/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start, call_complex, emit_result
_start:
    call fixture
    movl %eax, %edi
    movl $60, %eax
    syscall
#ifdef COMPLEX_CONSTRUCTOR
call_complex:
    movq %rsi, %r10
    movq 0(%r10), %rsi
    movq 8(%r10), %rdx
    movq 16(%r10), %rcx
    movq 24(%r10), %r8
    jmp _RNvMNtNtCs0A0OkH3uqB4_4core3num7complexINtB2_7ComplexC4f128E3newCs2aF6zGDbjex_17compiler_builtins
#else
/* RDI is the sole sret pointer. The eight scalar limbs are flattened:
 * RSI/RDX, RCX/R8, R9/stack[0], stack[8]/stack[16]. The boundary is Rust,
 * not the C pair-by-value register-group rule. */
call_complex:
    movq %rsi, %r10
    subq $24, %rsp
    movq 40(%r10), %rax
    movq %rax, 0(%rsp)
    movq 48(%r10), %rax
    movq %rax, 8(%rsp)
    movq 56(%r10), %rax
    movq %rax, 16(%rsp)
    movq 0(%r10), %rsi
    movq 8(%r10), %rdx
    movq 16(%r10), %rcx
    movq 24(%r10), %r8
    movq 32(%r10), %r9
.ifdef SWAP_SPILLED_LIMBS
    movq 0(%rsp), %rax
    xchgq %rax, 8(%rsp)
    movq %rax, 0(%rsp)
.endif
    call __rust_divtc3
    addq $24, %rsp
    ret
#endif
emit_result:
    movq %rsi, %rdx
    movq %rdi, %rsi
    movl $1, %edi
    movl $1, %eax
    syscall
    ret
.section .note.GNU-stack,"",@progbits
