#!/bin/sh
set -eu
SCRIPT_DIR=$(dirname "$0")
ROOT=$(CDPATH='' cd -- "$SCRIPT_DIR/.." && pwd)
FORGE=${FORGE:-$ROOT/target/debug/forge}
WORK=${WORK:-$ROOT/.work/tmp/aarch64-asm-labels}
os=$(uname -s)
arch=$(uname -m)
test "$os" = Linux
test "$arch" = aarch64
mkdir -p "$WORK/src/bin"
cp "$ROOT/tests/rust/inline_asm_aarch64_labels.rs" "$WORK/src/main.rs"
cp "$ROOT/tests/rust/inline_asm_aarch64_macros.rs" "$WORK/src/bin/macros.rs"
cat > "$WORK/Cargo.toml" <<'EOF'
[package]
name = "aarch64-asm-labels"
version = "0.1.0"
edition = "2024"

[workspace]
EOF
cd "$WORK"
"$FORGE" build --no-store --no-llvm-fallback
./target/debug/aarch64-asm-labels
./target/debug/macros
