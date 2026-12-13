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
.globl call
.type call,@function
call:
.ifdef SWAPPED_LIMBS
    xchgq %rdi, %rsi
.endif
.if WIDTH_CASE == 1
    jmp __extenddftf2
.elseif WIDTH_CASE == 2
    jmp __extendsftf2
.elseif WIDTH_CASE == 3
    jmp __trunctfsf2
.else
    .error "unsupported width case"
.endif
.size call, .-call
.section .note.GNU-stack,"",@progbits
