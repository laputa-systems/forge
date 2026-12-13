/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start
.type _start,@function

/* 32-byte return, 16-byte pointer alignment. Guard both sides, not padding. */
.macro prepare
    leaq result(%rip), %rdi
.ifdef MISALIGN
    addq $8, %rdi
.endif
    testq $15, %rdi
    jne layout_fail
    movabsq $0xa5a5a5a5a5a5a5a5, %rax
    movq %rax, -8(%rdi)
    movq %rax, 0(%rdi)
    movq %rax, 8(%rdi)
    movq %rax, 16(%rdi)
    movq %rax, 24(%rdi)
    movq %rax, 32(%rdi)
.endm

.macro guards
    leaq result(%rip), %rdi
    movabsq $0xa5a5a5a5a5a5a5a5, %r10
    cmpq %r10, -8(%rdi)
    jne layout_fail
    cmpq %r10, 32(%rdi)
    jne layout_fail
.endm

.macro qout offset low high fail
    movabsq $\low, %r10
    cmpq %r10, \offset(%rdi)
    jne \fail
    movabsq $\high, %r10
    cmpq %r10, \offset+8(%rdi)
    jne \fail
.endm

/* FMA x=(RSI,RDX), y=(RCX,R8), z=(R9,[RSP]); Round byte [RSP+8].
 * Sqrt x=(RSI,RDX), Round in CL. These are the Rust ABI, not a C struct. */
.macro sqrt_result value round
    prepare
    xorl %esi, %esi
    movabsq $\value, %rdx
    movl $\round, %ecx
    call FpSqrt
    guards
.endm

_start:
    andq $-16, %rsp
    subq $32, %rsp

    /* 1*1 + (2 + 1 ulp at 2) == 3 + 1 ulp at 3. */
    prepare
    xorl %esi, %esi
    movabsq $0x3fff000000000000, %rdx
    xorl %ecx, %ecx
    movq %rdx, %r8
    movl $1, %r9d
    movabsq $0x4000000000000000, %rax
.ifdef PACK_FMA
    /* Wrong unsplit third quad packing shifts z.high into the Round slot. */
    movq $0, (%rsp)
    movq %rax, 8(%rsp)
.else
    movq %rax, (%rsp)
    movq $0, 8(%rsp)
.endif
    call FpFma
    guards
    qout 0, 1, 0x4000800000000000, fma_fail
    cmpb $0, 16(%rdi)
    jne fma_fail

    /* sqrt(4)=2 exact, status OK. */
    sqrt_result 0x4001000000000000, 0
    qout 0, 0, 0x4000000000000000, sqrt_fail
    cmpb $0, 16(%rdi)
    jne sqrt_fail

    /* sqrt(2), nearest only; rounding-mode semantics are not asserted. */
    sqrt_result 0x4000000000000000, 0
    qout 0, 0xc908b2fb1366ea95, 0x3fff6a09e667f3bc, sqrt_fail

    /* sqrt(-1) returns NaN with INVALID=1. Do not assert NaN payload. */
    sqrt_result 0xbfff000000000000, 0
    movq 8(%rdi), %r10
    shrq $48, %r10
    andl $0x7fff, %r10d
    cmpl $0x7fff, %r10d
    jne sqrt_fail
    movq 8(%rdi), %r10
    shlq $16, %r10
    orq 0(%rdi), %r10
    jz sqrt_fail
.ifdef PACK_STATUS
    cmpb $1, 8(%rdi)
.else
    cmpb $1, 16(%rdi)
.endif
    jne status_fail

    xorl %edi, %edi
    jmp exit
layout_fail: movl $21, %edi; jmp exit
fma_fail: movl $24, %edi; jmp exit
sqrt_fail: movl $25, %edi; jmp exit
status_fail: movl $26, %edi
exit: movl $60, %eax; syscall; ud2
.size _start, .-_start
.bss
.p2align 4
.space 16
result: .space 32
.space 16
.section .note.GNU-stack,"",@progbits
