/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start, call_abs, call_copy
.type _start,@function
.type call_abs,@function
.type call_copy,@function
_start:
    andq $-16, %rsp
    call test_main
    movl %eax, %edi
    movl $60, %eax
    syscall
    ud2
.size _start, .-_start
call_abs:
    jmp fabsf128
.size call_abs, .-call_abs
call_copy:
    jmp copysignf128
.size call_copy, .-call_copy
.section .note.GNU-stack,"",@progbits
