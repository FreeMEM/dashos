/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y las cabeceras del programa, que la de relibc no ve si es estático. */
#include_next <link.h>
#ifndef DASHOS_MESA_LINK_H
#define DASHOS_MESA_LINK_H
#ifdef __cplusplus
extern "C" {
#endif
int dashos_dl_iterate_phdr(int (*llamar)(struct dl_phdr_info *, size_t, void *), void *dato);
#define dl_iterate_phdr dashos_dl_iterate_phdr
#ifdef __cplusplus
}
#endif
#endif
