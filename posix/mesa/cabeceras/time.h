/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y clock_nanosleep. */
#include_next <time.h>
#ifndef DASHOS_MESA_TIME_H
#define DASHOS_MESA_TIME_H
#ifdef __cplusplus
extern "C" {
#endif
int clock_nanosleep(clockid_t reloj, int banderas, const struct timespec *pedido, struct timespec *resto);
#ifdef __cplusplus
}
#endif
#endif
