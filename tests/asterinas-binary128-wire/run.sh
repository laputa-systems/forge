#!/bin/sh
set -eu
case "${1-}" in /*) ;; *) echo "usage: RUSTC=/abs/rustc RUST_LLD=/abs/rust-lld sh $0 /abs/backend.so" >&2; exit 2;; esac
fixture=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT HUP INT TERM
cp "$fixture"/*.sh "$fixture"/*.S "$fixture"/*.c "$fixture"/*.in "$scratch"
cd "$scratch"
unset FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT FORGE_AUDIT_X86_NONE_QUAD_TRANSPORT
sh mixed-run.sh
sh mixed-run.sh "$1"
sh mixed-run.sh "" Rust
sh mixed-run.sh "$1" Rust
sh audit-run.sh "$1"
sh wire-negative.sh "$1"
