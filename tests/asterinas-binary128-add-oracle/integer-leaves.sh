#!/bin/sh
# Prove the primitive integer lowering used by the quad-add closure.
# The diagnostic's exact FnAbi/Instance mapping is a separate gate.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
r=${RUSTC:?set RUSTC to the absolute pinned rustc}
l=${RUST_LLD:?set RUST_LLD to the absolute pinned rust-lld}
plugin=${1:?pass the absolute Forge plugin path}
test "$("$r" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cd "$out"
cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -mno-red-zone \
    -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/integer-leaves.c" -o driver.o
cc -c "$src/start.S" -o start.o

emit() {
    opt=$1
    shift
    FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 \
      "$r" --edition=2024 --crate-type=rlib --target=x86_64-unknown-none \
      "-Copt-level=$opt" -Cpanic=abort -Crelocation-model=static -Cno-redzone=y \
      -Cembed-bitcode=no -Clto=off --emit=obj "-Zcodegen-backend=$plugin" \
      "$src/integer-leaves.rs" -o leaves.o "$@"
}

audit() {
    # These leaves need no separate provider, local call, or indirect call.
    symbols=$(nm -u leaves.o) || return 70
    test -z "$symbols" || return 70
    objdump -d leaves.o > leaves.dis || return 70
    if grep -Eiq '[[:space:]](callq?|lcall|jmpq?)[[:space:]]+\*|[[:space:]](callq?|lcall)[[:space:]]|%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' leaves.dis; then
        echo "integer leaves used a call, indirect branch or forbidden register" >&2
        return 71
    fi
    readelf -rW leaves.o > leaves.relocs || return 70
    if grep -Eq "Relocation section '[.]rela?[.]text" leaves.relocs; then
        echo "integer leaf text has a relocation" >&2
        return 73
    fi
}

emit 0 --cfg negative_local_call
status=0
audit || status=$?
test "$status" = 71

for opt in 0 2; do
    emit "$opt"
    audit
    "$l" -flavor gnu -nostdlib -static --no-undefined -e _start start.o driver.o leaves.o -o probe
    test -z "$(nm -u probe)"
    readelf -lW probe > probe.phdrs
    if grep -q INTERP probe.phdrs; then exit 72; fi
    timeout 12s ./probe
    printf 'O%s: 529648 primitive checks (75664 vectors × 7), no helper calls or unresolved symbols\n' "$opt"
    sha256sum leaves.o probe
done
