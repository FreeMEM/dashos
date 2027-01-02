/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): lo que el proceso del controlador pide al sistema. Dos
    versiones: plataforma_dashos.c (las llamadas al kernel de DashOS) y plataforma_linux.c (un programa de Linux con
    un aparato de mentira, para probar la capa sin la Pi). El "FreeBSD mínimo" de fbsd/ solo habla con el sistema por
    aquí. Sin libc.

    La memoria (ver "La memoria del proceso" en docs/GPU_NATIVA_LOOP.md):
    - La "RAM física" del FreeBSD mínimo son trozos de memoria DMA (contiguos, hasta 4 MB, con su dirección de bus).
      Cada trozo se ve en DMAP_BASE + su dirección de bus: así PHYS_TO_DMAP y DMAP_TO_PHYS son una suma.
    - malloc(9) y las pilas van en memoria normal (con caché), en otra zona.
*/
#ifndef DASHOS_DRM_PLATAFORMA_H
#define DASHOS_DRM_PLATAFORMA_H

#ifdef _KERNEL
#include <sys/types.h>      /* dentro del FreeBSD mínimo: sus tipos */
#else
#include <stdint.h>
#include <stddef.h>
#endif

/* Dónde empieza la vista de la memoria DMA y la zona de la memoria normal (384 a 512 GB del proceso). */
#define PLAT_DMAP_BASE   0x6000000000ULL   /* 384 GB: + dirección de bus (hasta 64 GB) */
#define PLAT_NORMAL_BASE 0x7000000000ULL   /* 448 GB: montón, pilas y vistas (vmap), hasta 512 GB */
#define PLAT_NORMAL_FIN  0x8000000000ULL
#define PLAT_TROZO_MAX   (4u << 20)        /* lo más que da memoria_dma de una vez */

void plat_iniciar(void);
long plat_escribir(const char *s, size_t n);
__attribute__((noreturn)) void plat_salir(int codigo);

/* El reloj monótono y la hora del calendario, en nanosegundos (0 si no se sabe). */
uint64_t plat_ahora_ns(void);
uint64_t plat_hora_ns(void);
void plat_dormir_us(uint64_t us);

/* Esperar a que cambie una palabra (como futex): 0 si lo despertaron, 1 si ya no valía `valor`, 2 si venció el plazo
   (en µs; 0: sin plazo). Puede volver sin motivo: quien llama vuelve a mirar. */
int plat_esperar(volatile uint32_t *palabra, uint32_t valor, uint64_t plazo_us);
void plat_despertar(volatile uint32_t *palabra, uint32_t cuantos);

/* Un hilo que corre f(arg) con la pila [pila, pila + largo) y x18 = x18 (el pcpu del FreeBSD mínimo). Su número
   (>= 0) o un error negativo. Acaba con plat_hilo_salir. */
long plat_hilo_crear(void (*f)(void *), void *arg, void *pila, size_t largo, void *x18);
__attribute__((noreturn)) void plat_hilo_salir(void);

/* Memoria normal, a cero, proyectada para leer y escribir en `va` (alineada a 4 KB): 0 si fue bien. */
int plat_memoria(uintptr_t va, size_t largo);

/* Un trozo de memoria DMA de `largo` bytes (múltiplo de 4 KB, hasta PLAT_TROZO_MAX), a cero, proyectado en
   PLAT_DMAP_BASE + su dirección de bus: su número de trozo (>= 0), y en *bus la dirección. Error negativo si no hay. */
long plat_trozo(size_t largo, uint64_t *bus);
/* Proyecta otra vez el trozo entero en `va` (para juntar varios en una vista seguida, vmap): 0 si fue bien. */
int plat_trozo_proyectar(long trozo, uintptr_t va);
/* Suelta el trozo: su proyección en la DMAP y su llave. Si un programa lo tiene proyectado (plat_trozo_llave), sus
   páginas siguen hasta que lo quite. Solo cuando el aparato ya no lo usa. */
void plat_trozo_soltar(long trozo, uint64_t bus);
/* Una llave del trozo para darla a un programa: leer y escribir, y no puede pasarla a otro. Negativo si no hay. */
long plat_trozo_llave(long trozo);
/* Quita la proyección que empieza en `va` (de plat_memoria o plat_trozo_proyectar). */
void plat_quitar(uintptr_t va);

/* Canales y llaves, para el servicio de DRM (servicio.c). Los mensajes, como en docs/referencia/kernel.md. */
long plat_llave(const char *nombre);     /* la llave de nacimiento con ese nombre, o 0 */
#define PLAT_MENSAJE_MAX 256   /* lo más que mide un mensaje, y las llaves que lleva como mucho */
#define PLAT_LLAVES_MAX 8
/* Espera un mensaje: cuántos bytes, y en *num cuántas llaves. Negativo si se cerró, no cabe o venció el plazo (en µs;
   0: sin plazo). */
long plat_canal_leer(uint32_t canal, void *buf, size_t n, uint32_t *llaves, int max, int *num, uint64_t plazo_us);
/* 0 si se mandó; si no, las llaves siguen siendo de quien llama. Con la cola llena espera un poco (hasta 2 s). */
int plat_canal_escribir(uint32_t canal, const void *buf, size_t n, const uint32_t *llaves, int num);
void plat_llave_cerrar(uint32_t k);
long plat_memoria_tamano(uint32_t k);    /* los bytes de una llave de memoria, negativo si no lo es */
int plat_memoria_llave(uint32_t k, uintptr_t va);    /* proyecta una llave de memoria en `va`: 0 si fue bien */
uint64_t plat_azar(void);                /* 64 bits al azar, nunca 0 */
#define PLAT_VIAS_BASE   0x5000000000ULL   /* 320 GB: las ventanas de las vías del servicio */

/* El aparato: lo describe la plataforma (en DashOS, lo que le dio `inicio`; en Linux, uno de mentira). */
struct plat_recurso {
	const char *nombre;     /* reg-names del árbol ("hub", "core0"...) o "irq0", "irq1"... */
	uint64_t inicio;        /* dirección física de los registros, o número de interrupción */
	uint64_t largo;         /* bytes de registros; 0 en una interrupción */
	int es_irq;
};
struct plat_aparato {
	const char *compatible;
	int num_recursos;
	const struct plat_recurso *recursos;
};
/* Los aparatos que lleva este proceso (en `*lista`) y cuántos. */
int plat_aparatos(const struct plat_aparato **lista);
/* Proyecta los registros del recurso `r` del aparato `a` en `va`: 0 si fue bien. */
int plat_registros(int a, int r, uintptr_t va);
/* Espera a la interrupción del recurso `r` del aparato `a` (la primera vez la asocia): 0 cuando llega, negativo si
   no hay. Al atenderla, plat_irq_terminar la vuelve a abrir. */
int plat_irq_esperar(int a, int r);
void plat_irq_terminar(int a, int r);
/* Cuántas veces ha llegado la interrupción del recurso `r` del aparato `a` (para las pruebas). */
uint32_t plat_irq_llegadas(int a, int r);
/* El reinicio del aparato (en la Pi 5, el del bloque de energía "pm"): con hacer = 0 dice si lo hay (0 sí, negativo
   no); con hacer = 1 lo reinicia (0 si fue bien). */
int plat_reinicio(int a, int hacer);
/* Enciende el reloj del aparato (en la Pi, por el firmware) y devuelve su frecuencia en Hz (0 si no se sabe). */
unsigned long plat_reloj(int a, int encender);

#endif
