#!/bin/sh
# Run the pinned stock reference; an optional directory holds separate candidate-only CGUs.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
common=$src/../asterinas-binary128-add-oracle
archive=${ARCHIVE:?set the pinned stock LLVM archive}
lld=${RUST_LLD:?set the pinned musl rust-lld}
candidate=${1:-}
case "$archive:$lld:$candidate" in /*:/*:|/*:/*:/*) ;; *) exit 92;; esac
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" | sha256sum -c -
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cd "$out"
python3 "$src/bits.py"
cc -c "$common/start.S"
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
for tuple in '32 acosf 09' '64 acos 04'; do
    w=${tuple%% *}; rest=${tuple#* }; root=${rest% *}; cgu=${rest##* }
    ln -sf "inputs-$w.bin" vectors.bin
    cc -c "$common/vdata.S"
    cc -c "-DWORD=$w" -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c"
    test "$(nm -u driver.o | awk '{print $NF}')" = "$(printf '%s\nvectors_begin\nvectors_end' "$root")"
    if probe -o absent > absent.log 2>&1; then exit 93; fi
    grep -F "undefined symbol: $root" absent.log
    if [ -z "$candidate" ]; then
        probe "$archive" -o image > image.trace
        grep -E "cgu\.$cgu\.rcgu\.o\): definition of $root\$" image.trace
    else
        set -- "$candidate"/*.o
        test -f "$1"
        check_one() {
            nm -g --defined-only "$@" | awk -v root="$root" '$NF == root { n++ } END { exit n != 1 }'
        }
        check_one "$@"
        ar p "$archive" "compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.$cgu.rcgu.o" > competitor.o
        test "$(nm -g --defined-only competitor.o | awk -v n="$root" '$NF == n { print $2 }')" = W
        if check_one "$@" competitor.o; then exit 96; fi
        probe "$@" -o image > image.trace
        grep -F "$candidate/" image.trace | grep -F "definition of $root"
    fi
    test -z "$(nm -u image)"
    readelf -lW image > image.phdrs
    if grep -Eq 'INTERP|DYNAMIC' image.phdrs; then exit 94; fi
    objdump -d image > image.dis
    if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' image.dis; then exit 95; fi
    timeout 10s ./image > "outputs-$w.bin"
    python3 "$src/sentinels.py" "$w"
done
sha256sum -c <<'SHA'
315fcffef97ca257269caf49274f29aaa605fe0eb127dfe88a84df31c2b44a00  inputs-32.bin
80ab1e2db25afec7b3775f6cc8fbe9c85a93cec18bc79330b60cd3bade95c824  inputs-64.bin
d38ff7d95d7db552521bf259b6b7a81e9ae1d1f1cb6a38b92f34734513037f31  outputs-32.bin
37093c5d1bdcc6d8149dc6c03c3180e9ec2855986ebe534fe8775fa5ab47a46e  outputs-64.bin
SHA
echo '60,068 raw-bit results per actual libm root matched the pinned stock reference'
