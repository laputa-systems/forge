#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" -eq 3 ] || [ "$#" -eq 4 ] || { echo "usage: $0 PINNED_ARCHIVE RUST_LLD NEW_OUTPUT [trunc|ceil|floor|rint]" >&2; exit 2; }
a=$(realpath "$1"); lld=$(realpath "$2"); w=$3
source=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
hash() { sha256sum "$1" | awk '{print $1}'; }
[ "$(hash "$a")" = dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a ]
[ "$(hash "$lld")" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
mkdir "$w"; cd "$w"
mode=${4:-trunc}
case "$mode" in
    trunc) fn=5trunc12trunc_status; entry=04; body=06; flavor=TRUNC ;;
    ceil)  fn=4ceil11ceil_status; entry=07; body=08; flavor=CEIL ;;
    floor) fn=5floor12floor_status; entry=01; body=05; flavor=FLOOR ;;
    rint)  fn=4rint11rint_status; entry=13; body=13; flavor=RINT ;;
    *) exit 2 ;;
esac
public=${mode}f128
ref=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic${fn}C4f128EBa_
provider=$a
status=$ref
base=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu
ar x "$a" "$base.$body.rcgu.o"
readelf --debug-dump=info "$base.$body.rcgu.o" | awk '
    !found && /DW_AT_name.*: FpResult<f128>$/ {found=1; next}
    found && /^ *<[0-9]+><[^>]+>: Abbrev Number: 0$/ {exit}
    found && /DW_AT_(byte_size|alignment|data_member_location)/ {print $NF}
    found && /DW_AT_name.*: (val|status)$/ {print $NF}
' > status.layout
printf '%s\n' 32 16 val 16 0 status 1 16 | cmp - status.layout
if [ -n "${FORGE_OBJECT-}" ]; then
    provider=$(realpath "$FORGE_OBJECT")
    [ "$(hash "$provider")" = "${FORGE_OBJECT_SHA256:?}" ]
    status=${FORGE_TRUNC_STATUS:?}
fi
run() {
    name=$1; want=$2; shift 2
    cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "-D$flavor" "$@" "$source/probe.c" -o "$name-c.o"
    if [ "$name" = swapped ]; then set -- --defsym SWAP_LIMBS=1; else set --; fi
    if [ "$flavor" != TRUNC ]; then set -- "$@" --defsym "$flavor=1"; fi
    as --64 "$@" "$source/probe.S" -o "$name-s.o"
    "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu -static --no-undefined --gc-sections -e _start \
        --defsym "TruncStatus=$status" -Map="$name.map" "$name-c.o" "$name-s.o" "$provider" -o "$name.bin"
    [ -z "$(nm -u "$name.bin")" ]
    if [ -z "${FORGE_OBJECT-}" ]; then
        grep -F "cgu.$entry.rcgu.o):(.text.$public)" "$name.map" >/dev/null
        grep -F "cgu.$body.rcgu.o):(.text.$ref)" "$name.map" >/dev/null
        if [ "$mode" = rint ]; then
            grep -F 'cgu.06.rcgu.o):(.text.roundevenf128)' "$name.map" >/dev/null
        fi
    else
        grep -F "$provider" "$name.map" >/dev/null
        if grep -F "$a" "$name.map"; then exit 29; fi
    fi
    if readelf -lW "$name.bin" | grep -F INTERP; then exit 27; fi
    if objdump -d "$name.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 28; fi
    rc=0; timeout 8s "./$name.bin" || rc=$?
    [ "$rc" -eq "$want" ] || { printf '%s expected %s got %s\n' "$name" "$want" "$rc"; exit 1; }
    printf '%s:%s\n' "$name" "$rc"
}
run correct 0
run wrong-status 24 -DPACK_STATUS
run swapped 23
if [ "$mode" = rint ]; then run wrong-tie 23 -DWRONG_TIE; fi
if "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu -static --no-undefined --gc-sections -e _start \
    --defsym "TruncStatus=$status" correct-c.o correct-s.o -o missing.bin >missing.log 2>&1; then exit 30; fi
grep -F "undefined symbol: $public" missing.log
sha256sum correct.bin
if [ "$mode" = rint ]; then
    echo '395,220 binary128 cases through rintf128, roundevenf128 and the hidden status root'
else
    echo '393,216 raw binary128 encodings through public and exact hidden-sret roots; no padding assumption'
fi
