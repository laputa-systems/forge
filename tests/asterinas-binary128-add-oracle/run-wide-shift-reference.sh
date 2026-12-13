#!/bin/sh
# With no argument, test the actual pinned LLVM compiler-builtins u256::shr.
# With one argument, link only that Forge object as a candidate provider.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
archive=${ARCHIVE:?set absolute pinned LLVM archive}
lld=${RUST_LLD:?set absolute pinned x86-64 musl rust-lld path}
candidate=${1:-}
caller=${2:-}
case "$archive:$lld" in /*:/*) ;; *) exit 92;; esac
case "$candidate" in ''|/*) ;; *) exit 92;; esac
case "$caller" in ''|/*) ;; *) exit 92;; esac
test -z "$caller" || test -n "$candidate"
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" | sha256sum -c -
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cd "$out"
python3 "$src/wide-shift-vectors.py" vectors.bin
printf '%s  %s\n' 140523d542ab322cfeb7c5d6df03eaa8f4ac200ffc1deffd6affd3bdcab71068 vectors.bin | sha256sum -c -
cc -c "$src/vdata.S" -o vdata.o
symbol=_RNvXsB_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support3bigNtB5_4u256INtNtNtCs0A0OkH3uqB4_4core3ops3bit3ShrmE3shr
provider=$archive
if [ -n "$candidate" ]; then
    provider=$candidate
    test "$(nm -g --defined-only "$candidate" | awk '{print $NF}')" = "$symbol"
    test -z "$(nm -u "$candidate")"
    readelf -hW "$candidate" > candidate.header
    grep -Eq 'Type:.*REL ' candidate.header
    grep -F 'Advanced Micro Devices X86-64' candidate.header
    readelf -rW "$candidate" > candidate.relocs
    test "$(awk '/^Relocation section /{kind=$3} /^[0-9a-f]/{if(kind~"[.]rela[.]text[.]") t++; if(kind~"[.]rela[.]rodata[.]") d++} END{print t,d}' candidate.relocs)" = '3 7'
    member=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.02.rcgu.o
    ar p "$archive" "$member" > competing-llvm.o
    check_one_provider() {
        test "$(nm -g --defined-only "$@" | awk -v symbol="$symbol" '$NF == symbol {n++} END {print n+0}')" -eq 1
    }
    test "$(nm -g --defined-only competing-llvm.o | awk -v symbol="$symbol" '$NF == symbol {print $2}')" = T
    check_one_provider "$candidate"
    if check_one_provider "$candidate" competing-llvm.o; then exit 94; fi
    echo 'competing pinned LLVM shift refused before candidate link'
fi
set -- "$lld"
if [ -n "${MUSL_LOADER:-}" ]; then
    set -- "$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "$@"
fi
set -- "$@" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
for tag in positive WRONG_PAIR SHIFT_256; do
    cc -c "-D$tag" "$src/wide-shift.S" -o "$tag.o"
    "$@" "--trace-symbol=$symbol" "$tag.o" vdata.o "$provider" -o "$tag.elf" > "$tag.trace"
    if [ -n "$candidate" ]; then
        test "$(grep -cF "definition of $symbol" "$tag.trace")" -eq 1
        grep -Fx "$candidate: definition of $symbol" "$tag.trace"
    else
        grep -E "cgu\.02\.rcgu\.o\): definition of $symbol$" "$tag.trace"
    fi
    test -z "$(nm -u "$tag.elf")"
done
if "$@" positive.o vdata.o -o absent > absent.log 2>&1; then exit 93; fi
test ! -e absent
grep -F "undefined symbol: $symbol" absent.log
readelf -lW positive.elf > positive.phdrs
if grep -Eq 'INTERP|DYNAMIC' positive.phdrs; then exit 95; fi
objdump -d positive.elf > positive.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' positive.dis; then exit 96; fi
objdump -d --disassemble="$symbol" SHIFT_256.elf > cold.dis
grep -w ud2 cold.dis >/dev/null
if [ -n "$caller" ]; then
    test "$(nm -g --defined-only "$caller" | awk '{print $NF}')" = wide_caller
    test "$(nm -u "$caller" | awk '{print $NF}')" = "$symbol"
    cc -c -DTHROUGH_FORGE_CALLER "$src/wide-shift.S" -o caller-driver.o
    "$@" "--trace-symbol=$symbol" caller-driver.o vdata.o "$caller" "$candidate" -o caller.elf > caller.trace
    grep -Fx "$candidate: definition of $symbol" caller.trace
    objdump -d --disassemble=wide_caller caller.elf | grep -E "call.*<$symbol>"
    test -z "$(nm -u caller.elf)"
fi
WIDE_CALLER="$caller" python3 - <<'PY'
import os
import resource
import signal
import subprocess

resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
cases = [("positive", 0), ("WRONG_PAIR", 1), ("SHIFT_256", -signal.SIGILL)]
if os.environ["WIDE_CALLER"]:
    cases.append(("caller", 0))
for name, expected in cases:
    status = subprocess.run(["./" + name + ".elf"], timeout=5).returncode
    print(name, status)
    if status != expected:
        raise SystemExit(f"expected {name} status {expected}, got {status}")
PY
if [ -n "$candidate" ]; then
    sha256sum "$candidate" positive.elf
    echo '12,288 wide shifts: Forge-only Pair/sret ABI, limb-swap and invalid-count controls'
else
    echo '12,288 wide shifts: exact LLVM Pair/sret ABI, limb-swap and invalid-count controls'
fi
