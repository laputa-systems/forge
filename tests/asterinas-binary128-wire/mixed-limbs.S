.text
.macro partial name
.globl c_\name
.type c_\name,@function
c_\name:
    mov %r9,%r10
    mov 8(%rsp),%r9
    mov 16(%rsp),%r11
    mov %r11,8(%rsp)
    mov %r10,16(%rsp)
    jmp \name
.endm
.macro odd name
.globl c_\name
.type c_\name,@function
c_\name:
    mov 24(%rsp),%r10
    mov 32(%rsp),%r11
    mov 40(%rsp),%rax
    mov %r10,16(%rsp)
    mov %r11,24(%rsp)
    mov %rax,32(%rsp)
    jmp \name
.endm
partial a_via_partial
partial b_via_partial
odd a_via_odd
odd b_via_odd
partial a_via_partial_tail
partial b_via_partial_tail
odd a_via_odd_tail
odd b_via_odd_tail
partial a_q_split_bits
partial b_q_split_bits
odd a_q_odd_bits
odd b_q_odd_bits
.section .note.GNU-stack,"",@progbits
