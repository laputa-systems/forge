#!/bin/sh
set -eu
cd "$(dirname "$0")"
r=${RUSTC:?set RUSTC to the matching absolute rustc path}
p=$1
sha256sum "$p"
export FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1
set -- --edition=2024 --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static -Cno-redzone=y -Cembed-bitcode=no -Clto=off "--emit=obj" "-Zcodegen-backend=$p"
for case in cast arithmetic vector sret indirect rust-abi rust-callee c-unwind integer; do
    if FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=1 "$r" "$@" "$case.rs" -o "$case.wire-negative.o" > "$case.wire-negative.log" 2>&1; then exit 94; fi
    test ! -e "$case.wire-negative.o"
    case "$case" in
        rust-abi|rust-callee|c-unwind) grep -F 'f128 transport requires the proven extern C ABI' "$case.wire-negative.log" ;;
        *) grep -E 'Forge scalar f128 audit refused|requires the `sse` target feature' "$case.wire-negative.log" ;;
    esac
done
if "$r" "$@" identity.rs -o identity.wire-off.o > identity.wire-off.log 2>&1; then exit 95; fi
test ! -e identity.wire-off.o
grep -F 'supports integer ABI' identity.wire-off.log
if FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=0 "$r" "$@" identity.rs -o identity.wire-zero.o > identity.wire-zero.log 2>&1; then exit 98; fi
test ! -e identity.wire-zero.o
grep -F "supports integer ABI" identity.wire-zero.log
"$r" "$@" integer.rs -o integer.wire-off.o 2>integer.wire-off.log
cmp integer.normal.o integer.wire-off.o
echo 'nine opt-in refusals without object; default f128 refusal unchanged; default integer object byte-identical'
