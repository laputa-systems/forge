#!/bin/sh
set -eu
cd "$(dirname "$0")"
a=${ARCHIVE:-/work/exact-builtins-native/resume-f16-llvm/libcompiler_builtins-ec5498c06180fc36.rlib}
r=${RUSTC:-/work/tc09/bin/rustc}
l=${RUST_LLD:-/work/tc09/lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld}
norm=_RNvXs1_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traitsC4f128NtB5_5Float9normalize
impl=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins5float3add8___addtf3
generic=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3add3addC4f128EB6_
test "$("$r" -vV|sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$a"|sha256sum -c -
printf '%s  %s\n' 955071ca53c914c19b089a425038f5178eb9f4da83902adb98b7f94840bb942a vectors.bin|sha256sum -c -
cc -c start.S -o start.o
cc -c vdata.S -o vdata.o
cc -c norm.S -o norm.o
flags='-O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float'
cc -c $flags driver.c -o driver.o
objdump -dr driver.o > driver.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' driver.dis; then exit 96; fi
test "$(nm -u driver.o|awk '{print $NF}')" = "$(printf '__addtf3\nvectors_begin\nvectors_end')"
set -- -flavor gnu -nostdlib -static --no-undefined --gc-sections -e _start
test ! -e absent.bin
if "$l" "$@" start.o vdata.o driver.o -o absent.bin > absent.log 2>&1; then exit 95; fi
test ! -e absent.bin
grep -F 'undefined symbol: __addtf3' absent.log
"$l" "$@" --trace-symbol=__addtf3 "--trace-symbol=$norm" -Map oracle.map start.o vdata.o driver.o "$a" -o oracle.bin > oracle.trace
grep -E 'libcompiler_builtins-.*cgu\.11\.rcgu\.o\): definition of __addtf3' oracle.trace
grep -E "libcompiler_builtins-.*cgu\.04\.rcgu\.o\): definition of $norm" oracle.trace
for symbol in "$impl" "$generic"; do
    grep -E "libcompiler_builtins-.*cgu\.03\.rcgu\.o\).*\.text\.$symbol" oracle.map
done
python3 audit-linked.py --require-edge __addtf3 "$impl" 1 \
    --require-edge "$impl" "$generic" 1 --require-edge "$generic" "$norm" 2 \
    oracle.bin > oracle-linked.json
timeout 12s ./oracle.bin
cc -c $flags -DWRAP_NORM driver.c -o wrapped-driver.o
"$l" "$@" "--wrap=$norm" -Map wrapped.map start.o vdata.o wrapped-driver.o norm.o "$a" -o wrapped.bin
timeout 12s ./wrapped.bin
# The instrumented ELF passes arithmetic, but must not qualify as the
# uninstrumented addition-to-normalize link.
if python3 audit-linked.py --require-edge "$generic" "$norm" 2 wrapped.bin \
    > wrapped-unexpected.json 2>wrapped-audit.log; then exit 97; fi
grep -F 'wrong retained edge count' wrapped-audit.log
sha256sum vectors.bin oracle.bin wrapped.bin
echo '108,143 native baseline pairs matched the integer arithmetic oracle; separate instrumented subnormal witness hit .04 normalize twice'
