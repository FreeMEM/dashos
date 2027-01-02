/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G3 y G5): pruebas de la GPU desde dentro del proceso del
    controlador, sin servicio ni programa de usuario. Abre un fichero de DRM en el minor de render, como haría un
    open(), y usa la tabla de ioctl del controlador.

    La prueba: dos objetos GEM de v3d, uno con un patrón y otro a cero. La TFU (la unidad de texturas de la V3D) copia
    el primero en el segundo como una imagen RGBA8 de 64 x 64, de raster a raster, y la CPU compara. Prueba a la vez
    los objetos (shmem, vmap), la MMU de la GPU, el planificador, el trabajo y su interrupción.
    Los campos de la TFU de la V3D 7.1, como los pone Mesa (src/gallium/drivers/v3d/v3dx_tfu.c y
    src/broadcom/common/v3d_tfu.h, MIT): ICFG con el formato de entrada (raster, 0) en el bit 23 y el tipo de textura
    (RGBA8, 4) en el 16; IOS el alto en los 16 bits altos y el ancho en los bajos; IIS y la parte alta de IOC, la fila
    en píxeles; IOC con el formato de salida (raster, 0) en el bit 12.
    Solo usa la API general de DRM y la uapi de v3d (MIT).
*/
#include <linux/types.h>
#include <linux/err.h>
#include <linux/delay.h>
#include <linux/iosys-map.h>
#include <linux/platform_device.h>
#include <drm/drm_device.h>
#include <drm/drm_drv.h>
#include <drm/drm_file.h>
#include <drm/drm_gem.h>
#include <drm/drm_ioctl.h>
#include <drm/v3d_drm.h>
#include "drm_internal.h"
#include "plataforma.h"

struct platform_device *dashos_aparato(int i);

#define ANCHO 64
#define ALTO  64
#define BYTES (ANCHO * ALTO * 4)
#define TFU_RGBA8 4

static int ioctl_v3d(struct drm_device *drm, struct drm_file *f, unsigned int nr, void *args)
{
	if (nr >= (unsigned int)drm->driver->num_ioctls || drm->driver->ioctls[nr].func == NULL)
		return -EINVAL;
	return drm->driver->ioctls[nr].func(drm, args, f);
}

/* Crea un objeto y lo ve desde la CPU: 0 si fue bien. */
static int objeto(struct drm_device *drm, struct drm_file *f, struct drm_v3d_create_bo *bo, struct drm_gem_object **obj,
    struct iosys_map *mapa)
{
	bo->size = BYTES;
	int r = ioctl_v3d(drm, f, DRM_V3D_CREATE_BO, bo);
	if (r != 0) {
		printf("drm-v3d prueba: crear un objeto: %d\n", r);
		return r;
	}
	*obj = drm_gem_object_lookup(f, bo->handle);
	if (*obj == NULL)
		return -ENOENT;
	r = drm_gem_vmap_unlocked(*obj, mapa);
	if (r != 0 || mapa->is_iomem || mapa->vaddr == NULL) {
		printf("drm-v3d prueba: ver el objeto desde la CPU: %d\n", r);
		return r ? r : -EIO;
	}
	return 0;
}

int dashos_prueba_tfu(void)
{
	struct platform_device *pdev = dashos_aparato(0);
	struct drm_device *drm = pdev ? platform_get_drvdata(pdev) : NULL;
	if (drm == NULL || drm->render == NULL) {
		printf("drm-v3d prueba: no hay aparato de DRM con minor de render\n");
		return -1;
	}
	struct drm_file *f = drm_file_alloc(drm->render);
	if (IS_ERR(f)) {
		printf("drm-v3d prueba: drm_file_alloc: %ld\n", PTR_ERR(f));
		return -1;
	}
	struct drm_v3d_create_bo origen = { 0 }, destino = { 0 };
	struct drm_gem_object *obj_o, *obj_d;
	struct iosys_map mapa_o, mapa_d;
	if (objeto(drm, f, &origen, &obj_o, &mapa_o) != 0 || objeto(drm, f, &destino, &obj_d, &mapa_d) != 0)
		return -1;
	uint32_t *o = mapa_o.vaddr, *d = mapa_d.vaddr;
	for (int i = 0; i < ANCHO * ALTO; i++) {
		o[i] = 0xA5000000u ^ ((uint32_t)i * 0x00010203u);
		d[i] = 0;
	}
	printf("drm-v3d prueba: dos objetos de %d bytes, en la GPU en %#x y %#x\n", BYTES, origen.offset, destino.offset);

	uint32_t antes = plat_irq_llegadas(0, 2) + plat_irq_llegadas(0, 3);
	struct drm_v3d_submit_tfu tfu = {
		.icfg = (0u << 23) | (TFU_RGBA8 << 16),
		.iia = origen.offset,
		.iis = ANCHO,
		.ioa = destino.offset,
		.ios = (ALTO << 16) | ANCHO,
		.bo_handles = { destino.handle, origen.handle },
	};
	tfu.v71.ioc = (0u << 12) | (ANCHO << 16);
	int r = ioctl_v3d(drm, f, DRM_V3D_SUBMIT_TFU, &tfu);
	if (r != 0) {
		printf("drm-v3d prueba: mandar el trabajo de la TFU: %d\n", r);
		return -1;
	}
	struct drm_v3d_wait_bo espera = { .handle = destino.handle, .timeout_ns = 2000000000ull };
	r = ioctl_v3d(drm, f, DRM_V3D_WAIT_BO, &espera);
	uint32_t irqs = plat_irq_llegadas(0, 2) + plat_irq_llegadas(0, 3) - antes;
	int mal = 0, primero = -1;
	for (int i = 0; i < ANCHO * ALTO; i++)
		if (d[i] != o[i]) {
			if (primero < 0)
				primero = i;
			mal++;
		}
	if (mal == 0)
		printf("drm-v3d prueba: BIEN, la TFU copió %dx%d RGBA8 (espera %d, %u interrupciones)\n", ANCHO, ALTO, r, irqs);
	else
		printf("drm-v3d prueba: MAL, %d de %d píxeles distintos; el %d es %#x y debía ser %#x (espera %d, %u "
		    "interrupciones)\n", mal, ANCHO * ALTO, primero, d[primero], o[primero], r, irqs);
	return mal == 0 ? 0 : -1;
}
