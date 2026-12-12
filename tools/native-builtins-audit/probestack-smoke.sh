#!/bin/sh
# Independent pinned rustc integrated-assembler fixture. No LLVM rlib is read.
set -eu
audit=$(realpath "${1:?pass the built forge-native-audit executable}")
rustc=${RUSTC:-rustc}
"$rustc" -vV | grep -Fx 'commit-hash: 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494'
src=$("$rustc" --print sysroot)/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/probestack.rs
printf '%s  %s\n' 0ee11ae0cce89f3727341bb825e235736a4f666c5f04c9ac5303ba2f30fa460b "$src" | sha256sum -c -
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
cd "$tmp"
sym=_RNvCs6aSJSQt6MQz_7___rustc17___rust_probestack
{
    printf '.section .text.%s,"ax",@progbits\n.globl %s\n.hidden %s\n.type %s,@function\n.balign 4\n%s:\n' "$sym" "$sym" "$sym" "$sym" "$sym"
    printf '.intel_syntax noprefix\n'
    sed -n '61,106p' "$src"
    printf 'ret\n.cfi_endproc\n.att_syntax prefix\n.size %s, .-%s\n' "$sym" "$sym"
} > pinned.s
cat > stub.rs <<'RS'
#![no_std]
#![allow(bad_asm_style)]
core::arch::global_asm!(include_str!("stub.s"), options(att_syntax, raw));
RS
cat > root.s <<'ASM'
.text
.globl root
.type root,@function
root:
  ret
.size root, .-root
ASM
as --64 root.s -o root.o
assemble() {
    "$rustc" --target x86_64-unknown-none --crate-name forge_asm --crate-type lib \
        --emit=obj -Ccodegen-units=1 -Cdebuginfo=0 stub.rs -o "$1.o"
    ar crs "$1.a" root.o "$1.o"
}
reject() {
    if "$audit" "$1.a" --pinned-nov9-probestack root > "$1.log" 2>&1; then
        echo "unexpected acceptance: $1" >&2
        exit 1
    fi
    grep -F "$2" "$1.log"
}
cp pinned.s stub.s
assemble positive
"$audit" positive.a --pinned-nov9-probestack root
ar crs missing.a root.o
"$audit" missing.a root
reject missing "unresolved $sym"
# Non-control-flow byte substitution: preserve the ELF structure and body length.
sed 's/mov    r11, rax/mov    r11, rcx/' pinned.s > stub.s
assemble body
reject body 'pinned probestack text bytes or range differ'
"$audit" body.a root
# Alias into the same section, so no extra executable bytes obscure the test.
cp pinned.s stub.s
printf '.globl extra\n.set extra,%s\n' "$sym" >> stub.s
assemble extra
reject extra 'unexpected pinned probestack member symbol extra'
# Keep body and FDE bytes unchanged but add a text relocation.
cp pinned.s stub.s
printf '.reloc %s, R_X86_64_PC32, %s\n' "$sym" "$sym" >> stub.s
assemble relocation
reject relocation 'only the FDE may have a relocation'
sed 's/\.cfi_offset rbp, -16/.cfi_offset rbp, -24/' pinned.s > stub.s
assemble frame
reject frame 'pinned probestack CIE/FDE bytes differ'
# Keep the one exact FDE and PC32 relocation, but target the ELF null symbol.
cp positive.o wrong-target.o
rel_off=$(readelf -SW wrong-target.o | awk '{for (i=1; i<=NF; i++) if ($i==".rela.eh_frame") print $(i+3)}')
test -n "$rel_off"
printf '\000\000\000\000' | dd of=wrong-target.o bs=1 seek=$((0x$rel_off + 12)) conv=notrunc 2>/dev/null
ar crs wrong-target.a root.o wrong-target.o
reject wrong-target 'pinned FDE relocation does not target the exact executable section'
