#!/bin/sh
set -eu
audit=$(realpath "${1:?pass the built forge-native-audit executable}")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
cat >root.s <<'ASM'
.text
.globl root
.type root,@function
root:
  test %edi,%edi
  je .Lshort
  call helper
.Lshort:
  jmp .Lworker
.size root, .-root
.type .Lworker,@function
.Lworker:
  ret
.size .Lworker, .-.Lworker
ASM
cat >helper.s <<'ASM'
.text
.globl worker
.type worker,@function
worker:
  ret
.size worker, .-worker
.weak helper
.set helper,worker
ASM
as --64 -o root.o root.s
as --64 -o helper.o helper.s
ar crs positive.a root.o helper.o
"$audit" positive.a root helper
cat >cycle.s <<'ASM'
.text
.globl worker
.type worker,@function
worker:
  jmp root
.size worker, .-worker
.weak helper
.set helper,worker
ASM
as --64 -o cycle.o cycle.s
ar crs cycle.a root.o cycle.o
if "$audit" cycle.a root >cycle.log 2>&1; then exit 1; fi
grep 'cycle:' cycle.log
ar crs ambiguous.a root.o helper.o cycle.o
if "$audit" ambiguous.a root >ambiguous.log 2>&1; then exit 1; fi
grep 'ambiguous helper' ambiguous.log
cat >indirect.s <<'ASM'
.text
.globl root
.type root,@function
root:
  jmp *%rax
.size root, .-root
ASM
as --64 -o indirect.o indirect.s
ar crs indirect.a indirect.o
if "$audit" indirect.a root >indirect.log 2>&1; then exit 1; fi
grep 'IndirectBranch' indirect.log
cat >self.s <<'ASM'
.text
.globl root
.type root,@function
root:
.Lself:
  jmp .Lself
.size root, .-root
ASM
as --64 -o self.o self.s
ar crs self.a self.o
if "$audit" self.a root >self.log 2>&1; then exit 1; fi
grep 'cycle:' self.log
