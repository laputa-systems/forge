.globl _start
.section .text
_start:
  andq $-16,%rsp
  call witness
  movl %eax,%edi
  movl $60,%eax
  syscall
.section .note.GNU-stack,"",@progbits
