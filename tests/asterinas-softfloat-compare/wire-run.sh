set -eu
export LC_ALL=C
unset __FORGE_LLVM_CODEGEN
p=${1:?give absolute Forge plugin}
test "$(rustc -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_DUMP_MIR=1 \
    rustc --edition=2024 --crate-name compare_wire --crate-type=lib \
    --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static \
    "-Zcodegen-backend=$p" --emit=obj -o candidate.o wire.rs > candidate.log 2>&1 || {
    cat candidate.log >&2
    exit 1
}
test -z "$(nm -u candidate.o)"
objdump -d candidate.o > candidate.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' candidate.dis; then
    echo 'Comparison code used non-integer registers' >&2
    exit 1
fi
grep -F 'machine code of cmp32 (before register allocation)' candidate.log
grep -F 'machine code of cmp64 (before register allocation)' candidate.log
cc -O2 -fno-fast-math -no-pie wire.c candidate.o -o candidate.wire
./candidate.wire
