#!/usr/bin/env bash
# Replay the exact Nov 9 Asterinas compiler-builtins input. No archive publication.
set -euo pipefail
cap=${1:?CAPTURE} root=${2:?PRIVATE_SCRATCH_ROOT}
plugin=${3:?EXACT_BACKEND} checker=${4:?PRIVATE_EXISTING_CHECKER}
mode=${5:?REPLAY_MODE}
[[ $cap == /* && $root == /* && $plugin == /* && $checker == "$root/"* && -f $plugin && -f $checker ]]
out=$root/$mode
readonly ilogb_hashes=$(dirname "$(realpath "$0")")/../asterinas-binary128-complex-oracle/ilogb-native.sha256
printf '%s  %s\n' \
  f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$cap/argv.nul" \
  abdfdd19f5d73f1915dfd33744434169fd6263bcd55db764b18f22127c5b051c "$cap/env.nul" \
  "954d3d707596c1bd0e21266189fc6390b3170bde38ccb76d75bfbb31754c7e9f" "$plugin" | sha256sum -c -
IFS= read -r cwd < "$cap/cwd"
readonly expected=/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins
[[ $cwd == "$expected" ]]
mapfile -d '' argv < "$cap/argv.nul"
[[ ${argv[0]} == /work/tc09/bin/rustc ]]
test "$("${argv[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
stage=(FORGE_SCRATCH_X86_NONE_BUILTINS=1 "FORGE_BUILTINS_SCRATCH_ROOT=$root" "FORGE_BUILTINS_CHECKER=$checker" FORGE_ALLOW_PINNED_NOV09_PROBESTACK=1)
extra=()
bits=("${stage[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_SHARED=1 FORGE_AUDIT_PINNED_QUAD_DIV_BITS=1)
case $mode in
 rint-owners) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_RINT_OWNERS=1 FORGE_VERIFY=1); receipt='QRI_END:';;
 fmod-owners) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS=1 FORGE_VERIFY=1); receipt='QFM_END:';;
 complex-owners) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_VERIFY=1); receipt='QCD_END:';;
 complex-stage) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE=1 FORGE_VERIFY=1); receipt='QCD_STAGE_END:';;
 complex-stage-object) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE_OBJECT=1 FORGE_VERIFY=1); receipt='QCD_STAGE_OBJECT_END:';;
 complex-stage-object-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE_OBJECT=1); receipt='complex census requires the selected Div primitive alone';;
 complex-cmp) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP=1 FORGE_VERIFY=1); receipt='QCD_CMP_END:';;
 complex-cmp-trait) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP_TRAIT=1 FORGE_VERIFY=1); receipt='QCD_CMP_END:';;
 complex-cmp-trait-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP_TRAIT=1); receipt='complex census requires the selected Div primitive alone';;
 complex-scale) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE=1 FORGE_VERIFY=1); receipt='QCD_SCALE_END:';;
 complex-scale-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE_OBJECTS=1 FORGE_VERIFY=1); receipt='QCD_SCALE_OBJECTS_END:';;
 complex-finite) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_FINITE=1 FORGE_VERIFY=1); receipt='QCD_FINITE_END:';;
 complex-ilogb) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB=1 FORGE_VERIFY=1); receipt='QCD_ILOGB_END:';;
 complex-ilogb-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB_OBJECTS=1 FORGE_VERIFY=1); receipt='QCD_ILOGB_OBJECTS_END:';;
 complex-ilogb-objects-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB_OBJECTS=1); receipt='complex census requires the selected Div primitive alone';;
 complex-ilogb-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB=1); receipt='complex census requires the selected Div primitive alone';;
 complex-ilogb-mixed) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_FINITE=1 FORGE_VERIFY=1); receipt='complex census requires the selected Div primitive alone';;
 complex-finite-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_FINITE=1); receipt='complex census requires the selected Div primitive alone';;
 complex-finite-mixed) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_FINITE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_SIGN=1 FORGE_VERIFY=1); receipt='complex census requires the selected Div primitive alone';;
 complex-sign) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_SIGN=1 FORGE_VERIFY=1); receipt='QCD_SIGN_END:';;
 complex-sign-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_SIGN=1); receipt='complex census requires the selected Div primitive alone';;
 complex-stage-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE=1); receipt='complex census requires the selected Div primitive alone';;
 complex-cmp-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP=1); receipt='complex census requires the selected Div primitive alone';;
 complex-scale-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE=1); receipt='complex census requires the selected Div primitive alone';;
 complex-scale-objects-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE_OBJECTS=1); receipt='complex census requires the selected Div primitive alone';;
 complex-cmp-mixed) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP=1 FORGE_VERIFY=1); receipt='complex census requires the selected Div primitive alone';;
 complex-constructor) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_COMPLEX_CONSTRUCTOR=1 FORGE_VERIFY=1); receipt='QCD_END:';;
 complex-constructor-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_CONSTRUCTOR=1); receipt='complex census requires the selected Div primitive alone';;
 complex-owners-naked) args=(FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS=1); receipt='complex census requires the selected Div primitive alone';;
 fmod-stage|fmod-objects|fmod-link-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_FMOD_STAGE=1 FORGE_VERIFY=1); receipt='QFM_STAGE_END:'
   if [[ $mode == fmod-objects || $mode == fmod-link-objects ]]; then args+=(FORGE_AUDIT_PINNED_QUAD_FMOD_STAGE_OBJECTS=1); fi
   if [[ $mode == fmod-link-objects ]]; then args+=(FORGE_AUDIT_PINNED_QUAD_FMOD_REUSE_DIV=1); fi;;
 fmod-int) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_FMOD_INT=1 FORGE_VERIFY=1); receipt='QFM_INT_END:';;
 fmod-int-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_FMOD_INT=1 FORGE_AUDIT_PINNED_QUAD_FMOD_INT_OBJECTS=1 FORGE_VERIFY=1); receipt='QFM_INT_OBJECTS_END:';;
 fmod-int-objects-naked) args=(FORGE_AUDIT_PINNED_QUAD_FMOD_INT_OBJECTS=1); receipt='fmod census requires the selected Div primitive';;
 fmod-stage-naked) args=(FORGE_AUDIT_PINNED_QUAD_FMOD_STAGE_OBJECTS=1); receipt='fmod census requires the selected Div primitive';;
 fmod-mul) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_FMOD_MUL=1 FORGE_VERIFY=1); receipt='QFM_END:';;
 fmod-mul-naked) args=(FORGE_AUDIT_PINNED_QUAD_FMOD_MUL=1); receipt='fmod census requires the selected Div primitive';;
 fmod-owners-naked) args=(FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS=1); receipt='fmod census requires the selected Div primitive';;
 rint-stage|rint-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_RINT_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_RINT_STAGE=1 FORGE_VERIFY=1); receipt='QRI_STAGE_END:'
   if [[ $mode == rint-objects ]]; then args+=(FORGE_AUDIT_PINNED_QUAD_RINT_TEST_OBJECTS=1); fi;;
 rint-stage-naked) args=(FORGE_AUDIT_PINNED_QUAD_RINT_TEST_OBJECTS=1); receipt='native rounding requires the original owner census';;
 rint-eq|rint-eq-object) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_RINT_OWNERS=1 FORGE_VERIFY=1); receipt='QRI_EQ_END:'
   args+=(FORGE_AUDIT_PINNED_QUAD_RINT_EQ=1)
   if [[ $mode == rint-eq-object ]]; then args+=(FORGE_AUDIT_PINNED_QUAD_RINT_EQ_OBJECT=1); fi;;
 rint-eq-naked) args=(FORGE_AUDIT_PINNED_QUAD_RINT_EQ_OBJECT=1); receipt='rint equality requires the original owner census';;
 rint-arith|rint-arith-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_RINT_OWNERS=1 FORGE_VERIFY=1); receipt='QRI_ARITH_END:'
   args+=(FORGE_AUDIT_PINNED_QUAD_RINT_ARITH=1)
   if [[ $mode == rint-arith-objects ]]; then args+=(FORGE_AUDIT_PINNED_QUAD_RINT_ARITH_OBJECTS=1); fi;;
 rint-arith-naked) args=(FORGE_AUDIT_PINNED_QUAD_RINT_ARITH_OBJECTS=1); receipt='rint arithmetic requires the original owner census and its staged Div proof';;
 rint-owners-naked) args=(FORGE_AUDIT_PINNED_QUAD_RINT_OWNERS=1); receipt='rint original census requires the selected Div primitive without object export';;
 default) args=(); receipt='recursive freestanding soft-float lowering';;
 staged) args=("${stage[@]}"); receipt='freestanding x86-64 supports integer ABI and values only';;
 div-bits) args=("${bits[@]}"); receipt='QDI_BITS_END:';;
 div-bits-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_BITS=1); receipt='Div bit diagnostic requires the shared Div diagnostic';;
 pow-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_MULASSIGN_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_POW_STAGE=1 FORGE_AUDIT_PINNED_QUAD_POW_TEST_OBJECTS=1 FORGE_VERIFY=1); receipt='QPI_STAGE_END:';;
 pow-objects-naked) args=(FORGE_AUDIT_PINNED_QUAD_POW_TEST_OBJECTS=1); receipt='Pow numeric witness requires the selected original Pow stage';;
 pow-stage) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_MULASSIGN_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_POW_STAGE=1 FORGE_VERIFY=1); receipt='QPI_STAGE_END:';;
 pow-stage-naked) args=(FORGE_AUDIT_PINNED_QUAD_POW_STAGE=1); receipt='Pow native stage requires the selected MulAssign without object export';;
 mulassign) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_MULASSIGN_ORIGINAL=1 FORGE_VERIFY=1); receipt='QPI_MULASSIGN_END:';;
 mulassign-object) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_MULASSIGN_ORIGINAL=1 FORGE_AUDIT_PINNED_QUAD_MULASSIGN_TEST_OBJECT=1 FORGE_VERIFY=1); receipt='QPI_MULASSIGN_END:';;
 mulassign-naked) args=(FORGE_AUDIT_PINNED_QUAD_MULASSIGN_ORIGINAL=1); receipt='MulAssign diagnostic requires the original Pow and Div census';;
 pow-original) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL=1 FORGE_VERIFY=1); receipt='QPI_END:';;
 pow-original-naked) args=(FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL=1); receipt='Pow original census requires the selected Div primitive without object export';;
 primitive) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_VERIFY=1); receipt='QDI_PRIMITIVE_END:';;
 primitive-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_TEST_OBJECTS=1 FORGE_VERIFY=1); receipt='QDI_PRIMITIVE_END:';;
 primitive-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE=1); receipt='Div primitive requires the selected original native closure';;
 div-objects) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_AUDIT_PINNED_QUAD_DIV_TEST_OBJECTS=1 FORGE_VERIFY=1); receipt='QDI_NUMERIC_OBJECTS_END:';;
 div-objects-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_TEST_OBJECTS=1); receipt='Div numeric witness requires the selected native closure';;
 div-closure) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1 FORGE_VERIFY=1); receipt='QDI_CLOSURE_END:';;
 div-closure-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED=1); receipt='Div closure diagnostic requires the original provider census';;
 div-providers) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1 FORGE_VERIFY=1); receipt='QDI_NATIVE_END:';;
 div-providers-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS=1); receipt='Div provider census requires the native diagnostic';;
 div-native) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1 FORGE_VERIFY=1); receipt='QDI_NATIVE_END:';;
 div-native-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE=1); receipt='Div native diagnostic requires the selected IR diagnostic';;
 div-ir) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1 FORGE_VERIFY=1); receipt='QDI_IR_END:';;
 div-ir-wrong-cgu) args=("${bits[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_IR=1); extra=(-Ccodegen-units=1); receipt='QDI_REFUSED: expected 16 original CGUs';;
 div-ir-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_IR=1); receipt='Div IR diagnostic requires the exact bit and inbound diagnostics';;
 div) args=("${stage[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1); receipt='QDI_END:';;
 div-shared) args=("${stage[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_SHARED=1); receipt='QDI_SHARED_END:';;
 div-shared-wrong-cgu) args=("${stage[@]}" FORGE_AUDIT_PINNED_QUAD_DIV_OWNERS=1 FORGE_AUDIT_PINNED_QUAD_DIV_SHARED=1); extra=(-Ccodegen-units=1); receipt='QDI_REFUSED: expected 16 original CGUs';;
 div-shared-naked) args=(FORGE_AUDIT_PINNED_QUAD_DIV_SHARED=1); receipt='Shared Div diagnostic requires the original Div owner diagnostic';;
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
if [[ $mode == complex-stage-object ]]; then
    test -f "$out/complex-div-06.o"
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-div-06.o -print)"
elif [[ $mode == complex-ilogb-objects ]]; then
    test -d "$out/complex-ilogb-witness"
    test "$(find "$out/complex-ilogb-witness" -maxdepth 1 -name '*.o' | wc -l)" -eq 9
    (cd "$out/complex-ilogb-witness"; sha256sum -c "$ilogb_hashes")
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-ilogb-witness -print)"
elif [[ $mode == complex-finite ]]; then
    test -f "$out/complex-finite-00.o"
    grep -Fx $'QCD_FINITE_NATIVE\t7248\t287b7a57eece300e9741637da5dd327f00e85c715e3c1fb253a1b8265abb79d5' "$out/stderr"
    printf '%s  %s\n' 47807843220b263db7944c5bda63f9f2ebd383f8ac9599573b713cc58ff45c41 "$out/complex-finite-00.o" | sha256sum -c -
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-finite-00.o -print)"
elif [[ $mode == complex-sign ]]; then
    test -f "$out/complex-sign-00.o"
    grep -Fx $'QCD_SIGN_NATIVE\t4936\t68be8edfa5c84c2fda3d1e415ca14443d255b7468ac1318492d989c013df20ef' "$out/stderr"
    printf '%s  %s\n' 00db1bd02966b794872e6a356e168bfb1e626b08b0a1ca1ad26b8bb3d1b16928 "$out/complex-sign-00.o" | sha256sum -c -
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-sign-00.o -print)"
elif [[ $mode == complex-scale-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-scale-witness -print)"
    for group in 00 01 03 09 14; do test -f "$out/complex-scale-witness/scale-$group.o"; done
    test "$(find "$out/complex-scale-witness" -mindepth 1 -maxdepth 1 | wc -l)" -eq 5
    grep $'^QCD_SCALE_PROVIDER_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx '909573bb3b8101c544546d9c56f61e821093fae4b9dee5727525ebc214dcb5e7  -'
elif [[ $mode == complex-cmp || $mode == complex-cmp-trait ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-cmp-witness -print)"
    for leaf in is-nan is-infinite ne lt; do test -f "$out/complex-cmp-witness/$leaf.o"; done
    test "$(find "$out/complex-cmp-witness" -mindepth 1 -maxdepth 1 | wc -l)" -eq 4
    test "$(grep -c $'^QCD_CMP_NATIVE\t' "$out/stderr")" -eq 4
elif [[ $mode == complex-constructor ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name complex-new-08.o -print)"
    test -f "$out/complex-new-08.o"
elif [[ $mode == fmod-int-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name fmod-int-witness -print)"
    test "$(find "$out/fmod-int-witness" -maxdepth 1 -type f -name 'int-??.o' | wc -l)" -eq 8
elif [[ $mode == fmod-objects || $mode == fmod-link-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name fmod-witness -print)"
    test "$(find "$out/fmod-witness" -maxdepth 1 -type f -name 'fmod-??.o' | wc -l)" -eq 15
elif [[ $mode == fmod-mul ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name fmod-mul-witness -print)"
    test "$(find "$out/fmod-mul-witness" -maxdepth 1 -type f -name 'mul-12.o' | wc -l)" -eq 1
elif [[ $mode == rint-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name rounding-witness -print)"
    test "$(find "$out/rounding-witness" -maxdepth 1 -type f -name 'rint-*.o' | wc -l)" -eq 8
elif [[ $mode == rint-eq-object ]]; then
    test -f "$out/eq-03.o"
    printf "%s  %s\n" e4112eba3c8500787b301895cc1da40412a71c6dae8e701a921ae82b613b8f8f "$out/eq-03.o" | sha256sum -c -
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name eq-03.o -print)"
elif [[ $mode == rint-arith-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name rint-arithmetic-witness -print)"
    test "$(find "$out/rint-arithmetic-witness" -maxdepth 1 -type f | wc -l)" -eq 2
    printf '%s  %s\n' \
       45f8eccee9bba1ed7e7abda5a27b6b1c0689676313b639711a7762bdcddef2fc "$out/rint-arithmetic-witness/add-12.o" \
       579584d13f2024f63c21e69124b19a87abd52c7de9f8254a5bcbef2e464a3d43 "$out/rint-arithmetic-witness/sub-12.o" | sha256sum -c -
elif [[ $mode == pow-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name pow-numeric-witness -print)"
    test "$(find "$out/pow-numeric-witness" -mindepth 1 -maxdepth 1 -type f -name 'pow-*.o' | wc -l)" -eq 4
elif [[ $mode == mulassign-object ]]; then
    test -f "$out/mulassign-12.o"
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name mulassign-12.o -print)"
elif [[ $mode == div-objects || $mode == primitive-objects ]]; then
    test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout ! -name div-numeric-witness -print)"
    test "$(find "$out/div-numeric-witness" -mindepth 1 -maxdepth 1 -type f -name 'div-*.o' | wc -l)" -eq 12
    if [[ $mode == primitive-objects ]]; then
        test -f "$out/div-numeric-witness/primitive-12.o" && test ! -L "$out/div-numeric-witness/primitive-12.o"
    else
        test ! -e "$out/div-numeric-witness/primitive-12.o"
    fi
else
test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout -print)"
fi
if [[ $mode == complex-cmp-trait-naked || $mode == complex-stage-object-naked || $mode == complex-ilogb-objects-naked || $mode == complex-ilogb-naked || $mode == complex-ilogb-mixed || $mode == complex-finite-naked || $mode == complex-finite-mixed || $mode == complex-sign-naked || $mode == complex-owners-naked || $mode == complex-constructor-naked || $mode == complex-stage-naked || $mode == complex-cmp-naked || $mode == complex-scale-naked || $mode == complex-scale-objects-naked || $mode == complex-cmp-mixed ]]; then
    ! grep -q '^QCD_' "$out/stderr"
elif [[ $mode == complex-cmp-trait || $mode == complex-stage-object || $mode == complex-ilogb-objects || $mode == complex-ilogb || $mode == complex-finite || $mode == complex-sign || $mode == complex-owners || $mode == complex-constructor || $mode == complex-stage || $mode == complex-cmp || $mode == complex-scale || $mode == complex-scale-objects ]]; then
    grep -E '^QCD_(SRET|ROW)' "$out/stderr" | sha256sum | grep -Fx '8585f906fb1c2b095a4f42f03582dacf6d5139d366bef337de2d8f315487d0a9  -'
    if [[ $mode == complex-ilogb ]]; then
        grep -F $'QCD_ILOGB_VOLATILE\t2\t1\t8' "$out/stderr"
        grep '^QCD_ILOGB_' "$out/stderr" | sha256sum | grep -Fx '2e13f11b0bd2c306badd111db8628c0c88d558bd828079303195daf336c1d4de  -'
    fi
    if [[ $mode == complex-scale || $mode == complex-scale-objects ]]; then
        grep -Fx $'QCD_SCALE_ARITH\t6\t2' "$out/stderr"
        grep -Fx $'QCD_SCALE_NATIVE\t12920\tfc8996adda18863f51a25f9a8a96159d5c8f59decddc8c83de116451c2d4a624' "$out/stderr"
        grep $'^QCD_SCALE_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx '5fa615cf779bdcdb175446125c6100a4ed85437f9cd7197b191738b203acedec  -'
    fi
    if [[ $mode == complex-stage || $mode == complex-stage-object ]]; then
        grep -Fx $'QCD_STAGE_ARITH\t2\t4\t3\t20' "$out/stderr"
        grep -Fx $'QCD_STAGE_NATIVE\t19856\tae6f8e4844e77741c863465c827fdedb3550aa88cba9a9250d0c1e16c7a47f94' "$out/stderr"
        grep $'^QCD_STAGE_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx '7987ab19687c16328fd990d5ccfa822745480213f2fe43b5e3061868746324bb  -'
    fi
    if [[ $mode == complex-constructor ]]; then
        grep -Fx $'QCD_CONSTRUCTOR_NATIVE\t2136\t3b0bf56f6d27df695bf244099cbd748c2a9a5d70d227f1ab981c68729b39a8cc' "$out/stderr"
        printf '%s  %s\n' ec6691c678ee6816d1c5ab9b00c7dbd107f1d5a2edee4761bc4e499488ace72e "$out/complex-new-08.o" | sha256sum -c -
    fi
    grep -F $'QCD_SRET\tpublic\t' "$out/stderr"
    grep -F $'QCD_SRET\tgeneric\t' "$out/stderr"
    test "$(grep $'^QCD_ROW\tE\t1822944698280730987:11378569037821927640:Discriminant(0):\[f128\]\t\(19\|25\)\t487512371845802820:13207065961367959220:' "$out/stderr" | wc -l)" -eq 2
elif [[ $mode == fmod-owners-naked || $mode == fmod-mul-naked || $mode == fmod-stage-naked || $mode == fmod-int-objects-naked ]]; then
    ! grep -q '^QFM_' "$out/stderr"
elif [[ $mode == fmod-int || $mode == fmod-int-objects ]]; then
    grep -Fx $'QFM_INT_LEDGER\t9087f419e1f2e8ac7e015dabfe3fa48b6c492881db87c5fbef6540bbc81af746' "$out/stderr"
    if [[ $mode == fmod-int-objects ]]; then
        test "$(grep -c $'^QFM_STAGE_LOWER\t' "$out/stderr")" -eq 18
        grep $'^QFM_STAGE_NATIVE\t' "$out/stderr" | sha256sum | grep -Fx 'bfb5f461cbead15c26e76c3304a966a9e1fe42cc858bf61f8ab15121fd5327b0  -'
        grep $'^QFM_STAGE_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx '3a431e15f6d709c67af87ec4e1dcb858d2dc57641571ee1f181f5b277071cbb4  -'
    fi
elif [[ $mode == fmod-owners || $mode == fmod-mul || $mode == fmod-stage || $mode == fmod-objects || $mode == fmod-link-objects ]]; then
    grep $'^QFM_ROW\t' "$out/stderr" | sha256sum | grep -Fx '5d0fbb549d5c02a8d1a8bf6aade04f4889554dffea91eac4fe654fa31b71e24f  -'
    if [[ $mode == fmod-stage || $mode == fmod-objects ]]; then
        test "$(grep -c $'^QFM_STAGE_LOWER\t' "$out/stderr")" -eq 152
        grep $'^QFM_STAGE_NATIVE\t' "$out/stderr" | sha256sum | grep -Fx '1f511590505ca85e17b0a260e0cd1d6b03fd5f73ab8b5caeff60666fd6e97450  -'
        grep $'^QFM_STAGE_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx '1187bb62d017a3afc7654358f690a35ffce67ad8a3cb80110b036ac75636e7aa  -'
    fi
    if [[ $mode == fmod-link-objects ]]; then
        test "$(grep -c $'^QFM_SHARED_DIV\t' "$out/stderr")" -eq 26
        test "$(grep -c $'^QFM_STAGE_LOWER\t' "$out/stderr")" -eq 126
        grep $'^QFM_STAGE_NATIVE\t' "$out/stderr" | sha256sum | grep -Fx 'dfb72de449ce35d27e69aa27870d6a2133733c2ec8b702c90fcb88c67e19f8a5  -'
        grep $'^QFM_STAGE_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx '9fa75cc2d38aaf389a172d40d206f4ebf30937facf3a3c482167dd5528eeaf55  -'
        grep $'^QFM_SHARED_DIV\t' "$out/stderr" | sha256sum | grep -Fx '12b32063bc234bdf718f632552ce4ebeb566446fff722e50075e0d9070321c1c  -'
    fi
    if [[ $mode == fmod-mul ]]; then grep $'^QFM_MUL_NATIVE\t' "$out/stderr"; fi
    grep -F $'QFM_ROW\tE\t1822944698280730987:11182447896290296811:Discriminant(0):[f128]\t16\t487512371845802820:13207065961367959220:' "$out/stderr"
elif [[ $mode == rint-stage-naked || $mode == rint-owners-naked || $mode == rint-arith-naked || $mode == rint-eq-naked ]]; then
    ! grep -q '^QRI_' "$out/stderr"
elif [[ $mode == div ]]; then
    test "$(grep -c '^QDI_OWNER' "$out/stderr")" -eq 3
    test "$(grep -c '^QDI_EDGE' "$out/stderr")" -eq 2
    ! grep -q QDI_REFUSED "$out/stderr"
    grep -F $'QDI_OWNER\t0\t2978375878768944623\tcompiler_builtins.194c668b7234616b-cgu.06\tWeakAny\tDefault\t__divtf3\t' "$out/stderr"
    grep -F $'QDI_OWNER\t1\t1240360084284758336\tcompiler_builtins.194c668b7234616b-cgu.14\tExternal\tHidden\t' "$out/stderr"
    grep -F $'QDI_OWNER\t2\t12569793887556023740\tcompiler_builtins.194c668b7234616b-cgu.14\tInternal\tDefault\t' "$out/stderr"
    grep -E '^QDI_EDGE' "$out/stderr"
elif [[ $mode == rint-owners || $mode == rint-stage || $mode == rint-objects || $mode == rint-arith* || $mode == rint-eq* ]]; then
    grep -Fx $'QRI_LAYOUT\t1822944698280730987:15494859977412619701:Discriminant(0):[f128]\t32\t16\tval@0/f128\tstatus@16/1' "$out/stderr"
    grep -Fx $'QRI_ROW\tE\t1822944698280730987:15494859977412619701:Discriminant(0):[f128]\t0\t487512371845802820:13207065961367959220:Discriminant(0):[]' "$out/stderr"
    test "$(grep -c $'^QRI_ROW\tN\t' "$out/stderr")" -eq 22
    test "$(grep -c $'^QRI_ROW\tE\t' "$out/stderr")" -eq 28
    test "$(grep -c $'^QRI_ROW\tO\t' "$out/stderr")" -eq 22
    test "$(grep -c $'^QRI_ROW\tF\t' "$out/stderr")" -eq 3
    grep -E '^QRI_(LAYOUT|ROW)' "$out/stderr" | sha256sum | grep -Fx 'ca283a48d02c8639ce1dd2361f558430a2245d2d48de524310dc1895caeddbff  -'
    if [[ $mode == rint-stage || $mode == rint-objects ]]; then
        test "$(grep -c $'^QRI_STAGE_LOWER\t' "$out/stderr")" -eq 18
        grep $'^QRI_STAGE_NATIVE\t' "$out/stderr" | sha256sum | grep -Fx 'e1050a45af30f8410af02f56b9916c68853eefa81ece3503183bcf0f42a602d4  -'
        grep $'^QRI_STAGE_IMPORT\t' "$out/stderr" | sha256sum | grep -Fx 'e4c374c5479fe3d089ca7b20eae1c1ec3e8a218e4d62761c4ad194dcc38f1275  -'
    elif [[ $mode == rint-arith* ]]; then
        test "$(grep -c $'^QRI_ARITH_NATIVE\t' "$out/stderr")" -eq 2
        grep -E '^QRI_ARITH_NATIVE' "$out/stderr"
    elif [[ $mode == rint-eq* ]]; then
        test "$(grep -c $'^QRI_EQ_NATIVE\t' "$out/stderr")" -eq 1
        grep -E '^QRI_EQ_NATIVE' "$out/stderr"
    fi
elif [[ $mode == pow-stage || $mode == pow-objects ]]; then
    grep -Fx $'QPI_STAGE_WIRES\t1\t1\t1\t2' "$out/stderr"
    test "$(grep -c '^QPI_STAGE_NATIVE[[:space:]]' "$out/stderr")" -eq "$([[ $mode == pow-objects ]] && printf 4 || printf 2)"
    grep -E '^QPI_STAGE_NATIVE[[:space:]]' "$out/stderr"
elif [[ $mode == mulassign || $mode == mulassign-object ]]; then
    grep -E '^QPI_(MUL_ROOT_OWNER|MULASSIGN_(MIR|NATIVE))' "$out/stderr"
    test "$(grep -c '^QPI_MULASSIGN_NATIVE' "$out/stderr")" -eq 1
    grep -Fx $'QPI_MUL_ROOT_OWNER\tcompiler_builtins.194c668b7234616b-cgu.12\t(1822944698280730987, 274921645849867640)' "$out/stderr"
    grep -Eq '^QPI_MULASSIGN_NATIVE[[:space:]].*[[:space:]]2296[[:space:]]68b9cd6ade6bc9688dba6bc81d217dda3028ebea75b1a9f48d631f5a4d0945cd$' "$out/stderr"
    if [[ $mode == mulassign-object ]]; then
        printf '%s  %s\n' cd40429c8f78d1e6ae8f29096c4951f17fe15bafea226f530b0cd4e0860957a1 "$out/mulassign-12.o" | sha256sum -c -
    fi
elif [[ $mode == pow-original ]]; then
    grep -Fx $'QPI_COUNTS\t8\t9\t2' "$out/stderr"
    grep -E '^QPI_(OWNER|NO_ORIGINAL_ITEM|COUNTS)' "$out/stderr" | sha256sum | grep -F 'f8fd5dc0e13f8340de5d1a09667e9ab506baaff2a2b7c8cb03b172d511b4a681'
elif [[ $mode == primitive || $mode == primitive-objects ]]; then
    grep -Fx $'QDI_PRIMITIVE_CALLER_COUNT\t5' "$out/stderr"
    test "$(grep -c '^QDI_PRIMITIVE_NATIVE' "$out/stderr")" -eq 1
    grep -E '^QDI_PRIMITIVE_(OWNER|NATIVE)' "$out/stderr"
    grep -E '^QDI_PRIMITIVE_NATIVE[[:space:]].*[[:space:]]2256[[:space:]]d437e4bcf2c98b7c6dbc2dc6fb9b8c458e75c6744a71180b049915d1cccd1a3b$' "$out/stderr"
elif [[ $mode == div-closure || $mode == div-objects ]]; then
    grep -Fx $'QDI_CLOSURE_SUMMARY\t6\t12\t70\t44' "$out/stderr"
    grep -E '^QDI_CLOSURE_(UNIT|SUMMARY)' "$out/stderr" | sha256sum | grep -F '2408dd1d4d16fdb051011a703899aa59d81763b02191d62ddc4282ddc3f6dedb'
elif [[ $mode == div-native || $mode == div-providers ]]; then
    test "$(grep -c '^QDI_NATIVE_OBJ' "$out/stderr")" -eq 2
    grep -Fx $'QDI_NATIVE_OBJ\t6\t2096\t92c901cecc8afe267bb5a6232bd4d785cf6b64d8f063464f3d057342d809046d' "$out/stderr"
    grep -Fx $'QDI_NATIVE_OBJ\t14\t34248\t418d3b2b7e82af6208981cec5cfeff0522632422eaf09640662da4d2e7f3d137' "$out/stderr"
    grep -Fx $'QDI_NATIVE_SYMBOL\t6\t__divtf3\tDynamic\ttrue\tfalse' "$out/stderr"
    test "$(grep -c '^QDI_NATIVE_RELOC' "$out/stderr")" -eq 9
    test "$(awk -F '\t' '$1=="QDI_NATIVE_SYMBOL" && $2==14 && $6=="true"{++n} END{print n}' "$out/stderr")" -eq 54
    ! grep -E '^QDI_NATIVE_RELOC.*__divtf3[[:space:]]' "$out/stderr" | grep -q -F $'\t__divtf3\t'
    if [[ $mode == div-providers ]]; then
        test "$(grep -c '^QDI_PROVIDER_COUNT' "$out/stderr")" -eq 55
        test "$(grep -c '^QDI_PROVIDER[[:space:]]' "$out/stderr")" -eq 85
        grep -Fx $'QDI_PRIMITIVE_CALLER_COUNT\t5' "$out/stderr"
        awk -F '\t' '
          $1=="QDI_PROVIDER_COUNT" { seen[$2 FS $3]=1 }
          $1=="QDI_PROVIDER" {
            n=split($4, owner, ".");
            if ($5=="External" || ($5=="Internal" && owner[n]+0==$2)) eligible[$2 FS $3]++
          }
          END { for (x in seen) if (eligible[x]!=1) exit 1 }
        ' "$out/stderr"
        grep -E '^QDI_(PROVIDER|PRIMITIVE_(OWNER|CALLER))' "$out/stderr" | LC_ALL=C sort | sha256sum | grep -F 'df48d5d2ff650c9696f4412604d15d1df657f1c2b1d0d4ded78de3d6b9ea1953'
    else
        ! grep -q '^QDI_PROVIDER' "$out/stderr"
    fi
    grep -E '^QDI_NATIVE_RELOC' "$out/stderr"
elif [[ $mode == div-bits || $mode == div-ir ]]; then
    test "$(grep -c '^QDI_BIT_EDGE' "$out/stderr")" -eq 13
    test "$(grep -c '^QDI_WIRE' "$out/stderr")" -eq 3
    test "$(grep -c '^QDI_DIRECT_INBOUND' "$out/stderr")" -eq 2
    test "$(grep -c '^QDI_PRIMITIVE_INBOUND' "$out/stderr")" -eq 1
    grep -Fx $'QDI_PRIMITIVE_INBOUND\t13207065961367959220\t<f128 as Div>::div\t0\t0' "$out/stderr"
    if [[ $mode == div-ir ]]; then
        grep -Fx $'QDI_IR_CGU\t6\t1\t0x0000' "$out/stderr"
        grep -Fx $'QDI_IR_CGU\t14\t3\t0x1fff' "$out/stderr"
        ! grep -q 'QDI_BITS_END' "$out/stderr"
    else
        ! grep -Eq 'QDI_IR_CGU|QDI_IR_END' "$out/stderr"
    fi
elif [[ $mode == div-shared ]]; then
    test "$(grep -c '^QDI_SHARED_EDGE' "$out/stderr")" -eq 7
    test "$(grep -c '^QDI_SHARED_ABI' "$out/stderr")" -eq 7
    test "$(grep -c '^QDI_SHARED_OWNER_COUNT' "$out/stderr")" -eq 4
    ! grep -q QDI_REFUSED "$out/stderr"
    grep -E '^QDI_SHARED_(EDGE|OWNER|OWNER_COUNT)' "$out/stderr"
else
    ! grep -Eq 'QDI_END|QDI_SHARED_END|QDI_BITS_END|QDI_IR_END|QDI_NATIVE_END|QDI_CLOSURE_END|QDI_NUMERIC_OBJECTS_END|QDI_PRIMITIVE_END|QPI_END|QPI_MULASSIGN_END|QPI_STAGE_END' "$out/stderr"
fi
sha256sum "$out/stderr"
