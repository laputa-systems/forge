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
.if INT_CASE == 1
    jmp __floatditf
.elseif INT_CASE == 2
    jmp __floatunditf
.else
    .error "unsupported integer widening case"
.endif
.size call, .-call
.section .note.GNU-stack,"",@progbits
