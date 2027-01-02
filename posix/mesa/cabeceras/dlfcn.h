/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y de qué programa es una dirección. */
#include_next <dlfcn.h>
#ifndef DASHOS_MESA_DLFCN_H
#define DASHOS_MESA_DLFCN_H
#ifdef __cplusplus
extern "C" {
#endif
int dashos_dladdr(const void *dir, Dl_info *info);
#define dladdr dashos_dladdr
#ifdef __cplusplus
}
#endif
#endif
