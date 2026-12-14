#!/bin/sh
set -eu
cd "$(dirname "$0")"
r=${RUSTC:?set RUSTC to the matching absolute rustc path}
l=${RUST_LLD:?set RUST_LLD to the matching absolute rust-lld path}
test "$("$r" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
plugin=${1-}
abi=${2-C}
case "$abi" in C|Rust) ;; *) exit 95;; esac
sed -e 's/OWN/a/g;s/PEER/b/g' -e "s/extern \"C\"/extern \"$abi\"/g" mixed.rs.in > mixed-a.rs
sed -e 's/OWN/b/g;s/PEER/a/g' -e "s/extern \"C\"/extern \"$abi\"/g" mixed.rs.in > mixed-b.rs
set -- --edition=2024 --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static -Cno-redzone=y -Cembed-bitcode=no -Clto=off --emit=obj
"$r" "$@" mixed-a.rs -o mixed-a.o
if [ -n "$plugin" ]; then
    sha256sum "$plugin"
    FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=1 "$r" "$@" "-Zcodegen-backend=$plugin" mixed-b.rs -o mixed-b.o
else
    "$r" "$@" mixed-b.rs -o mixed-b.o
fi
cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float mixed-main.c -o mixed-main.o
cc -c mixed-limbs.S -o mixed-limbs.o
cc -c mixed-start.S -o mixed-start.o
"$l" -flavor gnu -nostdlib -static --no-undefined -e _start mixed-start.o mixed-main.o mixed-limbs.o mixed-a.o mixed-b.o -o mixed-abi.bin
test -z "$(nm -u mixed-abi.bin)"
if readelf -lW mixed-abi.bin | grep -q INTERP; then exit 96; fi
if objdump -d mixed-abi.bin | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 97; fi
timeout 12s ./mixed-abi.bin
sha256sum mixed-abi.bin
echo '324 wire checks (9 raw patterns × 18 result checks × 2 directions), no linked helper/archive/libc'
