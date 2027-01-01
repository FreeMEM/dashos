/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
 * distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/* DashOS (R5 de docs/RUST_STD_LOOP.md): lo que libwayland-client pide y relibc no tiene. */
#include <errno.h>
#include <stdio.h>

/* Solo para WAYLAND_DEBUG (wl_closure_print): sin ella, no se imprime la traza. */
FILE *open_memstream(char **buffer, size_t *largo)
{
	(void)buffer;
	(void)largo;
	errno = ENOSYS;
	return NULL;
}

/* La tabla de libxkbcommon para dlopen (rust/compat.c): quien enlaza libwayland-client se la lleva, y con ella
 * libxkbcommon entera (winit la abre con dlopen, así que nadie más la nombra). */
extern const char __dashos_xkb_tabla[];
const void *const __dashos_con_xkb = __dashos_xkb_tabla;
