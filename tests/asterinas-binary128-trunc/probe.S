/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl probe_status, probe_public, _start
/* Arguments from the integer C harness: output, low, high. */
probe_status:
.ifdef SWAP_LIMBS
    xchgq %rsi, %rdx
.endif
    jmp TruncStatus
probe_public:
    subq $24, %rsp
    movq %rdi, 0(%rsp)
    movq %rsi, %rdi
    movq %rdx, %rsi
.ifdef RINT
    call rintf128
.else
.ifdef CEIL
    call ceilf128
.else
.ifdef FLOOR
    call floorf128
.else
    call truncf128
.endif
.endif
.endif
    movq 0(%rsp), %rcx
    movq %rax, 0(%rcx)
    movq %rdx, 8(%rcx)
    addq $24, %rsp
    ret
.ifdef RINT
.globl probe_roundeven
probe_roundeven:
    subq $24, %rsp
    movq %rdi, 0(%rsp)
    movq %rsi, %rdi
    movq %rdx, %rsi
    call roundevenf128
    movq 0(%rsp), %rcx
    movq %rax, 0(%rcx)
    movq %rdx, 8(%rcx)
    addq $24, %rsp
    ret
.endif
_start:
    call fixture
    movl %eax, %edi
    movl $60, %eax
    syscall
.section .note.GNU-stack,"",@progbits
