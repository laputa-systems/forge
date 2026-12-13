#!/bin/sh
# Pinned ELF archive test; run with the Nov 9 rustc and an absolute Forge plugin.
set -eu
plugin=$(realpath "${1:?pass the Forge codegen plugin}")
rustc=${RUSTC:-rustc}
export FORGE_EXPERIMENTAL_X86_NONE=1
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
cd "$tmp"

cat >layout.ld <<'LDS'
ENTRY(_start)
PHDRS { all PT_LOAD FLAGS(5); note PT_NOTE FLAGS(4); }
SECTIONS {
    . = 0x10000;
    .text : { *(.text .text.*) } :all
    .note.Xen : { KEEP(*(.note.Xen)) } :all :note
}
LDS
cat >note.s <<'ASM'
.pushsection .note.Xen,"a",@note
.p2align 2
.long 4, 4, 18
.asciz "Xen"
.long selected
.popsection
ASM
cat >mixed.rs <<'RS'
#![no_std]
core::arch::global_asm!(include_str!("note.s"), options(att_syntax, raw));
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn selected() -> usize { 19 }
RS
cat >asm_only.rs <<'RS'
#![no_std]
core::arch::global_asm!(include_str!("note.s"), r#"
    .text
    .globl selected
    .type selected,@function
selected:
    mov $19,%eax
    ret
    .size selected,.-selected
"#, options(att_syntax, raw));
RS
cat >main.rs <<'RS'
#![no_std]
#![no_main]
#[cfg(not(unselected))]
extern crate dep;
#[cfg(not(unselected))]
unsafe extern "C" { fn selected() -> usize; }
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    #[cfg(not(unselected))]
    unsafe { let _ = selected(); }
    loop { core::hint::spin_loop(); }
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! { loop { core::hint::spin_loop(); } }
RS
native() {
    "$rustc" --edition 2024 --target x86_64-unknown-none -Cpanic=abort \
        -Crelocation-model=static -Ccodegen-units=1 "$@"
}
note_count() {
    { readelf -n "$1" || :; } | grep -Ec '^ +Xen +0x00000004.*\(0x00000012\)' || :
}
build() {
    variant=$1; backend=$2; shift 2
    mkdir -p "$backend/$variant"
    out=$backend/$variant
    if [ "$backend" = forge ]; then
        # Ensure an optimized library that could otherwise write a Forge LTO
        # sidecar stays native, and that a stale sidecar does not survive.
        printf 'stale\n' >"$out/libdep.forge-lto"
        FORGE_LTO=1 native "$@" -Copt-level=1 --crate-type rlib --crate-name dep "$variant.rs" -o "$out/libdep.rlib"
    else
        native "$@" --crate-type rlib --crate-name dep "$variant.rs" -o "$out/libdep.rlib"
    fi
    test "$(ar t "$out/libdep.rlib" | grep -c '\.rcgu\.o$')" -eq 1
    if ar t "$out/libdep.rlib" | grep -q '\.asm\.o$'; then
        echo "unexpected split assembly sidecar: $out" >&2; return 1
    fi
    if [ "$backend" = forge ]; then
        test ! -e "$out/libdep.forge-lto"
    fi
    for which in selected unselected; do (
        if [ "$which" = unselected ]; then
            set -- "$@" --cfg unselected "-Clink-arg=$PWD/$out/libdep.rlib"
        else
            set -- "$@" --extern "dep=$out/libdep.rlib"
        fi
        native "$@" --crate-name repro main.rs \
            -Clink-arg=-Tlayout.ld "-Clink-arg=--why-extract=$out/$which.trace" -o "$out/$which.elf"
        if [ "$which" = selected ]; then
            test "$(note_count "$out/$which.elf")" -eq 1
            readelf -lW "$out/$which.elf" | grep -q '^  NOTE '
            test "$(readelf -sW "$out/$which.elf" | awk '$4 == "FUNC" && $7 != "UND" && $8 == "selected" {n++} END {print n+0}')" -eq 1
            grep -q 'libdep.rlib(.*\.rcgu\.o).*selected$' "$out/$which.trace"
        else
            test "$(note_count "$out/$which.elf")" -eq 0
            if grep -q 'libdep.rlib(' "$out/$which.trace"; then
                echo "unexpected lazy member extraction: $out" >&2; return 1
            fi
        fi
    ); done
    printf '%s: one selected note/function; unreferenced archive stays lazy\n' "$out"
}
for variant in mixed asm_only; do
    build "$variant" llvm
    build "$variant" forge "-Zcodegen-backend=$plugin"
done
