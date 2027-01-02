/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G3): la plataforma (plataforma.h) sobre el kernel de DashOS
    (docs/referencia/kernel.md). Sin libc: las llamadas van por dashos_sc (plataforma_dashos_a64.S).

    El aparato sale de las llaves de nacimiento que da `inicio` (sus nombres, con la llamada 56):
    - "v3d-hub", "v3d-core0": los registros de la V3D de la BCM2712 (como los `reg` "hub" y "core0" del árbol);
    - "v3d-irq0", "v3d-irq1": sus dos interrupciones, en el orden del árbol (la del hub y la del núcleo 0);
    - "dma-v3d": el permiso DMA. La V3D ve la RAM con su dirección física (el bus `axi` del árbol es 1:1).
    Las medidas de los registros son las del árbol de la Pi 5: el proceso sabe qué aparato lleva.
    El reloj y la alimentación los deja puestos el firmware (medido con el banco: HUB_IDENT1 dice la 7.1 al arrancar
    DashOS). El reinicio, de momento, no hace nada (v3d solo lo usa si la GPU se cuelga).
*/
#include "plataforma.h"

long dashos_sc(long n, long a, long b, long c, long d, long e, long *x1);
void plat_dashos_hilo(void);

#define SC_ESCRIBIR           1
#define SC_SALIR              2
#define SC_CANAL_CREAR        3
#define SC_CANAL_ESCRIBIR     4
#define SC_CANAL_LEER         5
#define SC_CERRAR             6
#define SC_MEMORIA_CREAR      7
#define SC_MEMORIA_PROYECTAR  8
#define SC_REGISTROS_PROYECTAR 9
#define SC_IRQ_ASOCIAR        10
#define SC_IRQ_TERMINAR       11
#define SC_LLAVE_DUPLICAR     15
#define SC_MEMORIA_QUITAR     21
#define SC_MEMORIA_DMA        22
#define SC_DMA_LIBERAR        26
#define SC_MEMORIA_TAMANO     27
#define SC_DORMIR             30
#define SC_AZAR               34
#define SC_CANAL_LEER_PLAZO   35
#define SC_HORA               39
#define SC_HILO_CREAR         40
#define SC_ESPERAR            42
#define SC_DESPERTAR          43
#define SC_PROCESO_SALIR      44
#define SC_LLAVES_NOMBRES     56
#define E_LIMITE              (-8)
#define E_PLAZO               (-9)
/* Los derechos de una llave: leer, escribir, transferir, y que quien la reciba no la pueda pasar a otro. */
#define DERECHOS_PROGRAMA     (1 | 2 | 4 | 8)

static long sc(long n, long a, long b, long c)
{
	return dashos_sc(n, a, b, c, 0, 0, 0);
}

/* --- Las llaves de nacimiento --- */

#define MAX_LLAVES 32
static char nombres[MAX_LLAVES][16];
static int num_llaves;

static int igual(const char *a, const char *b)
{
	int i = 0;
	while (i < 16 && a[i] == b[i] && a[i] != 0)
		i++;
	return i == 16 || a[i] == b[i];
}

/* El número de la llave con ese nombre (la primera de nacimiento es la 1), o 0. */
static long llave(const char *nombre)
{
	for (int i = 0; i < num_llaves; i++)
		if (igual(nombres[i], nombre))
			return i + 1;
	return 0;
}

long plat_llave(const char *nombre)
{
	return llave(nombre);
}

/* --- El aparato --- */

static const struct plat_recurso recursos_v3d[] = {
	{ "hub", 0x1002000000ULL, 0x4000, 0 },
	{ "core0", 0x1002008000ULL, 0x6000, 0 },
	{ "irq0", 32 + 250, 0, 1 },
	{ "irq1", 32 + 249, 0, 1 },
};
static const char *llaves_v3d[] = { "v3d-hub", "v3d-core0", "v3d-irq0", "v3d-irq1" };
static const struct plat_aparato aparato_v3d = { "brcm,2712-v3d", 4, recursos_v3d };
static int hay_v3d;
/* El aparato de mentira (prueba_motor.c), en QEMU: `inicio` da "dma-prueba" cuando no hay V3D. */
static const struct plat_aparato aparato_prueba = { "dashos,drm-prueba", 0, 0 };
static int hay_prueba;
static long permiso_dma;

/* Las interrupciones: el extremo del canal donde llegan, una vez asociadas, y cuántas han llegado. */
static long canal_irq[4];
static volatile uint32_t llegadas[4];

uint32_t plat_irq_llegadas(int a, int r)
{
	return a == 0 && r >= 0 && r < 4 ? __atomic_load_n(&llegadas[r], __ATOMIC_RELAXED) : 0;
}

void plat_iniciar(void)
{
	static char buf[MAX_LLAVES * 16];
	long n = sc(SC_LLAVES_NOMBRES, (long)buf, sizeof(buf), 0);
	num_llaves = n < 0 ? 0 : n > MAX_LLAVES ? MAX_LLAVES : (int)n;
	for (int i = 0; i < num_llaves; i++)
		for (int j = 0; j < 16; j++)
			nombres[i][j] = buf[i * 16 + j];
	hay_v3d = llave("v3d-hub") && llave("v3d-core0") && llave("v3d-irq0") && llave("dma-v3d");
	hay_prueba = !hay_v3d && llave("dma-prueba") != 0;
	permiso_dma = llave(hay_prueba ? "dma-prueba" : "dma-v3d");
}

int plat_aparatos(const struct plat_aparato **lista)
{
	*lista = hay_prueba ? &aparato_prueba : &aparato_v3d;
	return hay_v3d || hay_prueba ? 1 : 0;
}

int plat_registros(int a, int r, uintptr_t va)
{
	if (a != 0 || r < 0 || r > 1)
		return -22;
	long k = llave(llaves_v3d[r]);
	if (k == 0)
		return -100;   /* sin la llave */
	long e = sc(SC_REGISTROS_PROYECTAR, k, (long)va, 0);
	return e == 0 ? 0 : (int)e;   /* el error del kernel (E_ARGUMENTO -1, E_LIMITE -8...) */
}

int plat_irq_esperar(int a, int r)
{
	if (a != 0 || r < 2 || r > 3)
		return -22;
	long irq = llave(llaves_v3d[r]);
	if (irq == 0)
		return -6;
	if (canal_irq[r] == 0) {
		long otro = 0;
		long uno = dashos_sc(SC_CANAL_CREAR, 0, 0, 0, 0, 0, &otro);
		if (uno <= 0 || sc(SC_IRQ_ASOCIAR, irq, uno, 0) != 0)
			return -5;
		canal_irq[r] = otro;
	}
	uint32_t num;
	long n = dashos_sc(SC_CANAL_LEER, canal_irq[r], (long)&num, sizeof(num), 0, 0, 0);
	if (n != sizeof(num))
		return -5;
	__atomic_add_fetch(&llegadas[r], 1, __ATOMIC_RELAXED);
	return 0;
}

void plat_irq_terminar(int a, int r)
{
	if (a == 0 && r >= 2 && r <= 3)
		sc(SC_IRQ_TERMINAR, llave(llaves_v3d[r]), 0, 0);
}

int plat_reinicio(int a, int hacer)
{
	(void)hacer;
	return a == 0 ? 0 : -19;
}

unsigned long plat_reloj(int a, int encender)
{
	(void)a;
	(void)encender;
	return 0;
}

/* --- Lo demás --- */

long plat_escribir(const char *s, size_t n)
{
	size_t hecho = 0;
	while (hecho < n) {
		long r = sc(SC_ESCRIBIR, (long)(s + hecho), (long)(n - hecho), 0);
		if (r <= 0)
			break;
		hecho += (size_t)r;
	}
	return (long)hecho;
}

void plat_salir(int codigo)
{
	for (;;)
		sc(SC_PROCESO_SALIR, codigo, 0, 0);
}

uint64_t plat_ahora_ns(void)
{
	uint64_t t, f;
	__asm__ volatile("isb; mrs %0, cntvct_el0; mrs %1, cntfrq_el0" : "=r"(t), "=r"(f));
	if (f == 0)
		return 0;
	return t / f * 1000000000ULL + t % f * 1000000000ULL / f;
}

uint64_t plat_hora_ns(void)
{
	long h = sc(SC_HORA, 0, 0, 0);
	return h > 0 ? (uint64_t)h : 0;
}

void plat_dormir_us(uint64_t us)
{
	while (us > 0) {
		uint64_t ahora = us > 3600000000ULL ? 3600000000ULL : us;
		sc(SC_DORMIR, (long)ahora, 0, 0);
		us -= ahora;
	}
}

int plat_esperar(volatile uint32_t *palabra, uint32_t valor, uint64_t plazo_us)
{
	long r = sc(SC_ESPERAR, (long)palabra, valor, (long)plazo_us);
	return r == 1 ? 1 : r == E_PLAZO ? 2 : 0;
}

void plat_despertar(volatile uint32_t *palabra, uint32_t cuantos)
{
	sc(SC_DESPERTAR, (long)palabra, cuantos, 0);
}

long plat_hilo_crear(void (*f)(void *), void *arg, void *pila, size_t largo, void *x18)
{
	uint64_t *tope = (uint64_t *)(((uintptr_t)pila + largo) & ~(uintptr_t)15);
	tope -= 4;
	tope[0] = (uint64_t)f;
	tope[1] = (uint64_t)arg;
	tope[2] = (uint64_t)x18;
	/* plat_dashos_hilo toma f, arg y x18 de x0 (lo que está en el tope) y corre f(arg) en esta pila. */
	return dashos_sc(SC_HILO_CREAR, (long)plat_dashos_hilo, (long)tope, (long)tope, 0, 0, 0);
}

void plat_hilo_salir(void)
{
	for (;;)
		sc(SC_SALIR, 0, 0, 0);
}

#define OBJETO_MAX (16u << 20)

int plat_memoria(uintptr_t va, size_t largo)
{
	if (largo == 0 || largo > OBJETO_MAX || (va & 4095) || (largo & 4095))
		return -22;
	long m = sc(SC_MEMORIA_CREAR, (long)largo, 0, 0);
	if (m <= 0)
		return -12;
	long r = sc(SC_MEMORIA_PROYECTAR, m, (long)va, 3);
	sc(SC_CERRAR, m, 0, 0);   /* la proyección guarda el objeto */
	return r == 0 ? 0 : -12;
}

/* Los trozos de memoria DMA: su llave (para proyectarlos otra vez), o 0 si el sitio está libre, y su largo. */
#define TROZOS 4096
static long trozo_llave[TROZOS];
static size_t trozo_largo[TROZOS];
static volatile uint32_t cerrojo_trozos;
static long num_trozos;
/* Lo soltado desde la última vez que la cuarentena del permiso volvió al sistema (llamada 26). */
static size_t en_cuarentena;
#define CUARENTENA_MAX (4u << 20)

static void cerrar_trozos(void)
{
	while (__atomic_exchange_n(&cerrojo_trozos, 1, __ATOMIC_ACQUIRE))
		;
}

static void abrir_trozos(void)
{
	__atomic_store_n(&cerrojo_trozos, 0, __ATOMIC_RELEASE);
}

long plat_trozo(size_t largo, uint64_t *bus)
{
	if (largo == 0 || largo > PLAT_TROZO_MAX || (largo & 4095))
		return -22;
	long b = 0;
	long m = dashos_sc(SC_MEMORIA_DMA, permiso_dma, (long)largo, 0, 0, 0, &b);
	if (m <= 0) {
		/* Puede que lo que falta esté en la cuarentena. */
		sc(SC_DMA_LIBERAR, permiso_dma, 0, 0);
		m = dashos_sc(SC_MEMORIA_DMA, permiso_dma, (long)largo, 0, 0, 0, &b);
	}
	if (m <= 0)
		return -12;
	if (sc(SC_MEMORIA_PROYECTAR, m, (long)(PLAT_DMAP_BASE + (uint64_t)b), 3) != 0) {
		sc(SC_CERRAR, m, 0, 0);
		return -12;
	}
	cerrar_trozos();
	long n = 0;
	while (n < num_trozos && trozo_llave[n] != 0)
		n++;
	if (n == TROZOS)
		n = -1;
	else if (n == num_trozos)
		num_trozos++;
	if (n >= 0) {
		trozo_llave[n] = m;
		trozo_largo[n] = largo;
	}
	abrir_trozos();
	if (n < 0) {
		sc(SC_MEMORIA_QUITAR, (long)(PLAT_DMAP_BASE + (uint64_t)b), 0, 0);
		sc(SC_CERRAR, m, 0, 0);
		return -12;
	}
	*bus = (uint64_t)b;
	return n;
}

void plat_trozo_soltar(long trozo, uint64_t bus)
{
	if (trozo < 0 || trozo >= num_trozos || trozo_llave[trozo] == 0)
		return;
	sc(SC_MEMORIA_QUITAR, (long)(PLAT_DMAP_BASE + bus), 0, 0);
	sc(SC_CERRAR, trozo_llave[trozo], 0, 0);
	cerrar_trozos();
	en_cuarentena += trozo_largo[trozo];
	trozo_llave[trozo] = 0;
	int liberar = en_cuarentena >= CUARENTENA_MAX;
	if (liberar)
		en_cuarentena = 0;
	abrir_trozos();
	if (liberar)
		sc(SC_DMA_LIBERAR, permiso_dma, 0, 0);
}

long plat_trozo_llave(long trozo)
{
	if (trozo < 0 || trozo >= num_trozos || trozo_llave[trozo] == 0)
		return -22;
	return sc(SC_LLAVE_DUPLICAR, trozo_llave[trozo], DERECHOS_PROGRAMA, 0);
}

int plat_trozo_proyectar(long trozo, uintptr_t va)
{
	if (trozo < 0 || trozo >= num_trozos)
		return -22;
	return sc(SC_MEMORIA_PROYECTAR, trozo_llave[trozo], (long)va, 3) == 0 ? 0 : -12;
}

void plat_quitar(uintptr_t va)
{
	sc(SC_MEMORIA_QUITAR, (long)va, 0, 0);
}

/* --- Canales y llaves --- */

long plat_canal_leer(uint32_t canal, void *buf, size_t n, uint32_t *llaves, int max, int *num, uint64_t plazo_us)
{
	long k = 0;
	long r = dashos_sc(SC_CANAL_LEER_PLAZO, canal, (long)buf, (long)n, (long)llaves, (long)(max | plazo_us << 16), &k);
	*num = r >= 0 ? (int)k : 0;
	return r;
}

int plat_canal_escribir(uint32_t canal, const void *buf, size_t n, const uint32_t *llaves, int num)
{
	for (int i = 0; i < 2000; i++) {
		long r = dashos_sc(SC_CANAL_ESCRIBIR, canal, (long)buf, (long)n, (long)llaves, num, 0);
		if (r != E_LIMITE)
			return (int)r;
		plat_dormir_us(1000);
	}
	return E_LIMITE;
}

void plat_llave_cerrar(uint32_t k)
{
	sc(SC_CERRAR, k, 0, 0);
}

long plat_memoria_tamano(uint32_t k)
{
	return sc(SC_MEMORIA_TAMANO, k, 0, 0);
}

int plat_memoria_llave(uint32_t k, uintptr_t va)
{
	return (int)sc(SC_MEMORIA_PROYECTAR, k, (long)va, 3);
}

uint64_t plat_azar(void)
{
	uint64_t v = 0;
	while (v == 0)
		if (sc(SC_AZAR, (long)&v, sizeof(v), 0) != sizeof(v))
			plat_dormir_us(1000);
	return v;
}
