/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, gráficas nativas: la idr de la LinuxKPI, con idr_init_base (los números ya se piden con su mínimo). */
#ifndef DASHOS_LINUX_IDR_H
#define DASHOS_LINUX_IDR_H
#include_next <linux/idr.h>
#define idr_init_base(idr, base) idr_init(idr)
#endif
