/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y los ficheros en memoria. Los números, los de Linux (man 2 memfd_create). */
#include_next <sys/mman.h>
#ifndef DASHOS_MESA_MMAN_H
#define DASHOS_MESA_MMAN_H
#define MFD_CLOEXEC 1u
#define MFD_ALLOW_SEALING 2u
#ifdef __cplusplus
extern "C" {
#endif
int memfd_create(const char *nombre, unsigned banderas);
#ifdef __cplusplus
}
#endif
#endif
