#!/bin/sh
set -eu
cd "$(dirname "$0")"
r=${RUSTC:?set RUSTC to the matching absolute rustc path}
p=$1
sha256sum "$p"
export FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1
set -- --edition=2024 --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static -Cno-redzone=y -Cembed-bitcode=no -Clto=off "--emit=obj" "-Zcodegen-backend=$p"
for case in cast wide-to-int int-to-wide unrelated-bitcast heap-bitcast arithmetic vector sret indirect rust-sret rust-complex c-unwind integer; do
    if FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=1 "$r" "$@" "$case.rs" -o "$case.wire-negative.o" > "$case.wire-negative.log" 2>&1; then exit 94; fi
    test ! -e "$case.wire-negative.o"
    case "$case" in
        wide-to-int|int-to-wide) grep -F 'unsupported MIR assignment (no numeric cast' "$case.wire-negative.log" ;;
        unrelated-bitcast|heap-bitcast) grep -F 'non-direct scalar ABI slot' "$case.wire-negative.log" ;;
        c-unwind) grep -F 'f128 transport requires extern C or direct Rust with panic=abort' "$case.wire-negative.log" ;;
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
echo 'thirteen opt-in refusals without object; default f128 refusal unchanged; default integer object byte-identical'
# The stock pinned compiler can emit this Rust-ABI identity with unwind.
# The scratch branch just proved panic=abort, and must not publish it.
sed 's/extern "C" /extern "Rust" /' identity.rs > rust-panic-unwind.rs
"$r" --edition=2024 --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=unwind -Crelocation-model=static -Cno-redzone=y -Cembed-bitcode=no -Clto=off --emit=obj rust-panic-unwind.rs -o rust-panic-unwind.llvm.o 2>rust-panic-unwind.llvm.log
test -s rust-panic-unwind.llvm.o
if FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=1 "$r" "$@" -Cpanic=unwind rust-panic-unwind.rs -o rust-panic-unwind.refused.o >rust-panic-unwind.refused.log 2>&1; then exit 99; fi
test ! -e rust-panic-unwind.refused.o
grep -F 'f128 transport requires extern C or direct Rust with panic=abort' rust-panic-unwind.refused.log
echo 'Rust ABI panic=unwind: stock LLVM emits; Forge opt-in refuses without object'
