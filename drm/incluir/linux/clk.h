/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): relojes. En la Pi los enciende el firmware (por el buzón); lo
    hace drm/plataforma_aparatos.c antes de la sonda. Aquí, un reloj es solo su frecuencia.
*/
#ifndef DASHOS_LINUX_CLK_H
#define DASHOS_LINUX_CLK_H

#include <linux/types.h>
#include <linux/err.h>

struct device;
struct clk;

struct clk *dashos_clk_get(struct device *dev, const char *id, bool opcional);
#define clk_get(d, id) dashos_clk_get((d), (id), false)
#define devm_clk_get(d, id) dashos_clk_get((d), (id), false)
#define devm_clk_get_optional(d, id) dashos_clk_get((d), (id), true)
static inline void clk_put(struct clk *c) { }
int clk_prepare_enable(struct clk *c);
void clk_disable_unprepare(struct clk *c);
unsigned long clk_get_rate(struct clk *c);
int clk_set_rate(struct clk *c, unsigned long hz);
static inline int clk_prepare(struct clk *c) { return 0; }
static inline void clk_unprepare(struct clk *c) { }
static inline int clk_enable(struct clk *c) { return clk_prepare_enable(c); }
static inline void clk_disable(struct clk *c) { clk_disable_unprepare(c); }

#endif
