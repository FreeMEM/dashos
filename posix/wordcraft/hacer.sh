#!/bin/sh
# This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
# distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# WordCraft (github.com/storytold/wordcraft, MIT o Apache-2.0) para DashOS, dibujando por CPU (R7 de
# docs/RUST_STD_LOOP.md). Baja su código en un commit fijo, sin cambiarlo, y le da a cargo otro egui-wgpu: el de la
# bifurcación de egui que usa WordCraft con su `winit.rs` cambiado por pintor.rs, y egui_software_backend con
# pintor-cpu.patch.
#
#   posix/wordcraft/hacer.sh [x86_64|aarch64] [orden de cargo] [argumentos]     (por omisión: x86_64 build --release)
#
# Hace falta el sysroot (make -C posix ARCH=...). El programa queda en $CASA/target/<arch>-unknown-linux-musl/release/.
set -eu
COMMIT=698928a4827109dd1950440645dc412356da6c59
PINTOR=hdrshot-egui-backend-0.2.0
HUELLA=088cf499827bfe1ffd6d6c860d1e3c31f52543a7fcc0f1f1734e8d92e79b9319
ARCH=${1:-x86_64}; [ $# -gt 0 ] && shift
[ $# -gt 0 ] || set -- build
ORDEN=$1; shift
[ $# -gt 0 ] || set -- $([ "$ORDEN" = build ] && echo --release) -p wordcraft
AQUI=$(cd "$(dirname "$0")" && pwd)
CASA=${WORDCRAFT_CASA:-$AQUI/../target/wordcraft}
mkdir -p "$CASA"; CASA=$(cd "$CASA" && pwd)
FUENTE=$CASA/fuente

if [ "$(git -C "$FUENTE" rev-parse HEAD 2>/dev/null || true)" != "$COMMIT" ]; then
    git init -q "$FUENTE"
    git -C "$FUENTE" fetch -q --depth 1 https://github.com/storytold/wordcraft.git "$COMMIT"
    git -C "$FUENTE" -c advice.detachedHead=false checkout -q --force "$COMMIT"
fi

# El pintor por CPU, con su huella.
if [ ! -f "$CASA/$PINTOR.crate" ]; then
    curl -fsSL "https://static.crates.io/crates/${PINTOR%-*}/$PINTOR.crate" -o "$CASA/$PINTOR.parte"
    mv "$CASA/$PINTOR.parte" "$CASA/$PINTOR.crate"
fi
echo "$HUELLA  $CASA/$PINTOR.crate" | sha256sum -c --quiet
# Lo cambiado se monta de cero solo si algo de aquí ha cambiado: rehacerlo le cambia las fechas y cargo lo recompila.
SELLO=$(cat "$AQUI/hacer.sh" "$AQUI/pintor.rs" "$AQUI/pintor-cpu.patch" "$AQUI/egui-wgpu.toml" | sha256sum)
if [ "$(cat "$CASA/sello" 2>/dev/null || true)" != "$SELLO" ]; then
rm -rf "$CASA/pintor-cpu" "$CASA/egui-wgpu" "$CASA/sello"
mkdir -p "$CASA/pintor-cpu" "$CASA/egui-wgpu/src"
tar xzf "$CASA/$PINTOR.crate" -C "$CASA/pintor-cpu" --strip-components=1
patch -s -d "$CASA/pintor-cpu" -p1 < "$AQUI/pintor-cpu.patch"

# El egui-wgpu de WordCraft: el commit de egui sale de su Cargo.lock.
EGUI=$(cd "$FUENTE" && cargo metadata --format-version 1 --locked |
    python3 -c 'import json,sys; print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"]=="egui-wgpu"))')
EGUI=$(dirname "$EGUI")
cp "$EGUI"/src/*.rs "$EGUI"/src/*.wgsl "$CASA/egui-wgpu/src/"
cp "$EGUI/README.md" "$EGUI/../../LICENSE-MIT" "$EGUI/../../LICENSE-APACHE" "$CASA/egui-wgpu/"
cp "$AQUI/egui-wgpu.toml" "$CASA/egui-wgpu/Cargo.toml"
cp "$AQUI/pintor.rs" "$CASA/egui-wgpu/src/winit.rs"
echo "$SELLO" > "$CASA/sello"
fi

# El cambio, en los dos sitios de donde sale: crates.io (craft-libs) y la bifurcación de egui (su eframe).
# cargo cambia el Cargo.lock del árbol (el egui-wgpu es otro): se devuelve al acabar.
trap 'git -C "$FUENTE" checkout -q -- Cargo.lock' EXIT
cd "$FUENTE"
# Que ocupe poco: con las opciones de WordCraft (velocidad) mide 203 MB ya sin símbolos, y DashOS lo lee entero para
# lanzarlo. Lo que dibuja, a toda velocidad: es la CPU.
for o in 'opt-level="s"' 'lto="thin"' 'strip="symbols"' 'package.hdrshot-egui-backend.opt-level=3' \
    'package.egui-wgpu.opt-level=3' 'package.epaint.opt-level=3' 'package.softbuffer.opt-level=3'; do
    set -- "$@" --config "profile.release.$o"
done
CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$CASA/target} "$AQUI/../cargo-dashos" --arch "$ARCH" "$ORDEN" \
    --config "patch.crates-io.egui-wgpu.path='$CASA/egui-wgpu'" \
    --config "patch.'https://github.com/storytold/egui.git'.egui-wgpu.path='$CASA/egui-wgpu'" "$@"
