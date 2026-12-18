#!/bin/sh
# Store-safety matrix on the release fixture. usage: matrix-fixture.sh OUTDIR  (SCRATCH, FORGE_ROOT set)
# Each case builds into the SAME target path (tA for source copy A, tB for copy B), so byte comparisons
# separate "same path" from "different source path". Mutations are judged against a --no-store oracle
# built from the same mutated source; hit/miss counts alone never decide a verdict.
set -u
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
. "$here/matrix-lib.sh"
OUT=$1
REC=$OUT/matrix-fixture.tsv
M=$SCRATCH/m
mkdir -p "$OUT"
: >"$REC"
rm -rf "$M"; mkdir -p "$M/P"
cp -R "$here/fixture/." "$M/P/"
reset() { rm -rf "$M/$1"; mkdir -p "$M/$1"; cp -R "$M/P/." "$M/$1/"; }
reset A; reset B
A=$M/A; B=$M/B; TA=$M/tA; TB=$M/tB
unset RUSTFLAGS

# ---- references (stores off) ---------------------------------------------------------------
bsnap ref-A1 "$A" "$TA" none
cp "$TA/$tgt/release/fx-bin" "$OUT/.ref-A.bin"
bsnap ref-A2 "$A" "$TA" none
cmp_sums ref-A1 ref-A2 fixed-path-nostore-repeat
bsnap ref-B1 "$B" "$TB" none
cmp_sums ref-A1 ref-B1 cross-source-path-nostore
bsnap ref-llvm "$A" "$TA" none --llvm
S1=$SCRATCH/fstore-m1
rm -rf "$S1"; mkdir -p "$S1"

# ---- seed, then restore into fresh targets at two source paths ----------------------------------
bsnap seed-A "$A" "$TA" "$S1"
rec seed-A store "$(store_stat "$S1")"
cmp_sums ref-A1 seed-A seed-vs-nostore-ref
bsnap restore-A "$A" "$TA" "$S1"
cmp_sums ref-A1 restore-A restore-A-vs-nostore-ref
cmp_sums seed-A restore-A restore-A-vs-seed
bsnap restore-B "$B" "$TB" "$S1"
cmp_sums ref-B1 restore-B restore-B-vs-nostore-ref-B
cmp_sums seed-A restore-B restore-B-vs-seed-A
cmp_sums restore-A restore-B restore-B-vs-restore-A
cmp -s "$OUT/.ref-A.bin" "$TA/$tgt/release/fx-bin" && rec restore-A exe_cmp identical || rec restore-A exe_cmp DIFFER

# ---- mutations: store under test vs --no-store oracle --------------------------------------------
mut() { # mut NAME 'shell mutation in A' [forge flags...]
  _mn=$1 _mm=$2; shift 2
  reset A
  (cd "$A" && eval "$_mm")
  copy_store "$S1" "$SCRATCH/fstore-$_mn"
  bsnap "mut-$_mn" "$A" "$TA" "$SCRATCH/fstore-$_mn" "$@"
  rm -rf "$SCRATCH/fstore-oracle"; mkdir -p "$SCRATCH/fstore-oracle"
  bsnap "oracle-$_mn" "$A" "$TA" "$SCRATCH/fstore-oracle" "$@"
  cmp_sums "oracle-$_mn" "mut-$_mn" "verdict-$_mn"
  rec "mut-$_mn" store_after "$(store_stat "$SCRATCH/fstore-$_mn")"
}
mut control ":"
mut src-body "sed -i 's/wrapping_mul(31)/wrapping_mul(33)/' fx-lib/src/lib.rs"
mut feature ":" --features fx-bin/extra
FX_TAG_BUILD=zzz mut build-env ":"
unset FX_TAG_BUILD
mut generated-input "echo 9 >fx-lib/input.txt"
mut bin-only "sed -i 's/fx tag=/fx TAG=/' fx-bin/src/main.rs"

# backend change: LLVM against the Forge-seeded store, then Forge again (Forge entries must survive)
reset A
copy_store "$S1" "$SCRATCH/fstore-backend"
bsnap backend-llvm "$A" "$TA" "$SCRATCH/fstore-backend" --llvm
rec backend-llvm store_after "$(store_stat "$SCRATCH/fstore-backend")"
cmp_sums ref-llvm backend-llvm backend-llvm-vs-nostore-llvm
bsnap backend-forge-again "$A" "$TA" "$SCRATCH/fstore-backend"
cmp_sums seed-A backend-forge-again backend-forge-again-vs-seed
# LLVM-built store entries restored by Forge-less LLVM again (second LLVM run must hit and match)
bsnap backend-llvm-again "$A" "$TA" "$SCRATCH/fstore-backend" --llvm
cmp_sums backend-llvm backend-llvm-again backend-llvm-again-vs-llvm-seed

# ---- store damage ----------------------------------------------------------------------------
dmg() { # dmg NAME SUFFIX ACTION(flip|delete|truncate) [VERIFY]
  _dn=$1 _suf=$2 _act=$3 _ver=${4:-}
  reset A
  copy_store "$S1" "$SCRATCH/fstore-$_dn"
  _db=$(blob_of "$SCRATCH/fstore-$_dn" "$_suf")
  rec "dmg-$_dn" blob "$(basename "$_db" | cut -c1-12) ($(stat -c %s "$_db") bytes) $_act verify=${_ver:-0}"
  case $_act in
    flip) flip_byte "$_db" ;;
    delete) rm -f "$_db" ;;
    truncate) chmod u+w "$_db"; : >"$_db" ;;
  esac
  if [ -n "$_ver" ]; then export FORGE_STORE_VERIFY=1; fi
  bsnap "dmg-$_dn" "$A" "$TA" "$SCRATCH/fstore-$_dn"
  unset FORGE_STORE_VERIFY
  cmp_sums seed-A "dmg-$_dn" "verdict-dmg-$_dn"
  rec "dmg-$_dn" exe_cmp "$(cmp -s "$OUT/.ref-A.bin" "$TA/$tgt/release/fx-bin" && echo identical || echo DIFFER)"
  rec "dmg-$_dn" log_notes "$(rg -o 'forge: (warning|note|error)[^\n]{0,160}|quarantin[^\n]{0,100}' "$OUT/dmg-$_dn.log" | head -3 | tr '\n' '|')"
  rec "dmg-$_dn" store_after "$(store_stat "$SCRATCH/fstore-$_dn")"
}
dmg rlib-flip .rlib flip
dmg rlib-flip-verify .rlib flip 1
dmg bin-flip fx_bin flip
dmg bin-flip-verify fx_bin flip 1
dmg lto-flip .forge-lto flip
dmg lto-flip-verify .forge-lto flip 1
dmg lto-delete .forge-lto delete
dmg lto-truncate .forge-lto truncate
dmg rlib-delete .rlib delete
dmg rmeta-delete .rmeta delete
dmg bin-delete fx_bin delete
dmg bin-truncate fx_bin truncate

# ---- target-side sidecar damage before a release link (stores off) -----------------------------
tsc() { # tsc NAME ACTION
  _tn=$1 _act=$2
  reset A
  bsnap "tsc-$_tn-prep" "$A" "$TA" none
  _ts=$(ls "$TA"/$tgt/release/build/fx-lib/*/out/*.forge-lto)
  case $_act in
    delete) rm -f "$_ts" ;;
    flip) flip_byte "$_ts" ;;
    truncate) chmod u+w "$_ts"; : >"$_ts" ;;
  esac
  (cd "$A" && sed -i 's/fx tag=/fx TAG=/' fx-bin/src/main.rs)     # relink of fx-bin only
  fbuild "tsc-$_tn" "$A" "$TA" none
  fx_sums "$TA" >"$OUT/tsc-$_tn.sums"
  rec "tsc-$_tn" run "$(fx_run "$TA")"
  rec "tsc-$_tn" log_notes "$(rg -o 'forge: (warning|note|error)[^\n]{0,160}' "$OUT/tsc-$_tn.log" | head -3 | tr '\n' '|')"
  rec "tsc-$_tn" bin_size "$(stat -c %s "$TA/$tgt/release/fx-bin")"
  rm -rf "$SCRATCH/fstore-oracle"; mkdir -p "$SCRATCH/fstore-oracle"
  bsnap "tsc-$_tn-oracle" "$A" "$TA" none
  rec "tsc-$_tn-oracle" bin_size "$(stat -c %s "$TA/$tgt/release/fx-bin")"
  cmp_sums "tsc-$_tn-oracle" "tsc-$_tn" "verdict-tsc-$_tn"
}
tsc side-delete delete
tsc side-flip flip
tsc side-truncate truncate

# ---- compile failures store nothing ---------------------------------------------------------------
reset A
S2=$SCRATCH/fstore-fail; rm -rf "$S2"; mkdir -p "$S2"
(cd "$A" && echo 'pub fn broken() -> u32 { "no" }' >>fx-lib/src/lib.rs)
rm -rf "$TA"; fbuild fail-lib "$A" "$TA" "$S2"
rec fail-lib store_after "$(store_stat "$S2")"
rm -rf "$TA"; fbuild fail-lib-again "$A" "$TA" "$S2"
rec fail-lib-again store_after "$(store_stat "$S2")"
rec fail-lib diag "$(rg -o 'error\[E[0-9]+\]' "$OUT/fail-lib.log" | head -1)"
reset A
(cd "$A" && echo 'fn broken() -> u32 { "no" }' >>fx-bin/src/main.rs)
S3=$SCRATCH/fstore-fail2; rm -rf "$S3"; mkdir -p "$S3"
rm -rf "$TA"; fbuild fail-bin "$A" "$TA" "$S3"
rec fail-bin store_after "$(store_stat "$S3")"
rec fail-bin diag "$(rg -o 'error\[E[0-9]+\]' "$OUT/fail-bin.log" | head -1)"
rg -c . "$REC"
