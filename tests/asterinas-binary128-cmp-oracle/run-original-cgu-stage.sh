#!/usr/bin/env bash
# Replay the exact Nov 9 Asterinas compiler-builtins input. No archive publication.
set -euo pipefail
cap=${1:?CAPTURE} root=${2:?PRIVATE_SCRATCH_ROOT}
plugin=${3:?EXACT_BACKEND} checker=${4:?PRIVATE_EXISTING_CHECKER}
mode=${5:?default, staged, projected, inbound, transport or wrong-owner}
[[ $cap == /* && $root == /* && $plugin == /* && $checker == "$root/"* && -f $plugin && -f $checker ]]
out=$root/$mode
printf '%s  %s\n' \
  f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$cap/argv.nul" \
  abdfdd19f5d73f1915dfd33744434169fd6263bcd55db764b18f22127c5b051c "$cap/env.nul" \
  49676dd36f3e59f0fb928f024250f5955df934872c296467ae068fbf11caafd1 "$plugin" | sha256sum -c -
IFS= read -r cwd < "$cap/cwd"
readonly expected=/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins
[[ $cwd == "$expected" ]]
mapfile -d '' argv < "$cap/argv.nul"
[[ ${argv[0]} == /work/tc09/bin/rustc ]]
test "$("${argv[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
stage=(FORGE_SCRATCH_X86_NONE_BUILTINS=1 "FORGE_BUILTINS_SCRATCH_ROOT=$root" "FORGE_BUILTINS_CHECKER=$checker" FORGE_ALLOW_PINNED_NOV09_PROBESTACK=1)
cmp=(FORGE_STAGE_PINNED_QUAD_CMP=1)
extra=()
case $mode in
 default) args=(); receipt='recursive freestanding soft-float lowering to __addsf3';;
 staged) args=("${stage[@]}"); receipt='float3cmp3cmpC4f128';;
 projected) args=("${stage[@]}" "${cmp[@]}" FORGE_STAGE_PINNED_QUAD_CMP_BIT_TRANSPORT=1); receipt='float3(div3div|pow3pow)C4f128';;
 inbound) args=("${stage[@]}" "${cmp[@]}" FORGE_STAGE_PINNED_QUAD_CMP_INBOUND_AUDIT=1); receipt='6 resolved exact to_bits sites';;
 transport) args=("${stage[@]}" "${cmp[@]}" FORGE_STAGE_PINNED_QUAD_CMP_TRANSPORT_AUDIT=1); receipt='transport inventory; diagnostic only';;
 wrong-owner) args=("${stage[@]}" "${cmp[@]}" FORGE_STAGE_PINNED_QUAD_CMP_BIT_TRANSPORT=1); extra=(-Ccodegen-units=1); receipt='wrong or duplicate original owner';;
 *) exit 98;;
esac
mkdir -m 700 "$out"
prev=; dirs=0; emits=0
for i in "${!argv[@]}"; do
 arg=${argv[$i]}
 case "$prev:$arg" in
   --out-dir:*) argv[$i]=$out; ((++dirs));;
   *:--emit=*) argv[$i]=--emit=link; ((++emits));;
   *:-Zcodegen-backend=*|*:-Cincremental=*|*:--out-dir=*) exit 98;;
 esac
 prev=$arg
done
(( dirs==1 && emits==1 ))
cd "$cwd"
rc=0
env -i PATH=/work/tc09/bin:/usr/bin:/bin LD_LIBRARY_PATH=/work/tc09/lib \
    FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 "${args[@]}" \
    "${argv[@]}" "-Zcodegen-backend=$plugin" -Clto=off "${extra[@]}" >"$out/stdout" 2>"$out/stderr" || rc=$?
test "$rc" -eq 1
if [[ $mode == projected ]]; then grep -E "$receipt" "$out/stderr"; else grep -F "$receipt" "$out/stderr"; fi
test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout -print)"
if [[ $mode == projected ]]; then
    test "$(grep -c '^Forge staged cmp projection:' "$out/stderr")" -eq 6
    grep -F '16 original owners and exact routed edges verified before/after prelegalization' "$out/stderr"
fi
sha256sum "$out/stderr"
