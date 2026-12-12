/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): los aparatos de plataforma (los del árbol de dispositivos, como
    la V3D de la Pi). La LinuxKPI de FreeBSD solo trae avisos de "TODO" (FreeBSD lleva las gráficas por PCI); esta
    cabecera la sustituye entera. Lo hace drm/aparatos.c: el proceso crea el aparato con lo que le da
    DashOS (registros, interrupciones) y llama a la sonda del controlador que case por "compatible".
*/
#ifndef DASHOS_LINUX_PLATFORM_DEVICE_H
#define DASHOS_LINUX_PLATFORM_DEVICE_H

#include <linux/kernel.h>
#include <linux/device.h>
#include <linux/ioport.h>
#include <linux/mod_devicetable.h>

struct of_device_id;

/* Un trozo de registros o una interrupción del aparato, con su nombre del árbol ("hub", "core0"...). */
struct dashos_recurso {
	const char *nombre;
	uint64_t inicio;     /* dirección física (registros) o número de interrupción */
	uint64_t largo;      /* bytes (registros); 0 en una interrupción */
	int es_irq;
};

struct platform_device {
	const char *name;
	int id;
	bool id_auto;
	struct device dev;
	const char *compatible;               /* el "compatible" del árbol con el que casó */
	const struct of_device_id *casado;    /* su fila de la tabla del controlador (of_device_get_match_data) */
	int aparato;                          /* su número para la plataforma (drm/plataforma.h) */
	int num_recursos;
	struct dashos_recurso *recursos;
};

struct platform_driver {
	int (*probe)(struct platform_device *);
	void (*remove)(struct platform_device *);
	void (*shutdown)(struct platform_device *);
	struct device_driver driver;
};

#define to_platform_device(d) container_of((d), struct platform_device, dev)
bool dashos_es_plataforma(struct device *d);
#define dev_is_platform(d) dashos_es_plataforma(d)

static inline void *platform_get_drvdata(const struct platform_device *pdev) { return dev_get_drvdata(&pdev->dev); }
static inline void platform_set_drvdata(struct platform_device *pdev, void *d) { dev_set_drvdata(&pdev->dev, d); }
static inline void *dev_get_platdata(struct device *dev) { return NULL; }

int dashos_platform_driver_register(struct platform_driver *pdrv);
void dashos_platform_driver_unregister(struct platform_driver *pdrv);
#define platform_driver_register(p) dashos_platform_driver_register(p)
#define platform_driver_unregister(p) dashos_platform_driver_unregister(p)
static inline int platform_device_register(struct platform_device *pdev) { return 0; }
static inline void platform_device_unregister(struct platform_device *pdev) { }

int platform_get_irq(struct platform_device *pdev, unsigned int n);
int platform_get_irq_optional(struct platform_device *pdev, unsigned int n);
int platform_get_irq_byname(struct platform_device *pdev, const char *nombre);
void __iomem *devm_platform_ioremap_resource(struct platform_device *pdev, unsigned int n);
void __iomem *devm_platform_ioremap_resource_byname(struct platform_device *pdev, const char *nombre);

/* Cada controlador de plataforma se apunta con su sonda en una sección: plataforma_aparatos.c las recorre. */
#define module_platform_driver(d) \
	static struct platform_driver *const __dashos_plataforma_##d \
	__attribute__((used, section("set_dashos_plataforma"))) = &(d)

#endif
