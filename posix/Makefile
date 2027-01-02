# POSIX nativo (docs/POSIX_LOOP.md): relibc sobre la capa de Linux de DashOS.
#
#   make -C posix                 el sysroot y el hola de x86-64 y de AArch64
#   make -C posix ARCH=x86_64     solo una arquitectura
#
# El sysroot queda en target/<arch>/sysroot: include/ (las cabeceras de relibc y de openlibm), lib/libc.a (relibc con
# la capa y openlibm) y lib/crt0.o (el _start de DashOS). Un programa se compila con clang para Linux contra él y se
# enlaza estático con ld.lld (ENLAZAR, abajo).

ARCHS ?= x86_64 aarch64
ARCH ?=
RELIBC := $(abspath ../third_party/relibc)
AQUI := $(abspath .)
TOOLCHAIN := nightly-2026-05-24
OBJCOPY := llvm-objcopy
NM := llvm-nm
AR := llvm-ar

MATES_RUST := cbrtf ceilf copysignf fabsf fdimf floorf fmaf fmaxf fminf fmodf rintf roundf sqrtf truncf \
	cbrt ceil copysign fabs fdim floor fmax fmin fmod rint round sqrt trunc

triple = $(1)-unknown-linux-gnu
destino = $(AQUI)/target/$(1)
sysroot = $(AQUI)/target/$(1)/sysroot

# Las opciones de clang para compilar contra el sysroot (C sin la libc del sistema).
CFLAGS_C = --target=$(call triple,$(1)) -nostdinc -isystem $(call sysroot,$(1))/include \
	-isystem $(shell clang -print-resource-dir)/include -fno-pic -fno-pie -fno-stack-protector -O2
# El ELF que acepta el kernel (docs/referencia/kernel.md): estático, sin PIE, cada segmento en sus páginas, sin RELRO,
# desde 4 MB y con 8 MB de pila en PT_GNU_STACK.
ENLAZAR = ld.lld -static -nostdlib --no-pie -z separate-loadable-segments -z norelro -z stack-size=8388608 \
	--image-base=0x400000 -e _start --gc-sections -s

.PHONY: all sysroot pruebas clean $(ARCHS)
# Los intermedios (librelibc.a, el sysroot) se quedan.
.SECONDARY:

all: $(if $(ARCH),$(ARCH),$(ARCHS))

PRUEBAS_C := hola ficheros hilos red espera drm

# Las cabeceras de DRM (de Linux, con licencia MIT) y las que piden ellas (uapi/, nuestras), para la prueba de la GPU.
UAPI_DRM := -I$(AQUI)/uapi -I$(AQUI)/../third_party/drm-kmod/include/uapi/drm -I$(AQUI)/../gpl/linux/include/uapi/drm -I$(AQUI)/../drm/uapi

$(ARCHS): %: target/%/sysroot/lib/libc.a target/%/sysroot/lib/crt0.o target/%/sysroot/include/stdio.h $(foreach p,$(PRUEBAS_C),target/%/$(p)) rust-%

FUENTES := $(shell find linux/src sc/src -name '*.rs') linux/Cargo.toml sc/Cargo.toml $(wildcard ../usuario/src/*.rs)

# relibc tal cual, con el `sc` de DashOS en vez del de crates.io.
target/%/librelibc.a: $(FUENTES) $(wildcard parches/relibc/*.patch)
	mkdir -p $(call destino,$*)
	@# Los parches de relibc (parches/relibc: los hilos, P2), sobre el submódulo si aún no están puestos.
	cd $(RELIBC) && for p in $(AQUI)/parches/relibc/*.patch; do git apply --reverse --check $$p 2>/dev/null || git apply $$p; done
	@# Lo poco de C que compila relibc (build.rs, con cc-rs), con clang para el objetivo.
	cd $(RELIBC) && CARGO_TARGET_DIR=$(call destino,$*)/cargo CC_$(subst -,_,$(call triple,$*))=clang \
		AR_$(subst -,_,$(call triple,$*))=$(AR) cargo +$(TOOLCHAIN) rustc --release \
		-Z build-std=core,alloc,compiler_builtins --target=$(call triple,$*) \
		--config 'patch.crates-io.sc.path="$(AQUI)/sc"' \
		-- --emit link=$(call destino,$*)/librelibc.a
	cd $(RELIBC) && NM=$(NM) OBJCOPY=$(OBJCOPY) ./renamesyms.sh $(call destino,$*)/librelibc.a \
		$(call destino,$*)/cargo/$(call triple,$*)/release/deps/
	@# Lo de stripcore.sh de relibc (las funciones de matemáticas de Rust, que chocarían con las de openlibm), pero
	@# débiles en vez de quitadas: la capa (con las órdenes) las usa, y llvm-objcopy no quita lo que se usa.
	$(OBJCOPY) $(foreach f,$(MATES_RUST),--weaken-symbol=$(f)) $(call destino,$*)/librelibc.a
	@# renamesyms.sh le pone __relibc_ a lo que exportan las dependencias; el arranque de la capa lo llama crt0.
	$(OBJCOPY) --redefine-sym __relibc___dashos_posix_arranque=__dashos_posix_arranque $(call destino,$*)/librelibc.a

# openlibm, la libm de relibc, con clang para Linux.
target/%/libopenlibm.a: target/%/sysroot/include/stdio.h
	rm -rf $(call destino,$*)/openlibm
	cp -r $(RELIBC)/openlibm $(call destino,$*)/openlibm
	$(MAKE) -s -C $(call destino,$*)/openlibm libopenlibm.a ARCH=$* AR=$(AR) CC="clang --target=$(call triple,$*)" \
		CPPFLAGS="-fno-stack-protector -fno-pic -fno-pie -nostdinc -I$(RELIBC)/include -I$(call sysroot,$*)/include -isystem $(shell clang -print-resource-dir)/include"
	cp $(call destino,$*)/openlibm/libopenlibm.a $@
	cd $(RELIBC) && NM=$(NM) OBJCOPY=$(OBJCOPY) ./renamesyms.sh $(abspath $@) $(call destino,$*)/cargo/$(call triple,$*)/release/deps/

target/%/sysroot/lib/libc.a: target/%/librelibc.a target/%/libopenlibm.a
	mkdir -p $(dir $@)
	rm -f $@
	printf 'create %s\naddlib %s\naddlib %s\nsave\nend\n' $@ $< $(call destino,$*)/libopenlibm.a | $(AR) -M

target/%/sysroot/lib/crt0.o: crt0/%.S
	mkdir -p $(dir $@)
	clang --target=$(call triple,$*) -c $< -o $@

# Las cabeceras: las fijas de relibc, las de openlibm y las que saca cbindgen de cada cabecera de relibc.
target/%/sysroot/include/stdio.h: target/%/librelibc.a
	rm -rf $(call sysroot,$*)/include
	mkdir -p $(call sysroot,$*)/include
	cp -r $(RELIBC)/include/. $(call sysroot,$*)/include/
	cp $(RELIBC)/openlibm/include/*.h $(RELIBC)/openlibm/src/*.h $(call sysroot,$*)/include/
	set -e; cd $(RELIBC); for h in $$(find src/header -mindepth 1 -maxdepth 1 -type d -not -name '_*' -not -name math -printf '%f\n'); do \
		if [ -f src/header/$$h/cbindgen.toml ]; then \
			out=$(call sysroot,$*)/include/$$(echo $$h | sed 's/_/\//g').h; mkdir -p $$(dirname $$out); \
			cat src/header/$$h/cbindgen.toml cbindgen.globdefs.toml | cbindgen src/header/$$h/mod.rs --config=/dev/stdin --output $$out 2>/dev/null; \
		fi; \
	done

# Los programas de prueba (pruebas/*.c): `hola`, `hilos` y `espera` van en las pruebas del arranque; `ficheros` y `red`, al disco
# como `C:posix-ficheros` y `C:posix-red` (los ejecuta el guion del Shell).
define programa_c
target/$(1)/$(2): pruebas/$(2).c target/$(1)/sysroot/lib/libc.a target/$(1)/sysroot/lib/crt0.o target/$(1)/sysroot/include/stdio.h
	clang $$(call CFLAGS_C,$(1)) $(if $(filter drm,$(2)),$(UAPI_DRM)) -c $$< -o $$(call destino,$(1))/$(2).o
	$$(ENLAZAR) -o $$@ $$(call sysroot,$(1))/lib/crt0.o $$(call destino,$(1))/$(2).o $$(call sysroot,$(1))/lib/libc.a
endef
$(foreach a,$(ARCHS),$(foreach p,$(PRUEBAS_C),$(eval $(call programa_c,$(a),$(p)))))

# Rust con std (docs/RUST_STD_LOOP.md): el std de rustup para <arch>-unknown-linux-musl, enlazado contra el sysroot.
# En target/<arch>/sysroot/lib/rust: libc.a (la de arriba con las funciones de RENOMBRAR_RUST como __relibc_<nombre>),
# compat.o (esas funciones con la forma de musl, rust/compat.c) y libunwind.a (la de musl de rustup). cargo-dashos
# compila con eso cualquier crate.
RENOMBRAR_RUST := getaddrinfo freeaddrinfo sigaction pthread_key_create pthread_key_delete pthread_getspecific \
	pthread_setspecific pthread_attr_setstacksize dl_iterate_phdr dlopen dlsym dlclose dlerror
RENOMBRAR_RUST_x86_64 := epoll_ctl epoll_wait epoll_pwait
RENOMBRAR_RUST_aarch64 := stat fstat lstat fstatat open openat
PRUEBAS_RUST := hola-rust posix-rust

# rust-<arch> y abi-<arch> no son ficheros (no van en .PHONY: make no busca reglas de patrón para esos).

rust-%: target/%/sysroot/lib/rust/libc.a target/%/sysroot/lib/rust/compat.o target/%/sysroot/lib/rust/libunwind.a \
		target/%/sysroot/lib/rust/libdl.a target/%/sysroot/lib/rust/libwayland-client.a target/%/hola-rust \
		target/%/rust-ventana
	@true

# R5: una libdl.a vacía, como la de musl (dlopen y compañía están en libc.a): hay crates que piden -ldl.
target/%/sysroot/lib/rust/libdl.a:
	mkdir -p $(dir $@)
	$(AR) rcs $@

# R5: libwayland-client (MIT), estática, para winit y softbuffer. Se baja al construir, con su huella, y no entra en
# git; se compila con clang contra el sysroot, con un libffi mínimo propio (wayland/ffi.c) y lo que relibc no tiene
# (wayland/apoyo.c). Las cabeceras del protocolo, con el wayland-scanner del PC. wayland-sys la encuentra por
# lib/rust/pkgconfig/wayland-client.pc (cargo-dashos le da PKG_CONFIG_PATH).
WAYLAND_VERSION := 1.23.1
WAYLAND_HUELLA := 864fb2a8399e2d0ec39d56e9d9b753c093775beadc6022ce81f441929a81e5ed
WAYLAND := target/wayland-$(WAYLAND_VERSION)
WAYLAND_FUENTES := wayland-client connection wayland-os wayland-util
WAYLAND_OBJETOS = $(foreach f,$(WAYLAND_FUENTES) wayland-protocol ffi apoyo tabla,target/$(1)/wayland/$(f).o)

$(WAYLAND)/src/wayland-client.c:
	mkdir -p target
	curl -sSL -o target/wayland-$(WAYLAND_VERSION).tar.xz \
		https://gitlab.freedesktop.org/wayland/wayland/-/releases/$(WAYLAND_VERSION)/downloads/wayland-$(WAYLAND_VERSION).tar.xz
	echo "$(WAYLAND_HUELLA)  target/wayland-$(WAYLAND_VERSION).tar.xz" | sha256sum -c --quiet
	tar -C target -xf target/wayland-$(WAYLAND_VERSION).tar.xz
	touch $@

target/%/wayland/wayland-protocol.c: $(WAYLAND)/src/wayland-client.c
	@# config.h también donde lo busca wayland-os.c ("../config.h", desde sub/).
	mkdir -p $(dir $@)sub
	cp wayland/config.h $(dir $@)config.h
	sed -e 's/@WAYLAND_VERSION_MAJOR@/$(word 1,$(subst ., ,$(WAYLAND_VERSION)))/' \
		-e 's/@WAYLAND_VERSION_MINOR@/$(word 2,$(subst ., ,$(WAYLAND_VERSION)))/' \
		-e 's/@WAYLAND_VERSION_MICRO@/$(word 3,$(subst ., ,$(WAYLAND_VERSION)))/' \
		-e 's/@WAYLAND_VERSION@/$(WAYLAND_VERSION)/' $(WAYLAND)/src/wayland-version.h.in > $(dir $@)wayland-version.h
	wayland-scanner client-header $(WAYLAND)/protocol/wayland.xml $(dir $@)wayland-client-protocol.h
	wayland-scanner public-code $(WAYLAND)/protocol/wayland.xml $@

# R5: libxkbcommon (MIT), estática, para el teclado de winit: lo mismo, bajada con su huella. El analizador, con el
# bison del PC. winit la abre con dlopen: va dentro de libwayland-client.a, con __dashos_xkb_tabla (cada función de
# xkbcommon.map y dónde está), que rust/compat.c da a dlopen("libxkbcommon.so.0"). wayland/apoyo.c la arrastra.
XKB_VERSION := 1.7.0
XKB_HUELLA := 65782f0a10a4b455af9c6baab7040e2f537520caa2ec2092805cdfd36863b247
XKB := target/libxkbcommon-$(XKB_VERSION)
XKB_FUENTES := compose/parser compose/paths compose/state compose/table xkbcomp/action xkbcomp/ast-build xkbcomp/compat \
	xkbcomp/expr xkbcomp/include xkbcomp/keycodes xkbcomp/keymap xkbcomp/keymap-dump xkbcomp/keywords xkbcomp/rules \
	xkbcomp/scanner xkbcomp/symbols xkbcomp/types xkbcomp/vmod xkbcomp/xkbcomp atom context context-priv keysym \
	keysym-utf keymap keymap-priv state text utf8 utils
XKB_OBJETOS = $(foreach f,$(XKB_FUENTES) xkbcomp/parser-generado tabla,target/$(1)/xkb/$(subst /,_,$(f)).o)

$(XKB)/xkbcommon.map:
	mkdir -p target
	curl -sSL -o target/libxkbcommon-$(XKB_VERSION).tar.xz https://xkbcommon.org/download/libxkbcommon-$(XKB_VERSION).tar.xz
	echo "$(XKB_HUELLA)  target/libxkbcommon-$(XKB_VERSION).tar.xz" | sha256sum -c --quiet
	tar -C target -xf target/libxkbcommon-$(XKB_VERSION).tar.xz
	touch $@

target/%/xkb/tabla.o: $(XKB)/xkbcommon.map xkbcommon/config.h xkbcommon/tabla.sh target/%/sysroot/include/stdio.h
	mkdir -p $(dir $@)
	cp xkbcommon/config.h $(dir $@)config.h
	bison --defines=$(dir $@)parser.h -o $(dir $@)parser.c -p _xkbcommon_ $(XKB)/src/xkbcomp/parser.y
	for f in $(XKB_FUENTES) GENERADO; do \
		if [ $$f = GENERADO ]; then src=$(dir $@)parser.c; obj=xkbcomp_parser-generado; \
		else src=$(XKB)/src/$$f.c; obj=$$(echo $$f | tr / _); fi; \
		clang $(call CFLAGS_C,$*) -std=gnu11 -include xkbcommon/config.h -I$(dir $@) -I$(XKB) -I$(XKB)/include \
			-I$(XKB)/src -I$(XKB)/src/xkbcomp -c $$src -o $(dir $@)$$obj.o || exit 1; \
	done
	sh xkbcommon/tabla.sh $(XKB)/xkbcommon.map > $(dir $@)tabla.c
	clang $(call CFLAGS_C,$*) -c $(dir $@)tabla.c -o $@

target/%/sysroot/lib/rust/libwayland-client.a: target/%/wayland/wayland-protocol.c wayland/ffi.c wayland/ffi.h \
		wayland/apoyo.c wayland/config.h target/%/sysroot/include/stdio.h target/%/xkb/tabla.o
	cp wayland/config.h target/$*/wayland/config.h
	for f in $(foreach f,$(WAYLAND_FUENTES),$(WAYLAND)/src/$(f).c) $< wayland/ffi.c wayland/apoyo.c; do \
		clang $(call CFLAGS_C,$*) -Wno-macro-redefined -D_GNU_SOURCE -include wayland/config.h -Iwayland \
			-Itarget/$*/wayland/sub -Itarget/$*/wayland -I$(WAYLAND)/src -c $$f -o target/$*/wayland/$$(basename $$f .c).o \
			|| exit 1; \
	done
	@# R7: la tabla de libwayland-client, para los programas que la abren con dlopen (winit de serie). Va en su propio
	@# objeto, que nadie nombra: solo la arrastra enlazar.sh, cuando hace falta.
	{ echo 'struct s { const char *n; void *d; };'; \
	$(NM) -g --defined-only $(foreach f,wayland-client wayland-util,target/$*/wayland/$(f).o) | \
		sed -n 's/^[0-9a-f]* T \(wl_[a-z0-9_]*\)$$/\1/p' | sort -u > target/$*/wayland/tabla.txt; \
	sed 's/.*/extern void &(void);/' target/$*/wayland/tabla.txt; \
	echo 'const struct s __dashos_wayland_tabla[] = {'; \
	sed 's/.*/    { "&", (void *)& },/' target/$*/wayland/tabla.txt; echo '    { 0, 0 }'; echo '};'; } > target/$*/wayland/tabla.c
	clang $(call CFLAGS_C,$*) -Wno-incompatible-library-redeclaration -c target/$*/wayland/tabla.c -o target/$*/wayland/tabla.o
	mkdir -p $(dir $@)pkgconfig
	$(AR) rcs $@ $(call WAYLAND_OBJETOS,$*) $(call XKB_OBJETOS,$*)
	@# Van compiladas con las cabeceras de relibc: llaman a las de relibc, no a las de forma musl de compat.c (en
	@# AArch64, la struct stat de musl no casa con la de relibc, y stat decía que SYS:Storage/Keymaps no es un cajón).
	$(OBJCOPY) $(foreach f,$(RENOMBRAR_RUST) $(RENOMBRAR_RUST_$*),--redefine-sym $(f)=__relibc_$(f)) $@
	printf 'libdir=%s\nName: wayland-client\nDescription: libwayland-client para DashOS\nVersion: %s\nLibs: -L$${libdir} -lwayland-client\nCflags:\n' \
		$(call sysroot,$*)/lib/rust $(WAYLAND_VERSION) > $(dir $@)pkgconfig/wayland-client.pc

target/%/sysroot/lib/rust/libc.a: target/%/sysroot/lib/libc.a Makefile
	mkdir -p $(dir $@)
	$(OBJCOPY) $(foreach f,$(RENOMBRAR_RUST) $(RENOMBRAR_RUST_$*),--redefine-sym $(f)=__relibc_$(f)) $< $@

target/%/sysroot/lib/rust/compat.o: rust/compat.c
	mkdir -p $(dir $@)
	clang --target=$(call triple,$*) -ffreestanding -fno-pic -fno-pie -fno-stack-protector -O2 -Wall -Werror \
		-Wno-incompatible-library-redeclaration -c $< -o $@

# Hace falta el target de rustup: rustup target add <arch>-unknown-linux-musl.
target/%/sysroot/lib/rust/libunwind.a:
	mkdir -p $(dir $@)
	cp $$(rustc --print sysroot)/lib/rustlib/$*-unknown-linux-musl/lib/self-contained/libunwind.a $@

# La comprobación de ABI entre relibc y el crate libc de musl (rust/abi): sale mal si algo difiere sin arreglar.
abi-%: target/%/sysroot/include/stdio.h
	python3 rust/abi/abi.py $* target/$*/sysroot target/$*/abi

# Los programas de prueba de Rust (pruebas/rust, un crate con un programa por src/bin/*.rs).
FUENTES_RUST := $(shell find pruebas/rust/src -name '*.rs') pruebas/rust/Cargo.toml
target/%/hola-rust: $(FUENTES_RUST) target/%/sysroot/lib/rust/libc.a target/%/sysroot/lib/rust/compat.o target/%/sysroot/lib/rust/libunwind.a target/%/sysroot/lib/crt0.o cargo-dashos
	CARGO_TARGET_DIR=$(call destino,$*)/cargo-rust ./cargo-dashos --arch $* build --release --manifest-path pruebas/rust/Cargo.toml
	for p in $(PRUEBAS_RUST); do cp $(call destino,$*)/cargo-rust/$*-unknown-linux-musl/release/$$p $(call destino,$*)/$$p; done

# R6: la ventana de egui (pruebas/rust-ventana: winit, softbuffer y egui_software_backend), con libwayland-client.
FUENTES_VENTANA := $(shell find pruebas/rust-ventana/src -name '*.rs') pruebas/rust-ventana/Cargo.toml pruebas/rust-ventana/Cargo.lock
target/%/rust-ventana: $(FUENTES_VENTANA) target/%/hola-rust target/%/sysroot/lib/rust/libwayland-client.a target/%/sysroot/lib/rust/libdl.a
	CARGO_TARGET_DIR=$(call destino,$*)/cargo-ventana ./cargo-dashos --arch $* build --release --manifest-path pruebas/rust-ventana/Cargo.toml
	cp $(call destino,$*)/cargo-ventana/$*-unknown-linux-musl/release/rust-ventana $@

clean:
	rm -rf target
