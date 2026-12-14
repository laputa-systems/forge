#!/bin/sh
set -eu
here=$(CDPATH='' cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
cd "$work"
cat > fixture.S <<'ASM'
.globl _start
.type _start,@function
_start:
    call __addtf3
    xor %edi,%edi
    cmp $42,%rax
    setne %dil
    mov $60,%eax
    syscall
.size _start,.-_start
.weak __addtf3
.type __addtf3,@function
__addtf3:
    call .Lnormalize
    ret
.size __addtf3,.-__addtf3
.type normalize,@function
normalize:
.Lnormalize:
    xor %eax,%eax
    je .Lvalue
    ret
.Lvalue:
    mov result(%rip),%rax
    ret
.size normalize,.-normalize
.section .rodata
result: .quad 42
.section .note.GNU-stack,"",@progbits
ASM
build() {
    cc -c "$1.S" -o "$1.o"
    ld -nostdlib -static --no-undefined -e _start "$1.o" -o "$1.elf"
}
audit() { python3 "$here/audit-linked.py" "$@"; }
refuse() {
    error=$1
    shift
    if audit "$@" >rejected.out 2>rejected.err; then
        echo 'unexpected accepted linked ELF' >&2
        exit 1
    fi
    test ! -s rejected.out
    grep -F "$error" rejected.err
}
build fixture
# The same-section call to local Normalize has no relocation.
test "$(readelf -rW fixture.o | grep -c 'R_X86_64_')" = 2
readelf -rW fixture.o | grep -E 'R_X86_64_PC32.*\.rodata'
if readelf -rW fixture.o | grep -F normalize; then exit 1; fi
timeout 5s ./fixture.elf
audit --require-edge __addtf3 normalize 1 fixture.elf > reviewed.json
audit --expected reviewed.json fixture.elf >/dev/null

sed 's/call .Lnormalize/call __addtf3/' fixture.S > recur.S
build recur
refuse 'intra-function call/recursion' recur.elf
sed 's/call .Lnormalize/call *%rax/' fixture.S > indirect.S
build indirect
refuse 'indirect/unknown transfer' indirect.elf
sed 's/call .Lnormalize/mov $42,%eax/' fixture.S > bypass.S
build bypass
timeout 5s ./bypass.elf
refuse 'wrong retained edge count' --require-edge __addtf3 normalize 1 bypass.elf
sed 's/mov result(%rip),%rax/lea .Lnormalize(%rip),%rax/' fixture.S > code-data.S
build code-data
refuse 'unresolved RIP-relative data owner' code-data.elf
sed 's/quad 42/quad 43/' fixture.S > changed.S
build changed
refuse 'linked inventory mismatch' --expected reviewed.json changed.elf
echo 'linked non-relocated branches, retained normalize and RIP-relative data controls passed'
