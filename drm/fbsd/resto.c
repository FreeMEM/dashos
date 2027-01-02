/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): lo demás del FreeBSD mínimo. Un newbus pequeño (aparatos con
    padre, nombre, número y softc), los cdev que crea la LinuxKPI (se guardan para que el servicio de DRM los
    encuentre por su nombre), y lo que aquí no hace nada: sysctl, eventhandler, kqueue, select, vnodes, paginadores...
    Escrito desde las páginas de manual y las cabeceras.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/sx.h>
#include <sys/proc.h>
#include <sys/bus.h>
#include <sys/conf.h>
#include <sys/malloc.h>
#include <sys/sysctl.h>
#include <sys/eventhandler.h>
#include <sys/event.h>
#include <sys/selinfo.h>
#include <sys/sigio.h>
#include <sys/file.h>
#include <sys/filio.h>
#include <sys/vnode.h>
#include <sys/sglist.h>
#include <sys/uio.h>
#include <sys/priv.h>
#include <sys/module.h>
#include <sys/linker.h>
#include <sys/firmware.h>
#include <sys/devctl.h>
#include <sys/domainset.h>
#include <sys/kobj.h>
#include <sys/pctrie.h>
#include <dev/pci/pcivar.h>
#include <sys/rwlock.h>
#include <vm/vm.h>
#include <vm/vm_param.h>
#include <vm/pmap.h>
#include <vm/vm_page.h>
#include <vm/vm_object.h>
#include <vm/vm_pager.h>
#include <vm/vm_extern.h>
#include <vm/vm_map.h>
#include <vm/vm_phys.h>
#include <machine/stdarg.h>
#include "fbsd.h"

MALLOC_DEFINE(M_RESTO, "resto", "newbus y cdev del FreeBSD mínimo");

/* --- Cosas sueltas del kernel --- */

const char osrelease[] = "14.3-DashOS";
_Bool lse_supported;                 /* atómicas LSE: no se usan (sirve LL/SC en cualquier AArch64) */
struct linker_file *__this_linker_file;
int linuxkpi_skip_ddb;
struct domainset domainset_fixed[MAXMEMDOM], domainset_prefer[MAXMEMDOM], domainset_roundrobin;

/* Los programas del servicio de DRM no tienen privilegios (capable() de Linux acaba aquí); el controlador, todos. */
int priv_check(struct thread *td, int priv) { return fbsd_hilo_actual()->usuario ? EPERM : 0; }
int getenv_int(const char *name, int *data) { return 0; }
int getenv_long(const char *name, long *data) { return 0; }
int kcmp_cmp(uintptr_t a, uintptr_t b) { return a == b ? 0 : a < b ? 1 : 2; }

/*
    El espacio de usuario es el de otro proceso. Mientras un hilo atiende a un programa (servicio.c), lo que el
    controlador copia de él o a él va por el servicio; en los demás hilos, lo de "usuario" ya está en este proceso.
*/
int copyin(const void *udaddr, void *kaddr, size_t len)
{
	struct fbsd_usuario *u = fbsd_hilo_actual()->usuario;
	if (u != NULL)
		return u->dentro(u->yo, (uintptr_t)udaddr, kaddr, len);
	memcpy(kaddr, udaddr, len);
	return 0;
}

int copyout(const void *kaddr, void *udaddr, size_t len)
{
	struct fbsd_usuario *u = fbsd_hilo_actual()->usuario;
	if (u != NULL)
		return u->fuera(u->yo, kaddr, (uintptr_t)udaddr, len);
	memcpy(udaddr, kaddr, len);
	return 0;
}

int subyte(volatile void *base, int byte)
{
	uint8_t b = byte;
	return copyout(&b, __DEVOLATILE(void *, base), 1) ? -1 : 0;
}

int suword64(volatile void *base, int64_t word)
{
	return copyout(&word, __DEVOLATILE(void *, base), 8) ? -1 : 0;
}

int uiomove(void *cp, int n, struct uio *uio)
{
	fbsd_panico("uiomove: no hay en DashOS");
}

/* --- Módulos: los SYSINIT de cada módulo los corre principal.c; aquí no hay que registrar nada --- */

void module_register_init(const void *data) { }
int driver_module_handler(struct module *mod, int what, void *arg) { return 0; }

const struct firmware *firmware_get_flags(const char *imagename, uint32_t flags) { return NULL; }
void firmware_put(const struct firmware *fw, int flags) { }

/* --- newbus --- */

/*
    Cada aparato empieza por su tabla de métodos de kobj, como en FreeBSD: los métodos de bus (BUS_READ_IVAR, que pide
    pci_get_vendor) se buscan en ella. Aquí ninguna clase tiene métodos: todas las entradas apuntan a un método nulo,
    así que la búsqueda acaba en kobj_lookup_method, que da el de por defecto.
*/
static kobj_method_t metodo_nulo = { NULL, NULL };
static struct kobj_ops ops_vacio = { .cache = { [0 ... KOBJ_CACHE_SIZE - 1] = &metodo_nulo } };

struct _device {
	kobj_ops_t ops;             /* el primero: (kobj_t)dev->ops */
	device_t padre;
	char nombre[32];
	char con_numero[40];
	int unidad;
	void *softc;
	devclass_t clase;
	driver_t *driver;
	void *ivars;
};

struct devclass {
	char nombre[32];
	struct devclass *siguiente;
};

static struct sx cerrojo_topo;
static int topo_listo;
static struct devclass *clases;
static struct _device raiz = { .ops = &ops_vacio, .nombre = "root", .con_numero = "root0" };
device_t root_bus = &raiz;

static void topo_iniciar(void)
{
	if (!topo_listo) {
		sx_init(&cerrojo_topo, "topo");
		topo_listo = 1;
	}
}

void bus_topo_lock(void) { topo_iniciar(); sx_xlock(&cerrojo_topo); }
void bus_topo_unlock(void) { sx_xunlock(&cerrojo_topo); }

devclass_t devclass_find(const char *classname)
{
	for (struct devclass *c = clases; c; c = c->siguiente)
		if (strcmp(c->nombre, classname) == 0)
			return c;
	return NULL;
}

devclass_t devclass_create(const char *classname)
{
	devclass_t c = devclass_find(classname);
	if (c)
		return c;
	c = malloc(sizeof(*c), M_RESTO, M_WAITOK | M_ZERO);
	strlcpy(c->nombre, classname, sizeof(c->nombre));
	c->siguiente = clases;
	clases = c;
	return c;
}

device_t devclass_get_device(devclass_t dc, int unit) { return NULL; }

device_t device_add_child(device_t dev, const char *name, int unit)
{
	device_t d = malloc(sizeof(*d), M_RESTO, M_WAITOK | M_ZERO);
	static int siguiente;
	d->ops = &ops_vacio;
	d->padre = dev;
	strlcpy(d->nombre, name ? name : "aparato", sizeof(d->nombre));
	d->unidad = unit >= 0 ? unit : siguiente++;
	snprintf(d->con_numero, sizeof(d->con_numero), "%s%d", d->nombre, d->unidad);
	d->clase = devclass_create(d->nombre);
	return d;
}

int device_delete_child(device_t dev, device_t child)
{
	free(child, M_RESTO);
	return 0;
}

device_t device_get_parent(device_t dev) { return dev ? dev->padre : NULL; }
int device_get_unit(device_t dev) { return dev->unidad; }
const char *device_get_name(device_t dev) { return dev->nombre; }
const char *device_get_nameunit(device_t dev) { return dev->con_numero; }
void *device_get_softc(device_t dev) { return dev->softc; }
void device_set_softc(device_t dev, void *softc) { dev->softc = softc; }
devclass_t device_get_devclass(device_t dev) { return dev->clase; }
driver_t *device_get_driver(device_t dev) { return dev ? dev->driver : NULL; }
void *device_get_ivars(device_t dev) { return dev->ivars; }
void device_set_ivars(device_t dev, void *ivars) { dev->ivars = ivars; }
int bus_get_domain(device_t dev, int *domain) { *domain = 0; return 0; }
void devctl_notify(const char *system, const char *subsystem, const char *type, const char *data) { }

int device_print_prettyname(device_t dev)
{
	return printf("%s: ", dev ? dev->con_numero : "drm");
}

int device_printf(device_t dev, const char *fmt, ...)
{
	va_list ap;
	int n = device_print_prettyname(dev);
	va_start(ap, fmt);
	n += vprintf(fmt, ap);
	va_end(ap);
	return n;
}

/* kobj: sin clases de verdad, ningún método encontrado (se usa el de por defecto). */
kobj_method_t *kobj_lookup_method(kobj_class_t cls, kobj_method_t **cep, kobjop_desc_t desc)
{
	return &desc->deflt;
}

/* --- cdev: se guardan para que el servicio de DRM los encuentre por su nombre --- */

static struct cdev *cdevs;
struct cdev *fbsd_cdev_siguiente(struct cdev *d) { return d ? d->si_parent : cdevs; }

void make_dev_args_init_impl(struct make_dev_args *args, size_t sz)
{
	memset(args, 0, sz);
	args->mda_size = sz;
}

static struct cdev *cdev_nuevo(struct cdevsw *sw, void *drv1, void *drv2, const char *fmt, va_list ap)
{
	struct cdev *d = malloc(sizeof(*d), M_RESTO, M_WAITOK | M_ZERO);
	vsnprintf(d->si_name, sizeof(d->si_name), fmt, ap);
	d->si_devsw = sw;
	d->si_drv1 = drv1;
	d->si_drv2 = drv2;
	dev_lock();
	d->si_parent = cdevs;   /* la lista va por si_parent: no hay padres de verdad */
	cdevs = d;
	dev_unlock();
	return d;
}

int make_dev_s(struct make_dev_args *args, struct cdev **cdev, const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	*cdev = cdev_nuevo(args->mda_devsw, args->mda_si_drv1, args->mda_si_drv2, fmt, ap);
	va_end(ap);
	/* También en la lista de su cdevsw, como en FreeBSD: por ahí busca linux_find_cdev (la LinuxKPI) los de un
	   register_chrdev, y DRM los suyos al dar cada minor. Los alias no van. */
	if (args->mda_devsw != NULL) {
		dev_lock();
		LIST_INSERT_HEAD(&args->mda_devsw->d_devs, *cdev, si_list);
		(*cdev)->si_flags |= SI_NAMED;
		dev_unlock();
	}
	return 0;
}

int make_dev_alias_p(int flags, struct cdev **cdev, struct cdev *pdev, const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	*cdev = cdev_nuevo(pdev->si_devsw, pdev->si_drv1, pdev->si_drv2, fmt, ap);
	va_end(ap);
	return 0;
}

static struct mtx cerrojo_cdev;
static volatile uint32_t cdev_listo;

void dev_lock(void)
{
	if (__atomic_exchange_n(&cdev_listo, 1, __ATOMIC_ACQ_REL) == 0)
		mtx_init(&cerrojo_cdev, "cdev", NULL, MTX_DEF);
	mtx_lock(&cerrojo_cdev);
}

void dev_unlock(void) { mtx_unlock(&cerrojo_cdev); }

void destroy_dev(struct cdev *dev)
{
	dev_lock();
	for (struct cdev **p = &cdevs; *p; p = &(*p)->si_parent)
		if (*p == dev) {
			*p = dev->si_parent;
			break;
		}
	if (dev->si_flags & SI_NAMED)
		LIST_REMOVE(dev, si_list);
	dev_unlock();
	free(dev, M_RESTO);
}

const char *devtoname(struct cdev *cdev) { return cdev->si_name; }
size_t devfs_iosize_max(void) { return 1 << 20; }
void *fiodgname_buf_get_ptr(void *fgnp, u_long com) { return ((struct fiodgname_arg *)fgnp)->buf; }

/* --- sysctl: no hay; las variables siguen siendo variables --- */

struct sysctl_oid_list sysctl__children;
struct sysctl_oid sysctl___compat, sysctl___dev, sysctl___hw;
static struct sysctl_oid oid_cualquiera;

struct sysctl_oid *sysctl_add_oid(struct sysctl_ctx_list *clist, struct sysctl_oid_list *parent, int nbr,
    const char *name, int kind, void *arg1, intmax_t arg2, int (*handler)(SYSCTL_HANDLER_ARGS), const char *fmt,
    const char *descr, const char *label)
{
	return &oid_cualquiera;
}

int sysctl_remove_oid(struct sysctl_oid *oidp, int del, int recurse) { return 0; }
int sysctl_remove_name(struct sysctl_oid *parent, const char *name, int del, int recurse) { return 0; }
int sysctl_handle_int(SYSCTL_HANDLER_ARGS) { return 0; }
int sysctl_handle_long(SYSCTL_HANDLER_ARGS) { return 0; }
int sysctl_handle_string(SYSCTL_HANDLER_ARGS) { return 0; }
int sysctl_handle_opaque(SYSCTL_HANDLER_ARGS) { return 0; }

/* --- eventhandler: nadie lanza eventos (no hay salida de procesos ni falta de memoria que avisar) --- */

static struct eventhandler_list lista_vacia;

eventhandler_tag eventhandler_register(struct eventhandler_list *list, const char *name, void *func, void *arg,
    int priority)
{
	return (eventhandler_tag)&lista_vacia;
}

void eventhandler_deregister(struct eventhandler_list *list, eventhandler_tag tag) { }
struct eventhandler_list *eventhandler_find_list(const char *name) { return NULL; }

/* --- kqueue, select, sigio: el servicio de DRM avisa por sus canales --- */

void knlist_init(struct knlist *knl, void *lock, void (*kl_lock)(void *), void (*kl_unlock)(void *),
    void (*kl_assert_lock)(void *, int))
{
	memset(knl, 0, sizeof(*knl));
}

void knlist_add(struct knlist *knl, struct knote *kn, int islocked) { }
void knlist_remove(struct knlist *knl, struct knote *kn, int islocked) { }
void knote(struct knlist *list, long hint, int lockflags) { }
int knote_triv_copy(struct knote *kn, struct proc *p1) { return 0; }
void seldrain(struct selinfo *sip) { }
void selrecord(struct thread *selector, struct selinfo *sip) { }
void selwakeup(struct selinfo *sip) { }
int fsetown(pid_t pgid, struct sigio **sigiop) { return 0; }
pid_t fgetown(struct sigio **sigiop) { return 0; }
void funsetown(struct sigio **sigiop) { }

/* --- Vnodes, mmap de procesos y paginadores: no hay en DashOS (el mmap de un objeto lo hace el servicio) --- */

struct vnodeop_desc vop_stat_desc, vop_unlock_desc;
const struct pagerops *pagertab[1];

#define NO_HAY(firma) firma { fbsd_panico("%s: no hay en DashOS", __func__); }
NO_HAY(int vn_fill_kinfo_vnode(struct vnode *vp, struct kinfo_file *kif))
NO_HAY(int _vn_lock(struct vnode *vp, int flags, const char *file, int line))
NO_HAY(void vref(struct vnode *vp))
NO_HAY(void vrele(struct vnode *vp))
NO_HAY(struct sglist *sglist_alloc(int nsegs, int mflags))
NO_HAY(int sglist_append_phys(struct sglist *sg, vm_paddr_t paddr, size_t len))
NO_HAY(void sglist_free(struct sglist *sg))
NO_HAY(vm_object_t cdev_pager_allocate(void *handle, enum obj_type tp, const struct cdev_pager_ops *ops,
    vm_ooffset_t size, vm_prot_t prot, vm_ooffset_t foff, struct ucred *cred))
NO_HAY(vm_object_t cdev_pager_lookup(void *handle))
NO_HAY(void cdev_mgtdev_pager_free_pages(vm_object_t object))
NO_HAY(int vm_mmap_object(vm_map_t map, vm_offset_t *addr, vm_size_t size, vm_prot_t prot, vm_prot_t maxprot,
    int flags, vm_object_t object, vm_ooffset_t foff, boolean_t writecounted, struct thread *td))
NO_HAY(int vm_fault_quick_hold_pages(vm_map_t map, vm_offset_t addr, vm_size_t len, vm_prot_t prot, vm_page_t *ma,
    int max_count))
NO_HAY(bool vm_map_range_valid_KBI(vm_map_t map, vm_offset_t start, vm_offset_t end))
NO_HAY(int vm_phys_fictitious_reg_range(vm_paddr_t start, vm_paddr_t end, vm_memattr_t memattr))
NO_HAY(void vm_phys_fictitious_unreg_range(vm_paddr_t start, vm_paddr_t end))
void vt_freeze_main_vd(vm_paddr_t base, size_t size) { }
void vt_unfreeze_main_vd(void) { }

/* --- Lo de PCI que pregunta el núcleo de DRM: aquí ningún aparato es PCI --- */

bool is_pci_device(device_t dev) { return false; }

static int ivar_no_hay(device_t dev, device_t child, int index, uintptr_t *result)
{
	*result = 0;   /* pci_get_vendor no mira el error: devuelve lo que haya */
	return ENOENT;
}
struct kobjop_desc bus_read_ivar_desc = { 0, { &bus_read_ivar_desc, (kobjop_t)ivar_no_hay } };

int copyinstr(const void *udaddr, void *kaddr, size_t len, size_t *lencopied)
{
	/* A trozos que no cruzan de página: el texto puede acabar justo antes de una que el programa no tiene. */
	for (size_t hecho = 0; hecho < len;) {
		uintptr_t de = (uintptr_t)udaddr + hecho;
		size_t n = MIN(MIN(len - hecho, 256), PAGE_SIZE - (de & (PAGE_SIZE - 1)));
		int r = copyin((const void *)de, (char *)kaddr + hecho, n);
		if (r != 0)
			return r;
		size_t largo = strnlen((char *)kaddr + hecho, n);
		if (largo < n) {
			if (lencopied)
				*lencopied = hecho + largo + 1;
			return 0;
		}
		hecho += n;
	}
	return ENAMETOOLONG;
}

NO_HAY(uint64_t *pctrie_iter_lookup_ge(struct pctrie_iter *it, uint64_t index))
NO_HAY(uint64_t *pctrie_iter_jump_ge(struct pctrie_iter *it, int64_t jump))
