/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G4): un aparato de DRM de mentira, "dashos-prueba". Copia objetos
    con la CPU, tras una espera, y señala una valla: lo justo para probar en QEMU el servicio "drm" y el lado del programa
    (abrir, ioctl con punteros, mmap, syncobj, dos conexiones) sin la V3D. La plataforma solo lo da si no hay una GPU de
    verdad (plataforma_dashos.c). Escrito desde la documentación del núcleo de DRM (MIT): no sale de ningún controlador.
*/
#include <linux/types.h>
#include <linux/module.h>
#include <linux/slab.h>
#include <linux/workqueue.h>
#include <linux/dma-fence.h>
#include <linux/platform_device.h>
#include <linux/of.h>
#include <drm/drm_device.h>
#include <drm/drm_drv.h>
#include <drm/drm_file.h>
#include <drm/drm_gem.h>
#include <drm/drm_ioctl.h>
#include <drm/drm_syncobj.h>
#include <vm/vm.h>
#include <vm/vm_page.h>
#include "uapi/dashos_prueba_drm.h"

#define OBJETO_MAX  (64u << 20)
#define PARES_MAX   1024

struct motor {
	struct drm_device drm;
	u64 contexto;
	atomic_t numero;
};

struct objeto {
	struct drm_gem_object base;
	struct page **paginas;
};

struct trabajo {
	struct delayed_work espera;
	struct dma_fence valla;
	spinlock_t cerrojo;
	u32 cuantos;
	struct drm_gem_object *objetos[];     /* origen, destino, origen, destino... */
};

static const char *nombre_motor(struct dma_fence *f) { return "dashos-prueba"; }

static void soltar_objeto(struct drm_gem_object *obj)
{
	struct objeto *o = container_of(obj, struct objeto, base);
	drm_gem_free_mmap_offset(obj);
	if (o->paginas)
		drm_gem_put_pages(obj, o->paginas, false, false);
	drm_gem_object_release(obj);
	kfree(o);
}

static const struct drm_gem_object_funcs ops_objeto = { .free = soltar_objeto };

static int crear(struct drm_device *dev, void *datos, struct drm_file *f)
{
	struct drm_dashos_crear *a = datos;
	size_t largo = PAGE_ALIGN((size_t)a->bytes);
	if (largo == 0 || largo > OBJETO_MAX)
		return -EINVAL;
	struct objeto *o = kzalloc(sizeof(*o), GFP_KERNEL);
	if (o == NULL)
		return -ENOMEM;
	o->base.funcs = &ops_objeto;
	drm_gem_private_object_init(dev, &o->base, largo);
	o->paginas = drm_gem_get_pages(&o->base);
	int r = 0;
	if (IS_ERR(o->paginas)) {
		r = PTR_ERR(o->paginas);
		o->paginas = NULL;
	}
	if (r == 0)
		r = drm_gem_create_mmap_offset(&o->base);
	if (r == 0)
		r = drm_gem_handle_create(f, &o->base, &a->asa);
	if (r == 0)
		a->desplazamiento = drm_vma_node_offset_addr(&o->base.vma_node);
	drm_gem_object_put(&o->base);     /* la referencia se queda en el asa */
	return r;
}

static void soltar_trabajo(struct trabajo *t)
{
	for (u32 i = 0; i < 2 * t->cuantos; i++)
		if (t->objetos[i])
			drm_gem_object_put(t->objetos[i]);
	t->cuantos = 0;
}

static void trabajar(struct work_struct *w)
{
	struct trabajo *t = container_of(to_delayed_work(w), struct trabajo, espera);
	for (u32 i = 0; i < t->cuantos; i++) {
		struct objeto *de = container_of(t->objetos[2 * i], struct objeto, base);
		struct objeto *a = container_of(t->objetos[2 * i + 1], struct objeto, base);
		size_t n = min(de->base.size, a->base.size) >> PAGE_SHIFT;
		for (size_t k = 0; k < n; k++)
			memcpy(PHYS_TO_DMAP(VM_PAGE_TO_PHYS(a->paginas[k])), PHYS_TO_DMAP(VM_PAGE_TO_PHYS(de->paginas[k])),
			    PAGE_SIZE);
	}
	soltar_trabajo(t);
	dma_fence_signal(&t->valla);
	dma_fence_put(&t->valla);        /* con la última referencia, valla_libre suelta el trabajo */
}

static void valla_libre(struct dma_fence *f)
{
	kfree(container_of(f, struct trabajo, valla));
}

static const struct dma_fence_ops ops_trabajo = {
	.get_driver_name = nombre_motor, .get_timeline_name = nombre_motor, .release = valla_libre,
};

static int copiar(struct drm_device *dev, void *datos, struct drm_file *f)
{
	struct motor *m = container_of(dev, struct motor, drm);
	struct drm_dashos_copiar *a = datos;
	if (a->cuantos == 0 || a->cuantos > PARES_MAX || a->espera_ms > 5000 || a->nada != 0)
		return -EINVAL;
	struct trabajo *t = kzalloc(struct_size(t, objetos, 2 * a->cuantos), GFP_KERNEL);
	struct drm_dashos_par *pares = kmalloc_array(a->cuantos, sizeof(*pares), GFP_KERNEL);
	int r = t && pares ? 0 : -ENOMEM;
	if (r == 0 && copy_from_user(pares, u64_to_user_ptr(a->pares), a->cuantos * sizeof(*pares)))
		r = -EFAULT;
	if (r == 0) {
		t->cuantos = a->cuantos;
		for (u32 i = 0; i < a->cuantos && r == 0; i++) {
			t->objetos[2 * i] = drm_gem_object_lookup(f, pares[i].origen);
			t->objetos[2 * i + 1] = drm_gem_object_lookup(f, pares[i].destino);
			if (!t->objetos[2 * i] || !t->objetos[2 * i + 1])
				r = -ENOENT;
		}
	}
	struct drm_syncobj *sincro = NULL;
	if (r == 0 && a->sincro) {
		sincro = drm_syncobj_find(f, a->sincro);
		if (sincro == NULL)
			r = -ENOENT;
	}
	kfree(pares);
	if (r != 0) {
		if (t)
			soltar_trabajo(t);
		kfree(t);
		return r;
	}
	spin_lock_init(&t->cerrojo);
	dma_fence_init(&t->valla, &ops_trabajo, &t->cerrojo, m->contexto, atomic_inc_return(&m->numero));
	if (sincro) {
		drm_syncobj_replace_fence(sincro, &t->valla);
		drm_syncobj_put(sincro);
	}
	INIT_DELAYED_WORK(&t->espera, trabajar);
	schedule_delayed_work(&t->espera, msecs_to_jiffies(a->espera_ms));
	return 0;
}

static const struct drm_ioctl_desc ioctl_prueba[] = {
	DRM_IOCTL_DEF_DRV(DASHOS_CREAR, crear, DRM_RENDER_ALLOW),
	DRM_IOCTL_DEF_DRV(DASHOS_COPIAR, copiar, DRM_RENDER_ALLOW),
};

static const struct file_operations fops_prueba = {
	.owner = THIS_MODULE,
	DRM_GEM_FOPS,
};

static const struct drm_driver controlador = {
	.driver_features = DRIVER_GEM | DRIVER_RENDER | DRIVER_SYNCOBJ,
	.ioctls = ioctl_prueba,
	.num_ioctls = ARRAY_SIZE(ioctl_prueba),
	.fops = &fops_prueba,
	.name = "dashos-prueba",
	.desc = "Aparato de prueba de DashOS",
	.major = 1,
	.minor = 0,
};

static int sondear_prueba(struct platform_device *pdev)
{
	struct motor *m = devm_drm_dev_alloc(&pdev->dev, &controlador, struct motor, drm);
	if (IS_ERR(m))
		return PTR_ERR(m);
	m->contexto = dma_fence_context_alloc(1);
	platform_set_drvdata(pdev, &m->drm);
	return drm_dev_register(&m->drm, 0);
}

static const struct of_device_id casa_con[] = { { .compatible = "dashos,drm-prueba" }, { } };

static struct platform_driver plataforma_prueba = {
	.probe = sondear_prueba,
	.driver = { .name = "dashos-prueba", .of_match_table = casa_con },
};
module_platform_driver(plataforma_prueba);
