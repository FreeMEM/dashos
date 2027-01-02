/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, gráficas nativas: el module.h de drm-kmod y la LinuxKPI, con MODULE_ALIAS (no hace falta: no hay módulos). */
#ifndef DASHOS_LINUX_MODULE_H
#define DASHOS_LINUX_MODULE_H
#include_next <linux/module.h>
#ifndef MODULE_ALIAS
#define MODULE_ALIAS(s)
#endif
#endif
