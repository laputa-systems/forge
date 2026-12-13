#!/bin/sh
# Exact pinned stock LLVM independently; optional Forge provider never uses LLVM at link.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
archive=${ARCHIVE:?set exact pinned compiler_builtins archive}
lld=${RUST_LLD:?set exact pinned rust-lld}
provider=${1:-}
quartet=${I128_DIV_QUARTET:-0}
case "$quartet" in 0|1) ;; *) exit 92;; esac
items="01:__divti3 15:__modti3 09:__udivti3"
exports=$(printf '__divti3\n__modti3\n__udivti3')
if [ "$quartet" = 1 ]; then
    items="$items 15:__umodti3"
    exports=$(printf '%s\n__umodti3' "$exports")
fi
case "$archive:$lld:$provider" in /*:/*:|/*:/*:/*) ;; *) exit 92;; esac
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" | sha256sum -c -
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
if [ -n "${KEEP_PROOF:-}" ]; then
    case "$KEEP_PROOF" in /*) ;; *) exit 92;; esac
    out=$KEEP_PROOF
    mkdir -m 700 -- "$out"
else
    out=$(mktemp -d)
    trap 'rm -rf -- "$out"' EXIT
fi
cd "$out"
python3 "$src/i128-div-vectors.py" .
sha256sum -c <<'SHA'
eba5126beb7eefae95d47ee4a8638d649e1aec3ced0daf75945175f761947fa7  __divti3.bin
c0591dd14ffbe21deacf1578467834806fb3de51e4700ea77d774ba0936422cf  __modti3.bin
fbe280e6cd67dddc499031f831e04fec179702689f9853ecea24118620e1864c  __udivti3.bin
604137b15a6810422194b533aa8c3bcafa5a11e60523daa26f19f9410276cff5  u128-remainder.bin
SHA
link() {
    if [ -n "${MUSL_LOADER:-}" ]; then
        set -- "$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "$lld" "$@"
    else
        set -- "$lld" "$@"
    fi
    "$@"
}
probe() {
    link -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start \
        "--trace-symbol=$root" -Map image.map start.o driver.o vdata.o "$@"
}
if [ -n "$provider" ]; then
    test -z "$(nm -u "$provider")"
    test "$(nm -g --defined-only "$provider" | awk '{ print $NF }')" = "$exports"
    readelf -hW "$provider" > provider.header
    grep -Eq 'Type:.*REL ' provider.header
    grep -Fq 'Advanced Micro Devices X86-64' provider.header
fi
pair=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins3int19specialized_div_rem12u128_div_rem
arch_helper=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins3int19specialized_div_rem19u128_by_u64_div_remB5_
cc -c "$src/start.S"
for item in $items; do
    cgu=${item%%:*}; root=${item#*:}
    case "$root" in
        __umodti3) ln -sf u128-remainder.bin vectors.bin;;
        *) ln -sf "$root.bin" vectors.bin;;
    esac
    cc -c "$src/vdata.S"
    cc -c "-D__addtf3=$root" -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c"
    test "$(nm -u driver.o | awk '{print $NF}')" = "$(printf '%s\nvectors_begin\nvectors_end' "$root")"
    if probe -o absent > absent.log 2>&1; then exit 93; fi
    test ! -e absent
    grep -F "undefined symbol: $root" absent.log
    if [ -z "$provider" ]; then
        probe "$archive" -o image > image.trace
        grep -E "cgu\.$cgu\.rcgu\.o\): definition of $root\$" image.trace
    else
        ar p "$archive" "compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.$cgu.rcgu.o" > competitor.o
        test "$(nm -g --defined-only competitor.o | awk -v root="$root" '$NF == root { print $2 }')" = W
        check_one() {
            nm -g --defined-only "$@" | awk -v root="$root" '$NF == root { n++ } END { exit n != 1 }'
        }
        check_one "$provider"
        if check_one "$provider" competitor.o; then exit 96; fi
        echo "competing pinned LLVM $root refused before candidate link"
        probe "$provider" -o image > image.trace
        grep -Fx "$provider: definition of $root" image.trace
        if [ "$root" = __umodti3 ]; then
            # The original C entry forwards directly to its source-owned Rust
            # remainder worker, which calls the checked division pair.
            readelf -sW "$provider" | awk '$NF=="__umodti3" && $4=="FUNC" && $5=="GLOBAL" && $6=="HIDDEN" && $7!="UND" && $3>0 {n++} END{exit n!=1}'
            rem=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins3int4udiv9___umodti3
            objdump -d --disassemble="$root" image | grep -qE "call.*<$rem>"
            objdump -d --disassemble="$rem" image | grep -qE "call.*<$pair>"
        fi
    fi
    test -z "$(nm -u image)"
    readelf -lW image > image.phdrs
    if grep -Eq 'INTERP|DYNAMIC' image.phdrs; then exit 94; fi
    objdump -d image > image.dis
    if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' image.dis; then exit 95; fi
    objdump -d --disassemble="$pair" image > pair.dis
    grep -qE "call.*<$arch_helper>" pair.dis
    objdump -d --disassemble="$arch_helper" image > helper.dis
    grep -E '[[:space:]]divq?[[:space:]]+%r' helper.dis
    timeout 10s ./image
    sha256sum image
    if [ -n "${KEEP_PROOF:-}" ]; then
        for file in image image.trace image.map helper.dis pair.dis; do mv "$file" "$root.$file"; done
    fi
done
echo '76,300 signed/unsigned integer cases per actual helper passed'
if [ -z "$provider" ]; then
    root=$pair
    cc -c -D__addtf3=pair_probe -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c"
    ln -sf __udivti3.bin vectors.bin
    cc -c "$src/vdata.S"
    cc -c "$src/i128-div-pair.S" -o pair.o
    probe pair.o "$archive" -o pair-quotient > pair-quotient.trace
    grep -E 'cgu\.08\.rcgu\.o\): definition of ' pair-quotient.trace
    timeout 10s ./pair-quotient
    cc -c -DSWAP_INPUT_LIMBS "$src/i128-div-pair.S" -o swapped.o
    probe swapped.o "$archive" -o swapped > swapped.trace
    status=0
    timeout 10s ./swapped > swapped.out 2>&1 || status=$?
    test "$status" -eq 10
    ln -sf u128-remainder.bin vectors.bin
    cc -c "$src/vdata.S"
    cc -c -DPAIR_RETURN_REM "$src/i128-div-pair.S" -o pair.o
    probe pair.o "$archive" -o pair-rem > pair-rem.trace
    timeout 10s ./pair-rem
    echo 'Pinned .08 local Rust pair passed 76,300 quotients and remainders, sret redzones/pointer; swapped limb control rejected'
fi
