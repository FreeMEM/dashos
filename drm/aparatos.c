/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): los aparatos de plataforma (incluir/linux/platform_device.h).

    - Los controladores se apuntan con module_platform_driver (sección set_dashos_plataforma). dashos_aparatos_sondear
      casa cada uno con los aparatos que da la plataforma por su "compatible" y llama a su sonda.
    - Los registros se proyectan donde diga kva_alloc (plat_registros).
    - Cada línea de interrupción tiene un hilo que espera a la plataforma y llama a sus manejadores (los de Linux corren
      en un hilo, no en una interrupción de verdad: les vale igual, no duermen).
    - Relojes y reinicio: los lleva la plataforma (en la Pi, el firmware y el bloque "pm").
*/
#include <linux/types.h>
#include <linux/kernel.h>
#include <linux/slab.h>
#include <linux/device.h>
#include <linux/interrupt.h>
#include <linux/platform_device.h>
#include <linux/of.h>
#include <linux/clk.h>
#include <linux/reset.h>
#include <linux/io.h>
#include <linux/kthread.h>
#include <sys/kthread.h>
#include <vm/vm.h>
#include <vm/vm_extern.h>
#include "plataforma.h"
#include "fbsd/fbsd.h"

/* Los números de interrupción que ve el controlador: IRQ_BASE + aparato * IRQ_POR_APARATO + recurso. */
#define IRQ_BASE 1000
#define IRQ_POR_APARATO 32

#define MAX_APARATOS 8
static struct platform_device *aparatos[MAX_APARATOS];
static int num_aparatos;

/* El aparato i que ya sondeó bien (para las pruebas: prueba_gpu.c), o NULL. */
struct platform_device *dashos_aparato(int i)
{
	return i >= 0 && i < num_aparatos ? aparatos[i] : NULL;
}

bool dashos_es_plataforma(struct device *d)
{
	for (int i = 0; i < num_aparatos; i++)
		if (d == &aparatos[i]->dev)
			return true;
	return false;
}

const void *of_device_get_match_data(const struct device *dev)
{
	for (int i = 0; i < num_aparatos; i++)
		if (dev == &aparatos[i]->dev)
			return aparatos[i]->casado ? aparatos[i]->casado->data : NULL;
	return NULL;
}

/* --- Registros --- */

static int recurso_por_nombre(struct platform_device *pdev, const char *nombre, int irq)
{
	for (int r = 0; r < pdev->num_recursos; r++)
		if (pdev->recursos[r].es_irq == irq && pdev->recursos[r].nombre &&
		    strcmp(pdev->recursos[r].nombre, nombre) == 0)
			return r;
	return -1;
}

/* El n-ésimo recurso de la clase pedida (registros o interrupción). */
static int recurso_n(struct platform_device *pdev, unsigned int n, int irq)
{
	for (int r = 0; r < pdev->num_recursos; r++)
		if (pdev->recursos[r].es_irq == irq && n-- == 0)
			return r;
	return -1;
}

static void __iomem *proyectar(struct platform_device *pdev, int r)
{
	if (r < 0)
		return IOMEM_ERR_PTR(-EINVAL);
	/* El desplazamiento dentro de la página. Ojo: aquí PAGE_MASK es el de Linux (las páginas, no el desplazamiento). */
	uint64_t desp = pdev->recursos[r].inicio & (PAGE_SIZE - 1);
	size_t largo = round_page(pdev->recursos[r].largo + desp);
	uintptr_t va = (uintptr_t)kva_alloc(largo);
	int e = va == 0 ? 0 : plat_registros(pdev->aparato, r, va);
	if (va == 0 || e != 0) {
		dev_err(&pdev->dev, "no se pudieron proyectar los registros \"%s\" (%#lx bytes en %#lx: %d)\n",
		    pdev->recursos[r].nombre, (unsigned long)largo, (unsigned long)va, e);
		return IOMEM_ERR_PTR(-ENOMEM);
	}
	return (void __iomem *)(va + desp);
}

void __iomem *devm_platform_ioremap_resource(struct platform_device *pdev, unsigned int n)
{
	return proyectar(pdev, recurso_n(pdev, n, 0));
}

void __iomem *devm_platform_ioremap_resource_byname(struct platform_device *pdev, const char *nombre)
{
	return proyectar(pdev, recurso_por_nombre(pdev, nombre, 0));
}

/* ioremap (pmap_mapdev_attr): los registros de algún aparato que empiecen en `pa`. */
void *fbsd_registros(uint64_t pa, size_t largo)
{
	for (int i = 0; i < num_aparatos; i++) {
		struct platform_device *pdev = aparatos[i];
		for (int r = 0; r < pdev->num_recursos; r++) {
			struct dashos_recurso *rc = &pdev->recursos[r];
			if (!rc->es_irq && pa >= rc->inicio && pa + largo <= rc->inicio + rc->largo) {
				void __iomem *va = proyectar(pdev, r);
				return IS_ERR(va) ? NULL : (char *)va + (pa - rc->inicio);
			}
		}
	}
	printf("drm: ioremap de %#lx: no es de ningún aparato\n", (unsigned long)pa);
	return NULL;
}

/* --- Interrupciones --- */

int platform_get_irq_optional(struct platform_device *pdev, unsigned int n)
{
	int r = recurso_n(pdev, n, 1);
	return r < 0 ? -ENXIO : IRQ_BASE + pdev->aparato * IRQ_POR_APARATO + r;
}

int platform_get_irq(struct platform_device *pdev, unsigned int n)
{
	int irq = platform_get_irq_optional(pdev, n);
	if (irq < 0)
		dev_err(&pdev->dev, "no tiene la interrupción %u\n", n);
	return irq;
}

int platform_get_irq_byname(struct platform_device *pdev, const char *nombre)
{
	int r = recurso_por_nombre(pdev, nombre, 1);
	return r < 0 ? -ENXIO : IRQ_BASE + pdev->aparato * IRQ_POR_APARATO + r;
}

struct manejador {
	irq_handler_t f, hilo;
	void *arg;
	const char *nombre;
	struct manejador *siguiente;
};

static struct linea {
	int aparato, recurso;
	struct manejador *manejadores;
	struct task_struct *hilo;
	int apagada;                    /* disable_irq sin enable_irq */
	volatile uint32_t en_manejador; /* 1 mientras corre un manejador (synchronize_irq) */
} lineas[MAX_APARATOS * IRQ_POR_APARATO];
static DEFINE_SPINLOCK(cerrojo_lineas);

static struct linea *linea_de(unsigned int irq)
{
	if (irq < IRQ_BASE || irq >= IRQ_BASE + MAX_APARATOS * IRQ_POR_APARATO)
		return NULL;
	int a = (irq - IRQ_BASE) / IRQ_POR_APARATO, r = (irq - IRQ_BASE) % IRQ_POR_APARATO;
	if (a >= num_aparatos || r >= aparatos[a]->num_recursos || !aparatos[a]->recursos[r].es_irq)
		return NULL;
	struct linea *l = &lineas[irq - IRQ_BASE];
	l->aparato = a;
	l->recurso = r;
	return l;
}

static int atender(void *arg)
{
	struct linea *l = arg;
	unsigned int irq = IRQ_BASE + l->aparato * IRQ_POR_APARATO + l->recurso;
	for (;;) {
		if (plat_irq_esperar(l->aparato, l->recurso) < 0) {
			printf("drm: la interrupción %u no se puede esperar\n", irq);
			return 0;
		}
		while (READ_ONCE(l->apagada))
			plat_dormir_us(1000);
		WRITE_ONCE(l->en_manejador, 1);
		spin_lock(&cerrojo_lineas);
		struct manejador *m = l->manejadores;
		spin_unlock(&cerrojo_lineas);
		for (; m; m = m->siguiente)
			if (m->f(irq, m->arg) == IRQ_WAKE_THREAD && m->hilo)
				m->hilo(irq, m->arg);
		WRITE_ONCE(l->en_manejador, 0);
		plat_despertar(&l->en_manejador, 0x7fffffff);
		plat_irq_terminar(l->aparato, l->recurso);
	}
}

int lkpi_request_irq(struct device *dev, unsigned int irq, irq_handler_t f, irq_handler_t hilo, unsigned long flags,
    const char *nombre, void *arg)
{
	struct linea *l = linea_de(irq);
	if (l == NULL)
		return -ENXIO;
	struct manejador *m = kzalloc(sizeof(*m), GFP_KERNEL);
	if (m == NULL)
		return -ENOMEM;
	m->f = f;
	m->hilo = hilo;
	m->arg = arg;
	m->nombre = nombre;
	spin_lock(&cerrojo_lineas);
	if (l->manejadores && !(flags & IRQF_SHARED)) {
		spin_unlock(&cerrojo_lineas);
		kfree(m);
		return -EBUSY;
	}
	m->siguiente = l->manejadores;
	l->manejadores = m;
	int arrancar = l->hilo == NULL;
	spin_unlock(&cerrojo_lineas);
	if (arrancar) {
		l->hilo = kthread_run(atender, l, "irq%u", irq);
		if (IS_ERR(l->hilo))
			return PTR_ERR(l->hilo);
	}
	return 0;
}

void lkpi_free_irq(unsigned int irq, void *arg)
{
	struct linea *l = linea_de(irq);
	if (l == NULL)
		return;
	spin_lock(&cerrojo_lineas);
	for (struct manejador **p = &l->manejadores; *p; p = &(*p)->siguiente)
		if ((*p)->arg == arg) {
			struct manejador *m = *p;
			*p = m->siguiente;
			spin_unlock(&cerrojo_lineas);
			_intr_drain(irq);
			kfree(m);
			return;
		}
	spin_unlock(&cerrojo_lineas);
}

void lkpi_devm_free_irq(struct device *dev, unsigned int irq, void *arg) { lkpi_free_irq(irq, arg); }

void lkpi_disable_irq(unsigned int irq)
{
	struct linea *l = linea_de(irq);
	if (l) {
		WRITE_ONCE(l->apagada, 1);
		_intr_drain(irq);
	}
}

int lkpi_enable_irq(unsigned int irq)
{
	struct linea *l = linea_de(irq);
	if (l == NULL)
		return -EINVAL;
	WRITE_ONCE(l->apagada, 0);
	return 0;
}

int lkpi_bind_irq_to_cpu(unsigned int irq, int cpu) { return 0; }

/* synchronize_irq: la LinuxKPI lo lleva a _intr_drain de FreeBSD. */
void _intr_drain(int irq)
{
	struct linea *l = linea_de(irq);
	while (l && READ_ONCE(l->en_manejador))
		plat_esperar(&l->en_manejador, 1, 1000);
}

/* --- Relojes y reinicio --- */

struct clk {
	int aparato;
	unsigned long hz;
};

struct reset_control {
	int aparato;
};

static int aparato_de(struct device *dev)
{
	for (int i = 0; i < num_aparatos; i++)
		if (dev == &aparatos[i]->dev)
			return i;
	return -1;
}

struct clk *dashos_clk_get(struct device *dev, const char *id, bool opcional)
{
	int a = aparato_de(dev);
	if (a < 0)
		return opcional ? NULL : ERR_PTR(-ENOENT);
	struct clk *c = kzalloc(sizeof(*c), GFP_KERNEL);
	c->aparato = aparatos[a]->aparato;
	return c;
}

int clk_prepare_enable(struct clk *c)
{
	if (c)
		c->hz = plat_reloj(c->aparato, 1);
	return 0;
}

void clk_disable_unprepare(struct clk *c) { }

unsigned long clk_get_rate(struct clk *c)
{
	if (c && c->hz == 0)
		c->hz = plat_reloj(c->aparato, 0);
	return c ? c->hz : 0;
}

int clk_set_rate(struct clk *c, unsigned long hz) { return -EOPNOTSUPP; }

struct reset_control *dashos_reset_get(struct device *dev, const char *id, bool opcional)
{
	int a = aparato_de(dev);
	if (a < 0 || plat_reinicio(aparatos[a]->aparato, 0) < 0)
		return opcional ? NULL : ERR_PTR(-ENOENT);
	struct reset_control *r = kzalloc(sizeof(*r), GFP_KERNEL);
	r->aparato = aparatos[a]->aparato;
	return r;
}

int reset_control_reset(struct reset_control *r)
{
	return r == NULL ? 0 : plat_reinicio(r->aparato, 1) == 0 ? 0 : -EIO;
}

int reset_control_assert(struct reset_control *r) { return 0; }
int reset_control_deassert(struct reset_control *r) { return 0; }

/* --- Registro de controladores y sonda --- */

SET_DECLARE(dashos_plataforma, struct platform_driver);

static struct platform_driver *registrados[16];
static int num_registrados;

static const struct of_device_id *casa(struct platform_driver *pdrv, const char *compatible)
{
	for (const struct of_device_id *id = pdrv->driver.of_match_table; id && id->compatible[0]; id++)
		if (strcmp(id->compatible, compatible) == 0)
			return id;
	return NULL;
}

static int sondear(struct platform_driver *pdrv)
{
	const struct plat_aparato *lista;
	int n = plat_aparatos(&lista), hechos = 0;
	for (int a = 0; a < n; a++) {
		const struct of_device_id *id = casa(pdrv, lista[a].compatible);
		if (id == NULL)
			continue;
		if (num_aparatos >= MAX_APARATOS)
			break;
		struct platform_device *pdev = kzalloc(sizeof(*pdev), GFP_KERNEL);
		pdev->name = pdrv->driver.name;
		pdev->id = num_aparatos;
		pdev->compatible = lista[a].compatible;
		pdev->casado = id;
		pdev->aparato = a;
		pdev->num_recursos = lista[a].num_recursos;
		pdev->recursos = kcalloc(pdev->num_recursos, sizeof(*pdev->recursos), GFP_KERNEL);
		for (int r = 0; r < pdev->num_recursos; r++) {
			pdev->recursos[r].nombre = lista[a].recursos[r].nombre;
			pdev->recursos[r].inicio = lista[a].recursos[r].inicio;
			pdev->recursos[r].largo = lista[a].recursos[r].largo;
			pdev->recursos[r].es_irq = lista[a].recursos[r].es_irq;
		}
		/* Lo de device_initialize sin clase: cuelga de la raíz de la LinuxKPI y tiene su aparato de newbus. */
		struct device *dev = &pdev->dev;
		dev->parent = &linux_root_device;
		dev->bsddev = device_add_child(root_bus, pdrv->driver.name, num_aparatos);
		device_set_softc(dev->bsddev, dev);
		dev->driver = &pdrv->driver;
		INIT_LIST_HEAD(&dev->irqents);
		/* dma_set_mask de la LinuxKPI da -EIO sin dma_priv (lo pone linux_pci.c a los de PCI). El nuestro (dma.c) no
		   lo mira: basta con que no sea nulo. */
		dev->dma_priv = pdev;
		kobject_init(&dev->kobj, &linux_dev_ktype);
		kobject_set_name(&dev->kobj, "%s.%d", pdrv->driver.name, num_aparatos);
		spin_lock_init(&dev->devres_lock);
		INIT_LIST_HEAD(&dev->devres_head);
		aparatos[num_aparatos++] = pdev;
		printf("drm: %s casa con %s; sondeo\n", lista[a].compatible, pdrv->driver.name);
		int r = pdrv->probe(pdev);
		if (r != 0) {
			printf("drm: la sonda de %s falló: %d\n", pdrv->driver.name, r);
			num_aparatos--;
			continue;
		}
		hechos++;
	}
	return hechos;
}

int dashos_platform_driver_register(struct platform_driver *pdrv)
{
	if (num_registrados < (int)nitems(registrados))
		registrados[num_registrados++] = pdrv;
	sondear(pdrv);
	return 0;
}

void dashos_platform_driver_unregister(struct platform_driver *pdrv) { }

/* Apunta y sondea los controladores de module_platform_driver. Cuántos aparatos quedaron en marcha. */
int dashos_aparatos_sondear(void)
{
	struct platform_driver **p;
	int hechos = 0;
	SET_FOREACH(p, dashos_plataforma) {
		if (num_registrados < (int)nitems(registrados))
			registrados[num_registrados++] = *p;
		hechos += sondear(*p);
	}
	return hechos;
}
