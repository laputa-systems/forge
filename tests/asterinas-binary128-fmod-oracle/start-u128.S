/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start
_start:
    call fixture
    movl %eax, %edi
    movl $60, %eax
    syscall
.section .note.GNU-stack,"",@progbits
