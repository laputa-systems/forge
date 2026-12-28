#!/bin/sh
# Builds Forge and its backend for the host, stages them and smoke-tests them, for
# scripts/release/buildlib.sh. It needs no git or rustup, which an emulated macOS lacks.
#
# Usage: scripts/release/compile.sh TARGET WORK STAGE
#   TARGET  the host, one of buildlib.sh's targets
#   WORK    a scratch directory
#   STAGE   receives bin/forge and lib/librustc_codegen_forge.{so,dylib}
#
# The pinned cargo and rustc come first on PATH, and SOURCE_DATE_EPOCH is set.
set -eu

if [ $# -ne 3 ]; then
    echo "usage: $0 TARGET WORK STAGE" >&2
    exit 2
fi
target=$1
work=$2
stage=$3
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
case "$target" in
    *-apple-darwin) plugin=librustc_codegen_forge.dylib ;;
    *) plugin=librustc_codegen_forge.so ;;
esac

host=$(rustc -vV | sed -n 's/^host: //p')
if [ "$host" != "$target" ]; then
    echo "compile.sh: rustc's host is $host, not $target" >&2
    exit 1
fi
rustc_commit=$(rustc -vV | sed -n 's/^commit-hash: //p')
expected_rustc_commit=$(cat "$ROOT/setup/rustc.commit")
if [ "$rustc_commit" != "$expected_rustc_commit" ]; then
    echo "compile.sh: rustc commit $rustc_commit does not match $expected_rustc_commit" >&2
    exit 1
fi

cargo_home=${CARGO_HOME:-$HOME/.cargo}
remap="--remap-path-prefix=$ROOT=/forge --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$work=/work"

# The plugin and forge are built with the same flags and one set of dependency features,
# so they share every library they have in common. On musl those flags turn crt-static
# off, as a shared library needs, and only the forge executable itself turns it back on.
static=
case "$target" in
    *-linux-musl)
        remap="-C target-feature=-crt-static $remap"
        static=-Ctarget-feature=+crt-static
        ;;
esac
RUSTFLAGS=$remap
CARGO_UNSTABLE_FEATURE_UNIFICATION=true
CARGO_RESOLVER_FEATURE_UNIFICATION=workspace
export RUSTFLAGS CARGO_UNSTABLE_FEATURE_UNIFICATION CARGO_RESOLVER_FEATURE_UNIFICATION
cargo build --locked --release -p rustc_codegen_forge --target-dir "$work/build"
cargo rustc --locked --release -p forge-tool --bin forge --target-dir "$work/build" -- ${static:+"$static"}
unset RUSTFLAGS CARGO_UNSTABLE_FEATURE_UNIFICATION CARGO_RESOLVER_FEATURE_UNIFICATION
case "$target" in
    *-linux-musl)
        if readelf -l "$work/build/release/forge" | grep -q INTERP; then
            echo "compile.sh: forge is not a static executable" >&2
            exit 1
        fi
        ;;
esac

mkdir -p "$stage/bin" "$stage/lib"
cp "$work/build/release/forge" "$stage/bin/forge"
cp "$work/build/release/$plugin" "$stage/lib/$plugin"

# Smoke test through FORGE_BACKEND, the way buildlib consumers run Forge, with
# no LLVM fallback.
mkdir -p "$work/hello/src"
printf '[package]\nname = "hello"\nversion = "0.1.0"\nedition = "2024"\n' >"$work/hello/Cargo.toml"
cat >"$work/hello/src/main.rs" <<'RUST'
use std::collections::BTreeMap;

fn fib(n: u64) -> u64 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}

fn main() {
    let v: Vec<u64> = (0..30).map(fib).collect();
    let hex: BTreeMap<u64, String> = v.iter().map(|x| (*x, format!("{x:x}"))).collect();
    println!("{} {}", v.iter().sum::<u64>(), hex.len());
}
RUST
(
    export FORGE_BACKEND="$stage/lib/$plugin" FORGE_HOME="$work/home"
    "$stage/bin/forge" doctor
    cd "$work/hello"
    "$stage/bin/forge" build --release --no-llvm-fallback
    test "$(./target/release/hello)" = "1346268 29"
)
