#!/bin/sh
# Source-only negative controls. Requires native x86-64 and the pinned rust-lld.
set -eu
: "${RUST_LLD:?set RUST_LLD to the pinned Nov 9 musl rust-lld}"
here=$(CDPATH='' cd "$(dirname "$0")" && pwd)
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT HUP INT TERM
cd "$d"
if [ -n "${MUSL_LOADER:-}" ]; then
    set -- --musl-loader "$MUSL_LOADER" "${MUSL_LIBDIR:?}"
else
    set --
fi
cat > start.S <<'ASM'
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
.section .note.GNU-stack,"",@progbits
ASM
cat > provider.S <<'ASM'
.weak __addtf3
.type __addtf3,@function
__addtf3:
    call helper
    ret
.size __addtf3,.-__addtf3
.section .note.GNU-stack,"",@progbits
ASM
cat > leaf.S <<'ASM'
.globl helper
.type helper,@function
helper:
    mov value(%rip),%rax
    ret
.size helper,.-helper
.section .rodata
value: .quad 42
.section .note.GNU-stack,"",@progbits
ASM
for f in start provider leaf; do cc -c "$f.S" -o "$f.o"; done
audit() { python3 "$here/audit.py" "$@"; }
refuse() {
    expected=$1
    shift
    if audit "$@" > rejected.out 2> rejected.err; then
        echo "unexpected successful audit: $*" >&2
        exit 1
    fi
    test ! -s rejected.out
    grep -F "$expected" rejected.err
}
audit --provider provider.o start.o provider.o leaf.o > reviewed.json
audit --provider provider.o --expected reviewed.json --rust-lld "$RUST_LLD" \
    "$@" --output fixture.elf start.o provider.o leaf.o > linked.json
timeout 5s ./fixture.elf
sha256sum fixture.elf > original.sha
refuse 'output already exists' --provider provider.o --expected reviewed.json --rust-lld "$RUST_LLD" \
    "$@" --output fixture.elf start.o provider.o leaf.o
sha256sum -c original.sha
refuse 'missing or competing __addtf3 provider' --provider start.o start.o leaf.o
refuse 'unresolved symbols: helper' --provider provider.o start.o provider.o
cp provider.o alternate.o
# The normal linker silently pulled no member from this extra weak-provider
# archive. Hashing or tracing only the selected linked result is not enough:
# our isolated link admits audited native objects only, never an archive.
ar crs alternate.a alternate.o
if [ -n "${MUSL_LOADER:-}" ]; then
    "$MUSL_LOADER" --library-path "$MUSL_LIBDIR" "$RUST_LLD" -flavor gnu \
        -nostdlib -static --no-undefined --gc-sections -e _start \
        start.o provider.o leaf.o alternate.a -o permissive.elf
else
    "$RUST_LLD" -flavor gnu -nostdlib -static --no-undefined --gc-sections -e _start \
        start.o provider.o leaf.o alternate.a -o permissive.elf
fi
timeout 5s ./permissive.elf
refuse 'not little-endian ELF64' --provider provider.o start.o provider.o leaf.o alternate.a
refuse 'missing or competing __addtf3 provider' --provider provider.o start.o provider.o leaf.o alternate.o
if [ -n "${LLVM_ARCHIVE:-}" ]; then
    printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$LLVM_ARCHIVE" | sha256sum -c -
    member=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.11.rcgu.o
    ar p "$LLVM_ARCHIVE" "$member" > llvm-public.o
    refuse 'missing or competing __addtf3 provider' --provider provider.o start.o provider.o leaf.o llvm-public.o
fi
sed 's/mov value(%rip),%rax/call __addtf3/' leaf.S > recursion.S
cc -c recursion.S -o recursion.o
refuse 'recursive executable relocation through' --provider provider.o start.o provider.o recursion.o
sed 's/quad 42/quad 43/' leaf.S > changed.S
cc -c changed.S -o leaf.o
refuse 'exact object or relocation inventory mismatch' --provider provider.o \
    --expected reviewed.json --rust-lld "$RUST_LLD" "$@" --output refused.elf start.o provider.o leaf.o
test ! -e refused.elf
echo 'Native ELF provenance fixture and rejection controls passed'
