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
.globl quad_to_double
.type quad_to_double,@function
quad_to_double:
    /* Real pinned x86_64-unknown-none soft-float ABI: two GPR limbs
       in RDI/RSI, binary64 output bits in RAX. */
.ifdef SWAPPED_LIMBS
    xchgq %rdi, %rsi
.endif
    jmp __trunctfdf2
.size quad_to_double, .-quad_to_double
.section .note.GNU-stack,"",@progbits
