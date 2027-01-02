/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G4): el servicio "drm". Da a los programas el fichero de render
    del controlador (/dev/dri/renderD128) por canales: abrir, ioctl, mmap y cerrar. El protocolo, en protocolo_drm.h.

    Nada de esto conoce al controlador: abre un drm_file en su minor de render, como drm_open, y llama a sus
    file_operations, como haría el kernel de Linux. Lo que el controlador copia del programa y a él (copyin, copyout) se
    pide por la vía que está atendiendo (struct fbsd_usuario, fbsd/fbsd.h).

    Cada vía la atiende un hilo entero, porque un ioctl puede dormir hasta que acabe la GPU. Los hilos son fijos (VIAS):
    al cerrarse una vía, el suyo espera a la siguiente.

    Lo que un programa no puede hacer: tocar los objetos de otro (cada conexión es un drm_file), quedarse un hilo sin
    contestar (las copias tienen plazo y, si vence, la vía se cierra) ni usar lo que Linux guarda para root (priv_check
    dice que no a los hilos que atienden a un programa). Los descriptores que dan los ioctl (syncobj y sync_file) van en la
    tabla de su conexión. No hay PRIME (un objeto como descriptor, para otro programa): EOPNOTSUPP.
*/
#include <linux/types.h>
#include <linux/err.h>
#include <linux/sched.h>
#include <linux/kthread.h>
#include <linux/slab.h>
#include <linux/mutex.h>
#include <linux/file.h>
#include <linux/platform_device.h>
#include <drm/drm_device.h>
#include <drm/drm_drv.h>
#include <drm/drm_file.h>
#include <drm/drm_gem.h>
#include <drm/drm_ioctl.h>
#include <drm/drm_vma_manager.h>
#include <drm/drm.h>
#include "fbsd/fbsd.h"
#include "plataforma.h"
#include "protocolo_drm.h"

#define VIAS            40           /* de los 64 hilos del proceso */
#define VIAS_CONEXION   8
#define PLAZO_COPIA_US  2000000      /* lo que se espera a que el programa conteste a una copia */

struct platform_device *dashos_aparato(int i);
int dashos_gem_trozos(struct drm_gem_object *obj, size_t desde, long *numeros, int max);

struct mensaje {
	u32 orden;
	u32 a;
	u64 b;
	u64 c;
};
_Static_assert(sizeof(struct mensaje) == DRM_MENSAJE, "el mensaje mide 24 bytes");

/* Un open() de un programa: su fichero de DRM. Se cierra con su última vía. */
struct conexion {
	struct file filp;
	struct fbsd_ficheros ficheros;   /* los descriptores que le dieron sus ioctl */
	int numero;
	int vias;            /* con cerrojo_vias */
	u64 secreto;         /* quien lo sabe puede pedir otra vía */
};

enum { LIBRE, RESERVADA, ATENDER };

struct via {
	int numero;
	volatile uint32_t ocupada;   /* LIBRE, RESERVADA (via_nueva la prepara) o ATENDER */
	u32 canal;
	struct conexion *con;
	u8 *ventana;
	bool rota;                   /* el programa no contestó bien: se cierra al acabar la llamada */
	struct fbsd_usuario usuario;
	u8 *argumento;               /* la copia del argumento del ioctl: el programa no la cambia a medias */
};

static struct via vias[VIAS];
static DEFINE_MUTEX(cerrojo_vias);
static int siguiente_conexion = 1;

/* Los errores del núcleo de DRM son los de la LinuxKPI, con los números de FreeBSD; el programa espera los de Linux (man
   3 errno). Hasta el 34 son iguales, menos el 11. En DRM un plazo vencido es ETIME, que la LinuxKPI junta con
   ETIMEDOUT. */
static int de_linux(long r)
{
	if (r == -ENOIOCTL)     /* en FreeBSD es un número negativo: aquí llega como 3 */
		return -25;
	if (r >= 0)
		return r;
	switch (-r) {
	case EDEADLK:      return -35;
	case EAGAIN:       return -11;
	case ETIME:        return -62;
	case EOPNOTSUPP:   return -95;
	case ENOBUFS:      return -105;
	case ENOSYS:       return -38;
	case EOVERFLOW:    return -75;
	case ECANCELED:    return -125;
	case EPROTO:       return -71;
	case EBADMSG:      return -74;
	case ESTALE:       return -116;
	case ERESTARTSYS:  return -4;
	}
	return -r <= 34 ? r : -5;
}

static int mandar(struct via *v, u32 orden, u32 a, u64 b, const u32 *llaves, int n)
{
	struct mensaje m = { orden, a, b, 0 };
	return plat_canal_escribir(v->canal, &m, sizeof(m), llaves, n);
}

/* --- Las copias de la memoria del programa --- */

/* Espera a que el programa haga la copia pedida: 0, o EFAULT (y la vía queda rota si no contestó bien). */
static int copiado(struct via *v)
{
	struct mensaje m;
	u32 llaves[1];
	int num;
	long n = plat_canal_leer(v->canal, &m, sizeof(m), llaves, 1, &num, PLAZO_COPIA_US);
	if (num > 0)
		plat_llave_cerrar(llaves[0]);
	if (n != sizeof(m) || m.orden != DRM_COPIADO) {
		v->rota = true;
		return EFAULT;
	}
	return m.a == 0 ? 0 : EFAULT;
}

static int copiar_dentro(void *yo, uint64_t dir, void *a, size_t largo)
{
	struct via *v = yo;
	for (size_t hecho = 0; hecho < largo;) {
		size_t n = min_t(size_t, largo - hecho, DRM_COPIA_MAX);
		if (v->rota || mandar(v, DRM_COPIA_DENTRO, n, dir + hecho, NULL, 0) != 0 || copiado(v) != 0)
			return EFAULT;
		memcpy((u8 *)a + hecho, v->ventana + DRM_VENTANA_COPIAS, n);
		hecho += n;
	}
	return 0;
}

static int copiar_fuera(void *yo, const void *de, uint64_t dir, size_t largo)
{
	struct via *v = yo;
	for (size_t hecho = 0; hecho < largo;) {
		size_t n = min_t(size_t, largo - hecho, DRM_COPIA_MAX);
		if (v->rota)
			return EFAULT;
		memcpy(v->ventana + DRM_VENTANA_COPIAS, (const u8 *)de + hecho, n);
		if (mandar(v, DRM_COPIA_FUERA, n, dir + hecho, NULL, 0) != 0 || copiado(v) != 0)
			return EFAULT;
		hecho += n;
	}
	return 0;
}

/* --- ioctl --- */

/* Los que dan o toman lo que un programa de DashOS no puede usar todavía: un objeto como descriptor, para otro programa,
   y un eventfd. */
static bool sin_hacer(u32 nr)
{
	switch (nr) {
	case DRM_IOCTL_NR(DRM_IOCTL_PRIME_HANDLE_TO_FD):
	case DRM_IOCTL_NR(DRM_IOCTL_PRIME_FD_TO_HANDLE):
	case DRM_IOCTL_NR(DRM_IOCTL_SYNCOBJ_EVENTFD):
		return true;
	}
	return false;
}

/* Un ioctl de la conexión (`filp` es su fichero de DRM) o de uno de sus descriptores. */
static long atender_ioctl(struct via *v, struct file *filp, u32 peticion)
{
	/* La petición viene como en Linux: 2 bits de sentido (1, el programa da datos; 2, los recibe), 14 de largo, 8 de
	   tipo y 8 de número. La LinuxKPI usa los de FreeBSD, que tienen el sentido al revés y 13 bits de largo. */
	u32 sentido = peticion >> 30, largo = (peticion >> 16) & 0x3fff;
	u32 cmd = (peticion & 0xffff) | largo << 16 | (sentido & 1 ? IOC_IN : 0) | (sentido & 2 ? IOC_OUT : 0) |
	    (sentido == 0 ? IOC_VOID : 0);
	bool drm = filp == &v->con->filp;
	if (largo >= IOCPARM_MAX || (drm && ((peticion >> 8) & 0xff) != DRM_IOCTL_BASE) || filp->f_op->unlocked_ioctl == NULL)
		return -ENOTTY;
	if (drm && sin_hacer(peticion & 0xff))
		return -EOPNOTSUPP;
	memcpy(v->argumento, v->ventana, largo);
	/* Como linux_file_ioctl_sub: el argumento está ya aquí, y lo que apunte a esta dirección va a esa copia. */
	current->bsd_ioctl_data = v->argumento;
	current->bsd_ioctl_len = largo;
	long r = filp->f_op->unlocked_ioctl(filp, cmd, 0x10000UL /* LINUX_IOCTL_MIN_PTR */);
	current->bsd_ioctl_data = NULL;
	current->bsd_ioctl_len = 0;
	if (sentido & 2)
		memcpy(v->ventana, v->argumento, largo);
	return r;
}

/* --- mmap --- */

/* El objeto GEM que empieza en ese desplazamiento, si es de esta conexión, con una referencia. */
static struct drm_gem_object *objeto_en(struct drm_file *f, u64 desplazamiento, u64 largo)
{
	struct drm_vma_offset_manager *mgr = f->minor->dev->vma_offset_manager;
	struct drm_gem_object *obj = NULL;
	if (mgr == NULL || (desplazamiento & ~PAGE_MASK) != 0 || largo == 0 || largo > (1ull << 40))
		return ERR_PTR(-EINVAL);
	drm_vma_offset_lock_lookup(mgr);
	struct drm_vma_offset_node *nodo = drm_vma_offset_exact_lookup_locked(mgr, desplazamiento >> PAGE_SHIFT,
	    PAGE_ALIGN(largo) >> PAGE_SHIFT);
	if (nodo != NULL) {
		obj = container_of(nodo, struct drm_gem_object, vma_node);
		if (!kref_get_unless_zero(&obj->refcount))
			obj = NULL;
	}
	drm_vma_offset_unlock_lookup(mgr);
	if (obj == NULL)
		return ERR_PTR(-EINVAL);
	if (!drm_vma_node_is_allowed(nodo, f)) {
		drm_gem_object_put(obj);
		return ERR_PTR(-EACCES);
	}
	return obj;
}

/* Lo mismo sobre el descriptor `fd` de la conexión. */
static long atender_ioctl_de(struct via *v, u64 fd, u32 peticion)
{
	struct file *f = fd < FBSD_DESCRIPTORES ? fget(fd) : NULL;
	if (f == NULL)
		return -EBADF;
	long r = atender_ioctl(v, f, peticion);
	fput(f);
	return r;
}

static long atender_mmap(struct via *v, u64 desplazamiento, u64 largo)
{
	struct drm_gem_object *obj = objeto_en(v->con->filp.private_data, desplazamiento, largo);
	if (IS_ERR(obj))
		return PTR_ERR(obj);
	long r = 0;
	for (size_t desde = 0;; desde += DRM_LLAVES_MAX) {
		long numeros[DRM_LLAVES_MAX];
		u32 llaves[DRM_LLAVES_MAX];
		int n = dashos_gem_trozos(obj, desde, numeros, DRM_LLAVES_MAX), k = 0;
		if (n <= 0) {
			r = n;
			break;
		}
		while (k < n) {
			long l = plat_trozo_llave(numeros[k]);
			if (l <= 0)
				break;
			llaves[k++] = l;
		}
		if (k < n || mandar(v, DRM_TROZOS, n, 0, llaves, n) != 0) {
			while (k > 0)
				plat_llave_cerrar(llaves[--k]);
			r = -ENOMEM;
			break;
		}
		if (n < DRM_LLAVES_MAX)
			break;
	}
	drm_gem_object_put(obj);
	return r;
}

/* --- Conexiones y vías --- */

static struct conexion *conexion_nueva(void)
{
	struct platform_device *pdev = dashos_aparato(0);
	struct drm_device *dev = pdev ? platform_get_drvdata(pdev) : NULL;
	if (dev == NULL || dev->render == NULL)
		return ERR_PTR(-ENODEV);
	struct conexion *c = kzalloc(sizeof(*c), GFP_KERNEL);
	if (c == NULL)
		return ERR_PTR(-ENOMEM);
	/* Como drm_open, sin inode: el minor es el de render. */
	struct drm_minor *minor = drm_minor_acquire(&drm_minors_xa, dev->render->index);
	if (IS_ERR(minor)) {
		kfree(c);
		return ERR_CAST(minor);
	}
	c->filp.f_op = dev->driver->fops;
	c->filp.f_flags = O_RDWR;
	c->filp.f_mode = FMODE_READ | FMODE_WRITE;
	atomic_inc(&dev->open_count);
	int r = drm_open_helper(&c->filp, minor);
	if (r != 0) {
		atomic_dec(&dev->open_count);
		drm_minor_release(minor);
		kfree(c);
		return ERR_PTR(r);
	}
	return c;
}

/* Una vía nueva: de la conexión de `secreto` o, si es 0, de una conexión nueva. Se queda con las dos llaves (el canal y
   la ventana) y contesta por ese canal. */
static void via_nueva(u64 secreto, const u32 *llaves, int num)
{
	struct conexion *c = NULL;
	struct via *v = NULL;
	int r = -EINVAL;
	if (num == 2 && plat_memoria_tamano(llaves[1]) == DRM_VENTANA) {
		mutex_lock(&cerrojo_vias);
		for (int i = 0; i < VIAS; i++) {
			if (vias[i].ocupada == LIBRE && v == NULL)
				v = &vias[i];
			if (secreto != 0 && vias[i].con != NULL && vias[i].con->secreto == secreto)
				c = vias[i].con;
		}
		if (secreto != 0 && c == NULL)
			r = -EACCES;
		else if (v == NULL || (c != NULL && c->vias >= VIAS_CONEXION))
			r = -EMFILE;
		else if (plat_memoria_llave(llaves[1], (uintptr_t)v->ventana) != 0)
			r = -ENOMEM;
		else {
			r = 0;
			if (c == NULL) {
				c = conexion_nueva();
				if (IS_ERR(c)) {
					r = PTR_ERR(c);
					plat_quitar((uintptr_t)v->ventana);
				} else {
					c->numero = siguiente_conexion++;
					c->secreto = plat_azar();
				}
			}
		}
		if (r == 0) {
			c->vias++;
			v->con = c;
			v->canal = llaves[0];
			v->rota = false;
			v->ocupada = RESERVADA;
			secreto = c->secreto;
		}
		mutex_unlock(&cerrojo_vias);
	}
	if (r != 0 && r != -EMFILE)
		printf("drm: una vía nueva no se abre: %d\n", r);
	if (num >= 1) {
		struct mensaje m = { DRM_HECHO, de_linux(r), r == 0 ? secreto : 0, 0 };
		plat_canal_escribir(llaves[0], &m, sizeof(m), NULL, 0);
	}
	/* La ventana ya está proyectada; el canal se queda en la vía. */
	for (int i = r == 0 ? 1 : 0; i < num; i++)
		plat_llave_cerrar(llaves[i]);
	if (r == 0) {
		__atomic_store_n(&v->ocupada, ATENDER, __ATOMIC_RELEASE);
		plat_despertar(&v->ocupada, 1);
	}
}

static void via_cerrar(struct via *v)
{
	plat_llave_cerrar(v->canal);
	plat_quitar((uintptr_t)v->ventana);
	mutex_lock(&cerrojo_vias);
	struct conexion *c = v->con;
	v->con = NULL;
	bool ultima = --c->vias == 0;
	mutex_unlock(&cerrojo_vias);
	if (ultima) {
		fbsd_cerrar_todos(&c->ficheros);
		c->filp.f_op->release(NULL, &c->filp);
		kfree(c);
	}
	__atomic_store_n(&v->ocupada, LIBRE, __ATOMIC_RELEASE);
}

static int hilo_via(void *arg)
{
	struct via *v = arg;
	for (;;) {
		uint32_t o;
		while ((o = __atomic_load_n(&v->ocupada, __ATOMIC_ACQUIRE)) != ATENDER)
			plat_esperar(&v->ocupada, o, 0);
		/* Para DRM, todos los hilos de una conexión son el mismo proceso. */
		current->pid = v->con->numero;
		v->usuario.ficheros = &v->con->ficheros;
		for (;;) {
			struct mensaje m;
			u32 llaves[2];
			int num;
			long n = plat_canal_leer(v->canal, &m, sizeof(m), llaves, 2, &num, 0);
			if (n != sizeof(m)) {
				for (int i = 0; i < num; i++)
					plat_llave_cerrar(llaves[i]);
				break;   /* el programa cerró su fichero, acabó o no habla el protocolo */
			}
			for (int i = 0; i < num; i++)
				plat_llave_cerrar(llaves[i]);
			long r = -EINVAL;
			fbsd_hilo_actual()->usuario = &v->usuario;
			if (m.orden == DRM_IOCTL)
				r = atender_ioctl(v, &v->con->filp, m.a);
			else if (m.orden == DRM_IOCTL_DE)
				r = atender_ioctl_de(v, m.b, m.a);
			else if (m.orden == DRM_CERRAR)
				r = m.b < FBSD_DESCRIPTORES ? -fbsd_cerrar(m.b) : -EBADF;
			else if (m.orden == DRM_MMAP)
				r = atender_mmap(v, m.b, m.c);
			fbsd_hilo_actual()->usuario = NULL;
			if (v->rota || mandar(v, DRM_HECHO, de_linux(r), 0, NULL, 0) != 0)
				break;
		}
		via_cerrar(v);
	}
	return 0;
}

/* Atiende el canal "drm" (lo da `inicio`). No vuelve. */
void dashos_drm_servir(u32 canal)
{
	for (int i = 0; i < VIAS; i++) {
		struct via *v = &vias[i];
		v->numero = i;
		v->ventana = (u8 *)(PLAT_VIAS_BASE + (u64)i * DRM_VENTANA);
		v->argumento = kzalloc(DRM_VENTANA_COPIAS, GFP_KERNEL);
		v->usuario.dentro = copiar_dentro;
		v->usuario.fuera = copiar_fuera;
		v->usuario.yo = v;
		if (v->argumento == NULL || IS_ERR(kthread_run(hilo_via, v, "via-%d", i))) {
			printf("drm: no se pudo crear la vía %d\n", i);
			return;
		}
	}
	printf("drm: servicio en marcha, %d vías\n", VIAS);
	for (;;) {
		/* Sitio para cualquier mensaje: uno que no cabe vuelve a la cola, y este canal es de todos. Con uno más largo
		   de la cuenta, el servicio no volvía a atender a nadie. */
		union { struct mensaje m; u8 todo[PLAT_MENSAJE_MAX]; } b;
		u32 llaves[PLAT_LLAVES_MAX];
		int num;
		long n = plat_canal_leer(canal, &b, sizeof(b), llaves, PLAT_LLAVES_MAX, &num, 0);
		struct mensaje m = b.m;
		if (n == sizeof(m) && (m.orden == DRM_ABRIR || (m.orden == DRM_VIA && m.b != 0))) {
			via_nueva(m.orden == DRM_VIA ? m.b : 0, llaves, num);
			continue;
		}
		for (int i = 0; i < num; i++)
			plat_llave_cerrar(llaves[i]);
		if (n == -4 /* E_CERRADO: ya nadie tiene el otro lado */)
			return;
		if (n < 0)
			plat_dormir_us(10000);
	}
}
