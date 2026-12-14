#!/bin/sh
# Link the real original Rust operators to the previously qualified Forge
# provider only. The independent integer vectors provide the oracle.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
[ "$#" -eq 7 ] || { echo 'usage: run-original-rint-arithmetic.sh WITNESS_DIR FORGE_PROVIDER ADD_VECTORS SUB_VECTORS PINNED_LLVM_REFERENCE RUST_LLD NEW_OUT' >&2; exit 2; }
primitive=$(realpath "$1")
provider=$(realpath "$2")
av=$(realpath "$3")
sv=$(realpath "$4")
ref=$(realpath "$5")
lld=$(realpath "$6")
out=$7
printf '%s  %s\n' \
    955071ca53c914c19b089a425038f5178eb9f4da83902adb98b7f94840bb942a "$av" \
    64e95b6000bd6037c7110e6611fd8bb99cdd94ebaee1cc34630bbf4021ccd547 "$sv" \
    dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" \
    23cd798387c30c1ad143a257b835b9e727e1c8c6e0b8bf4abdb98279f47ef6e4 "$provider" \
    45f8eccee9bba1ed7e7abda5a27b6b1c0689676313b639711a7762bdcddef2fc "$primitive/add-12.o" \
    579584d13f2024f63c21e69124b19a87abd52c7de9f8254a5bcbef2e464a3d43 "$primitive/sub-12.o" | sha256sum -c -
defs() { nm -g --defined-only "$@" | awk '$2 ~ /^[TW]$/ {print $3}' | LC_ALL=C sort; }
test "$(defs "$provider")" = "$(printf '__addtf3\n__subtf3')"
test -z "$(nm -u "$provider")"
mkdir "$out"; cd "$out"
base=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu
for op in add sub; do
    mkdir "$op"; (
        cd "$op"
        case "$op" in
            add) vectors=$av; root=__addtf3; ref_unit=11
                 actual=_RNvXsd_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB5_3Add3addCs2aF6zGDbjex_17compiler_builtins ;;
            sub) vectors=$sv; root=__subtf3; ref_unit=10
                 actual=_RNvXs1f_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_3Sub3subCs2aF6zGDbjex_17compiler_builtins ;;
        esac
        wire=$primitive/$op-12.o
        test "$(defs "$wire")" = "$actual"
        test "$(nm -u "$wire" | awk '{print $NF}')" = "$root"
        test "$(objdump -r "$wire" | awk -v root="$root" '$2 == "R_X86_64_PLT32" && index($3, root)==1 {n++} END {print n+0}')" -eq 1
        ln -s "$vectors" vectors.bin
        cc -c "$src/start.S" -o start.o
        cc -c "$src/vdata.S" -o vdata.o
        cc -c -DTEST_TRACKED_QUAD "-D__addtf3=$actual" -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
            -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" -o driver.o
        link() { "$lld" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start start.o driver.o vdata.o "$@"; }
        if link "$provider" -o no-wire >no-wire.log 2>&1; then exit 90; fi
        grep -F "undefined symbol: $actual" no-wire.log
        if link "$wire" -o no-provider >no-provider.log 2>&1; then exit 91; fi
        grep -F "undefined symbol: $root" no-provider.log
        ar p "$ref" "$base.$ref_unit.rcgu.o" > llvm-root.o
        test "$(defs llvm-root.o | grep -xc "$root")" -eq 1
        checked_link() {
            if [ "$(defs "$@" | grep -xc "$root")" -ne 1 ]; then return 96; fi
            link --trace-symbol="$root" --trace-symbol="$actual" -Map=candidate.map "$@" -o candidate >candidate.trace
        }
        status=0
        checked_link "$wire" "$provider" llvm-root.o || status=$?
        test "$status" -eq 96
        test ! -e candidate
        checked_link "$wire" "$provider"
        grep -F "$wire: definition of $actual" candidate.trace
        grep -F "$provider: definition of $root" candidate.trace
        test "$(grep -c "definition of $root$" candidate.trace)" -eq 1
        if grep -Fq "$ref" candidate.map || grep -Fq "llvm-root.o" candidate.map; then exit 92; fi
        test -z "$(nm -u candidate)"
        readelf -lW candidate >candidate.phdrs
        if grep -Eq 'INTERP|DYNAMIC' candidate.phdrs; then exit 93; fi
        objdump -d candidate >candidate.dis
        if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' candidate.dis; then exit 94; fi
        timeout 15s ./candidate
        sha256sum "$wire" candidate
        echo "$op: original tracked operator passed 108,143 independent binary128 vectors"
    )
done
