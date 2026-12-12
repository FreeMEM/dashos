/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): los cerrojos del kernel de FreeBSD (mtx, sx, rwlock) que
    piden la LinuxKPI y drm-kmod, en un proceso. Escrito desde las páginas de manual de FreeBSD (mutex(9), sx(9),
    rwlock(9)) y sus cabeceras (BSD), que fijan cómo se ve la palabra del cerrojo: el dueño (el struct thread) en los
    bits altos y las marcas abajo, porque mtx_owned, sx_xlocked y rw_wowned la leen directamente.

    Los hilos que esperan duermen en la mitad baja de la palabra (plat_esperar, como un futex) y quien suelta un
    cerrojo con la marca de esperas los despierta a todos. Los mtx de giro (MTX_SPIN) son como los otros: en un proceso
    no hay interrupciones que cerrar.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/sx.h>
#include <sys/rwlock.h>
#include <sys/proc.h>
#include "../plataforma.h"
#include "fbsd.h"

/* Como en kern_mutex.c y kern_rwlock.c: del puntero a la palabra del cerrojo al cerrojo. */
#define mtxlock2mtx(c) (__containerof(c, struct mtx, mtx_lock))
#define rwlock2rw(c) (__containerof(c, struct rwlock, rw_lock))

/* --- La espera en la palabra --- */

static inline volatile uint32_t *mitad_baja(volatile uintptr_t *c)
{
	return (volatile uint32_t *)c;   /* AArch64 y x86-64 son little-endian */
}

static void dormir_en(volatile uintptr_t *c, uintptr_t visto)
{
	plat_esperar(mitad_baja(c), (uint32_t)visto, 0);
}

static void despertar_en(volatile uintptr_t *c)
{
	plat_despertar(mitad_baja(c), 0x7fffffff);
}

/* --- mtx(9) --- */

#define MTX_ESPERAN MTX_WAITERS

void _mtx_init(volatile uintptr_t *c, const char *name, const char *type, int opts)
{
	struct mtx *m = mtxlock2mtx(c);
	m->lock_object.lo_name = name;
	m->lock_object.lo_flags = LO_INITIALIZED | ((opts & MTX_RECURSE) ? LO_RECURSABLE : 0) |
	    ((opts & MTX_SPIN) ? FBSD_CLASE_GIRO : FBSD_CLASE_MTX) << LO_CLASSSHIFT;
	m->lock_object.lo_data = 0;
	*c = MTX_UNOWNED;
}

void _mtx_destroy(volatile uintptr_t *c)
{
	struct mtx *m = mtxlock2mtx(c);
	*c = MTX_DESTROYED;
	m->lock_object.lo_flags &= ~LO_INITIALIZED;
}

void mtx_sysinit(const void *arg)
{
	const struct mtx_args *a = arg;
	mtx_init((struct mtx *)a->ma_mtx, a->ma_desc, NULL, a->ma_opts);
}

static void mtx_tomar(volatile uintptr_t *c, int recursable)
{
	uintptr_t td = (uintptr_t)curthread;
	struct mtx *m = mtxlock2mtx(c);
	uintptr_t nuevo = td;
	for (;;) {
		uintptr_t v = *c;
		if ((v & ~MTX_FLAGMASK) == td) {
			if (!recursable && !(m->lock_object.lo_flags & LO_RECURSABLE))
				fbsd_panico("mtx %s: recursión sin MTX_RECURSE", m->lock_object.lo_name);
			m->lock_object.lo_data++;
			__atomic_fetch_or(c, MTX_RECURSED, __ATOMIC_RELAXED);
			return;
		}
		if (v == MTX_UNOWNED) {
			if (__atomic_compare_exchange_n(c, &v, nuevo, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED))
				return;
			continue;
		}
		if (!(v & MTX_ESPERAN) &&
		    !__atomic_compare_exchange_n(c, &v, v | MTX_ESPERAN, 0, __ATOMIC_RELAXED, __ATOMIC_RELAXED))
			continue;
		dormir_en(c, v | MTX_ESPERAN);
		/* Quien despertó no sabe si quedan otros: entra con la marca puesta. */
		nuevo = td | MTX_ESPERAN;
	}
}

static void mtx_soltar(volatile uintptr_t *c)
{
	struct mtx *m = mtxlock2mtx(c);
	if (m->lock_object.lo_data > 0) {
		if (--m->lock_object.lo_data == 0)
			__atomic_fetch_and(c, ~(uintptr_t)MTX_RECURSED, __ATOMIC_RELAXED);
		return;
	}
	uintptr_t v = __atomic_exchange_n(c, MTX_UNOWNED, __ATOMIC_RELEASE);
	if (v & MTX_ESPERAN)
		despertar_en(c);
}

void __mtx_lock_flags(volatile uintptr_t *c, int opts, const char *file, int line)
{
	mtx_tomar(c, opts & MTX_RECURSE);
}

void __mtx_unlock_flags(volatile uintptr_t *c, int opts, const char *file, int line)
{
	mtx_soltar(c);
}

void __mtx_lock_spin_flags(volatile uintptr_t *c, int opts, const char *file, int line)
{
	critical_enter();
	mtx_tomar(c, opts & MTX_RECURSE);
}

void __mtx_unlock_spin_flags(volatile uintptr_t *c, int opts, const char *file, int line)
{
	mtx_soltar(c);
	critical_exit();
}

int _mtx_trylock_flags_(volatile uintptr_t *c, int opts, const char *file, int line)
{
	uintptr_t td = (uintptr_t)curthread, v = MTX_UNOWNED;
	struct mtx *m = mtxlock2mtx(c);
	if ((*c & ~MTX_FLAGMASK) == td && (m->lock_object.lo_flags & LO_RECURSABLE)) {
		m->lock_object.lo_data++;
		__atomic_fetch_or(c, MTX_RECURSED, __ATOMIC_RELAXED);
		return 1;
	}
	return __atomic_compare_exchange_n(c, &v, td, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED);
}

int __mtx_trylock_spin_flags(volatile uintptr_t *c, int opts, const char *file, int line)
{
	critical_enter();
	if (_mtx_trylock_flags_(c, opts, file, line))
		return 1;
	critical_exit();
	return 0;
}

/* El cerrojo de cada hilo (thread_lock): uno para todos basta, se toma poco y un rato. */
static struct mtx cerrojo_hilos;

void fbsd_cerrojos_iniciar(void)
{
	mtx_init(&cerrojo_hilos, "hilos", NULL, MTX_SPIN | MTX_RECURSE);
}

void thread_lock_flags_(struct thread *td, int opts, const char *file, int line)
{
	__mtx_lock_spin_flags(&cerrojo_hilos.mtx_lock, opts, file, line);
	td->td_lock = &cerrojo_hilos;
}

struct mtx *fbsd_cerrojo_hilos(void)
{
	return &cerrojo_hilos;
}

/* --- sx(9) y rwlock(9): la misma codificación (compartido con su cuenta, o exclusivo con su dueño) --- */

#define LE_COMPARTIDO 0x01        /* SX_LOCK_SHARED, RW_LOCK_READ */
#define LE_ESPERAN    0x06        /* las dos marcas de esperas */
#define LE_RECURSIVO  0x10        /* SX_LOCK_RECURSED, RW_LOCK_WRITER_RECURSED */
#define LE_MARCAS     0x1f
#define LE_UNO        (1 << 5)    /* un lector más */
#define LE_LIBRE      LE_COMPARTIDO

static void le_marcar_espera(volatile uintptr_t *c, uintptr_t v)
{
	if (!(v & LE_ESPERAN) &&
	    !__atomic_compare_exchange_n(c, &v, v | LE_ESPERAN, 0, __ATOMIC_RELAXED, __ATOMIC_RELAXED))
		return;   /* cambió: quien llama vuelve a mirar */
	dormir_en(c, v | LE_ESPERAN);
}

static void le_compartido(volatile uintptr_t *c)
{
	for (;;) {
		uintptr_t v = *c;
		if (v & LE_COMPARTIDO) {
			if (__atomic_compare_exchange_n(c, &v, v + LE_UNO, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED))
				return;
			continue;
		}
		le_marcar_espera(c, v);
	}
}

static void le_soltar_compartido(volatile uintptr_t *c)
{
	for (;;) {
		uintptr_t v = *c;
		uintptr_t nuevo = v - LE_UNO;
		int ultimo = (nuevo & ~(uintptr_t)LE_MARCAS) == 0;
		if (ultimo)
			nuevo = LE_LIBRE;
		if (__atomic_compare_exchange_n(c, &v, nuevo, 0, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) {
			if (ultimo && (v & LE_ESPERAN))
				despertar_en(c);
			return;
		}
	}
}

/* Exclusivo: 1 si lo tomó. `recursion` apunta a la cuenta de recursión del cerrojo (lo_data). */
static int le_exclusivo(volatile uintptr_t *c, u_int *recursion, int recursable, int probar)
{
	uintptr_t td = (uintptr_t)curthread, nuevo = td;
	for (;;) {
		uintptr_t v = *c;
		if ((v & ~(uintptr_t)LE_MARCAS) == td && !(v & LE_COMPARTIDO)) {
			if (!recursable)
				fbsd_panico("sx/rw: recursión sin permiso");
			(*recursion)++;
			__atomic_fetch_or(c, LE_RECURSIVO, __ATOMIC_RELAXED);
			return 1;
		}
		if (v == LE_LIBRE || v == (LE_LIBRE | LE_ESPERAN)) {
			if (__atomic_compare_exchange_n(c, &v, nuevo | (v & LE_ESPERAN), 0, __ATOMIC_ACQUIRE,
			    __ATOMIC_RELAXED))
				return 1;
			continue;
		}
		if (probar)
			return 0;
		le_marcar_espera(c, v);
		nuevo = td | LE_ESPERAN;
	}
}

static void le_soltar_exclusivo(volatile uintptr_t *c, u_int *recursion)
{
	if (*recursion > 0) {
		if (--*recursion == 0)
			__atomic_fetch_and(c, ~(uintptr_t)LE_RECURSIVO, __ATOMIC_RELAXED);
		return;
	}
	uintptr_t v = __atomic_exchange_n(c, LE_LIBRE, __ATOMIC_RELEASE);
	if (v & LE_ESPERAN)
		despertar_en(c);
}

void sx_init_flags(struct sx *sx, const char *description, int opts)
{
	sx->lock_object.lo_name = description;
	sx->lock_object.lo_flags = LO_INITIALIZED | ((opts & SX_RECURSE) ? LO_RECURSABLE : 0) |
	    FBSD_CLASE_SX << LO_CLASSSHIFT;
	sx->lock_object.lo_data = 0;
	sx->sx_lock = LE_LIBRE;
}

void sx_destroy(struct sx *sx)
{
	sx->sx_lock = SX_LOCK_DESTROYED;
	sx->lock_object.lo_flags &= ~LO_INITIALIZED;
}

void sx_sysinit(const void *arg)
{
	struct sx_args *a = arg;
	sx_init_flags(a->sa_sx, a->sa_desc, a->sa_flags);
}

int _sx_slock(struct sx *sx, int opts, const char *file, int line)
{
	le_compartido(&sx->sx_lock);
	return 0;
}

void _sx_sunlock(struct sx *sx, const char *file, int line)
{
	le_soltar_compartido(&sx->sx_lock);
}

int _sx_xlock(struct sx *sx, int opts, const char *file, int line)
{
	le_exclusivo(&sx->sx_lock, &sx->lock_object.lo_data, sx->lock_object.lo_flags & LO_RECURSABLE, 0);
	return 0;
}

void _sx_xunlock(struct sx *sx, const char *file, int line)
{
	le_soltar_exclusivo(&sx->sx_lock, &sx->lock_object.lo_data);
}

int sx_try_xlock_(struct sx *sx, const char *file, int line)
{
	return le_exclusivo(&sx->sx_lock, &sx->lock_object.lo_data, sx->lock_object.lo_flags & LO_RECURSABLE, 1);
}

int sx_try_slock_(struct sx *sx, const char *file, int line)
{
	uintptr_t v = sx->sx_lock;
	return (v & LE_COMPARTIDO) &&
	    __atomic_compare_exchange_n(&sx->sx_lock, &v, v + LE_UNO, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED);
}

void sx_downgrade_(struct sx *sx, const char *file, int line)
{
	uintptr_t v = __atomic_exchange_n(&sx->sx_lock, LE_LIBRE + LE_UNO, __ATOMIC_RELEASE);
	if (v & LE_ESPERAN)
		despertar_en(&sx->sx_lock);
}

void _rw_init_flags(volatile uintptr_t *c, const char *name, int opts)
{
	struct rwlock *rw = rwlock2rw(c);
	rw->lock_object.lo_name = name;
	rw->lock_object.lo_flags = LO_INITIALIZED | ((opts & RW_RECURSE) ? LO_RECURSABLE : 0) |
	    FBSD_CLASE_RW << LO_CLASSSHIFT;
	rw->lock_object.lo_data = 0;
	*c = LE_LIBRE;
}

void _rw_destroy(volatile uintptr_t *c)
{
	*c = RW_DESTROYED;
	rwlock2rw(c)->lock_object.lo_flags &= ~LO_INITIALIZED;
}

void __rw_rlock(volatile uintptr_t *c, const char *file, int line)
{
	le_compartido(c);
}

void _rw_runlock_cookie(volatile uintptr_t *c, const char *file, int line)
{
	le_soltar_compartido(c);
}

void _rw_wlock_cookie(volatile uintptr_t *c, const char *file, int line)
{
	struct rwlock *rw = rwlock2rw(c);
	le_exclusivo(c, &rw->lock_object.lo_data, rw->lock_object.lo_flags & LO_RECURSABLE, 0);
}

void _rw_wunlock_cookie(volatile uintptr_t *c, const char *file, int line)
{
	le_soltar_exclusivo(c, &rwlock2rw(c)->lock_object.lo_data);
}

int __rw_try_wlock(volatile uintptr_t *c, const char *file, int line)
{
	struct rwlock *rw = rwlock2rw(c);
	return le_exclusivo(c, &rw->lock_object.lo_data, rw->lock_object.lo_flags & LO_RECURSABLE, 1);
}

/* --- Soltar y volver a tomar un cerrojo cualquiera (cv_wait, _sleep): de qué clase es y cómo estaba tomado --- */

int fbsd_cerrojo_soltar(struct lock_object *lo)
{
	switch (LO_CLASSINDEX(lo)) {
	case FBSD_CLASE_MTX:
		__mtx_unlock_flags(&((struct mtx *)lo)->mtx_lock, 0, NULL, 0);
		return 0;
	case FBSD_CLASE_GIRO:
		__mtx_unlock_spin_flags(&((struct mtx *)lo)->mtx_lock, 0, NULL, 0);
		return 0;
	case FBSD_CLASE_SX: {
		struct sx *sx = (struct sx *)lo;
		if (sx->sx_lock & LE_COMPARTIDO) {
			_sx_sunlock(sx, NULL, 0);
			return 1;
		}
		_sx_xunlock(sx, NULL, 0);
		return 0;
	}
	case FBSD_CLASE_RW: {
		struct rwlock *rw = (struct rwlock *)lo;
		if (rw->rw_lock & LE_COMPARTIDO) {
			_rw_runlock_cookie(&rw->rw_lock, NULL, 0);
			return 1;
		}
		_rw_wunlock_cookie(&rw->rw_lock, NULL, 0);
		return 0;
	}
	}
	fbsd_panico("cerrojo %s de clase %d", lo->lo_name, (int)LO_CLASSINDEX(lo));
}

void fbsd_cerrojo_tomar(struct lock_object *lo, int compartido)
{
	switch (LO_CLASSINDEX(lo)) {
	case FBSD_CLASE_MTX:
		__mtx_lock_flags(&((struct mtx *)lo)->mtx_lock, 0, NULL, 0);
		return;
	case FBSD_CLASE_GIRO:
		__mtx_lock_spin_flags(&((struct mtx *)lo)->mtx_lock, 0, NULL, 0);
		return;
	case FBSD_CLASE_SX:
		if (compartido)
			_sx_slock((struct sx *)lo, 0, NULL, 0);
		else
			_sx_xlock((struct sx *)lo, 0, NULL, 0);
		return;
	case FBSD_CLASE_RW:
		if (compartido)
			__rw_rlock(&((struct rwlock *)lo)->rw_lock, NULL, 0);
		else
			_rw_wlock_cookie(&((struct rwlock *)lo)->rw_lock, NULL, 0);
		return;
	}
	fbsd_panico("cerrojo %s de clase %d", lo->lo_name, (int)LO_CLASSINDEX(lo));
}
