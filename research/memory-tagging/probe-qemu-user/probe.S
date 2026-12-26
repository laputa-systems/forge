.globl _start
_start:
  mov x0, #55
  movz x1, #0xfff3
  movk x1, #0x7, lsl #16
  mov x2, #0
  mov x3, #0
  mov x4, #0
  mov x8, #167
  svc #0
  cbnz x0, fail_prctl
  mov x0, #0
  mov x1, #4096
  mov x2, #0x23
  mov x3, #0x22
  mov x4, #-1
  mov x5, #0
  mov x8, #222
  svc #0
  cmn x0, #4096
  b.hi fail_mmap
  mov x9, x0
  irg x10, x9
  stg x10, [x10]
  mov x11, #42
  str x11, [x10]
  ldr x12, [x10]
  cmp x12, #42
  b.ne fail_value
  addg x13, x10, #0, #1
  ldr x14, [x13]
  mov x0, #3
  b exit
fail_prctl:
  mov x0, #4
  b exit
fail_mmap:
  mov x0, #5
  b exit
fail_value:
  mov x0, #6
exit:
  mov x8, #93
  svc #0
