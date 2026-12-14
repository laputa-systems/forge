#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Read-only native Rust codegen census of the original 16 archived CGUs.
set -euo pipefail
export LC_ALL=C
[[ $# == 4 ]] || { echo 'usage: run-native-frontier.sh CAPTURE BACKEND CHECKER NEW_SCRATCH_ROOT' >&2; exit 2; }
cap=$(realpath "$1"); plugin=$(realpath "$2"); checker=$(realpath "$3")
printf '%s  %s\n' \
  f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$cap/argv.nul" \
  abdfdd19f5d73f1915dfd33744434169fd6263bcd55db764b18f22127c5b051c "$cap/env.nul" \
  2c861358f408f155014ad4e75734736f40d34d15b5200716bb301977dd46460d "$plugin" | sha256sum -c -
IFS= read -r cwd <"$cap/cwd"
[[ $cwd == /work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins ]]
mapfile -d '' original <"$cap/argv.nul"
[[ ${original[0]} == /work/tc09/bin/rustc ]]
test "$("${original[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
mkdir -m 700 "$4"; root=$(realpath "$4"); cp "$checker" "$root/checker"; chmod 500 "$root/checker"
stage=(FORGE_SCRATCH_X86_NONE_BUILTINS=1 "FORGE_BUILTINS_SCRATCH_ROOT=$root"
       "FORGE_BUILTINS_CHECKER=$root/checker" FORGE_ALLOW_PINNED_NOV09_PROBESTACK=1
       FORGE_STAGE_PINNED_QUAD_CMP=1 FORGE_STAGE_PINNED_QUAD_CMP_BIT_TRANSPORT=1)
cd "$cwd"
for mode in frontier repeat naked wrong-cgu div div-repeat div-naked; do
    case $mode in
        frontier|repeat) args=("${stage[@]}"); extra=(); receipt='CB_FRONTIER_END: 16 original CGUs';;
        naked) args=(); extra=(); receipt='native builtins frontier requires trusted scratch';;
        wrong-cgu) args=("${stage[@]}"); extra=(-Ccodegen-units=1); receipt='wrong or duplicate original owner';;
        div|div-repeat) args=("${stage[@]}" FORGE_STAGE_PINNED_QUAD_DIV_FRONTIER=1); extra=(); receipt='CB_FRONTIER_END: 16 original CGUs';;
        div-naked) args=(FORGE_STAGE_PINNED_QUAD_DIV_FRONTIER=1 FORGE_AUDIT_PINNED_BUILTINS_NATIVE_FRONTIER=0); extra=(); receipt='original Div integration is restricted to the no-output archive frontier';;
    esac
    out=$root/$mode; mkdir -m 700 "$out"
    argv=("${original[@]}")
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
    ((dirs == 1 && emits == 1))
    rc=0
    env -i PATH=/work/tc09/bin:/usr/bin:/bin LD_LIBRARY_PATH=/work/tc09/lib \
        FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_VERIFY=1 \
        FORGE_AUDIT_PINNED_BUILTINS_NATIVE_FRONTIER=1 "${args[@]}" \
        "${argv[@]}" "-Zcodegen-backend=$plugin" -Clto=off "${extra[@]}" \
        >"$root/$mode.stdout" 2>"$root/$mode.stderr" || rc=$?
    [[ $rc == 1 && -z $(find "$out" -mindepth 1 -print -quit) ]]
    grep -Fq "$receipt" "$root/$mode.stderr"
    case $mode in
        frontier|repeat) grep $'^CB_FRONTIER\t' "$root/$mode.stderr" >"$root/$mode.tsv";;
        div|div-repeat)
            grep -Fxq 'CB_DIV_FRONTIER: three original owners, two exact calls, and 13 .14 projections verified' "$root/$mode.stderr"
            grep $'^CB_FRONTIER\t' "$root/$mode.stderr" >"$root/$mode.tsv";;
        *) ! grep -q '^CB_FRONTIER' "$root/$mode.stderr";;
    esac
done
cmp "$root/frontier.tsv" "$root/repeat.tsv"
cmp "$root/div.tsv" "$root/div-repeat.tsv"
diff -u "$root/frontier.tsv" "$root/div.tsv" >"$root/div.diff" || test "$?" = 1
awk -F '\t' '
    FNR == NR { before[FNR] = $0; next }
    $0 != before[FNR] {
        if ($2 == "compiler_builtins.194c668b7234616b-cgu.12" &&
            $4 == "deferred original core Div primitive and five callers") ++changed
        else if ($2 == "compiler_builtins.194c668b7234616b-cgu.14" &&
            $0 !~ /float3div3divC4f128/) ++changed
        else exit 1
    }
    END {if (FNR != 16 || changed != 2) exit 1}
' "$root/frontier.tsv" "$root/div.tsv"
awk -F '\t' '
    $2 != sprintf("compiler_builtins.194c668b7234616b-cgu.%02d", NR-1) {exit 1}
    $3 == "ok" {if ($4 !~ /^[1-9][0-9]*$/) exit 1; ++ok; next}
    $3 == "blocked" {if (!$4) exit 1; ++blocked; next}
    {exit 1}
    END {if (NR != 16 || ok + blocked != 16) exit 1}
' "$root/frontier.tsv"
printf '%s  %s\n' 0dad7ce04e5c393fc03b5850e8e445876d4e762a0ffdf5c63ebfa84b87e67b46 "$root/frontier.tsv" | sha256sum -c -
cat "$root/frontier.tsv"
printf '%s  %s\n' 46d06dd55e26ef9312c88c2f8bdd5aaf05c4614d45343c776e3996423c02205c "$root/div.tsv" | sha256sum -c -
cat "$root/div.diff"
