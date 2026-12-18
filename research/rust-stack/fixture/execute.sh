#!/usr/bin/env bash
# Deliberately closed executor for this one fixture. No Cargo or persistent cache.
set -euo pipefail
out="$PWD/$1"; behavior=$2
mkdir -- "$out"
host_args=(--target "$HOST_TRIPLE" --edition 2024)
target_args=(--target "$TARGET_TRIPLE" --edition 2024)
"$RUSTC" "${host_args[@]}" --crate-name leaf --crate-type rlib --cfg 'feature="host"' leaf/src/lib.rs -o "$out/libleaf_host.rlib"
"$RUSTC" "${target_args[@]}" --crate-name leaf --crate-type rlib --cfg 'feature="target"' leaf/src/lib.rs -o "$out/libleaf_target.rlib"
"$RUSTC" "${host_args[@]}" --crate-name make_number --crate-type proc-macro \
    --extern "leaf=$out/libleaf_host.rlib" make-number/src/lib.rs -o "$out/libmake_number.so"
"$RUSTC" "${host_args[@]}" --crate-name build_script_build \
    --extern "leaf=$out/libleaf_host.rlib" build.rs -o "$out/build_script_build"
OUT_DIR="$out" HOST="$HOST_TRIPLE" TARGET="$TARGET_TRIPLE" "$out/build_script_build" > "$out/script.stdout"
app_args=("${target_args[@]}" --crate-name rust_stack_fixture -L "dependency=$out" \
    --extern "leaf=$out/libleaf_target.rlib" --extern "make_number=$out/libmake_number.so" src/main.rs)
OUT_DIR="$out" FIXTURE_EXPECTED="$EXPECTED" "$RUSTC" "${app_args[@]}" -o "$out/program"
[[ "$behavior" = positive ]]
OUT_DIR="$out" FIXTURE_EXPECTED="$EXPECTED" "$RUSTC" "${app_args[@]}" --test -o "$out/tests"
"$out/tests"
