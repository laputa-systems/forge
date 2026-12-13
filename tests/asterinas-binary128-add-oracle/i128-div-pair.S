.text
.globl pair_probe
.type pair_probe,@function
pair_probe:
    sub $72,%rsp          # 16-byte aligned at nested call and sret buffer
    mov %rcx,%r8          # divisor high
    mov %rdx,%rcx         # divisor low
    mov %rsi,%rdx         # dividend high
    mov %rdi,%rsi         # dividend low
#ifdef SWAP_INPUT_LIMBS
    xchg %rsi,%rdx
#endif
    lea 16(%rsp),%rdi     # tuple storage with red zones on both sides
    movabs $0x18cd5db16fe23874,%rax
    mov %rax,8(%rsp)
    mov %rax,48(%rsp)
    call _RNvNtNtCs2aF6zGDbjex_17compiler_builtins3int19specialized_div_rem12u128_div_rem
    lea 16(%rsp),%rcx
    cmp %rcx,%rax
    jne .Lbad_return
    movabs $0x18cd5db16fe23874,%rax
    cmp %rax,8(%rsp)
    jne .Lbad_return
    cmp %rax,48(%rsp)
    jne .Lbad_return
#ifdef PAIR_RETURN_REM
    mov 32(%rsp),%rax
    mov 40(%rsp),%rdx
#else
    mov 16(%rsp),%rax
    mov 24(%rsp),%rdx
#endif
    add $72,%rsp
    ret
.Lbad_return:
    ud2
.size pair_probe,.-pair_probe
.section .note.GNU-stack,"",@progbits
