#!/bin/sh
# This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
# distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# El enlazador de cargo-dashos (R7 de docs/RUST_STD_LOOP.md): ld.lld y, si el programa abre libwayland-client con dlopen
# (el winit de serie), la biblioteca del sysroot con su tabla para el dlopen de rust/compat.c. Los demás programas no la
# llevan. Se sabe porque lleva dentro el nombre de la biblioteca: el de los .rlib no vale, que con LTO no llegan aquí.
#
# rustc pasa lo que no cabe en la orden en un fichero (@fichero), una opción por línea: se mira también dentro.
# Con muchos ficheros xargs llama a grep varias veces, y si en una no sale da error: vale lo que grep escriba.
opciones() {
    for a in "$@"; do
        case $a in
        @*) cat "${a#@}" ;;
        *) printf '%s\n' "$a" ;;
        esac
    done | tr -d '"'
}
if ! opciones "$@" | grep -q '^-lwayland-client' &&
    opciones "$@" | grep '\.\(o\|rlib\)$' | tr '\n' '\0' | xargs -0 grep -laF 'libwayland-client.so.0' | grep -q .; then
    set -- "$@" -u __dashos_wayland_tabla -u __dashos_con_xkb -Bstatic -lwayland-client
fi
exec ld.lld "$@"
