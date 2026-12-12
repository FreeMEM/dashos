/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): el tiempo del FreeBSD mínimo: el reloj (nanotime y
    compañía), los ticks (y los jiffies de la LinuxKPI) y los callout(9). Escrito desde sus páginas de manual.

    Un hilo, "reloj", lleva las dos cosas: sube ticks cada 1/hz s y llama a cada callout cuando le toca. Duerme hasta
    el primero que venza o hasta el siguiente tic.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/proc.h>
#include <sys/kthread.h>
#include <sys/callout.h>
#include <sys/time.h>
#include "../plataforma.h"
#include "fbsd.h"

int hz = 100;
int tick = 1000000 / 100;
sbintime_t tick_sbt;
volatile int ticks;
unsigned long jiffies;   /* la LinuxKPI la lee como contador de tics (en FreeBSD es la misma memoria que ticks) */

static uint64_t inicio_ns;

uint64_t fbsd_ahora_ns(void)
{
	return plat_ahora_ns() - inicio_ns + 1000000000ULL;   /* el arranque es el segundo 1: el 0 no vale */
}

void binuptime(struct bintime *bt) { struct timespec ts; nanouptime(&ts); timespec2bintime(&ts, bt); }
void getbinuptime(struct bintime *bt) { binuptime(bt); }
void nanouptime(struct timespec *ts) { uint64_t n = fbsd_ahora_ns(); ts->tv_sec = n / 1000000000; ts->tv_nsec = n % 1000000000; }
void getnanouptime(struct timespec *ts) { nanouptime(ts); }
void microuptime(struct timeval *tv) { uint64_t n = fbsd_ahora_ns(); tv->tv_sec = n / 1000000000; tv->tv_usec = n % 1000000000 / 1000; }
void getmicrouptime(struct timeval *tv) { microuptime(tv); }

void nanotime(struct timespec *ts)
{
	uint64_t n = plat_hora_ns();
	ts->tv_sec = n / 1000000000;
	ts->tv_nsec = n % 1000000000;
}

void getnanotime(struct timespec *ts) { nanotime(ts); }
void microtime(struct timeval *tv) { uint64_t n = plat_hora_ns(); tv->tv_sec = n / 1000000000; tv->tv_usec = n % 1000000000 / 1000; }
void getmicrotime(struct timeval *tv) { microtime(tv); }

/* Cuántas veces pasó algo por segundo: eventratecheck(9) y ppsratecheck(9). */
int eventratecheck(struct timeval *lasttime, int *cureps, int maxeps)
{
	struct timeval ahora;
	microuptime(&ahora);
	if (ahora.tv_sec != lasttime->tv_sec) {
		*lasttime = ahora;
		*cureps = 1;
		return 1;
	}
	return maxeps < 0 || ++*cureps <= maxeps;
}

/* --- callout(9) --- */

#define CORRIENDO 0x4000   /* en c_iflags: su función está corriendo ahora en el hilo del reloj */

static struct mtx cerrojo_callout;
static TAILQ_HEAD(, callout) pendientes = TAILQ_HEAD_INITIALIZER(pendientes);
static volatile uint32_t aviso;            /* cambia cada vez que entra uno nuevo (el reloj se despierta) */
static volatile uint32_t acabados;         /* cambia cada vez que acaba una función (callout_drain espera) */
static struct thread *hilo_reloj;

void callout_init(struct callout *c, int mpsafe)
{
	__builtin_memset(c, 0, sizeof(*c));
	c->c_iflags = 0;
	c->c_flags = 0;
}

void _callout_init_lock(struct callout *c, struct lock_object *lock, int flags)
{
	callout_init(c, 1);
	c->c_lock = lock;
	c->c_flags = flags & (CALLOUT_RETURNUNLOCKED | CALLOUT_SHAREDLOCK);
}

int callout_reset_sbt_on(struct callout *c, sbintime_t sbt, sbintime_t prec, callout_func_t *func, void *arg,
    int cpu, int flags)
{
	int estaba = 0;
	if (!(flags & C_ABSOLUTE))
		sbt += nstosbt(fbsd_ahora_ns());
	mtx_lock_spin(&cerrojo_callout);
	if (c->c_iflags & CALLOUT_PENDING) {
		TAILQ_REMOVE(&pendientes, c, c_links.tqe);
		estaba = 1;
	}
	c->c_time = sbt;
	c->c_func = func;
	c->c_arg = arg;
	c->c_iflags |= CALLOUT_PENDING;
	c->c_flags |= CALLOUT_ACTIVE;
	TAILQ_INSERT_TAIL(&pendientes, c, c_links.tqe);
	__atomic_fetch_add(&aviso, 1, __ATOMIC_RELEASE);
	mtx_unlock_spin(&cerrojo_callout);
	plat_despertar(&aviso, 1);
	return estaba;
}

int callout_schedule_on(struct callout *c, int to_ticks, int cpu)
{
	return callout_reset_sbt_on(c, tick_sbt * to_ticks, 0, c->c_func, c->c_arg, cpu, 0);
}

int callout_schedule(struct callout *c, int to_ticks)
{
	return callout_schedule_on(c, to_ticks, -1);
}

int _callout_stop_safe(struct callout *c, int flags)
{
	int r = -1;
	mtx_lock_spin(&cerrojo_callout);
	if (c->c_iflags & CALLOUT_PENDING) {
		TAILQ_REMOVE(&pendientes, c, c_links.tqe);
		c->c_iflags &= ~CALLOUT_PENDING;
		r = 1;
	} else if (c->c_iflags & CORRIENDO) {
		r = 0;
		if ((flags & CS_DRAIN) && curthread != hilo_reloj) {
			while (c->c_iflags & CORRIENDO) {
				uint32_t visto = acabados;
				mtx_unlock_spin(&cerrojo_callout);
				plat_esperar(&acabados, visto, 10000);
				mtx_lock_spin(&cerrojo_callout);
			}
		}
	}
	c->c_flags &= ~CALLOUT_ACTIVE;
	mtx_unlock_spin(&cerrojo_callout);
	return r;
}

static void reloj(void *arg)
{
	uint64_t paso = 1000000000ULL / hz, siguiente_tic = fbsd_ahora_ns() + paso;
	for (;;) {
		uint64_t ahora = fbsd_ahora_ns();
		while (ahora >= siguiente_tic) {
			__atomic_fetch_add(&ticks, 1, __ATOMIC_RELAXED);
			__atomic_fetch_add(&jiffies, 1, __ATOMIC_RELAXED);
			siguiente_tic += paso;
		}
		mtx_lock_spin(&cerrojo_callout);
		struct callout *toca = NULL;
		uint64_t primero = siguiente_tic;
		struct callout *c;
		TAILQ_FOREACH(c, &pendientes, c_links.tqe) {
			uint64_t cuando = sbttons(c->c_time);
			if (cuando <= ahora) {
				toca = c;
				break;
			}
			if (cuando < primero)
				primero = cuando;
		}
		if (toca == NULL) {
			uint32_t visto = aviso;
			mtx_unlock_spin(&cerrojo_callout);
			plat_esperar(&aviso, visto, (primero - ahora + 999) / 1000);
			continue;
		}
		TAILQ_REMOVE(&pendientes, toca, c_links.tqe);
		toca->c_iflags = (toca->c_iflags & ~CALLOUT_PENDING) | CORRIENDO;
		callout_func_t *f = toca->c_func;
		void *a = toca->c_arg;
		struct lock_object *lock = toca->c_lock;
		int sin_soltar = toca->c_flags & CALLOUT_RETURNUNLOCKED;
		mtx_unlock_spin(&cerrojo_callout);
		if (lock)
			fbsd_cerrojo_tomar(lock, toca->c_flags & CALLOUT_SHAREDLOCK);
		/* Si lo pararon mientras se tomaba su cerrojo, ya no toca (callout(9): con cerrojo, parar es seguro). */
		if (lock && !(toca->c_flags & CALLOUT_ACTIVE)) {
			fbsd_cerrojo_soltar(lock);
		} else {
			f(a);
			if (lock && !sin_soltar)
				fbsd_cerrojo_soltar(lock);
		}
		mtx_lock_spin(&cerrojo_callout);
		toca->c_iflags &= ~CORRIENDO;
		mtx_unlock_spin(&cerrojo_callout);
		__atomic_fetch_add(&acabados, 1, __ATOMIC_RELEASE);
		plat_despertar(&acabados, 0x7fffffff);
	}
}

void fbsd_tiempo_iniciar(void)
{
	inicio_ns = plat_ahora_ns();
	tick_sbt = SBT_1S / hz;
	mtx_init(&cerrojo_callout, "callout", NULL, MTX_SPIN);
	if (kthread_add(reloj, NULL, NULL, &hilo_reloj, 0, 0, "reloj") != 0)
		fbsd_panico("no hay hilo para el reloj");
}
