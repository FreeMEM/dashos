/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS (docs/GPU_NATIVA_LOOP.md, G4): los ioctl del aparato de DRM de mentira (drm/prueba_motor.c), para probar el
   servicio "drm" sin una GPU (en QEMU). Se incluye después de drm.h. */
#ifndef DASHOS_PRUEBA_DRM_H
#define DASHOS_PRUEBA_DRM_H

/* Crea un objeto a cero: su asa y el desplazamiento para mmap. */
struct drm_dashos_crear {
	__u32 bytes;
	__u32 asa;
	__u64 desplazamiento;
};

struct drm_dashos_par {
	__u32 origen;
	__u32 destino;
};

/* Un trabajo: espera `espera_ms` y copia cada origen en su destino, como haría una GPU. Al acabar, señala `sincro` (un
   syncobj, 0 si ninguno). `pares` es un puntero a `cuantos` struct drm_dashos_par (hasta 1024). */
struct drm_dashos_copiar {
	__u64 pares;
	__u32 cuantos;
	__u32 sincro;
	__u32 espera_ms;
	__u32 nada;
};

#define DRM_DASHOS_CREAR   0x00
#define DRM_DASHOS_COPIAR  0x01
#define DRM_IOCTL_DASHOS_CREAR   DRM_IOWR(DRM_COMMAND_BASE + DRM_DASHOS_CREAR, struct drm_dashos_crear)
#define DRM_IOCTL_DASHOS_COPIAR  DRM_IOW(DRM_COMMAND_BASE + DRM_DASHOS_COPIAR, struct drm_dashos_copiar)

#endif
