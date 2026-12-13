#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Replay only the pinned OSDK capture, with exact source and no outputs.
set -euo pipefail
capt=${1:?pass the exact OSDK capture directory}
out=${2:?pass a fresh absolute scratch directory}
plugin=${3:?pass the absolute Forge backend with width inventory enabled}
root=${4:?expected known width root}
negative=${5:-}
[[ $capt == /* && $out == /* && $plugin == /* && -f $plugin && ! -e $out ]]
[[ -z $negative || $negative == --source-negative || $negative == --native ]]
printf '%s  %s\n' f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$capt/argv.nul" | sha256sum -c -
IFS= read -r cwd < "$capt/cwd"
[[ $cwd == /work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins ]]
mapfile -d '' argv < "$capt/argv.nul"
[[ ${argv[0]} == /work/tc09/bin/rustc ]]
test "$("${argv[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
mkdir -m 700 "$out"
if [[ $negative == --source-negative ]]; then
    # Byte-identical source copied elsewhere. This must reach the backend
    # guard and fail on canonical source identity, not a Rust source error.
    mkdir "$out/lookalike"
    cp -a "$cwd/." "$out/lookalike/compiler-builtins"
    cp -a "$cwd/../libm" "$out/lookalike/libm"
fi
previous=
emits=0 dirs=0 sources=0
for i in "${!argv[@]}"; do
    arg=${argv[$i]}
    case "$previous:$arg" in
        --out-dir:*) argv[$i]=$out; ((++dirs));;
        *:--emit=*) argv[$i]=--emit=link=$out/must-not-exist.rlib; ((++emits));;
        *:"$cwd/src/lib.rs")
            ((++sources))
            if [[ $negative == --source-negative ]]; then argv[$i]=$out/lookalike/compiler-builtins/src/lib.rs; fi;;
        *:-Zcodegen-backend=*|*:-Cincremental=*|*:-Clto=*|*:--out-dir=*) exit 98;;
    esac
    previous=$arg
done
(( emits == 1 && dirs == 1 && sources == 1 ))
cd "$cwd"
status=0
native=()
if [[ $negative == --native ]]; then native=(FORGE_EXPERIMENTAL_X86_NONE_QUAD_WIDTH_OBJECT=1); fi
env -i PATH=/work/tc09/bin:/usr/bin:/bin LD_LIBRARY_PATH=/work/tc09/lib \
    FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 \
    FORGE_AUDIT_PINNED_QUAD_WIDTH_INSTANCE="$root" "${native[@]}" \
    "${argv[@]}" "-Zcodegen-backend=$plugin" > "$out/stdout" 2> "$out/stderr" || status=$?
test "$status" = 1
if [[ $negative == --native ]]; then
    grep -F 'quad width closure emitted an isolated scratch object; no archive or guest link' "$out/stderr"
    test -s "$out/forge-quad-width-probe.o"
    test "$(find "$out" -maxdepth 1 -type f | wc -l)" -eq 3
    sha256sum "$out/forge-quad-width-probe.o"
elif [[ $negative == --source-negative ]]; then
    test "$(find "$out" -maxdepth 1 -type f | wc -l)" -eq 2
    grep -F 'expected exact pinned freestanding compiler_builtins source entry' "$out/stderr"
    ! grep -q '^QNC_' "$out/stderr"
else
    test "$(find "$out" -maxdepth 1 -type f | wc -l)" -eq 2
    grep -F 'quad narrowing inventory only; no artifact emitted' "$out/stderr"
    grep '^QNC_ITEM' "$out/stderr" >"$out/items.tsv"
    grep '^QNC_ROW' "$out/stderr" >"$out/graph.tsv"
    grep '^QNC_DATA' "$out/stderr" >"$out/data.tsv"
    sha256sum "$out/items.tsv" "$out/graph.tsv" "$out/data.tsv"
fi
