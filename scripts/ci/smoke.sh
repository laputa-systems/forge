#!/bin/sh
# Smoke test: `forge build --release` builds a real workload with no LLVM fallback on
# both nightlies, through backends and a CLI built by earlier jobs.
#
# Usage: FORGE_TOOLCHAIN=<nightly> scripts/ci/smoke.sh PLUGIN_NAME
#   PLUGIN_NAME  the backend's file name, for example librustc_codegen_forge.so
#
# Run from the repository root with target-plugin/release/{forge,PLUGIN_NAME} and
# target-plugin-1109/release/PLUGIN_NAME in place.
set -eu

if [ $# -ne 1 ]; then
    echo "usage: $0 PLUGIN_NAME" >&2
    exit 2
fi
plugin=$1
: "${FORGE_TOOLCHAIN:?FORGE_TOOLCHAIN is not set}"

FORGE_HOME=$(mktemp -d)
export FORGE_HOME
export FORGE_STORE="$FORGE_HOME/store"
cleanup() { rm -rf "$FORGE_HOME"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM

chmod +x target-plugin/release/forge
target-plugin/release/forge setup \
    --backend "target-plugin/release/$plugin" \
    --backend "target-plugin-1109/release/$plugin"
(cd "$FORGE_HOME" && PATH="$FORGE_HOME/bin:$PATH" "$FORGE_HOME/bin/forge" doctor)
(cd bench/realworld && "$FORGE_HOME/bin/forge" "+$FORGE_TOOLCHAIN" build --release --no-store --no-llvm-fallback)
bench/realworld/target/release/realworld >/dev/null
(cd bench/realworld && "$FORGE_HOME/bin/forge" +nightly-2026-11-09 build --release --no-store --no-llvm-fallback)
bench/realworld/target/release/realworld >/dev/null
