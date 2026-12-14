#!/usr/bin/env bash
set -euo pipefail
pow=${1:?absolute Pow witness directory}
div=${2:?absolute original Div and primitive witness directory}
assign=${3:?absolute original MulAssign object}
mul=${4:?absolute pinned isolated Mul provider}
vectors=${5:?absolute pinned Pow vectors}
archive=${ARCHIVE:?absolute pinned LLVM negative-control archive}
lld=${RUST_LLD:?absolute pinned rust-lld}
case "$pow:$div:$assign:$mul:$vectors:$archive:$lld" in /*:/*:/*:/*:/*:/*:/*) ;; *) exit 92;; esac
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" \
  914a7236cf76b6e5b04439536ef7a2122b514c27cc4101ac89be756a41cec9de "$vectors" \
  dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" \
  2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$mul" \
  cd40429c8f78d1e6ae8f29096c4951f17fe15bafea226f530b0cd4e0860957a1 "$assign" | sha256sum -c -
printf '%s  %s\n' \
  6ec31d7599495dfd92148bb443159ebde98b945372d550e886433db306c7e27e "$pow/pow-01.o" \
  c2165e7c913fbd6e2663e3e0eea8261b0656f61c8eb3bf1da212a8254d60ef63 "$pow/pow-02.o" \
  85f2995f79f00287240024b4f70793c697576fc0d907cd5fed8c4a3bb6b4ef88 "$pow/pow-13.o" \
  301e7b98e1239f10eaae11f5445d72fdeb72bf78b76d2df15696fcaf2eb5b82f "$pow/pow-15.o" \
  e461100a9495f2fc60a0ebb9f1c5a37e906faa545f5bf45b4355d2c0eb5fbca9 "$div/primitive-12.o" | sha256sum -c -
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
cd "$w"
ln -s "$vectors" vectors.bin
shopt -s failglob
pows=("$pow"/pow-*.o)
divs=("$div"/div-*.o)
test "${#pows[@]}" -eq 4
test "${#divs[@]}" -eq 12
cc -c "$src/start.S" -o start.o
cc -c "$src/vdata.S" -o vdata.o
cc -c -DTEST_POWI -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
   -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" -o driver.o
link() {
    "$lld" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start \
        --trace-symbol=__powitf2 --trace-symbol=__multf3 --trace-symbol=__divtf3 start.o driver.o vdata.o "$@"
}
if link -o absent > absent.log 2>&1; then exit 94; fi
test ! -e absent
grep -F 'undefined symbol: __powitf2' absent.log
args=("${pows[@]}" "${divs[@]}" "$div/primitive-12.o" "$assign" "$mul")
for pair in '13 __powitf2' '01 __multf3' '06 __divtf3'; do
    no=${pair%% *}; sym=${pair#* }
    ar p "$archive" "compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.$no.rcgu.o" > competing.o
    test "$(nm -g --defined-only competing.o | awk -v n="$sym" '$NF==n {print $2}')" = W
    test "$(nm -g --defined-only "${args[@]}" | awk -v n="$sym" '$NF==n {++c} END{print c+0}')" -eq 1
    test "$(nm -g --defined-only "${args[@]}" competing.o | awk -v n="$sym" '$NF==n {++c} END{print c+0}')" -eq 2
done
if link "${args[@]:0:${#args[@]}-1}" -o no-mul > no-mul.log 2>&1; then exit 95; fi
grep -F 'undefined symbol: __multf3' no-mul.log
without_div=("${pows[@]}" "$div/primitive-12.o" "$assign" "$mul")
if link "${without_div[@]}" -o no-div > no-div.log 2>&1; then exit 96; fi
grep -F 'undefined symbol: __divtf3' no-div.log
link "${args[@]}" -Map image.map -o image > image.trace
grep -Fx "$pow/pow-13.o: definition of __powitf2" image.trace
grep -Fx "$mul: definition of __multf3" image.trace
grep -Fx "$div/div-06.o: definition of __divtf3" image.trace
test -z "$(nm -u image)"
readelf -lW image > image.phdrs
! grep -Eq 'INTERP|DYNAMIC' image.phdrs
objdump -d image > image.dis
! grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' image.dis
powworker=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3pow3powC4f128EB6_
mul_assign=_RNvXs6J_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_9MulAssign10mul_assignCs2aF6zGDbjex_17compiler_builtins
divide=_RNvXs3T_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_3Div3divCs2aF6zGDbjex_17compiler_builtins
objdump -d --disassemble="$powworker" image > pow.dis
test "$(grep -Ec "call.*<$mul_assign>" pow.dis)" -eq 2
test "$(grep -Ec "(call|jmp).*<$divide>" pow.dis)" -eq 1
objdump -d --disassemble="$mul_assign" image | grep -E '(call|jmp).*<__multf3>'
objdump -d --disassemble="$divide" image | grep -E '(call|jmp).*<__divtf3>'
timeout 15s ./image
sha256sum image
echo '44,560 original native Pow cases passed with no LLVM provider'
