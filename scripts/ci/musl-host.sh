#!/bin/sh
# Builds Forge on a musl Linux host and compiles a program with it, with no
# LLVM fallback. CI runs it in an Alpine container:
#
#   docker run --rm -v "$PWD:/checkout:ro" alpine:3.24 \
#       sh -c 'cp -R /checkout /src && sh /src/scripts/ci/musl-host.sh'
#
# The copy is owned by the container's user: `forge setup` refuses a plugin
# from a directory another user owns.
#
# The musl host's rustc links musl dynamically, so the plugin it loads is a
# shared library built with crt-static off. `forge` is a static executable.
#
# Environment:
#   BUILD_DIR  cargo target directory (default target-musl)
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BUILD_DIR=${BUILD_DIR:-$ROOT/target-musl}

if command -v apk >/dev/null 2>&1; then
    apk add --no-cache binutils curl gcc git musl-dev
fi
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
        sh -s -- -y --profile minimal --default-toolchain none --no-modify-path
fi
PATH=$HOME/.forge/bin:$HOME/.cargo/bin:$PATH
export PATH

cd "$ROOT"
# rust-toolchain.toml names the nightly and its components.
rustup show active-toolchain || rustup toolchain install
host=$(rustc -vV | sed -n 's/^host: //p')
case "$host" in
    *-linux-musl) ;;
    *) echo "musl-host.sh: rustc's host is $host, not a musl host" >&2; exit 1 ;;
esac
toolchain=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)

# One build for both, as in scripts/release/buildlib.sh: the same flags and dependency
# features, and only the forge executable itself links the C runtime statically.
(
    export RUSTFLAGS="-C target-feature=-crt-static"
    export CARGO_UNSTABLE_FEATURE_UNIFICATION=true CARGO_RESOLVER_FEATURE_UNIFICATION=workspace
    cargo build --locked --release -p rustc_codegen_forge --target-dir "$BUILD_DIR"
    cargo rustc --locked --release -p forge-tool --bin forge --target-dir "$BUILD_DIR" -- -C target-feature=+crt-static
)
if readelf -l "$BUILD_DIR/release/forge" | grep -q INTERP; then
    echo "musl-host.sh: forge is not a static executable" >&2
    exit 1
fi

"$BUILD_DIR/release/forge" setup --backend "$BUILD_DIR/release/librustc_codegen_forge.so"
forge doctor
forge doctor | grep -q "$host: native Linux host"

work=$(mktemp -d)
mkdir -p "$work/hello/src"
cat >"$work/hello/Cargo.toml" <<'EOF'
[package]
name = "hello"
version = "0.1.0"
edition = "2024"
EOF
printf '[toolchain]\nchannel = "%s"\n' "$toolchain" >"$work/hello/rust-toolchain.toml"
cat >"$work/hello/src/main.rs" <<'EOF'
use std::collections::BTreeMap;

fn fib(n: u64) -> u64 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}

fn main() {
    let v: Vec<u64> = (0..30).map(fib).collect();
    let hex: BTreeMap<u64, String> = v.iter().map(|x| (*x, format!("{x:x}"))).collect();
    println!("{} {}", v.iter().sum::<u64>(), hex.len());
}
EOF
cd "$work/hello"
forge build --release --no-llvm-fallback
test "$(./target/release/hello)" = "1346268 29"
rm -rf "$work"
echo "musl-host.sh: $host builds with Forge"
