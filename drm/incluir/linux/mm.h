/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS (docs/GPU_NATIVA_LOOP.md): lo de mm.h que la LinuxKPI no tiene. Lo da drm/drm_extra.c. */
#ifndef DASHOS_LINUX_MM_H
#define DASHOS_LINUX_MM_H
#include_next <linux/mm.h>

/* Del fallo de página de un mmap: aquí no hay (el mmap de un objeto lo hace el servicio de DRM). */
vm_fault_t vmf_insert_pfn(struct vm_area_struct *vma, unsigned long addr, unsigned long pfn);
#endif
