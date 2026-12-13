#!/bin/sh
# Test the actual pinned LLVM compiler-builtins u256::shr, not a replacement.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
archive=${ARCHIVE:?set absolute pinned LLVM archive}
lld=${RUST_LLD:?set absolute pinned x86-64 musl rust-lld path}
case "$archive:$lld" in /*:/*) ;; *) exit 92;; esac
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" | sha256sum -c -
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cd "$out"
python3 "$src/wide-shift-vectors.py" vectors.bin
printf '%s  %s\n' 140523d542ab322cfeb7c5d6df03eaa8f4ac200ffc1deffd6affd3bdcab71068 vectors.bin | sha256sum -c -
cc -c "$src/vdata.S" -o vdata.o
symbol=_RNvXsB_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support3bigNtB5_4u256INtNtNtCs0A0OkH3uqB4_4core3ops3bit3ShrmE3shr
set -- "$lld"
if [ -n "${MUSL_LOADER:-}" ]; then
    set -- "$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "$@"
fi
set -- "$@" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
for tag in positive WRONG_PAIR SHIFT_256; do
    cc -c "-D$tag" "$src/wide-shift.S" -o "$tag.o"
    "$@" "--trace-symbol=$symbol" "$tag.o" vdata.o "$archive" -o "$tag.elf" > "$tag.trace"
    grep -E "cgu\.02\.rcgu\.o\): definition of $symbol$" "$tag.trace"
    test -z "$(nm -u "$tag.elf")"
done
if "$@" positive.o vdata.o -o absent > absent.log 2>&1; then exit 93; fi
test ! -e absent
grep -F "undefined symbol: $symbol" absent.log
objdump -d --disassemble="$symbol" SHIFT_256.elf > cold.dis
grep -w ud2 cold.dis >/dev/null
python3 - <<'PY'
import resource
import signal
import subprocess

resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
for name, expected in [("positive", 0), ("WRONG_PAIR", 1), ("SHIFT_256", -signal.SIGILL)]:
    status = subprocess.run(["./" + name + ".elf"], timeout=5).returncode
    print(name, status)
    if status != expected:
        raise SystemExit(f"expected {name} status {expected}, got {status}")
PY
echo '12,288 wide shifts: exact LLVM Pair/sret ABI, limb-swap and invalid-count controls'
