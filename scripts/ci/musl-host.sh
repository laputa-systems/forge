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
#   PLUGIN_DIR  cargo target directory for the plugin (default target-musl-plugin)
#   CLI_DIR     cargo target directory for forge (default target-musl-cli)
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PLUGIN_DIR=${PLUGIN_DIR:-$ROOT/target-musl-plugin}
CLI_DIR=${CLI_DIR:-$ROOT/target-musl-cli}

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

RUSTFLAGS="-C target-feature=-crt-static" \
    cargo build --locked --release -p rustc_codegen_forge --target-dir "$PLUGIN_DIR"
cargo build --locked --release -p forge-tool --target-dir "$CLI_DIR"
if readelf -l "$CLI_DIR/release/forge" | grep -q INTERP; then
    echo "musl-host.sh: forge is not a static executable" >&2
    exit 1
fi

"$CLI_DIR/release/forge" setup --no-download --backend "$PLUGIN_DIR/release/librustc_codegen_forge.so"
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
