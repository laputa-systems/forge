/* Exact Nov 9 u256 Pair -> sret witness, no wrappers in the tested callee. */
#ifdef THROUGH_FORGE_CALLER
#define SHR wide_caller
#else
#define SHR _RNvXsB_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support3bigNtB5_4u256INtNtNtCs0A0OkH3uqB4_4core3ops3bit3ShrmE3shr
#endif
.text
.globl _start
.type _start,@function
_start:
    and $-16,%rsp
    lea vectors_begin(%rip),%r12
    lea vectors_end(%rip),%r13
.Lnext:
    lea result(%rip),%rdi
    movq $-1,0(%rdi)
    movq $-1,8(%rdi)
    movq $-1,16(%rdi)
    movq $-1,24(%rdi)
#ifdef WRONG_PAIR
    mov 16(%r12),%rsi
    mov 24(%r12),%rdx
    mov 0(%r12),%rcx
    mov 8(%r12),%r8
#else
    mov 0(%r12),%rsi
    mov 8(%r12),%rdx
    mov 16(%r12),%rcx
    mov 24(%r12),%r8
#endif
#ifdef SHIFT_256
    mov $256,%r9d
#else
    mov 32(%r12),%r9d
#endif
    call SHR
    lea result(%rip),%rdi
    cmp %rdi,%rax
    jne .Lfail
    cmpq $-2,-8(%rdi)
    jne .Lfail
    cmpq $-3,32(%rdi)
    jne .Lfail
    lea 40(%r12),%rsi
    mov $4,%ecx
    cld
    repe cmpsq
    jne .Lfail
    add $72,%r12
    cmp %r13,%r12
    jne .Lnext
    xor %edi,%edi
    jmp .Lexit
.Lfail:
    mov $1,%edi
.Lexit:
    mov $60,%eax
    syscall
.size _start,.-_start
.data
.balign 16
.quad -5,-2
result: .quad -1,-1,-1,-1
.quad -3,-4
.section .note.GNU-stack,"",@progbits
