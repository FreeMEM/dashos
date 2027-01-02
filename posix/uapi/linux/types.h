/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS: los tipos con nombre de Linux que usan las cabeceras `uapi` de DRM (docs/GPU_NATIVA_LOOP.md, G4). Escrito a
   mano: solo son otros nombres de los de <stdint.h>. */
#ifndef DASHOS_LINUX_TYPES_H
#define DASHOS_LINUX_TYPES_H

#include <stddef.h>
#include <stdint.h>

typedef int8_t __s8;
typedef uint8_t __u8;
typedef int16_t __s16;
typedef uint16_t __u16;
typedef int32_t __s32;
typedef uint32_t __u32;
/* `long long`, como en Linux: así `%llu` vale en las dos arquitecturas. */
typedef signed long long __s64;
typedef unsigned long long __u64;
typedef size_t __kernel_size_t;

/* La marca de los punteros del programa en el kernel de Linux: fuera de él no es nada. */
#define __user

#endif
