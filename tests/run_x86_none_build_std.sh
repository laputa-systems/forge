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
        printf '%s\n' "$*" >> "$FORGE_UNIT_LOG"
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
unset CARGO_ENCODED_RUSTFLAGS CARGO_PROFILE_DEV_DEBUG CARGO_INCREMENTAL __FORGE_LLVM_CODEGEN
export RUSTC_WRAPPER='' RUSTC_WORKSPACE_WRAPPER=''
export LC_ALL=C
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
    echo "ok   $backend linked"
done
for unit in core alloc compiler_builtins none_builtins; do
    rg -q -- "--crate-name $unit " units || { echo "missing Forge unit $unit" >&2; exit 1; }
done

if [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ]; then
    rustc --edition=2024 --target="$target" --crate-type=lib -Copt-level=2 \
        -Crelocation-model=static --emit=obj -Zcodegen-backend="$PLUGIN" quad.rs -o quad.o
    nm -u quad.o > quad.undefined
    set -- forge/"$target"/debug/build/compiler_builtins/*/out/libcompiler_builtins-*.rlib
    test "$#" -eq 1
    nm -gj --defined-only "$1" > forge.providers
    for helper in __floatuntitf __extenddftf2 __multf3 __addtf3 __subtf3 __divtf3 \
        __getf2 __netf2 __fixtfti __fixunstfti __trunctfdf2; do
        rg -q " U $helper$" quad.undefined
        rg -qx "$helper" forge.providers
    done
    cc -no-pie -nodefaultlibs quad.o "$1" -lc -o quad
    ./quad
    echo "ok   Forge binary128 product"
fi
