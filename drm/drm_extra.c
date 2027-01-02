/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): lo del núcleo de DRM y de Linux que no está en drm-kmod ni en
    la LinuxKPI, o que aquí no se compila:

    - Las páginas de los objetos GEM (drm_gem_get_pages): en drm-kmod son de Linux (shmem). Aquí cada objeto son trozos
      enteros de DMA, para que vmap pueda verlos seguidos (fbsd/memoria.c).
    - KMS (modos, pantallas, planos): el proceso drm-v3d solo hace render. Sus ioctl dicen EOPNOTSUPP, como un
      controlador sin DRIVER_MODESET.
    - mmap de objetos: el servicio de DRM (servicio.c) da al programa las llaves de sus trozos, no páginas sueltas.
      eventfd, no hay.
*/
#include <linux/types.h>
#include <linux/kernel.h>
#include <linux/slab.h>
#include <linux/mm.h>
#include <linux/mutex.h>
#include <linux/dma-buf.h>
#include <linux/eventfd.h>
#include <drm/drm_device.h>
#include <drm/drm_drv.h>
#include <drm/drm_file.h>
#include <drm/drm_gem.h>
#include <drm/drm_managed.h>
#include <drm/drm_atomic.h>
#include <drm/drm_modeset_lock.h>
#include <drm/drm_property.h>
#include <drm/drm_connector.h>
#include <drm/drm_plane.h>
#include "drm_crtc_internal.h"
#include "drm_internal.h"
#include <vm/vm.h>
#include <vm/vm_page.h>
#include "fbsd/fbsd.h"

/* --- Páginas de los objetos GEM --- */

/* Las páginas de cada objeto, para que el servicio de DRM dé sus trozos a un programa (mmap). */
struct paginas_gem {
	struct list_head lista;
	struct drm_gem_object *obj;
	struct page **pages;
	size_t n;
};
static DEFINE_MUTEX(cerrojo_paginas);
static LIST_HEAD(paginas_de_objetos);

/* Los trozos de `obj`, en orden: sus números en `numeros` (hasta `max`) desde el `desde`. Cuántos puso, 0 al acabar, o
   un error si el objeto no tiene páginas. Quien llama tiene una referencia al objeto. */
int dashos_gem_trozos(struct drm_gem_object *obj, size_t desde, long *numeros, int max)
{
	struct paginas_gem *p;
	int hechos = -ENXIO;
	mutex_lock(&cerrojo_paginas);
	list_for_each_entry(p, &paginas_de_objetos, lista) {
		if (p->obj != obj)
			continue;
		size_t trozo = 0;
		hechos = 0;
		for (size_t i = 0; i < p->n && hechos < max; trozo++) {
			size_t largo;
			long n = fbsd_trozo_numero(p->pages[i], &largo);
			if (n < 0) {
				hechos = -ENXIO;
				break;
			}
			if (trozo >= desde)
				numeros[hechos++] = n;
			i += largo;
		}
		break;
	}
	mutex_unlock(&cerrojo_paginas);
	return hechos;
}

struct page **drm_gem_get_pages(struct drm_gem_object *obj)
{
	size_t n = obj->size >> PAGE_SHIFT, hechas = 0;
	struct page **pages = kvmalloc_array(n, sizeof(struct page *), GFP_KERNEL);
	struct paginas_gem *p = kzalloc(sizeof(*p), GFP_KERNEL);
	if (pages == NULL || p == NULL) {
		kvfree(pages);
		kfree(p);
		return ERR_PTR(-ENOMEM);
	}
	memset(pages, 0, n * sizeof(struct page *));
	while (hechas < n) {
		size_t trozo = MIN(n - hechas, (size_t)(4u << 20) >> PAGE_SHIFT);
		vm_page_t m = fbsd_trozo_entero(trozo << PAGE_SHIFT);
		if (m == NULL) {
			kfree(p);
			drm_gem_put_pages(obj, pages, false, false);
			return ERR_PTR(-ENOMEM);
		}
		for (size_t i = 0; i < trozo; i++)
			pages[hechas + i] = &m[i];
		hechas += trozo;
	}
	p->obj = obj;
	p->pages = pages;
	p->n = n;
	mutex_lock(&cerrojo_paginas);
	list_add(&p->lista, &paginas_de_objetos);
	mutex_unlock(&cerrojo_paginas);
	return pages;
}

void drm_gem_put_pages(struct drm_gem_object *obj, struct page **pages, bool dirty, bool accessed)
{
	size_t n = obj->size >> PAGE_SHIFT;
	struct paginas_gem *p, *q;
	mutex_lock(&cerrojo_paginas);
	list_for_each_entry_safe(p, q, &paginas_de_objetos, lista)
		if (p->pages == pages) {
			list_del(&p->lista);
			kfree(p);
		}
	mutex_unlock(&cerrojo_paginas);
	for (size_t i = 0; i < n && pages[i]; i++)
		if (vm_page_unwire_noq(pages[i]))
			vm_page_free(pages[i]);
	kvfree(pages);
}

/* --- drm_managed --- */

static void soltar_mutex(struct drm_device *dev, void *lock)
{
	mutex_destroy(lock);
}

int drmm_mutex_init(struct drm_device *dev, struct mutex *lock)
{
	mutex_init(lock);
	return drmm_add_action_or_reset(dev, soltar_mutex, lock);
}

/* --- mmap (lo hace el servicio de DRM) y eventfd --- */

vm_fault_t vmf_insert_pfn(struct vm_area_struct *vma, unsigned long addr, unsigned long pfn)
{
	return VM_FAULT_SIGBUS;
}

int dma_buf_mmap(struct dma_buf *dmabuf, struct vm_area_struct *vma, unsigned long pgoff)
{
	return -EOPNOTSUPP;
}

struct eventfd_ctx *lkpi_eventfd_ctx_fdget(int fd) { return ERR_PTR(-EOPNOTSUPP); }
void lkpi_eventfd_ctx_put(struct eventfd_ctx *ctx) { }
void eventfd_signal(struct eventfd *efd) { }

/* La FPU no se usa nunca en el proceso (se compila con -mgeneral-regs-only): basta con llamar. */
void lkpi_fpu_safe_exec(fpu_safe_exec_cb_t func, void *ctx)
{
	func(ctx);
}

int drm_sysctl_init(struct drm_device *dev) { return 0; }
int drm_sysctl_cleanup(struct drm_device *dev) { return 0; }

/* --- KMS: no hay --- */

#define SIN_KMS(n) int n(struct drm_device *dev, void *data, struct drm_file *fp) { return -EOPNOTSUPP; }
SIN_KMS(drm_connector_property_set_ioctl)
SIN_KMS(drm_crtc_get_sequence_ioctl)
SIN_KMS(drm_crtc_queue_sequence_ioctl)
SIN_KMS(drm_mode_addfb2_ioctl)
SIN_KMS(drm_mode_addfb_ioctl)
SIN_KMS(drm_mode_atomic_ioctl)
SIN_KMS(drm_mode_closefb_ioctl)
SIN_KMS(drm_mode_createblob_ioctl)
SIN_KMS(drm_mode_create_dumb_ioctl)
SIN_KMS(drm_mode_create_lease_ioctl)
SIN_KMS(drm_mode_cursor2_ioctl)
SIN_KMS(drm_mode_cursor_ioctl)
SIN_KMS(drm_mode_destroyblob_ioctl)
SIN_KMS(drm_mode_destroy_dumb_ioctl)
SIN_KMS(drm_mode_dirtyfb_ioctl)
SIN_KMS(drm_mode_gamma_get_ioctl)
SIN_KMS(drm_mode_gamma_set_ioctl)
SIN_KMS(drm_mode_getblob_ioctl)
SIN_KMS(drm_mode_getconnector)
SIN_KMS(drm_mode_getcrtc)
SIN_KMS(drm_mode_getencoder)
SIN_KMS(drm_mode_getfb)
SIN_KMS(drm_mode_getfb2_ioctl)
SIN_KMS(drm_mode_get_lease_ioctl)
SIN_KMS(drm_mode_getplane)
SIN_KMS(drm_mode_getplane_res)
SIN_KMS(drm_mode_getproperty_ioctl)
SIN_KMS(drm_mode_getresources)
SIN_KMS(drm_mode_list_lessees_ioctl)
SIN_KMS(drm_mode_mmap_dumb_ioctl)
SIN_KMS(drm_mode_page_flip_ioctl)
SIN_KMS(drm_mode_revoke_lease_ioctl)
SIN_KMS(drm_mode_rmfb_ioctl)
SIN_KMS(drm_mode_setcrtc)
SIN_KMS(drm_mode_setplane)
SIN_KMS(drm_wait_vblank_ioctl)

int drm_atomic_commit(struct drm_atomic_state *state) { return -EOPNOTSUPP; }
int drm_atomic_connector_commit_dpms(struct drm_atomic_state *state, struct drm_connector *connector, int mode)
{
	return -EOPNOTSUPP;
}
int drm_atomic_get_property(struct drm_mode_object *obj, struct drm_property *property, uint64_t *val)
{
	return -EOPNOTSUPP;
}
int drm_atomic_set_property(struct drm_atomic_state *state, struct drm_file *file_priv, struct drm_mode_object *obj,
    struct drm_property *prop, u64 prop_value, bool async_flip)
{
	return -EOPNOTSUPP;
}
struct drm_atomic_state *drm_atomic_state_alloc(struct drm_device *dev) { return NULL; }
void drm_atomic_state_clear(struct drm_atomic_state *state) { }
void __drm_atomic_state_free(struct kref *ref) { }
void drm_connector_ida_init(void) { }
void drm_connector_ida_destroy(void) { }
int drm_connector_set_obj_prop(struct drm_mode_object *obj, struct drm_property *property, uint64_t value)
{
	return -EOPNOTSUPP;
}
ssize_t drm_edid_connector_property_show(struct drm_connector *connector, char *buf, loff_t off, size_t count)
{
	return 0;
}
void drm_fb_release(struct drm_file *file_priv) { }
const char *drm_get_connector_status_name(enum drm_connector_status status) { return "unknown"; }
const char *drm_get_dpms_name(int val) { return "unknown"; }
void drm_mode_config_validate(struct drm_device *dev) { }
int drm_mode_crtc_set_obj_prop(struct drm_mode_object *obj, struct drm_property *property, uint64_t value)
{
	return -EOPNOTSUPP;
}
int drm_mode_plane_set_obj_prop(struct drm_plane *plane, struct drm_property *property, uint64_t value)
{
	return -EOPNOTSUPP;
}
void drm_modeset_acquire_init(struct drm_modeset_acquire_ctx *ctx, uint32_t flags) { memset(ctx, 0, sizeof(*ctx)); }
void drm_modeset_acquire_fini(struct drm_modeset_acquire_ctx *ctx) { }
int drm_modeset_backoff(struct drm_modeset_acquire_ctx *ctx) { return 0; }
void drm_modeset_drop_locks(struct drm_modeset_acquire_ctx *ctx) { }
int drm_modeset_lock_all_ctx(struct drm_device *dev, struct drm_modeset_acquire_ctx *ctx) { return 0; }
int drm_modeset_register_all(struct drm_device *dev) { return 0; }
void drm_modeset_unregister_all(struct drm_device *dev) { }
bool drm_property_change_valid_get(struct drm_property *property, uint64_t value, struct drm_mode_object **ref)
{
	return false;
}
void drm_property_change_valid_put(struct drm_property *property, struct drm_mode_object *ref) { }
void drm_property_destroy_user_blobs(struct drm_device *dev, struct drm_file *file_priv) { }
