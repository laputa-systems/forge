#!/usr/bin/env bash
# Replays the captured Nov 9 OSDK invocation, not a replacement Rust source.
# Run inside the corresponding Alpine scratch with the capture's /work paths.
set -euo pipefail
capt=${1:?pass the exact OSDK capture directory}
out=${2:?pass a fresh absolute scratch output directory}
plugin=${3:?pass the absolute newly built Forge backend}
[[ $capt == /* && $out == /* && $plugin == /* && -f $plugin && ! -e $out ]]
printf '%s  %s\n' f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$capt/argv.nul" | sha256sum -c -
IFS= read -r cwd < "$capt/cwd"
[[ $cwd == /work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins ]]
mapfile -d '' argv < "$capt/argv.nul"
[[ ${argv[0]} == /work/tc09/bin/rustc ]]
test "$("${argv[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
(cd "$cwd" && sha256sum -c - <<'SHA256'
e5c657d8adad00cd6448cd8728c0334a957aed3c01c9e4025b462bc3179f2ef6  src/float/conv.rs
a0f317dcaf1197fb78ccaaf4b84a75587eb5320c0bd0e360c154713ebacc6b42  src/math/../../../libm/src/math/support/int_traits.rs
117f066ef4b4ef4c8beed4048ec255b33d5d63da726c8adf05028717428a4223  src/math/../../../libm/src/math/support/float_traits.rs
SHA256
)
mkdir -m 700 "$out"
previous=
emits=0 dirs=0
for i in "${!argv[@]}"; do
    arg=${argv[$i]}
    case "$previous:$arg" in
        --out-dir:*) argv[$i]=$out; ((++dirs));;
        *:--emit=*) argv[$i]=--emit=link=$out/must-not-exist.rlib; ((++emits));;
        *:-Zcodegen-backend=*|*:-Cincremental=*|*:-Clto=*|*:--out-dir=*) exit 98;;
    esac
    previous=$arg
done
(( emits == 1 && dirs == 1 ))
cd "$cwd"
status=0
env -i PATH=/work/tc09/bin:/usr/bin:/bin \
    LD_LIBRARY_PATH=/work/tc09/lib \
    FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 \
    FORGE_AUDIT_PINNED_QUAD_FLOATTI_INSTANCE=1 FORGE_EXPERIMENTAL_X86_NONE_QUAD_FLOATTI_OBJECT=1 \
    "${argv[@]}" "-Zcodegen-backend=$plugin" > "$out/stdout" 2> "$out/stderr" || status=$?
test "$status" = 1
grep -F 'quad floatti closure emitted an isolated scratch object; no archive or guest link' "$out/stderr"
test -f "$out/forge-quad-floatti-probe.o"
test "$(find "$out" -maxdepth 1 -type f | wc -l)" -eq 3
sha256sum "$plugin" "$out/forge-quad-floatti-probe.o"
