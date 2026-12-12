/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): dormir y despertar en el FreeBSD mínimo: las colas de espera
    (sleepqueue(9)), condvar(9), sleep(9) y pause. Escrito desde sus páginas de manual.

    Cada canal (wchan) cae en una de CADENAS cadenas, cada una con su cerrojo y la lista de quienes duermen en ella.
    Quien duerme espera en su propia palabra (fbsd_hilo.despierto); quien despierta lo saca de la lista y la pone a 1.
    No hay señales: las esperas "interrumpibles" no se interrumpen nunca.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/proc.h>
#include <sys/sleepqueue.h>
#include <sys/condvar.h>
#include <sys/time.h>
#include "../plataforma.h"
#include "fbsd.h"

#define CADENAS 128

static struct cadena {
	volatile uint32_t cerrojo;
	struct fbsd_hilo *primero;
} cadenas[CADENAS];

static struct cadena *cadena_de(const void *canal)
{
	uintptr_t v = (uintptr_t)canal;
	return &cadenas[((v >> 3) ^ (v >> 10)) % CADENAS];
}

/* El cerrojo de una cadena: no usa curthread ni duerme más que lo justo (se toma un momento). */
static void cadena_cerrar(struct cadena *c)
{
	for (;;) {
		uint32_t v = 0;
		if (__atomic_compare_exchange_n(&c->cerrojo, &v, 1, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED))
			return;
		if (v == 1)
			__atomic_compare_exchange_n(&c->cerrojo, &v, 2, 0, __ATOMIC_RELAXED, __ATOMIC_RELAXED);
		plat_esperar(&c->cerrojo, 2, 0);
		v = 0;
		if (__atomic_compare_exchange_n(&c->cerrojo, &v, 2, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED))
			return;
	}
}

static void cadena_abrir(struct cadena *c)
{
	if (__atomic_exchange_n(&c->cerrojo, 0, __ATOMIC_RELEASE) == 2)
		plat_despertar(&c->cerrojo, 1);
}

void sleepq_lock(const void *wchan)
{
	cadena_cerrar(cadena_de(wchan));
}

void sleepq_release(const void *wchan)
{
	cadena_abrir(cadena_de(wchan));
}

void sleepq_add(const void *wchan, struct lock_object *lock, const char *wmesg, int flags, int queue)
{
	struct cadena *c = cadena_de(wchan);
	struct fbsd_hilo *h = fbsd_hilo_actual();
	h->canal = wchan;
	h->cola = queue;
	h->plazo_ns = 0;
	h->despierto = 0;
	h->siguiente = c->primero;
	c->primero = h;
	curthread->td_wchan = (void *)(uintptr_t)wchan;
	curthread->td_wmesg = wmesg;
}

static sbintime_t ahora_sbt(void)
{
	return nstosbt(fbsd_ahora_ns());
}

void sleepq_set_timeout_sbt(const void *wchan, sbintime_t sbt, sbintime_t pr, int flags)
{
	struct fbsd_hilo *h = fbsd_hilo_actual();
	if (!(flags & C_ABSOLUTE))
		sbt += ahora_sbt();
	h->plazo_ns = sbttons(sbt);
	if (h->plazo_ns == 0)
		h->plazo_ns = 1;
}

static void quitar(struct cadena *c, struct fbsd_hilo *h)
{
	for (struct fbsd_hilo **p = &c->primero; *p; p = &(*p)->siguiente)
		if (*p == h) {
			*p = h->siguiente;
			return;
		}
}

/* Duerme hasta que lo despierten o venza el plazo: 0, o EWOULDBLOCK si venció. Entra con la cadena cerrada y sale
   con ella abierta. */
static int dormir(const void *wchan)
{
	struct cadena *c = cadena_de(wchan);
	struct fbsd_hilo *h = fbsd_hilo_actual();
	uint64_t plazo = h->plazo_ns;
	cadena_abrir(c);
	for (;;) {
		if (__atomic_load_n(&h->despierto, __ATOMIC_ACQUIRE))
			break;
		uint64_t espera = 0;
		if (plazo) {
			uint64_t ahora = fbsd_ahora_ns();
			if (ahora >= plazo) {
				cadena_cerrar(c);
				int despierto = h->despierto;
				if (!despierto)
					quitar(c, h);
				cadena_abrir(c);
				if (!despierto) {
					curthread->td_wchan = NULL;
					return EWOULDBLOCK;
				}
				break;
			}
			espera = (plazo - ahora + 999) / 1000;
		}
		plat_esperar(&h->despierto, 0, espera);
	}
	curthread->td_wchan = NULL;
	return 0;
}

void sleepq_wait(const void *wchan, int pri) { dormir(wchan); }
int sleepq_wait_sig(const void *wchan, int pri) { return dormir(wchan); }
int sleepq_timedwait(const void *wchan, int pri) { return dormir(wchan); }
int sleepq_timedwait_sig(const void *wchan, int pri) { return dormir(wchan); }

static int despertar(const void *wchan, int queue, int todos)
{
	struct cadena *c = cadena_de(wchan);
	int n = 0;
	for (struct fbsd_hilo **p = &c->primero; *p;) {
		struct fbsd_hilo *h = *p;
		if (h->canal == wchan && h->cola == queue) {
			*p = h->siguiente;
			__atomic_store_n(&h->despierto, 1, __ATOMIC_RELEASE);
			plat_despertar(&h->despierto, 1);
			n++;
			if (!todos)
				break;
		} else
			p = &h->siguiente;
	}
	return n;
}

/* Las dos con la cadena cerrada (sleepq_lock), como en FreeBSD. */
void sleepq_signal(const void *wchan, int flags, int pri, int queue)
{
	despertar(wchan, queue, 0);
}

void sleepq_broadcast(const void *wchan, int flags, int pri, int queue)
{
	despertar(wchan, queue, 1);
}

u_int sleepq_sleepcnt(const void *wchan, int queue)
{
	u_int n = 0;
	for (struct fbsd_hilo *h = cadena_de(wchan)->primero; h; h = h->siguiente)
		n += h->canal == wchan && h->cola == queue;
	return n;
}

/* --- condvar(9) --- */

void cv_init(struct cv *cvp, const char *desc)
{
	cvp->cv_description = desc;
	cvp->cv_waiters = 0;
}

void cv_destroy(struct cv *cvp) { }

static int cv_esperar(struct cv *cvp, struct lock_object *lock, sbintime_t sbt, int flags)
{
	sleepq_lock(cvp);
	cvp->cv_waiters++;
	sleepq_add(cvp, lock, cvp->cv_description, SLEEPQ_CONDVAR, 0);
	if (sbt)
		sleepq_set_timeout_sbt(cvp, sbt, 0, flags);
	int compartido = fbsd_cerrojo_soltar(lock);
	int r = dormir(cvp);
	fbsd_cerrojo_tomar(lock, compartido);
	return r;
}

void _cv_wait(struct cv *cvp, struct lock_object *lock) { cv_esperar(cvp, lock, 0, 0); }
int _cv_wait_sig(struct cv *cvp, struct lock_object *lock) { return cv_esperar(cvp, lock, 0, 0); }

void _cv_wait_unlock(struct cv *cvp, struct lock_object *lock)
{
	cv_esperar(cvp, lock, 0, 0);
	fbsd_cerrojo_soltar(lock);
}

int _cv_timedwait_sbt(struct cv *cvp, struct lock_object *lock, sbintime_t sbt, sbintime_t pr, int flags)
{
	return cv_esperar(cvp, lock, sbt ? sbt : 1, flags);
}

int _cv_timedwait_sig_sbt(struct cv *cvp, struct lock_object *lock, sbintime_t sbt, sbintime_t pr, int flags)
{
	return cv_esperar(cvp, lock, sbt ? sbt : 1, flags);
}

void cv_signal(struct cv *cvp)
{
	sleepq_lock(cvp);
	if (cvp->cv_waiters > 0 && despertar(cvp, 0, 0))
		cvp->cv_waiters--;
	sleepq_release(cvp);
}

void cv_broadcastpri(struct cv *cvp, int pri)
{
	sleepq_lock(cvp);
	despertar(cvp, 0, 1);
	cvp->cv_waiters = 0;
	sleepq_release(cvp);
}

/* --- sleep(9) y pause(9) --- */

int _sleep(const void *chan, struct lock_object *lock, int pri, const char *wmesg, sbintime_t sbt, sbintime_t pr,
    int flags)
{
	sleepq_lock(chan);
	sleepq_add(chan, lock, wmesg, SLEEPQ_SLEEP, 0);
	if (sbt)
		sleepq_set_timeout_sbt(chan, sbt, pr, flags);
	int compartido = 0;
	if (lock)
		compartido = fbsd_cerrojo_soltar(lock);
	int r = dormir(chan);
	if (lock && !(pri & PDROP))
		fbsd_cerrojo_tomar(lock, compartido);
	return r;
}

void wakeup(const void *chan)
{
	sleepq_lock(chan);
	despertar(chan, 0, 1);
	sleepq_release(chan);
}

void wakeup_one(const void *chan)
{
	sleepq_lock(chan);
	despertar(chan, 0, 0);
	sleepq_release(chan);
}

int pause_sbt(const char *wmesg, sbintime_t sbt, sbintime_t pr, int flags)
{
	uint64_t ns = sbttons(sbt);
	if (flags & C_ABSOLUTE) {
		uint64_t ahora = fbsd_ahora_ns();
		ns = ns > ahora ? ns - ahora : 0;
	}
	plat_dormir_us((ns + 999) / 1000);
	return EWOULDBLOCK;
}
