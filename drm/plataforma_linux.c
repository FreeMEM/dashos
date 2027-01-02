/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): la plataforma (plataforma.h) como programa de Linux en AArch64,
    para probar la capa sin la Pi (con qemu-aarch64 en el PC). Sin libc: las llamadas de Linux van a mano.

    - La "memoria DMA" son trozos de memfd con direcciones de bus inventadas (desde 0x10000000), para poder verlos en
      dos sitios (DMAP y las vistas).
    - El aparato es de mentira: sus registros son memoria normal con los valores que le pone quien prueba
      (plat_linux_registros) y sus interrupciones las lanza plat_linux_irq.
*/
#include <stdint.h>
#include <stddef.h>
#include "plataforma.h"
#include "plataforma_linux.h"

enum {
	SYS_FTRUNCATE = 46, SYS_WRITE = 64, SYS_EXIT = 93, SYS_EXIT_GROUP = 94, SYS_FUTEX = 98, SYS_NANOSLEEP = 101,
	SYS_CLOCK_GETTIME = 113, SYS_MUNMAP = 215, SYS_CLONE = 220, SYS_MMAP = 222, SYS_MEMFD_CREATE = 279,
};

static long sc6(long n, long a, long b, long c, long d, long e, long f)
{
	register long x8 __asm__("x8") = n;
	register long x0 __asm__("x0") = a;
	register long x1 __asm__("x1") = b;
	register long x2 __asm__("x2") = c;
	register long x3 __asm__("x3") = d;
	register long x4 __asm__("x4") = e;
	register long x5 __asm__("x5") = f;
	__asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory");
	return x0;
}
#define sc(n, a, b, c) sc6((n), (long)(a), (long)(b), (long)(c), 0, 0, 0)

void plat_iniciar(void)
{
}

long plat_escribir(const char *s, size_t n)
{
	return sc(SYS_WRITE, 2, s, n);
}

void plat_salir(int codigo)
{
	sc(SYS_EXIT_GROUP, codigo, 0, 0);
	for (;;)
		;
}

struct ts { long s, ns; };

static uint64_t reloj(int cual)
{
	struct ts t;
	if (sc(SYS_CLOCK_GETTIME, cual, &t, 0) != 0)
		return 0;
	return (uint64_t)t.s * 1000000000ULL + (uint64_t)t.ns;
}

uint64_t plat_ahora_ns(void) { return reloj(1); }   /* CLOCK_MONOTONIC */
uint64_t plat_hora_ns(void) { return reloj(0); }    /* CLOCK_REALTIME */

void plat_dormir_us(uint64_t us)
{
	struct ts t = { (long)(us / 1000000), (long)(us % 1000000) * 1000 };
	sc(SYS_NANOSLEEP, &t, 0, 0);
}

int plat_esperar(volatile uint32_t *palabra, uint32_t valor, uint64_t plazo_us)
{
	struct ts t = { (long)(plazo_us / 1000000), (long)(plazo_us % 1000000) * 1000 };
	long r = sc6(SYS_FUTEX, (long)palabra, 128 /* FUTEX_WAIT_PRIVATE */, valor, plazo_us ? (long)&t : 0, 0, 0);
	if (r == -11 /* EAGAIN */)
		return 1;
	if (r == -110 /* ETIMEDOUT */)
		return 2;
	return 0;
}

void plat_despertar(volatile uint32_t *palabra, uint32_t cuantos)
{
	sc(SYS_FUTEX, palabra, 129 /* FUTEX_WAKE_PRIVATE */, cuantos);
}

/* El hilo nuevo empieza aquí (plataforma_linux_a64.S): x18 y los argumentos van en su pila. */
long plat_linux_clonar(long marcas, void *pila);

long plat_hilo_crear(void (*f)(void *), void *arg, void *pila, size_t largo, void *x18)
{
	uint64_t *tope = (uint64_t *)((uintptr_t)pila + largo);
	tope -= 4;
	tope[0] = (uint64_t)f;
	tope[1] = (uint64_t)arg;
	tope[2] = (uint64_t)x18;
	/* CLONE_VM | FS | FILES | SIGHAND | THREAD | SYSVSEM */
	return plat_linux_clonar(0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000, tope);
}

void plat_hilo_salir(void)
{
	for (;;)
		sc(SYS_EXIT, 0, 0, 0);
}

static long mmap6(uintptr_t va, size_t largo, int fd, long desde)
{
	/* PROT_READ|WRITE; MAP_FIXED_NOREPLACE | (fd < 0 ? MAP_PRIVATE|ANON : MAP_SHARED) */
	long marcas = 0x100000 | (fd < 0 ? 0x02 | 0x20 : 0x01);
	return sc6(SYS_MMAP, (long)va, (long)largo, 3, marcas, fd, desde);
}

int plat_memoria(uintptr_t va, size_t largo)
{
	return mmap6(va, largo, -1, 0) == (long)va ? 0 : -12;
}

#define TROZOS 4096
static struct { int fd; uint64_t bus; size_t largo; } trozos[TROZOS];
static uint32_t num_trozos;
static uint64_t bus_libre = 0x10000000;
static uint32_t cerrojo_trozos;

static void cerrar_trozos(void)
{
	while (__atomic_exchange_n(&cerrojo_trozos, 1, __ATOMIC_ACQUIRE))
		;
}

long plat_trozo(size_t largo, uint64_t *bus)
{
	if (largo == 0 || largo > PLAT_TROZO_MAX || (largo & 4095))
		return -22;
	cerrar_trozos();
	long n = num_trozos;
	if (n >= TROZOS) {
		__atomic_store_n(&cerrojo_trozos, 0, __ATOMIC_RELEASE);
		return -12;
	}
	uint64_t b = bus_libre;
	bus_libre += largo + 4096;   /* una página de hueco: un desborde no cae en el trozo siguiente */
	num_trozos++;
	__atomic_store_n(&cerrojo_trozos, 0, __ATOMIC_RELEASE);
	int fd = (int)sc(SYS_MEMFD_CREATE, "drm-trozo", 1 /* MFD_CLOEXEC */, 0);
	if (fd < 0 || sc(SYS_FTRUNCATE, fd, largo, 0) != 0)
		return -12;
	if (mmap6(PLAT_DMAP_BASE + b, largo, fd, 0) != (long)(PLAT_DMAP_BASE + b))
		return -12;
	trozos[n].fd = fd;
	trozos[n].bus = b;
	trozos[n].largo = largo;
	*bus = b;
	return n;
}

int plat_trozo_proyectar(long trozo, uintptr_t va)
{
	if (trozo < 0 || trozo >= (long)num_trozos)
		return -22;
	return mmap6(va, trozos[trozo].largo, trozos[trozo].fd, 0) == (long)va ? 0 : -22;
}

/* Linux no sabe cuánto mide lo proyectado en `va`: se apunta al proyectar con plat_linux_largo. Para las pruebas basta
   con no quitar (los procesos de prueba son cortos). */
void plat_quitar(uintptr_t va)
{
	(void)va;
}

/* El aparato de mentira. */
static struct plat_aparato aparato;
static struct plat_recurso recursos[8];
static uint8_t *registros_falsos[8];
static volatile uint32_t irq_pendiente[8];

void plat_linux_aparato(const char *compatible, const struct plat_recurso *r, int n, uint8_t **memoria)
{
	aparato.compatible = compatible;
	aparato.num_recursos = n;
	aparato.recursos = recursos;
	for (int i = 0; i < n && i < 8; i++) {
		recursos[i] = r[i];
		registros_falsos[i] = memoria ? memoria[i] : 0;
	}
}

void plat_linux_irq(int r)
{
	__atomic_store_n(&irq_pendiente[r], 1, __ATOMIC_RELEASE);
	plat_despertar(&irq_pendiente[r], 1);
}

int plat_aparatos(const struct plat_aparato **lista)
{
	*lista = &aparato;
	return aparato.compatible ? 1 : 0;
}

int plat_registros(int a, int r, uintptr_t va)
{
	if (a != 0 || r < 0 || r >= aparato.num_recursos || recursos[r].es_irq || !registros_falsos[r])
		return -22;
	/* Los registros de mentira se copian a su sitio y el aparato de prueba mira allí (plat_linux_registros_va). */
	if (plat_memoria(va, (recursos[r].largo + 4095) & ~4095ULL) != 0)
		return -12;
	uint8_t *d = (uint8_t *)va;
	for (uint64_t i = 0; i < recursos[r].largo; i++)
		d[i] = registros_falsos[r][i];
	registros_falsos[r] = d;
	return 0;
}

uint8_t *plat_linux_registros_va(int r)
{
	return registros_falsos[r];
}

int plat_irq_esperar(int a, int r)
{
	if (a != 0 || r < 0 || r >= aparato.num_recursos || !recursos[r].es_irq)
		return -22;
	while (!__atomic_exchange_n(&irq_pendiente[r], 0, __ATOMIC_ACQUIRE))
		plat_esperar(&irq_pendiente[r], 0, 0);
	return 0;
}

void plat_irq_terminar(int a, int r)
{
	(void)a;
	(void)r;
}

uint32_t plat_irq_llegadas(int a, int r)
{
	(void)a;
	(void)r;
	return 0;
}

unsigned long plat_reloj(int a, int encender)
{
	(void)a;
	(void)encender;
	return 500000000;
}

/* El aparato de mentira se puede reiniciar siempre (y no hace nada). */
int plat_reinicio(int a, int hacer)
{
	return 0;
}

/* El servicio de DRM (servicio.c) no va en Linux: no hay canales. */
void plat_trozo_soltar(long trozo, uint64_t bus) { }
long plat_trozo_llave(long trozo) { return -38; }
long plat_llave(const char *nombre) { return 0; }
long plat_canal_leer(uint32_t canal, void *buf, size_t n, uint32_t *llaves, int max, int *num, uint64_t plazo_us)
{
	*num = 0;
	return -38;
}
int plat_canal_escribir(uint32_t canal, const void *buf, size_t n, const uint32_t *llaves, int num) { return -38; }
void plat_llave_cerrar(uint32_t k) { }
long plat_memoria_tamano(uint32_t k) { return -38; }
int plat_memoria_llave(uint32_t k, uintptr_t va) { return -38; }
uint64_t plat_azar(void) { return 1; }
