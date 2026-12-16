#!/bin/sh
set -eu
target=x86_64-unknown-none
if [ "$#" -gt 0 ] && [ -n "${FORGE_UNIT_LOG:-}" ]; then
    is_target=no
    emit=no
    backend=
    previous=
    for arg do
        case "$previous:$arg" in
            "--target:$target"|*:"--target=$target") is_target=yes ;;
            *:--emit|*:--emit=*) emit=yes ;;
            *:-Zcodegen-backend=*|-Z:codegen-backend=*) backend=${arg#*=} ;;
        esac
        previous=$arg
    done
    if [ "$is_target:$emit" = yes:yes ]; then
        if [ "$backend" != "$PLUGIN" ]; then
            echo "error: missing Forge backend for $CARGO_CRATE_NAME" >&2
            exit 1
        fi
        if [ "$CARGO_CRATE_NAME" = none_builtins ]; then
            set -- "$@" -C "link-arg=-Map=$FORGE_UNIT_LOG.map" -C link-arg=--no-demangle
        elif [ "$CARGO_CRATE_NAME" = compiler_builtins ]; then
            set -- "$@" -Csave-temps
        fi
        log=$(mktemp "$FORGE_UNIT_LOG.$CARGO_CRATE_NAME.XXXXXX")
        FORGE_TIME=1 __FORGE_TIME_LOG="$log" "$@"
        if ! rg -q '^\[forge\] cgu .*: [0-9]+ fns, [1-9][0-9]* bytes, backend ' "$log"; then
            echo "error: no Forge object generation for $CARGO_CRATE_NAME" >&2
            exit 1
        fi
        printf '%s\n' "$*" >> "$FORGE_UNIT_LOG"
        exit 0
    fi
    exec "$@"
fi

here=$(dirname "$0")
root=$(cd "$here/.." && pwd)
export RUSTUP_TOOLCHAIN="${FORGE_TOOLCHAIN:-nightly-2026-11-09}"
export PLUGIN="${PLUGIN:-$root/target-plugin/release/librustc_codegen_forge.so}"
export TMPDIR="$root/.work/tmp"
mkdir -p "$TMPDIR"
out=$(mktemp -d "$TMPDIR/build-std.XXXXXX")
echo "builds and logs: $out"
cp -R "$root/tests/x86_none_build_std/." "$out/"
cd "$out"
git -C "${ASTERINAS:-$HOME/repos/laputa-systems/asterinas}" show \
    5c35fa56ec8e1427dbfcddb32c2acf0f07243fc5:osdk/src/base_crate/x86_64.ld.template > x86_64.ld
unset CARGO_ENCODED_RUSTFLAGS CARGO_PROFILE_DEV_DEBUG __FORGE_LLVM_CODEGEN
export CARGO_INCREMENTAL=0
export RUSTC_WRAPPER='' RUSTC_WORKSPACE_WRAPPER=''
export LC_ALL=C
probe() {
    PLUGIN="$1" CARGO_CRATE_NAME=unwind FORGE_UNIT_LOG="$out/probe" \
        FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 \
        "$root/tests/run_x86_none_build_std.sh" rustc --edition=2024 --target="$target" \
        --crate-type=lib -Ccodegen-units=1 -Crelocation-model=static --emit=obj \
        -Zcodegen-backend="$1" unwind.rs -o "$2"
}
if probe llvm llvm.o 2> llvm-control.log || probe "$out/missing.so" missing.o 2> missing-control.log; then
    echo "error: accepted invalid Forge backend" >&2
    exit 1
fi
test -s llvm.o
rg -q 'no Forge object generation for unwind' llvm-control.log
if [ ! -f "$PLUGIN" ] || [ ! -r "$PLUGIN" ]; then
    echo "error: expected Forge plugin file, got $PLUGIN" >&2
    exit 1
fi
probe "$PLUGIN" unwind.o
objdump -r unwind.o > unwind.relocs
rg -q 'R_X86_64_[A-Z0-9_]+ +__muldf3(-|$)' unwind.relocs
echo "ok   rustc compiler-builtins nounwind provider"
export RUSTFLAGS="-C link-arg=-Tx86_64.ld -C relocation-model=static -C relro-level=off -C force-unwind-tables=yes --check-cfg cfg(ktest) -C no-redzone=y -C target-feature=+ermsb"
for backend in llvm forge; do
    if [ "$backend" = forge ]; then
        export FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1
        export RUSTC_WRAPPER="$root/tests/run_x86_none_build_std.sh" FORGE_UNIT_LOG="$out/units"
        RUSTFLAGS="$RUSTFLAGS -Zcodegen-backend=$PLUGIN"
    fi
    if ! cargo build -vv --target-dir "$out/$backend" --target "$target" --profile dev \
        -Zbuild-std=core,alloc,compiler_builtins -Zbuild-std-features=compiler-builtins-mem \
        > "$backend.log" 2>&1; then
        rg '^(error|thread .*panicked|fatal)' "$backend.log" >&2 || tail -20 "$backend.log" >&2
        exit 1
    fi
    test -s "$backend/$target/debug/none-builtins"
    set -- "$out/$backend/$target/debug/build/compiler_builtins/"*/out/libcompiler_builtins-*.rlib
    test "$#" -eq 1
    nm -gj --defined-only "$1" > "$backend.providers"
    if [ "$backend" = forge ]; then
        forge_archive=$1
        sh archive.sh "$forge_archive" "$llvm_archive"
        cat llvm.providers forge.providers > providers
        nm --defined-only "$backend/$target/debug/none-builtins" > symbols
        awk -v archive="$forge_archive" -f owners.awk providers symbols units.map
        if awk -v archive="$llvm_archive" -f owners.awk providers symbols units.map > wrong-owner.log; then
            echo "error: accepted wrong archive owner" >&2
            exit 1
        fi
        rg -q '^unexpected provider __multf3 ' wrong-owner.log
        echo "ok   linked helpers owned by Forge archive"
    else
        llvm_archive=$1
    fi
    echo "ok   $backend linked"
done
for unit in core alloc compiler_builtins none_builtins; do
    rg -q -- "--crate-name $unit " units || { echo "missing Forge unit $unit" >&2; exit 1; }
done

if [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ]; then
    set -- rustc --edition=2024 --target="$target" --crate-type=lib -Copt-level=2 \
        -Crelocation-model=static --emit=obj quad.rs
    "$@" -Zcodegen-backend=llvm -o llvm.quad.o
    CARGO_CRATE_NAME=quad "$RUSTC_WRAPPER" "$@" -Zcodegen-backend="$PLUGIN" -o forge.quad.o
    cc -c "$root/tests/asterinas-softfloat-arithmetic/start.S" -o start.o
    cc -O2 -ffreestanding -c hosted.c -o hosted.o
    objdump -d hosted.o > hosted.dis
    grep -E 'divsd.*%xmm1, *%xmm0' hosted.dis > hosted.division
    awk 'NR == FNR {provider[$1] = 1; next} $3 in provider && $3 ~ /^__/ {print $3}' providers symbols > live.helpers
    printf '%s\n' __udivti3 __floatuntidf __divdf3 __floatuntitf __extenddftf2 __multf3 > expected.helpers
    sort -o expected.helpers expected.helpers
    sort -o live.helpers live.helpers
    diff -u expected.helpers live.helpers
    printf '%s\n' __addtf3 __subtf3 __divtf3 __getf2 __netf2 __fixtfti __fixunstfti __trunctfdf2 >> expected.helpers
    for caller in llvm forge; do
        nm -u "$caller.quad.o" > "$caller.undefined"
        while IFS= read -r helper; do
            rg -q " U $helper$" "$caller.undefined"
            rg -qx "$helper" forge.providers
        done < expected.helpers
        for archive in "$llvm_archive" "$forge_archive"; do
            ld -static --gc-sections -e _start start.o "$caller.quad.o" "$archive" -o quad
            timeout 5 ./quad
        done
        ld -static --gc-sections -e _start start.o "$caller.quad.o" hosted.o "$forge_archive" -o mixed
        if timeout 5 ./mixed; then
            echo "error: $caller accepted hosted __divdf3" >&2
            exit 1
        else
            test "$?" -eq 4
        fi
    done
    echo "ok   LLVM and Forge helper ABI in both directions, hosted division rejected"
fi
