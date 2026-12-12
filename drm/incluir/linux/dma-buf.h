/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS (docs/GPU_NATIVA_LOOP.md): lo de dma-buf.h que drm-kmod no tiene. Lo da drm/drm_extra.c. */
#ifndef DASHOS_LINUX_DMA_BUF_H
#define DASHOS_LINUX_DMA_BUF_H
#include_next <linux/dma-buf.h>

int dma_buf_mmap(struct dma_buf *dmabuf, struct vm_area_struct *vma, unsigned long pgoff);
#endif
