/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa (compat.c): la de relibc y un FILE sobre memoria. */
#include_next <stdio.h>
#ifndef DASHOS_MESA_STDIO_H
#define DASHOS_MESA_STDIO_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
FILE *open_memstream(char **texto, size_t *largo);
#ifdef __cplusplus
}
#endif
#endif
