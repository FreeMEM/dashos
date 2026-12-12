/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
 * distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/* DashOS: el libffi mínimo de ffi.h. */
#include <stdint.h>
#include <stdlib.h>

#include "ffi.h"

enum { VACIO, CON_SIGNO, SIN_SIGNO, PUNTERO };
#define MAX_ARGS 24

ffi_type ffi_type_void = { 0, VACIO };
ffi_type ffi_type_sint32 = { 4, CON_SIGNO };
ffi_type ffi_type_uint32 = { 4, SIN_SIGNO };
ffi_type ffi_type_pointer = { 8, PUNTERO };

ffi_status ffi_prep_cif(ffi_cif *cif, ffi_abi abi, unsigned nargs, ffi_type *rtype, ffi_type **atypes)
{
	if (abi != FFI_DEFAULT_ABI || nargs > MAX_ARGS || rtype != &ffi_type_void)
		return FFI_BAD_TYPEDEF;
	cif->nargs = nargs;
	cif->arg_types = atypes;
	cif->rtype = rtype;
	return FFI_OK;
}

typedef void (*funcion_t)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t,
			  uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t,
			  uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);

void ffi_call(ffi_cif *cif, void (*fn)(void), void *rvalue, void **avalue)
{
	uint64_t a[MAX_ARGS] = { 0 };
	(void)rvalue;
	if (cif->nargs > MAX_ARGS)
		abort();
	for (unsigned i = 0; i < cif->nargs; i++) {
		switch (cif->arg_types[i]->tipo) {
		case CON_SIGNO: a[i] = (uint64_t)(int64_t)*(int32_t *)avalue[i]; break;
		case SIN_SIGNO: a[i] = *(uint32_t *)avalue[i]; break;
		case PUNTERO: a[i] = (uint64_t)(uintptr_t)*(void **)avalue[i]; break;
		default: abort();
		}
	}
	((funcion_t)fn)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14],
			a[15], a[16], a[17], a[18], a[19], a[20], a[21], a[22], a[23]);
}
