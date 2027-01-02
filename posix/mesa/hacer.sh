#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Mesa (v3dv, el Vulkan de la GPU de la Pi 4 y la Pi 5) y libdrm para programas de DashOS (docs/GPU_NATIVA_LOOP.md, G6).
#
#   posix/mesa/hacer.sh      deja en posix/target/aarch64/mesa/: include/, lib/libvulkan_broadcom.a (con todo lo de Mesa
#                            dentro), lib/libdrm.a y las pruebas, `vulkan` y `ventana`. Antes, `make -C posix ARCH=aarch64` (el sysroot).
#
# Las fuentes (MIT) se bajan de sus sitios, con la huella comprobada, a ~/.cache/dashos-gpu/bajadas y no entran en git. Lo
# que se les cambia está en parches/, y lo que relibc no tiene, en compat.c. Hacen falta meson, ninja, clang, lld, rsync,
# glslangValidator y python con mako y yaml. Con NUCLEOS=n, cuántos usa (4 si no se dice).
set -euo pipefail
AQUI=$(cd "$(dirname "$0")" && pwd)
T=$AQUI/../target/aarch64; T=$(cd "$T" && pwd)
SYS=$T/sysroot; D=$T/mesa; B=${XDG_CACHE_HOME:-$HOME/.cache}/dashos-gpu/bajadas; N=${NUCLEOS:-4}
MESA=mesa-26.3.3; MESA_SHA=36d5dd6f96244ceb3ab27e93cd20da63c8c57800151d032955d4d7adc81df025
DRM=libdrm-2.4.134; DRM_SHA=ac5e74d157830eb8bee44c6a6bf3ad49774ef0dd2a72bdad74a8f20308b52a95
[ -f "$SYS/lib/libc.a" ] || { echo "falta el sysroot: make -C posix ARCH=aarch64" >&2; exit 1; }

traer() {  # traer DIRECCION FICHERO HUELLA
    [ -f "$B/$2" ] || { mkdir -p "$B"; curl -fsSL -o "$B/$2.medias" "$1/$2"; mv "$B/$2.medias" "$B/$2"; }
    echo "$3  $B/$2" | sha256sum -c --quiet || { echo "$2: la huella no casa" >&2; exit 1; }
}
traer https://archive.mesa3d.org $MESA.tar.xz $MESA_SHA
traer https://dri.freedesktop.org/libdrm $DRM.tar.xz $DRM_SHA

mkdir -p "$D/fuentes"
rm -rf "$D/cabeceras" && mkdir "$D/cabeceras"
# Las fuentes se extraen otra vez si cambian los parches.
HUELLA=$(cat "$AQUI"/parches/*.patch | sha256sum | cut -c1-16)-$MESA-$DRM
if [ "$(cat "$D/fuentes/HUELLA" 2>/dev/null)" != "$HUELLA" ]; then
    rm -rf "$D/fuentes" "$D/b-mesa" "$D/b-drm"
    mkdir -p "$D/fuentes"
    tar -C "$D/fuentes" -xf "$B/$MESA.tar.xz"
    tar -C "$D/fuentes" -xf "$B/$DRM.tar.xz"
    for p in "$AQUI"/parches/*.patch; do patch -s -d "$D/fuentes/$MESA" -p1 < "$p"; done
    echo "$HUELLA" > "$D/fuentes/HUELLA"
fi
# Todas las cabeceras en una copia, y solo cambian de fecha las que cambian: el sysroot se instala entero cada vez, y ninja
# lo compilaría todo de nuevo. Las de aquí tapan a las de relibc y las completan con #include_next.
cp -a "$AQUI/../uapi/." "$AQUI/cabeceras/." "$D/cabeceras/"
mkdir -p "$D/relibc"
rsync -rlc --delete "$SYS/include/" "$D/relibc/"

# Sin PIC ni libc del sistema, para cualquier AArch64 (la Pi 4 no tiene las atómicas de la 8.1).
OPC="'--target=aarch64-unknown-linux-gnu', '-nostdlibinc', '-isystem$D/cabeceras', '-isystem$D/relibc', '-fno-pic', '-fno-pie', '-fno-stack-protector', '-march=armv8-a+crc', '-mno-outline-atomics'"
ENL="'--target=aarch64-unknown-linux-gnu', '-fuse-ld=lld', '-static', '-nostdlib', '$SYS/lib/crt0.o', '$D/compat.o', '$SYS/lib/libc.a'"
clang --target=aarch64-unknown-linux-gnu -nostdlibinc -isystem"$D/cabeceras" -isystem"$D/relibc" -fno-pic -fno-pie -fno-stack-protector \
    -march=armv8-a+crc -mno-outline-atomics -O2 -Wall -c "$AQUI/compat.c" -o "$D/compat.o"

# Wayland, para pintar en una ventana: libwayland-client la compila posix/Makefile (R5 de docs/RUST_STD_LOOP.md). Aquí van
# sus objetos tal cual salen del compilador: en la biblioteca para Rust, algunas funciones llevan otro nombre. Los protocolos
# (wayland-protocols) son los del PC. Mesa pide también la parte del servidor, pero no la usa; y un wayland-scanner de la
# misma versión que la biblioteca: se compila aquí, para el PC.
WV=$(sed -n 's/.*WAYLAND_VERSION "\(.*\)".*/\1/p' "$T/wayland/wayland-version.h")
mkdir -p "$D/wayland" "$D/lib/pkgconfig"
rsync -c "$AQUI/../target/wayland-$WV/src/"wayland-{client,client-core,util}.h "$T/wayland/"wayland-{version,client-protocol}.h "$D/wayland/"
rm -f "$D/lib/libwayland-client.a"
llvm-ar rcs "$D/lib/libwayland-client.a" "$T/wayland/"{wayland-client,connection,wayland-os,wayland-util,wayland-protocol,ffi}.o
printf 'Name: wayland-client\nDescription: libwayland-client para DashOS\nVersion: %s\nLibs: -L%s -lwayland-client\nCflags: -I%s\n' \
    "$WV" "$D/lib" "$D/wayland" > "$D/lib/pkgconfig/wayland-client.pc"
printf 'Name: wayland-server\nDescription: nada, Mesa solo la nombra\nVersion: %s\n' "$WV" > "$D/lib/pkgconfig/wayland-server.pc"
cp "$(pkg-config --variable=pcfiledir wayland-protocols)/wayland-protocols.pc" "$D/lib/pkgconfig/"
mkdir -p "$D/pc"
if [ "$("$D/pc/wayland-scanner" --version 2>&1)" != "wayland-scanner $WV" ]; then
    cc -O2 -w -I"$AQUI/../wayland" -I"$D/wayland" -o "$D/pc/wayland-scanner" "$AQUI/../target/wayland-$WV/src/"{scanner,wayland-util}.c -lexpat
fi

# Con la huella de lo que completa a relibc: meson mira al configurar qué funciones hay.
cat > "$D/dashos.ini.nuevo" <<F
# $(cat "$AQUI/compat.c" $(find "$AQUI/cabeceras" -type f | sort) | sha256sum | cut -c1-16)
[binaries]
c = 'clang'
cpp = 'clang++'
ar = 'llvm-ar'
strip = 'llvm-strip'
pkg-config = 'pkg-config'
wayland-scanner = '$D/pc/wayland-scanner'
[properties]
needs_exe_wrapper = true
skip_sanity_check = true
pkg_config_libdir = '$D/lib/pkgconfig'
[built-in options]
c_args = [$OPC]
cpp_args = [$OPC, '-nostdinc++', '-fno-exceptions', '-fno-rtti']
c_link_args = [$ENL]
cpp_link_args = [$ENL]
[host_machine]
system = 'linux'
cpu_family = 'aarch64'
cpu = 'armv8-a'
endian = 'little'
F
if ! cmp -s "$D/dashos.ini.nuevo" "$D/dashos.ini"; then
    mv "$D/dashos.ini.nuevo" "$D/dashos.ini"
    rm -rf "$D/b-mesa" "$D/b-drm"
fi
COMUN=(--cross-file "$D/dashos.ini" --prefix "$D" --libdir lib -Dbuildtype=release -Db_staticpic=false)

no() { local p=$1; shift; for o in "$@"; do printf -- '-D%s=%s ' "$o" "$p"; done; }
if [ ! -f "$D/b-drm/build.ninja" ]; then
    # shellcheck disable=SC2046
    meson setup "$D/b-drm" "$D/fuentes/$DRM" "${COMUN[@]}" -Ddefault_library=static $(no disabled intel radeon amdgpu nouveau \
        vmwgfx freedreno vc4 etnaviv omap exynos tegra cairo-tests man-pages valgrind) $(no false tests udev) > "$D/b-drm.log"
fi
ninja -C "$D/b-drm" -j"$N" install > "$D/ninja-drm.log" || { tail -40 "$D/ninja-drm.log"; exit 1; }
if [ ! -f "$D/b-mesa/build.ninja" ]; then
    # shellcheck disable=SC2046
    meson setup "$D/b-mesa" "$D/fuentes/$MESA" "${COMUN[@]}" -Dvulkan-drivers=broadcom -Dgallium-drivers= -Dplatforms=wayland -Dtools= \
        -Dvideo-codecs= $(no disabled glx egl gbm gles1 gles2 llvm shader-cache zstd zlib expat xmlconfig valgrind libunwind \
        lmsensors spirv-tools display-info allow-kcmp) $(no false opengl build-tests) > "$D/b-mesa.log"
fi
ninja -C "$D/b-mesa" -j"$N" src/broadcom/vulkan/libvulkan_broadcom.a > "$D/ninja-mesa.log" || { grep -E 'error:' "$D/ninja-mesa.log" | head -40; exit 1; }

# Todo Mesa en un solo objeto. Las tablas de funciones de Vulkan nombran las suyas como "weak", y el enlazador no saca un
# objeto de una biblioteca por una referencia así: las que las llevan (v3dv y src/vulkan) entran enteras. Al enlazar un
# programa, --gc-sections quita lo que no use.
# Los protocolos de Wayland van dos veces (en el WSI y en su ayudante), iguales: vale el primero (-z muldefs, y se comprueba
# que no haya otros repetidos). Lo interno de Mesa ("hidden") queda sin nombre fuera: un programa puede traer esos mismos
# protocolos, o su propia copia de otra biblioteca de Mesa.
cd "$D/b-mesa"
ENTERAS=$(find src/broadcom/vulkan src/vulkan -name '*.a' | sort); RESTO=$(find src -name '*.a' -not -path 'src/vulkan/*' -not -path 'src/broadcom/vulkan/*' | sort)
# shellcheck disable=SC2086
DOS=$(llvm-nm --defined-only --extern-only --no-weak --format=just-symbols $ENTERAS 2> /dev/null | grep -vE ':$|^$' | sort | uniq -d | grep -v '_interface$' || true)
[ -z "$DOS" ] || { echo "símbolos repetidos en Mesa: $DOS"; exit 1; }
# shellcheck disable=SC2086
ld.lld -r -z muldefs -m aarch64elf -o "$D/v3dv.o" --whole-archive $ENTERAS --no-whole-archive --start-group $RESTO --end-group "$D/compat.o"
# Los hilos de C11 de Mesa (src/c11/impl) chocan con los de relibc y no llevan los mismos números: con otro nombre.
llvm-nm --defined-only -g --format=just-symbols src/c11/impl/*.a.p/threads_posix.c.o | grep -v : | sed 's/.*/& mesa_&/' > "$D/hilos.txt"
llvm-objcopy --redefine-syms="$D/hilos.txt" --localize-hidden "$D/v3dv.o"
rm -f "$D/lib/libvulkan_broadcom.a"
llvm-ar rcs "$D/lib/libvulkan_broadcom.a" "$D/v3dv.o"
cd "$AQUI"
mkdir -p "$D/include"
cp -r "$D/fuentes/$MESA/include/vulkan" "$D/fuentes/$MESA/include/vk_video" "$D/include/"

# Las pruebas (pruebas/vulkan.c y ventana.c), con sus shaders en SPIR-V dentro. La huella de compilación (--build-id) la pide
# v3dv. El controlador pide memoria a trozos: pila de 8 MB, como los demás programas de POSIX (docs/referencia/kernel.md).
for s in cubo.vert cubo.frag cuentas.comp; do
    glslangValidator -V --quiet --vn "${s//./_}" -o "$D/include/${s//./_}.h" "$AQUI/pruebas/$s"
done
compilar() {  # compilar FUENTE OBJETO
    clang --target=aarch64-unknown-linux-gnu -nostdlibinc -isystem"$D/cabeceras" -isystem"$D/relibc" -I"$D/include" -I"$D/wayland" \
        -fno-pic -fno-pie -fno-stack-protector -march=armv8-a+crc -mno-outline-atomics -O2 -Wall -Wno-unused-function -c "$1" -o "$2"
}
WP=$(pkg-config --variable=pkgdatadir wayland-protocols)
for x in stable/xdg-shell/xdg-shell unstable/xdg-decoration/xdg-decoration-unstable-v1; do
    f=$(basename "$x" -unstable-v1)
    "$D/pc/wayland-scanner" client-header "$WP/$x.xml" "$D/include/$f-client-protocol.h"
    "$D/pc/wayland-scanner" private-code "$WP/$x.xml" "$D/$f.c"
    compilar "$D/$f.c" "$D/$f.o"
done
enlazar() {  # enlazar PROGRAMA OBJETOS...
    local p=$1; shift
    ld.lld -static -nostdlib --no-pie -z separate-loadable-segments -z norelro -z stack-size=8388608 --image-base=0x400000 -e _start \
        --gc-sections --build-id=sha1 -o "$D/$p.sim" "$SYS/lib/crt0.o" "$@" --start-group "$D/lib/libvulkan_broadcom.a" \
        "$D/lib/libdrm.a" "$D/lib/libwayland-client.a" "$SYS/lib/libc.a" --end-group
    # Con sus símbolos, para buscar una dirección de un fallo; al programa se le quitan.
    llvm-objcopy --strip-all "$D/$p.sim" "$D/$p"
}
compilar "$AQUI/pruebas/vulkan.c" "$D/vulkan.o"
compilar "$AQUI/pruebas/ventana.c" "$D/ventana.o"
enlazar vulkan "$D/vulkan.o"
enlazar ventana "$D/ventana.o" "$D/xdg-shell.o" "$D/xdg-decoration.o"
ls -l "$D/lib/libvulkan_broadcom.a" "$D/lib/libdrm.a" "$D/vulkan" "$D/ventana"
