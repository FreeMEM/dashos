# Gráficas nativas (docs/GPU_NATIVA_LOOP.md): los controladores DRM de Linux en un proceso de DashOS.
#
# Tres capas, de abajo arriba:
#   drm/fbsd, drm/*.c        lo nuestro (MPL): un "FreeBSD mínimo" sobre la plataforma (DashOS o Linux, para pruebas)
#   third_party/freebsd      la LinuxKPI y las cabeceras del kernel de FreeBSD que pide (BSD), tal cual
#   third_party/drm-kmod     el núcleo de DRM de Linux 6.14 de FreeBSD (MIT y BSD), tal cual
#   gpl/linux                v3d y drm_gem_shmem_helper de Linux 6.14 (GPL-2.0): solo en el proceso drm-v3d
#
#   make -C drm                 compila todo (ARCH=aarch64 por omisión)
#   make -C drm simbolos        lo que falta por dar: los símbolos sin definir al juntarlo todo
#   make -C drm deps FREEBSD=... DRMKMOD=... LINUXGPL=...
#                               los ficheros de esos árboles que hacen falta (tools/drm_fuentes.py)

ARCH ?= aarch64
AQUI := $(abspath .)
FREEBSD ?= $(abspath ../third_party/freebsd/sys)
DRMKMOD ?= $(abspath ../third_party/drm-kmod)
LINUXGPL ?= $(abspath ../gpl/linux)
OBJ := $(AQUI)/target/$(ARCH)
GEN := $(OBJ)/gen
KPI := $(FREEBSD)/compat/linuxkpi

ifeq ($(ARCH),aarch64)
MAQUINA := arm64
DESTINO := aarch64-unknown-freebsd
OPC_ARCH := -mgeneral-regs-only -ffixed-x18
else
MAQUINA := amd64
DESTINO := x86_64-unknown-freebsd
OPC_ARCH := -mno-red-zone -mno-sse -mno-mmx -mcmodel=kernel
endif

# Las CONFIG_ de Linux que valen aquí (las de drm-kmod que no son de pantalla ni de i915/amdgpu, y las de v3d).
KCONFIG := DRM_EXEC DRM_GPUVM ARCH_HAVE_NMI_SAFE_CMPXCHG NEED_SG_DMA_LENGTH PM MMU DRM_SCHED DRM_GEM_SHMEM_HELPER \
	DRM_V3D COMMON_CLK OF

# Como compila FreeBSD un módulo de drm-kmod (drm/Makefile y compiler_flags.mk de drm-kmod), sin su libc.
OPC_COMUNES := --target=$(DESTINO) -ffreestanding -nostdinc -isystem $(shell clang -print-resource-dir)/include \
	-D_KERNEL -DKLD_MODULE -fno-pic -fno-pie -fno-stack-protector -fno-common -O2 -g -std=gnu11 $(OPC_ARCH) \
	-I$(AQUI)/incluir -I$(OBJ)/maquina -I$(GEN)
OPC_FREEBSD := -I$(FREEBSD) -I$(FREEBSD)/contrib/ck/include \
	-include $(KPI)/common/include/linux/compiler_types.h -include $(KPI)/common/include/linux/kconfig.h
AVISOS := -Wno-pointer-sign -Wno-format -Wno-gnu-pointer-arith -Wno-default-const-init-var-unsafe \
	-Wno-unused-but-set-variable -Wno-unused-variable -Wno-unused-function -Wno-int-conversion -Wno-everything

# La LinuxKPI se compila como parte del kernel de FreeBSD: sin LINUXKPI_VERSION ni las cabeceras de drm-kmod.
OPC_KPI := $(OPC_COMUNES) -I$(KPI)/common/include -I$(KPI)/dummy/include $(OPC_FREEBSD) $(AVISOS)
# drm-kmod y v3d: como un módulo de drm-kmod.
OPC_DRM := $(OPC_COMUNES) -I$(DRMKMOD)/linuxkpi/bsd/include -I$(KPI)/common/include -I$(KPI)/dummy/include \
	$(OPC_FREEBSD) -I$(DRMKMOD)/drivers/gpu/drm -I$(DRMKMOD)/include -I$(DRMKMOD)/include/drm \
	-I$(DRMKMOD)/include/uapi -I$(DRMKMOD)/include/uapi/drm -I$(DRMKMOD)/drivers/gpu \
	-I$(LINUXGPL)/include -I$(LINUXGPL)/include/uapi \
	-DLINUXKPI_VERSION=61400 -DLINUXKPI_PARAM_PREFIX=drm_ -DDRM_SYSCTL_PARAM_PREFIX=_dri \
	$(addprefix -DCONFIG_,$(KCONFIG)) $(AVISOS)

# Lo que se compila. Se añade según lo pida cada controlador.
FUENTES_KPI := $(addprefix $(KPI)/common/src/,linux_compat.c linux_current.c linux_devres.c linux_domain.c \
	linux_folio.c linux_hrtimer.c linux_idr.c linux_interrupt.c linux_kmod.c linux_kobject.c linux_kthread.c \
	linux_lock.c linux_math.c linux_page.c linux_pci.c linux_radix.c linux_rcu.c linux_schedule.c linux_seq_buf.c \
	linux_seq_file.c linux_shmemfs.c linux_shrinker.c linux_simple_attr.c linux_slab.c linux_tasklet.c \
	linux_timesub.c linux_work.c linux_xarray.c linux_firmware.c)
FUENTES_DRM := $(addprefix $(DRMKMOD)/drivers/gpu/drm/,drm_auth.c drm_cache.c drm_drv.c drm_exec.c drm_file.c \
	drm_fourcc.c drm_gem.c drm_ioctl.c drm_managed.c drm_mm.c drm_mode_object.c drm_os_freebsd.c drm_prime.c \
	drm_print.c drm_syncobj.c drm_sysfs.c drm_vma_manager.c scheduler/sched_entity.c scheduler/sched_fence.c \
	scheduler/sched_main.c) \
	$(addprefix $(DRMKMOD)/drivers/dma-buf/,dma-buf.c dma-buf-kmod.c dma-fence-array.c dma-fence.c \
	dma-fence-chain.c dma-fence-unwrap.c dma-resv.c sync_file.c)
FUENTES_V3D := $(addprefix $(LINUXGPL)/drivers/gpu/drm/,drm_gem_shmem_helper.c $(addprefix v3d/,v3d_bo.c \
	v3d_drv.c v3d_fence.c v3d_gem.c v3d_gemfs.c v3d_irq.c v3d_mmu.c v3d_perfmon.c v3d_sched.c v3d_submit.c \
	v3d_sysfs.c))

# Las cabeceras que FreeBSD genera al compilar (de los .m y de vnode_if.src).
GENERADAS := $(addprefix $(GEN)/,device_if.h bus_if.h pci_if.h pcib_if.h pci_iov_if.h backlight_if.h fb_if.h \
	vnode_if.h vnode_if_typedef.h vnode_if_newproto.h $(addprefix opt_,global.h stack.h inet.h inet6.h ddb.h \
	vm.h acpi.h drm.h))
M_DE = $(firstword $(wildcard $(addprefix $(FREEBSD)/,kern/$(1).m dev/pci/$(1).m dev/backlight/$(1).m dev/fb/$(1).m)))

objeto = $(OBJ)/$(1)/$(basename $(notdir $(2))).o
OBJ_KPI := $(foreach f,$(FUENTES_KPI),$(call objeto,kpi,$(f)))
OBJ_DRM := $(foreach f,$(FUENTES_DRM),$(call objeto,drm,$(f)))
OBJ_V3D := $(foreach f,$(FUENTES_V3D),$(call objeto,v3d,$(f)))

.PHONY: all simbolos deps clean
all: $(OBJ)/kpi-drm-v3d.o

$(OBJ)/maquina/machine:
	mkdir -p $(@D) && ln -sfn $(FREEBSD)/$(MAQUINA)/include $@
$(GEN)/opt_%.h:
	mkdir -p $(@D) && : > $@
$(GEN)/vnode_if.h $(GEN)/vnode_if_typedef.h $(GEN)/vnode_if_newproto.h:
	mkdir -p $(GEN) && cd $(GEN) && for o in -h -q -p; do awk -f $(FREEBSD)/tools/vnode_if.awk $(FREEBSD)/kern/vnode_if.src $$o; done
$(GEN)/%_if.h:
	mkdir -p $(@D) && cd $(@D) && awk -f $(FREEBSD)/tools/makeobjops.awk $(call M_DE,$*_if) -h

PREVIOS := $(OBJ)/maquina/machine $(GENERADAS)

define regla
$(call objeto,$(1),$(2)): $(2) | $(PREVIOS)
	@mkdir -p $$(@D)
	clang $(3) -MMD -c $$< -o $$@
endef
$(foreach f,$(FUENTES_KPI),$(eval $(call regla,kpi,$(f),$$(OPC_KPI))))
$(foreach f,$(FUENTES_DRM),$(eval $(call regla,drm,$(f),$$(OPC_DRM) '-DKBUILD_MODNAME="drm"')))
$(foreach f,$(FUENTES_V3D),$(eval $(call regla,v3d,$(f),$$(OPC_DRM) '-DKBUILD_MODNAME="v3d"' -I$(LINUXGPL)/drivers/gpu/drm/v3d)))
-include $(OBJ_KPI:.o=.d) $(OBJ_DRM:.o=.d) $(OBJ_V3D:.o=.d)

# Todo junto, sin enlazar del todo: lo que quede sin definir es lo que tiene que dar lo nuestro.
$(OBJ)/kpi-drm-v3d.o: $(OBJ_KPI) $(OBJ_DRM) $(OBJ_V3D)
	ld.lld -r -o $@ $^

simbolos: $(OBJ)/kpi-drm-v3d.o
	@llvm-nm -u $< | awk '{print $$2}' | sort -u

# Los ficheros de FREEBSD, DRMKMOD y LINUXGPL que hacen falta, uno por línea (sin los generados).
deps: | $(PREVIOS)
	@{ echo $(FUENTES_KPI) $(FUENTES_DRM) $(FUENTES_V3D); \
	   for f in $(FUENTES_KPI); do clang $(OPC_KPI) -MM $$f; done; \
	   for f in $(FUENTES_DRM); do clang $(OPC_DRM) -MM $$f; done; \
	   for f in $(FUENTES_V3D); do clang $(OPC_DRM) -I$(LINUXGPL)/drivers/gpu/drm/v3d -MM $$f; done; } 2>/dev/null \
	| tr ' \\' '\n\n' | grep '^/' | xargs -r realpath -e | grep -v '^$(OBJ)' | grep -v '^$(AQUI)' | sort -u

clean:
	rm -rf target
