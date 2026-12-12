.section .rodata
.p2align 4
.globl vectors_begin
.globl vectors_end
vectors_begin:
.incbin "vectors.bin"
vectors_end:
.section .note.GNU-stack,"",@progbits
