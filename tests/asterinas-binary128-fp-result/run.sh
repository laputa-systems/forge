#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Exact OSDK compiler_builtins LLVM archive; never relabel a stock rlib.
set -eu
export LC_ALL=C
[ "$#" -eq 3 ] || { echo "usage: $0 EXACT_RLIB BUNDLE_RUST_LLD EMPTY_OUTPUT_PATH" >&2; exit 2; }
a=$(realpath "$1")
lld=$(realpath "$2")
w=$3
script=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
sha() { sha256sum "$1" | awk '{print $1}'; }
[ "$(sha "$a")" = dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a ]
[ "$(sha "$lld")" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
mkdir "$w"
cd "$w"
base=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu
ar x "$a" "$base.02.rcgu.o" "$base.07.rcgu.o"
fma=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic3fma9fma_roundC4f128EBa_
sqrt=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic4sqrt10sqrt_roundC4f128EBa_

check_root() {
    root=$1; member=$2; symbol=$3
    readelf --debug-dump=info "$member" >"$root.dwarf"
    awk '
        !found && /DW_AT_name.*: FpResult<f128>$/ {found=1; next}
        found && /^ *<[0-9]+><[^>]+>: Abbrev Number: 0$/ {exit}
        found && /DW_AT_(byte_size|alignment|data_member_location)/ {print $NF}
        found && /DW_AT_name.*: (val|status)$/ {print $NF}
    ' "$root.dwarf" >"$root.layout"
    printf '%s\n' 32 16 val 16 0 status 1 16 | cmp - "$root.layout"
    objdump -drw -Mintel -j ".text.$symbol" "$member" >"$root.asm"
    ! grep -Eq '\b[xyz]mm[0-9]+\b' "$root.asm"
    awk '/R_X86_64/ {
        for (i=1; i<=NF; i++) if ($i ~ /^R_X86_64_/) {
            if ($i == "R_X86_64_32S" && $(i+1) ~ /^\.rodata\./) data++
            else if ($i == "R_X86_64_PLT32") call++
            else bad++
        }
    } END {if (bad) exit 2; print data, call}' "$root.asm" >"$root.reloc-counts"
}
check_root fma "$base.02.rcgu.o" "$fma"
check_root sqrt "$base.07.rcgu.o" "$sqrt"
printf '33 94\n' | cmp - fma.reloc-counts
printf '31 69\n' | cmp - sqrt.reloc-counts

run() {
    name=$1; expected=$2
    if [ "$name" = correct ]; then
        as --64 "$script/oracle.S" -o "$name.o"
    else
        as --64 --defsym "$name=1" "$script/oracle.S" -o "$name.o"
    fi
    # A musl host executes the pinned ELF directly. On a developer Linux
    # host an absolute loader/library adapter may exec the SAME ELF.
    "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu --gc-sections --no-undefined -static \
        --defsym "FpFma=$fma" --defsym "FpSqrt=$sqrt" -e _start \
        -Map="$name.map" -o "$name.elf" "$name.o" "$a"
    grep -F "($base.02.rcgu.o):(.text.$fma)" "$name.map" >/dev/null
    grep -F "($base.07.rcgu.o):(.text.$sqrt)" "$name.map" >/dev/null
    rc=0
    "./$name.elf" || rc=$?
    [ "$rc" = "$expected" ] ||
        { echo "$name: expected $expected, got $rc" >&2; exit 1; }
    printf '%s:%s\n' "$name" "$rc"
}
run correct 0
run PACK_FMA 24
run PACK_STATUS 26
run MISALIGN 21
sha256sum correct.elf
