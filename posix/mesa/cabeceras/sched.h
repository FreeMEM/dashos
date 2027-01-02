/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y en qué núcleo se está. */
#include_next <sched.h>
#ifndef DASHOS_MESA_SCHED_H
#define DASHOS_MESA_SCHED_H
#ifdef __cplusplus
extern "C" {
#endif
int sched_getcpu(void);
#ifdef __cplusplus
}
#endif
#endif
