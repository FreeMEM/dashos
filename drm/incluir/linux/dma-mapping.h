/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS (docs/GPU_NATIVA_LOOP.md): lo de dma-mapping.h que la LinuxKPI no tiene. Lo da drm/dma.c. */
#ifndef DASHOS_LINUX_DMA_MAPPING_H
#define DASHOS_LINUX_DMA_MAPPING_H
#include_next <linux/dma-mapping.h>

/* Memoria para el aparato, vista por la CPU con escritura combinada (en DashOS, la memoria DMA ya es sin caché). */
void *dma_alloc_wc(struct device *dev, size_t size, dma_addr_t *dma_addr, gfp_t gfp);
void dma_free_wc(struct device *dev, size_t size, void *cpu_addr, dma_addr_t dma_addr);
#endif
