/* SPDX-License-Identifier: MIT OR Apache-2.0 */
.text
.globl _start, call_fmod, emit_result
_start:
    call fixture
    movl %eax, %edi
    movl $60, %eax
    syscall
call_fmod:
    pushq %rdi
    movq %rsi, %rdi
    movq %rdx, %rsi
    movq %rcx, %rdx
    movq %r8, %rcx
.ifdef SWAP_LIMBS
    xchgq %rdi, %rsi
.endif
    call fmodf128
    popq %rcx
    movq %rax, 0(%rcx)
    movq %rdx, 8(%rcx)
    ret
emit_result:
    movq %rsi, %rdx
    movq %rdi, %rsi
    movl $1, %edi
    movl $1, %eax
    syscall
    ret
.section .note.GNU-stack,"",@progbits
