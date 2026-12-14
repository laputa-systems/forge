#!/bin/sh
# Reference only by default. Three candidate objects run without LLVM.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
archive=${ARCHIVE:?set absolute pinned rustc LLVM-built archive}
lld=${RUST_LLD:?set absolute pinned rust-lld}
case "$archive:$lld" in /*:/*) ;; *) exit 92;; esac
case "$#" in 0|3) ;; *) exit 92;; esac
for arg; do case "$arg" in /*) ;; *) exit 92;; esac; done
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
PYTHONDONTWRITEBYTECODE=1 python3 "$src/powi-vectors.py" vectors.bin
printf '%s  %s\n' 914a7236cf76b6e5b04439536ef7a2122b514c27cc4101ac89be756a41cec9de vectors.bin | sha256sum -c -
cc -c "$src/start.S" -o start.o
cc -c "$src/vdata.S" -o vdata.o
cc -c -DTEST_POWI -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
    -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" -o driver.o
test "$(nm -u driver.o | awk '{print $NF}')" = "$(printf '__powitf2\nvectors_begin\nvectors_end')"
link() {
    if [ -n "${MUSL_LOADER:-}" ]; then
        set -- "$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "$lld" "$@"
    else
        set -- "$lld" "$@"
    fi
    "$@" # common linker flags are supplied by link_probe
}
link_probe() {
    link -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start \
        --trace-symbol=__powitf2 --trace-symbol=__multf3 --trace-symbol=__divtf3 start.o driver.o vdata.o "$@"
}
if link_probe -o absent > absent.log 2>&1; then exit 93; fi
test ! -e absent
grep -F 'undefined symbol: __powitf2' absent.log
case "$#" in
    0)
        link_probe "$archive" -Map image.map -o image > image.trace
        grep -E 'cgu\.13\.rcgu\.o\): definition of __powitf2$' image.trace
        grep -E 'cgu\.01\.rcgu\.o\): definition of __multf3$' image.trace
        grep -E 'cgu\.06\.rcgu\.o\): definition of __divtf3$' image.trace
        ;;
    3)
        test "$(nm -g --defined-only "$1" | awk '{print $NF}')" = __powitf2
        test "$(nm -u "$1" | awk '{print $NF}')" = "$(printf '__divtf3\n__multf3')"
        test "$(nm -g --defined-only "$2" | awk '{print $NF}')" = __multf3
        test "$(nm -g --defined-only "$3" | awk '{print $NF}')" = __divtf3
        test -z "$(nm -u "$2")"
        test -z "$(nm -u "$3")"
        for candidate; do
            readelf -hW "$candidate" > candidate.header
            grep -Eq 'Type:.*REL ' candidate.header
            grep -Fq 'Advanced Micro Devices X86-64' candidate.header
        done
        for member_symbol in '13 __powitf2' '01 __multf3' '06 __divtf3'; do
            member_no=${member_symbol%% *}; symbol=${member_symbol#* }
            ar p "$archive" "compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.$member_no.rcgu.o" > competitor.o
            test "$(nm -g --defined-only competitor.o | awk -v n="$symbol" '$NF == n { print $2 }')" = W
            check_provider_count() {
                nm -g --defined-only "$@" | awk -v n="$symbol" '$NF == n { c++ } END { exit c != 1 }'
            }
            check_provider_count "$@"
            if check_provider_count "$@" competitor.o; then exit 96; fi
            echo "competing pinned LLVM $symbol refused before candidate link"
        done
        if link_probe "$1" "$3" -o no-mul > no-mul.log 2>&1; then exit 93; fi
        if link_probe "$1" "$2" -o no-div > no-div.log 2>&1; then exit 93; fi
        grep -F 'undefined symbol: __multf3' no-mul.log
        grep -F 'undefined symbol: __divtf3' no-div.log
        link_probe "$@" -Map image.map -o image > image.trace
        grep -Fx "$1: definition of __powitf2" image.trace
        grep -Fx "$2: definition of __multf3" image.trace
        grep -Fx "$3: definition of __divtf3" image.trace
        ;;
esac
test -z "$(nm -u image)"
readelf -lW image > image.phdrs
if grep -Eq 'INTERP|DYNAMIC' image.phdrs; then exit 94; fi
objdump -d image > image.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' image.dis; then exit 95; fi
pow=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3pow3powC4f128EB6_
objdump -d --disassemble="$pow" image > pow.dis
mul_assign=_RNvXs6J_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_9MulAssign10mul_assignCs2aF6zGDbjex_17compiler_builtins
divide=_RNvXs3T_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_3Div3divCs2aF6zGDbjex_17compiler_builtins
test "$(grep -Ec "call.*<$mul_assign>" pow.dis)" -eq 2
test "$(grep -Ec "(call|jmp).*<$divide>" pow.dis)" -eq 1
objdump -d --disassemble="$mul_assign" image > mul.dis
objdump -d --disassemble="$divide" image > div.dis
grep -E '(call|jmp).*<__multf3>' mul.dis
grep -E '(call|jmp).*<__divtf3>' div.dis
timeout 15s ./image
sha256sum image
echo '44,560 staged integer binary128 power cases passed'
