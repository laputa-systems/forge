/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start
.type _start,@function
_start:
    andq $-16, %rsp
    call test_main
    movl %eax, %edi
    movl $60, %eax
    syscall
    ud2
.size _start, .-_start
.globl native_min,native_max
.type native_min,@function
.type native_max,@function
native_min:
    jmp fminf128
.size native_min, .-native_min
native_max:
    jmp fmaxf128
.size native_max, .-native_max
.section .note.GNU-stack,"",@progbits
