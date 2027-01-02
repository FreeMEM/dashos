/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): líneas de reinicio de un aparato. Si el árbol no da ninguna,
    devm_reset_control_get_exclusive devuelve un error y el controlador usa su otro camino (la V3D: el puente).
*/
#ifndef DASHOS_LINUX_RESET_H
#define DASHOS_LINUX_RESET_H

#include <linux/types.h>
#include <linux/err.h>

struct device;
struct reset_control;

struct reset_control *dashos_reset_get(struct device *dev, const char *id, bool opcional);
#define devm_reset_control_get_exclusive(d, id) dashos_reset_get((d), (id), false)
#define devm_reset_control_get_optional_exclusive(d, id) dashos_reset_get((d), (id), true)
#define devm_reset_control_get(d, id) dashos_reset_get((d), (id), false)
int reset_control_reset(struct reset_control *r);
int reset_control_assert(struct reset_control *r);
int reset_control_deassert(struct reset_control *r);

#endif
