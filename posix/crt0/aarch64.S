/* El _start de los programas de C en DashOS (docs/POSIX_LOOP.md), AArch64. El kernel deja SP en el tope de la pila
   y nada más. __dashos_posix_arranque (posix/linux) monta la pila de Linux que espera relibc y no vuelve.
   SPDX-License-Identifier: MPL-2.0 */
    .text
    .globl _start
    .type _start, %function
_start:
    mov x0, sp
    mov x1, #0
    and x2, x0, #~15
    mov sp, x2
    mov x29, #0
    mov x30, #0
    bl __dashos_posix_arranque
    brk #0
    .size _start, . - _start
    .section .note.GNU-stack, "", %progbits
