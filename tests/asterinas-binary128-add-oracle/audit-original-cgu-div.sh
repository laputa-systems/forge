#!/usr/bin/env bash
# Replay the exact Nov 9 Asterinas compiler-builtins input. No archive publication.
set -euo pipefail
cap=${1:?CAPTURE} root=${2:?PRIVATE_SCRATCH_ROOT}
plugin=${3:?EXACT_BACKEND} checker=${4:?PRIVATE_EXISTING_CHECKER}
mode=${5:?div, div-wrong-cgu, div-naked, default, staged}
[[ $cap == /* && $root == /* && $plugin == /* && $checker == "$root/"* && -f $plugin && -f $checker ]]
out=$root/$mode
printf '%s  %s\n' \
  f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$cap/argv.nul" \
  abdfdd19f5d73f1915dfd33744434169fd6263bcd55db764b18f22127c5b051c "$cap/env.nul" \
  "f6f1f556a326cfcd6a18dcd5a3ec080851033f6653d9e62501d3eb3cd23ad31f" "$plugin" | sha256sum -c -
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
 div) args=("${stage[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1); receipt='QDI_END:';;
 div-wrong-cgu) args=("${stage[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1); extra=(-Ccodegen-units=1); receipt='QDI_REFUSED: expected 16 original CGUs';;
 div-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1); receipt='Div owner diagnostic requires trusted Forge scratch admission';;
 default) args=(); receipt='recursive freestanding soft-float lowering to __addsf3';;
 staged) args=("${stage[@]}"); receipt='freestanding x86-64 supports integer ABI and values only';;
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
grep -F "$receipt" "$out/stderr"
test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout -print)"
if [[ $mode == div ]]; then
    test "$(grep -c '^QDI_OWNER' "$out/stderr")" -eq 3
    test "$(grep -c '^QDI_EDGE' "$out/stderr")" -eq 2
    ! grep -q QDI_REFUSED "$out/stderr"
    grep -F $'QDI_OWNER\t0\t2978375878768944623\tcompiler_builtins.194c668b7234616b-cgu.06\tWeakAny\tDefault\t__divtf3\t' "$out/stderr"
    grep -F $'QDI_OWNER\t1\t1240360084284758336\tcompiler_builtins.194c668b7234616b-cgu.14\tExternal\tHidden\t' "$out/stderr"
    grep -F $'QDI_OWNER\t2\t12569793887556023740\tcompiler_builtins.194c668b7234616b-cgu.14\tInternal\tDefault\t' "$out/stderr"
    grep -E '^QDI_EDGE' "$out/stderr"
else
    ! grep -q QDI_END "$out/stderr"
fi
sha256sum "$out/stderr"
