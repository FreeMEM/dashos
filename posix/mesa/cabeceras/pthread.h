/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y el nombre de un hilo. */
#include_next <pthread.h>
#ifndef DASHOS_MESA_PTHREAD_H
#define DASHOS_MESA_PTHREAD_H
#ifdef __cplusplus
extern "C" {
#endif
int pthread_setname_np(pthread_t hilo, const char *nombre);
#ifdef __cplusplus
}
#endif
#endif
