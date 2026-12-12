/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): los hilos del FreeBSD mínimo.

    - Cada hilo de FreeBSD es un hilo de la plataforma con su struct thread, su struct pcpu y lo nuestro (fbsd_hilo),
      en un bloque. x18 apunta a su pcpu, como en el kernel de FreeBSD en AArch64: curthread es leer [x18].
    - Cada hilo tiene su CPU virtual (de FBSD_CPUS): su cpuid y su copia de los datos por CPU (DPCPU). Así nada de lo
      que FreeBSD protege con critical_enter o sched_pin lo tocan dos hilos a la vez, sin tener que imitar que una CPU
      no se puede quitar a quien corre. critical_enter solo cuenta.
    - Un solo proceso, proc0, con todos los hilos.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/sx.h>
#include <sys/proc.h>
#include <sys/kthread.h>
#include <sys/sched.h>
#include <sys/smp.h>
#include <sys/pcpu.h>
#include <sys/unistd.h>
#include <sys/kdb.h>
#include <machine/stdarg.h>
#include "../plataforma.h"
#include "fbsd.h"

struct bloque_hilo {
	struct thread td;
	struct pcpu pc;
	struct fbsd_hilo h;
};

/* Lo que el kernel de FreeBSD tiene como variables globales. */
int mp_ncpus = FBSD_CPUS;
u_int mp_maxid = FBSD_CPUS - 1;
cpuset_t all_cpus;
uintptr_t dpcpu_off[MAXCPU];
bool scheduler_stopped;
u_char kdb_active;
const char *panicstr;
struct mtx Giant;
struct proclist allproc = LIST_HEAD_INITIALIZER(allproc);
struct sx allproc_lock;
int linux_alloc_current_noop(struct thread *td, int flags) { return 0; }
int (*lkpi_alloc_current)(struct thread *, int) = linux_alloc_current_noop;

struct proc proc0;
static struct ucred cred0;
static struct mtx cerrojo_cpus;
static uint64_t cpus_libres = ~0ULL;   /* un bit por CPU virtual libre */
static struct bloque_hilo *por_cpu[FBSD_CPUS];
static lwpid_t siguiente_tid = 100000;

static char *copias_dpcpu;

static void poner_x18(struct pcpu *pc)
{
#if defined(__aarch64__)
	__asm__ volatile("mov x18, %0" :: "r"(pc) : "memory");
#else
#error "Falta curthread en esta arquitectura"
#endif
}

struct fbsd_hilo *fbsd_hilo_de(struct thread *td)
{
	return &__containerof(td, struct bloque_hilo, td)->h;
}

struct fbsd_hilo *fbsd_hilo_actual(void)
{
	return fbsd_hilo_de(curthread);
}

static int cpu_tomar(void)
{
	mtx_lock_spin(&cerrojo_cpus);
	int cpu = cpus_libres ? __builtin_ctzll(cpus_libres) : -1;
	if (cpu >= 0)
		cpus_libres &= ~(1ULL << cpu);
	mtx_unlock_spin(&cerrojo_cpus);
	return cpu;
}

/* Un bloque nuevo, con su CPU virtual. NULL si no quedan. */
static struct bloque_hilo *bloque_nuevo(const char *nombre)
{
	struct bloque_hilo *b = fbsd_normal(sizeof(*b), 64);
	if (b == NULL)
		return NULL;
	__builtin_memset(b, 0, sizeof(*b));
	int cpu = por_cpu[0] == NULL ? 0 : cpu_tomar();   /* el primero (el principal) aún no tiene cerrojos */
	if (cpu < 0) {
		fbsd_normal_soltar(b);
		return NULL;
	}
	if (cpu == 0)
		cpus_libres &= ~1ULL;
	b->td.td_proc = &proc0;
	b->td.td_ucred = &cred0;
	b->td.td_tid = __atomic_fetch_add(&siguiente_tid, 1, __ATOMIC_RELAXED);
	b->td.td_lock = fbsd_cerrojo_hilos();
	b->td.td_priority = PVM;
	strlcpy(b->td.td_name, nombre, sizeof(b->td.td_name));
	TD_SET_STATE(&b->td, TDS_RUNNING);
	b->pc.pc_curthread = &b->td;
	b->pc.pc_cpuid = cpu;
	b->pc.pc_dynamic = dpcpu_off[cpu];
	b->h.td = &b->td;
	b->h.pc = &b->pc;
	b->h.cpu = cpu;
	por_cpu[cpu] = b;
	return b;
}

void fbsd_hilos_iniciar(void)
{
	size_t largo = DPCPU_BYTES;
	for (int i = 0; i < FBSD_CPUS; i++)
		CPU_SET(i, &all_cpus);
	if (largo) {
		copias_dpcpu = fbsd_normal(largo * FBSD_CPUS, 64);
		for (int i = 0; i < FBSD_CPUS; i++) {
			__builtin_memcpy(copias_dpcpu + i * largo, (void *)DPCPU_START, largo);
			dpcpu_off[i] = (uintptr_t)(copias_dpcpu + i * largo) - DPCPU_START;
		}
	}
	proc0.p_pid = 1;
	proc0.p_state = PRS_NORMAL;
	proc0.p_ucred = &cred0;
	strlcpy(proc0.p_comm, "drm", sizeof(proc0.p_comm));
	TAILQ_INIT(&proc0.p_threads);
	struct bloque_hilo *b = bloque_nuevo("principal");
	poner_x18(&b->pc);
	/* Ya hay curthread: los cerrojos se pueden iniciar. */
	fbsd_cerrojos_iniciar();
	mtx_init(&cerrojo_cpus, "cpus", NULL, MTX_SPIN);
	mtx_init(&proc0.p_mtx, "proc0", NULL, MTX_DEF | MTX_DUPOK);
	mtx_init(&proc0.p_slock, "proc0 giro", NULL, MTX_SPIN);
	mtx_init(&Giant, "Giant", NULL, MTX_DEF | MTX_RECURSE);
	sx_init(&allproc_lock, "allproc");
	LIST_INSERT_HEAD(&allproc, &proc0, p_list);
	TAILQ_INSERT_TAIL(&proc0.p_threads, &b->td, td_plist);
	proc0.p_numthreads = 1;
}

/* --- kthread(9) --- */

static void hilo_empieza(void *arg)
{
	struct bloque_hilo *b = arg;
	while (__atomic_load_n(&b->h.arrancar, __ATOMIC_ACQUIRE) == 0)
		plat_esperar(&b->h.arrancar, 0, 0);
	b->h.funcion(b->h.arg);
	kthread_exit();
}

int kthread_add(void (*func)(void *), void *arg, struct proc *p, struct thread **newtdp, int flags, int pages,
    const char *fmt, ...)
{
	char nombre[MAXCOMLEN + 1];
	va_list ap;
	va_start(ap, fmt);
	vsnprintf(nombre, sizeof(nombre), fmt, ap);
	va_end(ap);
	struct bloque_hilo *b = bloque_nuevo(nombre);
	if (b == NULL) {
		printf("kthread_add %s: no quedan CPU virtuales (%d hilos)\n", nombre, FBSD_CPUS);
		return (ENOMEM);
	}
	b->h.funcion = func;
	b->h.arg = arg;
	b->h.largo_pila = (pages ? pages : 16) * PAGE_SIZE;
	b->h.pila = fbsd_normal(b->h.largo_pila, 16);
	b->h.arrancar = (flags & RFSTOPPED) ? 0 : 1;
	PROC_LOCK(&proc0);
	TAILQ_INSERT_TAIL(&proc0.p_threads, &b->td, td_plist);
	proc0.p_numthreads++;
	PROC_UNLOCK(&proc0);
	if (newtdp)
		*newtdp = &b->td;
	if (b->h.pila == NULL || plat_hilo_crear(hilo_empieza, b, b->h.pila, b->h.largo_pila, &b->pc) < 0)
		fbsd_panico("kthread_add %s: no se pudo crear el hilo", nombre);
	return (0);
}

int kproc_kthread_add(void (*func)(void *), void *arg, struct proc **procptr, struct thread **tdptr, int flags,
    int pages, const char *procname, const char *fmt, ...)
{
	char nombre[MAXCOMLEN + 1];
	va_list ap;
	va_start(ap, fmt);
	vsnprintf(nombre, sizeof(nombre), fmt, ap);
	va_end(ap);
	if (procptr)
		*procptr = &proc0;
	return kthread_add(func, arg, &proc0, tdptr, flags, pages, "%s", nombre);
}

void kthread_exit(void)
{
	struct bloque_hilo *b = __containerof(curthread, struct bloque_hilo, td);
	PROC_LOCK(&proc0);
	TAILQ_REMOVE(&proc0.p_threads, &b->td, td_plist);
	proc0.p_numthreads--;
	PROC_UNLOCK(&proc0);
	/* El bloque y la pila se quedan (la pila es la que usa este hilo hasta el final); la CPU virtual se suelta. */
	mtx_lock_spin(&cerrojo_cpus);
	por_cpu[b->h.cpu] = NULL;
	cpus_libres |= 1ULL << b->h.cpu;
	mtx_unlock_spin(&cerrojo_cpus);
	plat_hilo_salir();
}

/* --- El planificador: lo hace la plataforma. Aquí solo arrancar los hilos parados. --- */

void sched_add(struct thread *td, int flags)
{
	struct fbsd_hilo *h = fbsd_hilo_de(td);
	if ((flags & SRQ_HOLDTD) == 0)
		thread_unlock(td);
	__atomic_store_n(&h->arrancar, 1, __ATOMIC_RELEASE);
	plat_despertar(&h->arrancar, 1);
}

void sched_prio(struct thread *td, u_char prio) { td->td_priority = prio; }
void sched_bind(struct thread *td, int cpu) { }
void sched_unbind(struct thread *td) { }
int sched_is_bound(struct thread *td) { return 0; }

void critical_enter_KBI(void)
{
	curthread->td_critnest++;
}

void critical_exit_KBI(void)
{
	curthread->td_critnest--;
}

void mi_switch(int flags)
{
	plat_dormir_us(0);
}

void smp_no_rendezvous_barrier(void *arg) { }

void smp_rendezvous(void (*setup)(void *), void (*action)(void *), void (*teardown)(void *), void *arg)
{
	/* Cada CPU virtual es un hilo: lo de cada CPU se hace aquí, una vez (basta para lo que lo usa: barreras). */
	if (setup && setup != smp_no_rendezvous_barrier)
		setup(arg);
	if (action)
		action(arg);
	if (teardown && teardown != smp_no_rendezvous_barrier)
		teardown(arg);
}

void thread_reap_barrier(void) { }
void tdsignal(struct thread *td, int sig) { }

struct thread *tdfind(lwpid_t tid, pid_t pid)
{
	struct thread *td;
	if (pid != -1 && pid != proc0.p_pid)
		return NULL;
	PROC_LOCK(&proc0);
	TAILQ_FOREACH(td, &proc0.p_threads, td_plist)
		if (td->td_tid == tid)
			return td;   /* con el proceso tomado, como FreeBSD */
	PROC_UNLOCK(&proc0);
	return NULL;
}

struct proc *pfind(pid_t pid)
{
	if (pid != proc0.p_pid)
		return NULL;
	PROC_LOCK(&proc0);
	return &proc0;
}
