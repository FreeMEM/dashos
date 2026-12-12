/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
 * distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/* DashOS (R5 de docs/RUST_STD_LOOP.md): lo poco de libffi que usa libwayland-client (wl_closure_invoke, en
 * connection.c), para no traer libffi entera. libwayland llama así a los listeners de C con argumentos que son todos
 * enteros de 32 bits o punteros, como mucho WL_CLOSURE_MAX_ARGS + 2; ffi.c los pasa como palabras de 64 bits, que en
 * SysV x86-64 y en AAPCS64 (Linux) es lo mismo para quien los recibe. Otro tipo de argumento aborta. */
#ifndef DASHOS_FFI_H
#define DASHOS_FFI_H

typedef struct ffi_type {
	unsigned short size;
	unsigned short tipo;
} ffi_type;

extern ffi_type ffi_type_void, ffi_type_sint32, ffi_type_uint32, ffi_type_pointer;

typedef enum { FFI_OK = 0, FFI_BAD_TYPEDEF, FFI_BAD_ABI } ffi_status;
typedef enum { FFI_DEFAULT_ABI = 1 } ffi_abi;

typedef struct {
	unsigned nargs;
	ffi_type **arg_types;
	ffi_type *rtype;
} ffi_cif;

ffi_status ffi_prep_cif(ffi_cif *cif, ffi_abi abi, unsigned nargs, ffi_type *rtype, ffi_type **atypes);
void ffi_call(ffi_cif *cif, void (*fn)(void), void *rvalue, void **avalue);

#endif
