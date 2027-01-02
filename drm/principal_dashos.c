/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G3): el proceso del controlador en DashOS. Arranca el FreeBSD
    mínimo, la LinuxKPI y el núcleo de DRM sobre plataforma_dashos.c y sondea la V3D con las llaves que le dio
    `inicio`. Lo que dice va a la consola (y a la pantalla del diagnóstico).
    Con el canal "drm" (también de `inicio`), sirve la GPU a los programas (G4, servicio.c).
    En el banco de la Pi 5 (si `inicio` le da "apagar"): si v3d arrancó, reinicia a los 90 s, o antes si acaba el programa de prueba; si no, se queda y el
    kernel reinicia a los 120 s. Desde el Linux de la Pi, el tiempo fuera lo dice.
*/
#include "plataforma.h"

int drm_arrancar(void);
long dashos_sc(long n, long a, long b, long c, long d, long e, long *x1);
int printf(const char *, ...);
int dashos_prueba_tfu(void);
void dashos_drm_servir(uint32_t canal);
struct proc;
struct thread;
int kthread_add(void (*f)(void *), void *arg, struct proc *p, struct thread **t, int marcas, int paginas,
    const char *fmt, ...);

static long llave_apagar;

/* El banco: la Pi vuelve a su Linux (llamada 51, reiniciar) a los 90 s, por si el programa de prueba se cuelga. Si
   acaba, el kernel reinicia antes (kernel/src/banco.rs, `fin`). */
static void reiniciar(void *nada)
{
	plat_dormir_us(90 * 1000000ULL);
	dashos_sc(51, llave_apagar, 1, 0, 0, 0, 0);
}

void drm_principal_dashos(void)
{
	plat_iniciar();
	const struct plat_aparato *lista;
	int hay = plat_aparatos(&lista);
	printf("drm-v3d: %s\n", hay ? "llaves del aparato recibidas" : "sin las llaves del aparato");
	int n = drm_arrancar();
	printf("drm-v3d: %s\n", n > 0 ? "en marcha" : "no arrancó");
	int v3d = hay && lista[0].num_recursos > 0;
	if (n > 0 && v3d)
		dashos_prueba_tfu();
	long apagar = plat_llave("apagar"), canal = plat_llave("drm");
	if (apagar > 0 && n > 0) {
		llave_apagar = apagar;
		if (kthread_add(reiniciar, 0, 0, 0, 0, 0, "reiniciar") != 0)
			printf("drm-v3d: sin el hilo que reinicia\n");
	}
	if (canal > 0 && n > 0)
		dashos_drm_servir((uint32_t)canal);
	for (;;)
		plat_dormir_us(3600 * 1000000ULL);
}
