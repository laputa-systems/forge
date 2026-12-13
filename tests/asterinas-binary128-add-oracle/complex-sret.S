/* Pinned Rust Complex<f128> ABI, not the hosted C complex ABI.
 * At callee entry: sret rdi; a rsi/rdx; b rcx/r8; c r9/[rsp+8];
 * d [rsp+16]/[rsp+24]. Low limb precedes high in every case.
 */
.section .text
.globl _start
.type _start,@function
_start:
    and $-16,%rsp
    sub $32,%rsp
    movabs $0x3fff000000000000,%r11

    /* (1+0i)*(c+di): c,d include nonzero distinct low limbs. */
    mov %r11,0(%rsp)
    movq $3,8(%rsp)
    movabs $0xc000000000000000,%rax
    mov %rax,16(%rsp)
    lea result(%rip),%rdi
    xor %esi,%esi
    mov %r11,%rdx
    xor %ecx,%ecx
    xor %r8d,%r8d
    mov $1,%r9d
    call __rust_multc3
    call .Lcheck

    /* (c+di)/(1+0i): reuse output buffer only after overwriting it. */
    lea result(%rip),%rdi
    movq $-1,(%rdi)
    movq $-1,8(%rdi)
    movq $-1,16(%rdi)
    movq $-1,24(%rdi)
    mov $1,%esi
    movabs $0x3fff000000000000,%rdx
    mov $3,%ecx
    movabs $0xc000000000000000,%r8
    xor %r9d,%r9d
    mov %rdx,0(%rsp)
    movq $0,8(%rsp)
    movq $0,16(%rsp)
    call __rust_divtc3
    call .Lcheck
    xor %edi,%edi
.Lexit:
    mov $60,%eax
    syscall

.Lcheck:
    lea result(%rip),%r11
    cmp %r11,%rax
    jne .Lfail
    cmpq $1,0(%r11)
    jne .Lfail
    movabs $0x3fff000000000000,%rax
    cmp %rax,8(%r11)
    jne .Lfail
    cmpq $3,16(%r11)
    jne .Lfail
    movabs $0xc000000000000000,%rax
    cmp %rax,24(%r11)
    jne .Lfail
    cmpq $-2,-8(%r11)
    jne .Lfail
    cmpq $-3,32(%r11)
    jne .Lfail
    ret
.Lfail:
    mov $1,%edi
    jmp .Lexit
.size _start,.-_start

.section .data
.balign 16
.quad -5,-2
result: .quad -1,-1,-1,-1
.quad -3,-4
.section .note.GNU-stack,"",@progbits
