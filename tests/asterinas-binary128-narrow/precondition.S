/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start
.type _start,@function
_start:
    andq $-16, %rsp
    movl $127, %edi
    leaq caller_location(%rip), %rsi
    call _RNvNvMs8_NtCs0A0OkH3uqB4_4core3numo13unchecked_shr18precondition_checkCs2aF6zGDbjex_17compiler_builtins
.ifdef BAD_SHIFT
    movl $128, %edi
    leaq caller_location(%rip), %rsi
    call _RNvNvMs8_NtCs0A0OkH3uqB4_4core3numo13unchecked_shr18precondition_checkCs2aF6zGDbjex_17compiler_builtins
.endif
    xorl %edi, %edi
    movl $60, %eax
    syscall
    ud2
.size _start, .-_start
.section .rodata
.p2align 3
caller_location:
    .quad source_name
    .quad 8
    .long 1
    .long 1
source_name:
    .ascii "oracle.S"
.section .note.GNU-stack,"",@progbits
