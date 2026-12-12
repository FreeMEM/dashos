/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): lo del árbol de dispositivos que piden los controladores de
    plataforma. La LinuxKPI no trae nada (FreeBSD los lleva por PCI): la tabla de "compatible" y poco más. Lo demás del
    árbol lo lee drm/plataforma_aparatos.c y lo deja en el aparato.
*/
#ifndef DASHOS_LINUX_OF_H
#define DASHOS_LINUX_OF_H

#include_next <linux/of.h>

struct of_device_id {
	char name[32];
	char type[32];
	char compatible[128];
	const void *data;
};

/* La tabla ya va en el platform_driver (driver.of_match_table): no hace falta exportarla. */
#define MODULE_DEVICE_TABLE_BUS_of(_bus, _table)

struct device;
const void *of_device_get_match_data(const struct device *dev);
#define device_get_match_data(d) of_device_get_match_data(d)

#endif
