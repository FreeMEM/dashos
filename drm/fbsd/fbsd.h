/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): lo que comparten los ficheros del "FreeBSD mínimo" (fbsd/).
    Se compilan con las cabeceras del kernel de FreeBSD (third_party/freebsd), como si fueran parte de él.
*/
#ifndef DASHOS_DRM_FBSD_H
#define DASHOS_DRM_FBSD_H

#include <sys/types.h>

/* Las clases de cerrojo (lo_flags, LO_CLASSINDEX): así cv_wait y _sleep saben soltarlo y volverlo a tomar. */
#define FBSD_CLASE_MTX  1
#define FBSD_CLASE_GIRO 2
#define FBSD_CLASE_SX   3
#define FBSD_CLASE_RW   4
struct lock_object;
/* Suelta el cerrojo y dice cómo estaba (1 compartido); fbsd_cerrojo_tomar lo vuelve a tomar igual. */
int fbsd_cerrojo_soltar(struct lock_object *lo);
void fbsd_cerrojo_tomar(struct lock_object *lo, int compartido);

/* Cuántos hilos puede haber vivos a la vez: cada uno tiene su CPU virtual (su cpuid y su copia de los datos por CPU),
   así lo que FreeBSD protege con critical_enter o sched_pin no lo comparten dos hilos nunca. */
#define FBSD_CPUS 64

struct thread;
struct mtx;

/* Una tabla de descriptores (ficheros.c): la de cada programa al que se atiende, o la del propio proceso. */
#define FBSD_DESCRIPTORES 256
struct fbsd_ficheros {
	void *de[FBSD_DESCRIPTORES];        /* struct file *, que para la LinuxKPI se llama de otra forma */
};
int fbsd_cerrar(int fd);                             /* cierra un descriptor de la tabla del hilo que llama: 0 o un errno */
void fbsd_cerrar_todos(struct fbsd_ficheros *t);     /* la vacía, cuando su programa se va */

/* Lo que copia de "usuario" el hilo que llama, mientras atiende a un programa (servicio.c): 0 o un errno. Con las dos a
   NULL (los demás hilos), copyin y copyout copian dentro de este proceso. */
struct fbsd_usuario {
	int (*dentro)(void *yo, uint64_t dir, void *a, size_t largo);
	int (*fuera)(void *yo, const void *de, uint64_t dir, size_t largo);
	void *yo;
	struct fbsd_ficheros *ficheros;     /* sus descriptores: los números de un programa no valen en otro */
};

/* El hilo de FreeBSD y lo nuestro de cada hilo, juntos (hilos.c). */
struct fbsd_hilo {
	struct thread *td;
	struct pcpu *pc;
	int cpu;                            /* su CPU virtual */
	volatile uint32_t despierto;        /* sleepq: 1 cuando lo despiertan */
	volatile uint32_t arrancar;         /* kthread_add con RFSTOPPED: espera a sched_add */
	const void *canal;                  /* sleepq: dónde duerme */
	int cola;
	uint64_t plazo_ns;                  /* sleepq_set_timeout_sbt: 0 sin plazo */
	struct fbsd_hilo *siguiente;        /* en la cadena de su canal */
	void (*funcion)(void *);
	void *arg;
	void *pila;
	size_t largo_pila;
	struct fbsd_usuario *usuario;       /* el programa al que atiende este hilo, o NULL */
};

struct fbsd_hilo *fbsd_hilo_actual(void);
struct fbsd_hilo *fbsd_hilo_de(struct thread *td);

/* Arranque (principal.c los llama en este orden). */
void fbsd_hilos_iniciar(void);          /* el hilo principal pasa a ser un hilo de FreeBSD */
void fbsd_cerrojos_iniciar(void);
void fbsd_memoria_iniciar(void);
void fbsd_tiempo_iniciar(void);         /* el reloj (ticks) y los callout */
void fbsd_tareas_iniciar(void);         /* taskqueue_thread y los grupos */
void fbsd_sysinit(void);                /* los SYSINIT, por orden */

__attribute__((noreturn, format(printf, 1, 2))) void fbsd_panico(const char *fmt, ...);
uint64_t fbsd_ahora_ns(void);
struct mtx *fbsd_cerrojo_hilos(void);

/* Memoria normal del proceso (memoria.c): para malloc(9) y las pilas. */
void *fbsd_normal(size_t largo, size_t alineacion);
void fbsd_normal_soltar(void *p);
/* Páginas de un trozo de DMA entero, para un solo dueño (drm_gem_get_pages): así se puede ver seguido con vmap. */
struct vm_page;
struct vm_page *fbsd_trozo_entero(size_t largo);
/* El trozo de una página y cuántas páginas tiene: su número (de plat_trozo), o negativo si no es de ninguno. */
long fbsd_trozo_numero(struct vm_page *m, size_t *paginas);


/* Los registros de un aparato que empiezan en la dirección física `pa` (ioremap; aparatos.c). NULL si no son de
   ningún aparato de este proceso. */
void *fbsd_registros(uint64_t pa, size_t largo);

#endif
