/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): el mapeo DMA de la LinuxKPI (dma-mapping.h) para los aparatos
    de plataforma, en lugar del de linux_pci.c (que va por busdma de PCI).

    En el proceso, la "dirección física" de una página es ya su dirección de bus (fbsd/memoria.c): mapear es no hacer
    nada, y como la memoria DMA de DashOS no pasa por la caché, sincronizar tampoco. Si un aparato tuviera IOMMU o una
    ventana con desplazamiento, aquí es donde se traduciría.
*/
#include <linux/types.h>
#include <linux/device.h>
#include <linux/dma-mapping.h>
#include <linux/scatterlist.h>
#include <linux/mm.h>
#include <vm/vm.h>
#include <vm/vm_extern.h>
#include <vm/vm_kern.h>
#include <vm/pmap.h>
#include "fbsd/fbsd.h"

int linux_dma_tag_init(struct device *dev, u64 mask) { return 0; }
int linux_dma_tag_init_coherent(struct device *dev, u64 mask) { return 0; }

void *linux_dma_alloc_coherent(struct device *dev, size_t size, dma_addr_t *dma_handle, gfp_t flag)
{
	void *va = kmem_alloc_contig(round_page(size), flag & GFP_NATIVE_MASK, 0, ~0UL, PAGE_SIZE, 0,
	    VM_MEMATTR_DEFAULT);
	if (va == NULL) {
		*dma_handle = 0;
		return NULL;
	}
	*dma_handle = DMAP_TO_PHYS((vm_offset_t)va);
	return va;
}

void *linuxkpi_dmam_alloc_coherent(struct device *dev, size_t size, dma_addr_t *dma_handle, gfp_t flag)
{
	return linux_dma_alloc_coherent(dev, size, dma_handle, flag);
}

void linuxkpi_dmam_free_coherent(struct device *dev, size_t size, void *addr, dma_addr_t dma_handle)
{
	kmem_free(addr, round_page(size));
}

void *linuxkpi_dma_alloc_noncoherent(struct device *dev, size_t size, dma_addr_t *dma_handle,
    enum dma_data_direction dir, gfp_t gfp)
{
	return linux_dma_alloc_coherent(dev, size, dma_handle, gfp);
}

void linuxkpi_dma_free_noncoherent(struct device *dev, size_t size, void *va, dma_addr_t dma,
    enum dma_data_direction dir)
{
	kmem_free(va, round_page(size));
}

void *linuxkpi_dma_alloc_attrs(struct device *dev, size_t size, dma_addr_t *dma_handle, gfp_t gfp,
    unsigned long attrs)
{
	return linux_dma_alloc_coherent(dev, size, dma_handle, gfp);
}

void linuxkpi_dma_free_attrs(struct device *dev, size_t size, void *va, dma_addr_t dma, unsigned long attrs)
{
	kmem_free(va, round_page(size));
}

void *dma_alloc_wc(struct device *dev, size_t size, dma_addr_t *dma_addr, gfp_t gfp)
{
	return linux_dma_alloc_coherent(dev, size, dma_addr, gfp);
}

void dma_free_wc(struct device *dev, size_t size, void *cpu_addr, dma_addr_t dma_addr)
{
	kmem_free(cpu_addr, round_page(size));
}

dma_addr_t lkpi_dma_map_phys(struct device *dev, vm_paddr_t phys, size_t len, enum dma_data_direction dir,
    unsigned long attrs)
{
	return phys;
}

dma_addr_t linux_dma_map_phys(struct device *dev, vm_paddr_t phys, size_t len)
{
	return phys;
}

void lkpi_dma_unmap(struct device *dev, dma_addr_t dma, size_t len, enum dma_data_direction dir, unsigned long attrs)
{
}

void linux_dma_unmap(struct device *dev, dma_addr_t dma, size_t size) { }

int linux_dma_map_sg_attrs(struct device *dev, struct scatterlist *sgl, int nents, enum dma_data_direction dir,
    unsigned long attrs)
{
	struct scatterlist *sg;
	int i;
	for_each_sg(sgl, sg, nents, i) {
		sg->dma_address = sg_phys(sg);
		sg->dma_length = sg->length;
	}
	return nents;
}

void linux_dma_unmap_sg_attrs(struct device *dev, struct scatterlist *sg, int nents, enum dma_data_direction dir,
    unsigned long attrs)
{
}

void linuxkpi_dma_sync(struct device *dev, dma_addr_t dma, size_t len, bus_dmasync_op_t op) { }
void lkpi_dma_sync_sg(struct device *dev, struct scatterlist *sg, bus_dmasync_op_t op) { }
