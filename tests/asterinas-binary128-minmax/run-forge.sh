#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Require exactly these qualified Forge producers; no LLVM archive can link.
set -eu
[ "$#" -eq 5 ] || { echo "usage: $0 NEW_OUT RUST_LLD MINMAX_OBJECT CMP_OBJECT MUL_OBJECT" >&2; exit 2; }
out=$1 lld=$(realpath "$2") minmax=$(realpath "$3") cmp=$(realpath "$4") mul=$(realpath "$5")
printf '%s  %s\n' \
    bff59a82d426d6c211f8a90ff84cd669bf88e5f8d94e8341b5af7b67e6235f4a "$minmax" \
    8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5 "$cmp" \
    2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$mul" |
    sha256sum -c -
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
sh "$here/run.sh" "$out" "$lld" "$minmax" "$cmp" "$mul"
for root in fminf128 fmaxf128; do grep -F "$minmax:(.text.$root)" "$out/test.map"; done
for root in __lttf2 __netf2; do grep -F "$cmp:(.text.$root)" "$out/test.map"; done
grep -F "$mul:(.text.__multf3)" "$out/test.map"
if objdump -d -Mintel "$out/test.elf" | grep -Eiq '\b([xyz]mm[0-9]+|mm[0-9]+|k[0-9]+)\b|\bst\([0-7]\)'; then exit 2; fi
cd "$out"
omit() {
    root=$1; shift
    if "$lld" -flavor gnu --gc-sections --no-undefined -static \
        -o missing-provider.elf start.o oracle.o "$@" >"$root-missing.log" 2>&1; then exit 2; fi
    grep -F "undefined symbol: $root" "$root-missing.log"
    test ! -e missing-provider.elf
}
omit __multf3 "$minmax" "$cmp"
omit __lttf2 "$minmax" "$mul"
