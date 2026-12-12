/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): la prueba de la capa en Linux (make -C drm prueba-linux, con
    qemu-aarch64). Arranca el FreeBSD mínimo, la LinuxKPI y el núcleo de DRM sobre plataforma_linux.c, con un aparato
    de mentira que ningún controlador reconoce.
*/
#include "plataforma_linux.h"

int drm_arrancar(void);

static const struct plat_recurso recursos[] = {
	{ "regs", 0x1000000, 0x4000, 0 },
	{ "irq0", 0, 0, 1 },
};

void drm_principal_linux(void)
{
	static uint8_t regs[0x4000];
	uint8_t *memoria[] = { regs, 0 };
	plat_iniciar();
	plat_linux_aparato("dashos,prueba", recursos, 2, memoria);
	int n = drm_arrancar();
	static const char ok[] = "prueba-linux: la capa arrancó\n";
	plat_escribir(ok, sizeof(ok) - 1);
	plat_salir(n == 0 ? 0 : 1);
}
