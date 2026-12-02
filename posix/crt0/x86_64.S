/* El _start de los programas de C en DashOS (docs/POSIX_LOOP.md), x86-64. El kernel deja rsp en el tope de la pila
   y la frecuencia del TSC en rdi; nada más. __dashos_posix_arranque (posix/linux) monta la pila de Linux que espera
   relibc y no vuelve. SPDX-License-Identifier: MPL-2.0 */
    .text
    .globl _start
    .type _start, @function
_start:
    mov %rdi, %rsi
    mov %rsp, %rdi
    and $-16, %rsp
    xor %ebp, %ebp
    call __dashos_posix_arranque
    ud2
    .size _start, . - _start
    .section .note.GNU-stack, "", @progbits
