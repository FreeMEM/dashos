/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G3): la primera prueba de la GPU desde dentro del proceso del
    controlador, sin servicio ni programa de usuario. Abre un fichero de DRM en el minor de render, como haría un
    open(), y manda por la tabla de ioctl del controlador un trabajo de la TFU (la unidad de texturas de la V3D) con
    todo a cero: sin objetos, sin sincronización. Al acabarlo, o al fallar su acceso a memoria (la dirección 0 no está
    en la MMU de la GPU), la V3D da una interrupción del hub. La prueba cuenta las que llegan.
    Solo usa la API general de DRM y la uapi de v3d (MIT).
*/
#include <linux/types.h>
#include <linux/err.h>
#include <linux/delay.h>
#include <linux/platform_device.h>
#include <drm/drm_device.h>
#include <drm/drm_drv.h>
#include <drm/drm_file.h>
#include <drm/drm_ioctl.h>
#include <drm/v3d_drm.h>
#include "drm_internal.h"
#include "plataforma.h"

struct platform_device *dashos_aparato(int i);


int dashos_prueba_tfu(void)
{
	struct platform_device *pdev = dashos_aparato(0);
	struct drm_device *drm = pdev ? platform_get_drvdata(pdev) : NULL;
	if (drm == NULL || drm->render == NULL || drm->driver->num_ioctls <= DRM_V3D_SUBMIT_TFU) {
		printf("drm-v3d prueba: no hay aparato de DRM con minor de render\n");
		return -1;
	}
	struct drm_file *f = drm_file_alloc(drm->render);
	if (IS_ERR(f)) {
		printf("drm-v3d prueba: drm_file_alloc: %ld\n", PTR_ERR(f));
		return -1;
	}
	uint32_t antes = plat_irq_llegadas(0, 2) + plat_irq_llegadas(0, 3);
	struct drm_v3d_submit_tfu args = { 0 };
	int r = drm->driver->ioctls[DRM_V3D_SUBMIT_TFU].func(drm, &args, f);
	printf("drm-v3d prueba: trabajo de la TFU mandado: %d\n", r);
	uint32_t despues = antes;
	for (int i = 0; i < 40 && despues == antes; i++) {
		msleep(50);
		despues = plat_irq_llegadas(0, 2) + plat_irq_llegadas(0, 3);
	}
	printf("drm-v3d prueba: interrupciones de la V3D: hub %u, núcleo %u (%s)\n", plat_irq_llegadas(0, 2),
	    plat_irq_llegadas(0, 3), despues > antes ? "BIEN, llegan" : "MAL, no llega ninguna");
	return despues > antes ? 0 : -1;
}
