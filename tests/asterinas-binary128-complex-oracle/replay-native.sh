#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# In the pinned Alpine OSDK scratch, replay the original inputs for the
# private numeric witness. The checker and provider inputs are not mutated.
set -euo pipefail
[ "$#" = 5 ] || {
    echo 'usage: replay-native.sh OSDK_CAPTURE FORGE_BACKEND CHECKER RUST_LLD NEW_OUTPUT' >&2
    exit 2
}
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
cap=$(realpath "$1"); plugin=$(realpath "$2"); checker=$(realpath "$3"); ld=$(realpath "$4")
mkdir -m 700 "$5"; root=$(realpath "$5"); cd "$root"
cp "$checker" checker; chmod 500 checker
audit=$src/../asterinas-binary128-add-oracle/audit-original-cgu-div-ir.sh
modes=(complex-stage-object complex-constructor complex-finite complex-sign complex-cmp-trait
       complex-scale-objects complex-ilogb-objects rint-arith-objects rint-eq-object
       fmod-mul mulassign-object primitive-objects)
pids=()
for mode in "${modes[@]}"; do
    dir=$root/capture-$mode; mkdir -m 700 "$dir"
    cp checker "$dir/checker"; chmod 500 "$dir/checker"
    bash "$audit" "$cap" "$dir" "$plugin" "$dir/checker" "$mode" >"$mode.log" 2>&1 &
    pids+=("$!")
done
for i in "${!pids[@]}"; do
    if ! wait "${pids[$i]}"; then cat "${modes[$i]}.log" >&2; exit 1; fi
done
bash "$src/../asterinas-binary128-cmp-oracle/emit-cmp.sh" "$cap" "$root/cmp-provider" "$plugin" >cmp-provider.log
bash "$src/../asterinas-binary128-mul-oracle/emit-mul.sh" "$cap" "$root/mul-provider" "$plugin" >mul-provider.log
bash "$src/../asterinas-binary128-add-oracle/emit-quad-add.sh" "$cap" "$root/addsub-provider" "$plugin" sub >addsub-provider.log
p() { printf 'capture-%s/%s' "$1" "$1"; }
mkdir -m 700 raw
cp "$(p complex-stage-object)/complex-div-06.o" "$(p complex-constructor)/complex-new-08.o" \
    "$(p complex-finite)/complex-finite-00.o" "$(p complex-sign)/complex-sign-00.o" raw/
cp "$(p complex-cmp-trait)"/complex-cmp-witness/{is-nan,is-infinite,ne}.o \
    "$(p complex-scale-objects)"/complex-scale-witness/*.o "$(p complex-ilogb-objects)"/complex-ilogb-witness/*.o raw/
cp "$(p rint-arith-objects)"/rint-arithmetic-witness/*.o "$(p rint-eq-object)/eq-03.o" \
    "$(p fmod-mul)"/fmod-mul-witness/*.o "$(p mulassign-object)/mulassign-12.o" \
    "$(p primitive-objects)"/div-numeric-witness/*.o raw/
cp cmp-provider/forge-quad-cmp-probe.o mul-provider/forge-quad-mul-probe.o addsub-provider/forge-quad-sub-probe.o raw/
sh "$src/prepare-native.sh" "$root/raw" "$root/link-input"
sh "$src/run-native.sh" "$root/link-input" "$ld" "$root/numeric"
