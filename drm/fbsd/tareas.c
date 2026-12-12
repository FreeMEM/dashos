/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): las colas de tareas del FreeBSD mínimo: taskqueue(9) (de ella
    salen las colas de trabajo de la LinuxKPI) y los grupos (gtaskqueue, para los tasklet). Escrito desde la página de
    manual y las cabeceras.

    Cada cola tiene sus hilos (como mucho HILOS_MAX: la LinuxKPI pide tantos como CPU, y aquí cada hilo es una CPU
    virtual) y una lista ordenada por prioridad. Un grupo es una sola cola de gtask con un hilo.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/proc.h>
#include <sys/kthread.h>
#include <sys/sched.h>
#include <sys/unistd.h>
#include <sys/taskqueue.h>
#include <sys/gtaskqueue.h>
#include <sys/malloc.h>
#include <machine/stdarg.h>
#include "../plataforma.h"
#include "fbsd.h"

#define HILOS_MAX 4

struct taskqueue {
	const char *nombre;
	struct mtx cerrojo;
	STAILQ_HEAD(, task) tareas;
	int hilos;
	struct task *corriendo[HILOS_MAX];
	struct thread *td[HILOS_MAX];
	volatile uint32_t aviso;      /* cambia al entrar una tarea */
	volatile uint32_t acabadas;   /* cambia al acabar una */
	int cerrando;
};

struct taskqueue *taskqueue_thread;
struct taskqueue *taskqueue_fast;
struct taskqueue *taskqueue_swi;
struct taskqueue *taskqueue_swi_giant;

MALLOC_DEFINE(M_TAREAS, "tareas", "colas de tareas");

struct taskqueue *taskqueue_create(const char *name, int mflags, taskqueue_enqueue_fn enqueue, void *context)
{
	struct taskqueue *q = malloc(sizeof(*q), M_TAREAS, mflags | M_ZERO);
	if (q == NULL)
		return NULL;
	q->nombre = name;
	mtx_init(&q->cerrojo, "taskqueue", NULL, MTX_DEF);
	STAILQ_INIT(&q->tareas);
	return q;
}

struct taskqueue *taskqueue_create_fast(const char *name, int mflags, taskqueue_enqueue_fn enqueue, void *context)
{
	return taskqueue_create(name, mflags, enqueue, context);
}

void taskqueue_thread_enqueue(void *context) { }

static void trabajar(void *arg)
{
	struct taskqueue *q = arg;
	int yo = -1;
	mtx_lock(&q->cerrojo);
	for (int i = 0; i < q->hilos; i++)
		if (q->td[i] == curthread)
			yo = i;
	for (;;) {
		struct task *t = STAILQ_FIRST(&q->tareas);
		if (t == NULL) {
			if (q->cerrando)
				break;
			uint32_t visto = q->aviso;
			mtx_unlock(&q->cerrojo);
			plat_esperar(&q->aviso, visto, 0);
			mtx_lock(&q->cerrojo);
			continue;
		}
		STAILQ_REMOVE_HEAD(&q->tareas, ta_link);
		int pendientes = t->ta_pending;
		t->ta_pending = 0;
		if (yo >= 0)
			q->corriendo[yo] = t;
		mtx_unlock(&q->cerrojo);
		t->ta_func(t->ta_context, pendientes);
		mtx_lock(&q->cerrojo);
		if (yo >= 0)
			q->corriendo[yo] = NULL;
		q->acabadas++;
		plat_despertar(&q->acabadas, 0x7fffffff);
	}
	q->hilos--;
	q->acabadas++;
	mtx_unlock(&q->cerrojo);
	plat_despertar(&q->acabadas, 0x7fffffff);
	kthread_exit();
}

static int arrancar(struct taskqueue **qp, int count, const char *nombre)
{
	struct taskqueue *q = *qp;
	if (count > HILOS_MAX)
		count = HILOS_MAX;
	for (int i = 0; i < count; i++) {
		mtx_lock(&q->cerrojo);
		int n = q->hilos;
		if (n >= HILOS_MAX) {
			mtx_unlock(&q->cerrojo);
			break;
		}
		q->hilos++;
		mtx_unlock(&q->cerrojo);
		/* RFSTOPPED: el hilo no empieza hasta tener su sitio en q->td (trabajar lo busca ahí). */
		if (kthread_add(trabajar, q, NULL, &q->td[n], RFSTOPPED, 0, "%s", nombre) != 0)
			return ENOMEM;
		thread_lock(q->td[n]);
		sched_add(q->td[n], SRQ_BORING);
	}
	return 0;
}

int taskqueue_start_threads(struct taskqueue **tqp, int count, int pri, const char *name, ...)
{
	char nombre[MAXCOMLEN + 1];
	va_list ap;
	va_start(ap, name);
	vsnprintf(nombre, sizeof(nombre), name, ap);
	va_end(ap);
	return arrancar(tqp, count, nombre);
}

int taskqueue_start_threads_cpuset(struct taskqueue **tqp, int count, int pri, cpuset_t *mask, const char *name, ...)
{
	char nombre[MAXCOMLEN + 1];
	va_list ap;
	va_start(ap, name);
	vsnprintf(nombre, sizeof(nombre), name, ap);
	va_end(ap);
	return arrancar(tqp, count, nombre);
}

static int esta_en_cola(struct taskqueue *q, struct task *t)
{
	return t->ta_pending > 0;
}

static int corre(struct taskqueue *q, struct task *t)
{
	for (int i = 0; i < HILOS_MAX; i++)
		if (q->corriendo[i] == t)
			return 1;
	return 0;
}

int taskqueue_enqueue_flags(struct taskqueue *q, struct task *t, int flags)
{
	mtx_lock(&q->cerrojo);
	if (t->ta_pending) {
		if (flags & TASKQUEUE_FAIL_IF_PENDING) {
			mtx_unlock(&q->cerrojo);
			return EEXIST;
		}
		if (t->ta_pending < USHRT_MAX)
			t->ta_pending++;
		mtx_unlock(&q->cerrojo);
		return 0;
	}
	/* Por prioridad: delante de la primera de menos. */
	struct task *ant = NULL, *ins;
	STAILQ_FOREACH(ins, &q->tareas, ta_link) {
		if (ins->ta_priority < t->ta_priority)
			break;
		ant = ins;
	}
	if (ant)
		STAILQ_INSERT_AFTER(&q->tareas, ant, t, ta_link);
	else
		STAILQ_INSERT_HEAD(&q->tareas, t, ta_link);
	t->ta_pending = 1;
	q->aviso++;
	int sin_hilos = q->hilos == 0;
	mtx_unlock(&q->cerrojo);
	if (sin_hilos)
		arrancar(&q, 1, q->nombre);
	plat_despertar(&q->aviso, 1);
	return 0;
}

int taskqueue_enqueue(struct taskqueue *q, struct task *t)
{
	return taskqueue_enqueue_flags(q, t, 0);
}

int taskqueue_poll_is_busy(struct taskqueue *q, struct task *t)
{
	mtx_lock(&q->cerrojo);
	int r = esta_en_cola(q, t) || corre(q, t);
	mtx_unlock(&q->cerrojo);
	return r;
}

int taskqueue_cancel(struct taskqueue *q, struct task *t, u_int *pendp)
{
	mtx_lock(&q->cerrojo);
	u_int pendientes = t->ta_pending;
	if (pendientes) {
		STAILQ_REMOVE(&q->tareas, t, task, ta_link);
		t->ta_pending = 0;
	}
	int r = corre(q, t) ? EBUSY : 0;
	mtx_unlock(&q->cerrojo);
	if (pendp)
		*pendp = pendientes;
	return r;
}

void taskqueue_drain(struct taskqueue *q, struct task *t)
{
	mtx_lock(&q->cerrojo);
	while (esta_en_cola(q, t) || corre(q, t)) {
		uint32_t visto = q->acabadas;
		mtx_unlock(&q->cerrojo);
		plat_esperar(&q->acabadas, visto, 0);
		mtx_lock(&q->cerrojo);
	}
	mtx_unlock(&q->cerrojo);
}

void taskqueue_drain_all(struct taskqueue *q)
{
	mtx_lock(&q->cerrojo);
	for (;;) {
		int ocupada = !STAILQ_EMPTY(&q->tareas);
		for (int i = 0; i < HILOS_MAX; i++)
			ocupada |= q->corriendo[i] != NULL;
		if (!ocupada)
			break;
		uint32_t visto = q->acabadas;
		mtx_unlock(&q->cerrojo);
		plat_esperar(&q->acabadas, visto, 0);
		mtx_lock(&q->cerrojo);
	}
	mtx_unlock(&q->cerrojo);
}

void taskqueue_quiesce(struct taskqueue *q)
{
	taskqueue_drain_all(q);
}

int taskqueue_member(struct taskqueue *q, struct thread *td)
{
	for (int i = 0; i < HILOS_MAX; i++)
		if (q->td[i] == td)
			return 1;
	return 0;
}

void taskqueue_free(struct taskqueue *q)
{
	taskqueue_drain_all(q);
	mtx_lock(&q->cerrojo);
	q->cerrando = 1;
	q->aviso++;
	plat_despertar(&q->aviso, 0x7fffffff);
	while (q->hilos > 0) {
		uint32_t visto = q->acabadas;
		mtx_unlock(&q->cerrojo);
		plat_esperar(&q->acabadas, visto, 0);
		mtx_lock(&q->cerrojo);
	}
	mtx_unlock(&q->cerrojo);
	mtx_destroy(&q->cerrojo);
	free(q, M_TAREAS);
}

/* --- Los grupos (gtaskqueue): todos a una cola de gtask con un hilo --- */

struct gtaskqueue {
	struct mtx cerrojo;
	STAILQ_HEAD(, gtask) tareas;
	struct gtask *corriendo;
	volatile uint32_t aviso, acabadas;
};

struct taskqgroup {
	struct gtaskqueue *cola;
};

static struct gtaskqueue cola_grupos;
static struct taskqgroup grupo_softirq = { &cola_grupos };
struct taskqgroup *qgroup_softirq = &grupo_softirq;

static void trabajar_grupo(void *arg)
{
	struct gtaskqueue *q = arg;
	mtx_lock(&q->cerrojo);
	for (;;) {
		struct gtask *t = STAILQ_FIRST(&q->tareas);
		if (t == NULL) {
			uint32_t visto = q->aviso;
			mtx_unlock(&q->cerrojo);
			plat_esperar(&q->aviso, visto, 0);
			mtx_lock(&q->cerrojo);
			continue;
		}
		STAILQ_REMOVE_HEAD(&q->tareas, ta_link);
		t->ta_flags &= ~TASK_ENQUEUED;
		q->corriendo = t;
		mtx_unlock(&q->cerrojo);
		t->ta_func(t->ta_context);
		mtx_lock(&q->cerrojo);
		q->corriendo = NULL;
		q->acabadas++;
		plat_despertar(&q->acabadas, 0x7fffffff);
	}
}

int grouptaskqueue_enqueue(struct gtaskqueue *q, struct gtask *t)
{
	mtx_lock(&q->cerrojo);
	if (!(t->ta_flags & (TASK_ENQUEUED | TASK_NOENQUEUE))) {
		STAILQ_INSERT_TAIL(&q->tareas, t, ta_link);
		t->ta_flags |= TASK_ENQUEUED;
		q->aviso++;
	}
	mtx_unlock(&q->cerrojo);
	plat_despertar(&q->aviso, 1);
	return 0;
}

int taskqgroup_attach_cpu(struct taskqgroup *qg, struct grouptask *gt, void *uniq, int cpu, device_t dev,
    struct resource *irq, const char *name)
{
	gt->gt_taskqueue = qg->cola;
	gt->gt_uniq = uniq;
	if (name)
		strlcpy(gt->gt_name, name, sizeof(gt->gt_name));
	return 0;
}

void taskqgroup_attach(struct taskqgroup *qg, struct grouptask *gt, void *uniq, device_t dev, struct resource *irq,
    const char *name)
{
	taskqgroup_attach_cpu(qg, gt, uniq, 0, dev, irq, name);
}

void taskqgroup_detach(struct taskqgroup *qg, struct grouptask *gt)
{
	struct gtaskqueue *q = qg->cola;
	mtx_lock(&q->cerrojo);
	if (gt->gt_task.ta_flags & TASK_ENQUEUED) {
		STAILQ_REMOVE(&q->tareas, &gt->gt_task, gtask, ta_link);
		gt->gt_task.ta_flags &= ~TASK_ENQUEUED;
	}
	while (q->corriendo == &gt->gt_task) {
		uint32_t visto = q->acabadas;
		mtx_unlock(&q->cerrojo);
		plat_esperar(&q->acabadas, visto, 0);
		mtx_lock(&q->cerrojo);
	}
	mtx_unlock(&q->cerrojo);
	gt->gt_taskqueue = NULL;
}

void taskqgroup_drain_all(struct taskqgroup *qg)
{
	struct gtaskqueue *q = qg->cola;
	mtx_lock(&q->cerrojo);
	while (!STAILQ_EMPTY(&q->tareas) || q->corriendo) {
		uint32_t visto = q->acabadas;
		mtx_unlock(&q->cerrojo);
		plat_esperar(&q->acabadas, visto, 0);
		mtx_lock(&q->cerrojo);
	}
	mtx_unlock(&q->cerrojo);
}

void fbsd_tareas_iniciar(void)
{
	taskqueue_thread = taskqueue_create("thread", M_WAITOK, taskqueue_thread_enqueue, &taskqueue_thread);
	taskqueue_start_threads(&taskqueue_thread, 1, PWAIT, "taskq");
	taskqueue_fast = taskqueue_thread;
	taskqueue_swi = taskqueue_thread;
	taskqueue_swi_giant = taskqueue_thread;
	mtx_init(&cola_grupos.cerrojo, "grupos", NULL, MTX_DEF);
	STAILQ_INIT(&cola_grupos.tareas);
	if (kthread_add(trabajar_grupo, &cola_grupos, NULL, NULL, 0, 0, "softirq") != 0)
		fbsd_panico("no hay hilo para los grupos de tareas");
}
