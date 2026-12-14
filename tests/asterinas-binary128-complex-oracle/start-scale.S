/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start, emit_result
_start:
    call fixture
    mov %eax, %edi
    mov $60, %eax
    syscall
emit_result:
    mov %rsi, %rdx
    mov %rdi, %rsi
    mov $1, %edi
    mov $1, %eax
    syscall
    ret
.section .note.GNU-stack,"",@progbits
