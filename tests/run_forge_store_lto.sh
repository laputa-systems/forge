#!/bin/sh
# Usage: sh tests/run_forge_store_lto.sh /absolute/path/to/forge /absolute/path/to/backend
set -eu
forge=${1:?supply the Forge CLI}
export FORGE_BACKEND="${2:?supply the Forge backend}"
toolchain=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)}
unset FORGE_TOOLCHAIN FORGE_LTO FORGE_LTO_PRUNE RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
scratch=${TMPDIR:-$PWD/.work/tmp}
mkdir -p "$scratch"
scratch=$(cd "$scratch" && pwd -P)
work=$(mktemp -d "$scratch/forge-store-lto.XXXXXX")
trap 'rm -rf "$work"' EXIT
interrupt() {
    trap - INT TERM EXIT
    printf '%s\n' 'Interrupted, discarding temporary builds' >&2
    rm -rf "$work"
    kill -s "$1" "$$"
}
trap 'interrupt INT' INT
trap 'interrupt TERM' TERM
cd "$work"
export FORGE_HOME="$PWD/home" FORGE_STORE="$PWD/store" FORGE_TIME=1
export CARGO_TARGET_DIR="$PWD/target" CARGO_HOME="$PWD/cargo"
mkdir src
cat > Cargo.toml <<'EOF'
[package]
name = "slots"
version = "0.1.0"
edition = "2021"
[workspace]
[profile.release]
lto = "fat"
codegen-units = 1
panic = "abort"
EOF
cat > src/lib.rs <<'EOF'
#[inline(never)]
pub fn mix(x: u64) -> u64 {
    let mut a = [x; 4];
    let mut b = [x + 1; 4];
    std::hint::black_box((&mut a, &mut b));
    a[0] + b[1]
}
EOF
# An embedded target path keeps the final executable out of the unit
# store so the warm build must exercise the whole-program cache.
cat > src/main.rs <<'EOF'
fn main() {
    println!("{} {}", env!("CARGO_TARGET_DIR"), slots::mix(20));
}
EOF
build() {
    mode=$1
    shift
    rm -rf "$CARGO_TARGET_DIR"
    "$forge" "+$toolchain" build --offline --release --no-llvm-fallback -vv "$@" > "$mode.log" 2>&1 ||
        { cat "$mode.log"; exit 1; }
    mv target/release/slots "$mode"
    output=$("./$mode")
    test "$output" = "$CARGO_TARGET_DIR 41"
}

build clean --no-store
build cold
build warm
grep -F 'whole program of 2 crates' clean.log
grep -F 'whole program of 2 crates' cold.log
grep -F 'whole program from the store' warm.log
cmp clean cold
cmp clean warm
