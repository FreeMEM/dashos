/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G3): el proceso del controlador en DashOS. Arranca el FreeBSD
    mínimo, la LinuxKPI y el núcleo de DRM sobre plataforma_dashos.c y sondea la V3D con las llaves que le dio
    `inicio`. Lo que dice va a la consola (y a la pantalla del diagnóstico).
    En el banco de la Pi 5 (si `inicio` le da "apagar"): si v3d arrancó, espera 20 s y reinicia; si no, se queda y el
    kernel reinicia a los 120 s. Desde el Linux de la Pi, el tiempo fuera lo dice.
*/
#include "plataforma.h"

int drm_arrancar(void);
long dashos_sc(long n, long a, long b, long c, long d, long e, long *x1);
int printf(const char *, ...);

void drm_principal_dashos(void)
{
	plat_iniciar();
	const struct plat_aparato *lista;
	int hay = plat_aparatos(&lista);
	printf("drm-v3d: %s\n", hay ? "llaves de la V3D recibidas" : "sin las llaves de la V3D");
	int n = drm_arrancar();
	printf("drm-v3d: %s\n", n > 0 ? "v3d en marcha" : "v3d no arrancó");
	extern int dashos_prueba_tfu(void);
	if (n > 0)
		dashos_prueba_tfu();
	/* El banco: la llave "apagar" es la última de nacimiento si está. */
	extern long plat_dashos_llave(const char *nombre);
	long apagar = plat_dashos_llave("apagar");
	if (apagar > 0) {
		if (n > 0) {
			plat_dormir_us(20 * 1000000ULL);
			dashos_sc(51, apagar, 1, 0, 0, 0, 0);
		}
	}
	for (;;)
		plat_dormir_us(3600 * 1000000ULL);
}
