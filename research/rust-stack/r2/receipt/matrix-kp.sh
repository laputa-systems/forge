#!/bin/sh
# Store-safety matrix on kache 9fdff052 kache-protocol --lib (musl target, debug test profile), plus SIGKILL during restore.
# usage: matrix-kp.sh OUTDIR  (SCRATCH, FORGE_ROOT, KSRC set; KSRC = exported kache source)
set -u
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
. "$here/matrix-lib.sh"
OUT=$1
REC=$OUT/matrix-kp.tsv
M=$SCRATCH/mk
mkdir -p "$OUT"; : >"$REC"
rm -rf "$M"; mkdir -p "$M"
cp -R "$KSRC" "$M/P"
reset() { rm -rf "$M/$1"; cp -R "$M/P" "$M/$1"; }
reset A; reset B
A=$M/A; B=$M/B; TA=$M/tA; TB=$M/tB
unset RUSTFLAGS
want() { case ",${PHASES:-all}," in *,all,*|*,"$1",*) return 0 ;; esac; return 1; }

# ktest CASE SRC TARGET STORE [flags]: forge test of the scope; saves sums, test list and result line.
ktest() {
  _kc=$1 _ks=$2 _kt=$3 _kst=$4; shift 4
  rm -rf "$_kt"
  if [ "$_kst" = none ]; then _kn=--no-store; _kse=$SCRATCH/fstore-unused; else _kn=; _kse=$_kst; fi
  case " $* " in *" --llvm "*) _knf= ;; *) _knf=--no-llvm-fallback ;; esac
  _t0=$(now_ms)
  (cd "$_ks" && FORGE_VERBOSE=1 FORGE_STORE=$_kse CARGO_TARGET_DIR=$_kt "$FORGE_BIN" test --frozen $_knf --no-host-macros $_kn \
     -p kache-protocol --lib --target $tgt -j2 "$@" -- --test-threads=1) >"$OUT/$_kc.log" 2>&1
  _rc=$?
  _t1=$(now_ms)
  rec "$_kc" rc "$_rc"
  rec "$_kc" wall_ms "$((_t1 - _t0))"
  rec "$_kc" units "hit=$(rg -c '^forge: +hit ' "$OUT/$_kc.log" || echo 0) miss=$(rg -c '^forge: +miss ' "$OUT/$_kc.log" || echo 0)"
  rec "$_kc" result "$(rg -o 'test result: .*' "$OUT/$_kc.log" | head -1 | sed 's/; finished in.*//')"
  rg -o '^test [a-z_:0-9]+ \.\.\. [a-z]+' "$OUT/$_kc.log" | sort >"$OUT/$_kc.tests"
  rec "$_kc" tests_sha "$(sha256sum <"$OUT/$_kc.tests" | cut -c1-12) n=$(wc -l <"$OUT/$_kc.tests" | tr -d ' ')"
  ksums "$_kt" >"$OUT/$_kc.sums"
}
# ksums TARGET: normalized name + sha256 of every compiled artifact (no fingerprints, dep-info or Forge bookkeeping).
ksums() {
  (cd "$1" && fd -t f -H . . -E fingerprint -E run -E incremental -E '.forge-ids' -E '.forge-fp-scan' -E '*.d' -E '.cargo-*' -E CACHEDIR.TAG -E .rustc_info.json 2>/dev/null \
     | while read -r f; do printf '%s %s\n' "$(printf '%s' "$f" | sed 's/[0-9a-f]\{16\}/<h>/g')" "$(sha256sum "$f" | cut -c1-16)"; done | sort)
}
kcmp() { # kcmp A B LABEL
  if cmp -s "$OUT/$1.sums" "$OUT/$2.sums"; then rec "$3" "bytes($1 vs $2)" identical
  else rec "$3" "bytes($1 vs $2)" "DIFFER n=$(diff "$OUT/$1.sums" "$OUT/$2.sums" | rg -c '^<') : $(diff "$OUT/$1.sums" "$OUT/$2.sums" | sed -n 's/^< \([^ ]*\) .*/\1/p' | sed 's#.*/##; s/-<h>//' | sort -u | head -6 | tr '\n' ',')"; fi
  cmp -s "$OUT/$1.tests" "$OUT/$2.tests" && rec "$3" "tests($1 vs $2)" identical || rec "$3" "tests($1 vs $2)" DIFFER
}

# ---- references and fixed-path equality -----------------------------------------------------------------
ktest ref-A1 "$A" "$TA" none
ktest ref-A2 "$A" "$TA" none
kcmp ref-A1 ref-A2 fixed-path-nostore-repeat
ktest ref-B1 "$B" "$TB" none
kcmp ref-A1 ref-B1 cross-source-path-nostore
ktest ref-llvm "$A" "$TA" none --llvm
rec ref-llvm note "tests compared against forge below"
kcmp ref-A1 ref-llvm forge-vs-llvm-tests-only

# ---- seed and restore (same path, other source path) ---------------------------------------------------
S1=$SCRATCH/fstore-mk1; rm -rf "$S1"; mkdir -p "$S1"
ktest seed-A "$A" "$TA" "$S1"
rec seed-A store "$(store_stat "$S1") bytes=$(du -sk "$S1" | cut -f1)KiB"
kcmp ref-A1 seed-A seed-vs-nostore
ktest restore-A "$A" "$TA" "$S1"
kcmp seed-A restore-A restore-A-vs-seed
ktest restore-B "$B" "$TB" "$S1"
kcmp seed-A restore-B restore-B-vs-seed-A
kcmp ref-B1 restore-B restore-B-vs-nostore-B

# ---- mutations -----------------------------------------------------------------------------------------------
kmut() { # kmut NAME 'mutation' [forge flags]
  _mn=$1 _mm=$2; shift 2
  reset A
  (cd "$A" && eval "$_mm")
  copy_store "$S1" "$SCRATCH/fstore-mk-$_mn"
  ktest "mut-$_mn" "$A" "$TA" "$SCRATCH/fstore-mk-$_mn" "$@"
  rm -rf "$SCRATCH/fstore-mk-oracle"; mkdir -p "$SCRATCH/fstore-mk-oracle"
  ktest "oracle-$_mn" "$A" "$TA" "$SCRATCH/fstore-mk-oracle" "$@"
  kcmp "oracle-$_mn" "mut-$_mn" "verdict-$_mn"
  rec "mut-$_mn" store_after "$(store_stat "$SCRATCH/fstore-mk-$_mn")"
}
if want mut; then
kmut body-edit "printf '\n#[cfg(test)]\nmod r2_probe {\n    #[test]\n    fn added_by_r2_probe() {\n        assert_eq!(1 + 1, 2);\n    }\n}\n' >>crates/kache-protocol/src/lib.rs"
reset A
copy_store "$S1" "$SCRATCH/fstore-mk-backend"
ktest backend-llvm "$A" "$TA" "$SCRATCH/fstore-mk-backend" --llvm
rec backend-llvm store_after "$(store_stat "$SCRATCH/fstore-mk-backend")"
ktest backend-forge-again "$A" "$TA" "$SCRATCH/fstore-mk-backend"
kcmp seed-A backend-forge-again backend-forge-again-vs-seed
fi

# ---- damage ----------------------------------------------------------------------------------------------------
kdmg() { # kdmg NAME SUFFIX_OR_NAME ACTION [VERIFY]
  _dn=$1 _suf=$2 _act=$3 _ver=${4:-}
  reset A
  copy_store "$S1" "$SCRATCH/fstore-mk-$_dn"
  _db=$(blob_of "$SCRATCH/fstore-mk-$_dn" "$_suf")
  rec "dmg-$_dn" blob "$(basename "$_db" | cut -c1-12) ($(stat -c %s "$_db") bytes) $_act verify=${_ver:-0}"
  case $_act in
    flip) flip_byte "$_db" ;;
    delete) rm -f "$_db" ;;
  esac
  if [ -n "$_ver" ]; then export FORGE_STORE_VERIFY=1; fi
  ktest "dmg-$_dn" "$A" "$TA" "$SCRATCH/fstore-mk-$_dn"
  unset FORGE_STORE_VERIFY
  kcmp seed-A "dmg-$_dn" "verdict-dmg-$_dn"
  rec "dmg-$_dn" log_notes "$(rg -o 'quarantin[^\n]{0,60}|forge: (warning|error)[^\n]{0,100}' "$OUT/dmg-$_dn.log" | head -2 | tr '\n' '|')"
}
if want dmg; then
kdmg exe-flip 'kache_protocol-[0-9a-f]{16}' flip
kdmg exe-flip-verify 'kache_protocol-[0-9a-f]{16}' flip 1
kdmg dep-rlib-flip 'libdeser-[0-9a-f]{16}\.rlib' flip
kdmg dep-rlib-flip-verify 'libdeser-[0-9a-f]{16}\.rlib' flip 1
kdmg dep-rlib-delete 'libdeser-[0-9a-f]{16}\.rlib' delete
kdmg rmeta-delete '\.rmeta' delete
fi
if want fail; then

# ---- compile failure stores nothing ---------------------------------------------------------------------------
reset A
copy_store "$S1" "$SCRATCH/fstore-mk-fail"
rec fail before "$(store_stat "$SCRATCH/fstore-mk-fail")"
(cd "$A" && echo 'pub fn r2_broken() -> u32 { "no" }' >>crates/kache-protocol/src/lib.rs)
ktest fail "$A" "$TA" "$SCRATCH/fstore-mk-fail"
rec fail after "$(store_stat "$SCRATCH/fstore-mk-fail")"
rec fail diag "$(rg -o 'error\[E[0-9]+\]' "$OUT/fail.log" | head -1)"
fi

# ---- SIGKILL during restore ---------------------------------------------------------------------------------------
if want kill; then
reset A
for d in ${KILL_DELAYS:-0.05 0.15 0.3 0.5 0.8 1.2}; do
  _kt=$M/tK; rm -rf "$_kt"
  copy_store "$S1" "$SCRATCH/fstore-mk-kill"
  (cd "$A" && FORGE_VERBOSE=1 FORGE_STORE=$SCRATCH/fstore-mk-kill CARGO_TARGET_DIR=$_kt "$FORGE_BIN" test --frozen --no-llvm-fallback --no-host-macros -p kache-protocol --lib --target $tgt -j2 -- --test-threads=1 >"$OUT/kill-$d.first.log" 2>&1 &
   echo $! >"$OUT/.pid")
  sleep "$d"
  _p=$(cat "$OUT/.pid")
  if kill -0 "$_p" 2>/dev/null; then killtree "$_p"; _state=killed; else _state=finished-before-kill; fi
  sleep 0.3
  _hits=$(rg -c '^forge: +hit ' "$OUT/kill-$d.first.log" || echo 0)
  _tmp=$(fd -t f -H 'tmp|\.forge-tmp' "$_kt" 2>/dev/null | wc -l | tr -d ' ')
  rec "kill-$d" state "$_state hits_logged=$_hits tmpfiles_in_target=$_tmp store=$(store_stat "$SCRATCH/fstore-mk-kill")"
  # rerun into the SAME target dir (no cleanup)
  (cd "$A" && FORGE_VERBOSE=1 FORGE_STORE=$SCRATCH/fstore-mk-kill CARGO_TARGET_DIR=$_kt "$FORGE_BIN" test --frozen --no-llvm-fallback --no-host-macros -p kache-protocol --lib --target $tgt -j2 -- --test-threads=1) >"$OUT/kill-$d.rerun.log" 2>&1
  rec "kill-$d" rerun_rc "$?"
  rec "kill-$d" rerun_units "hit=$(rg -c '^forge: +hit ' "$OUT/kill-$d.rerun.log" || echo 0) miss=$(rg -c '^forge: +miss ' "$OUT/kill-$d.rerun.log" || echo 0)"
  rec "kill-$d" rerun_result "$(rg -o 'test result: .*' "$OUT/kill-$d.rerun.log" | head -1 | sed 's/; finished in.*//')"
  ksums "$_kt" >"$OUT/kill-$d.sums"
  rg -o '^test [a-z_:0-9]+ \.\.\. [a-z]+' "$OUT/kill-$d.rerun.log" | sort >"$OUT/kill-$d.tests"
  kcmp seed-A "kill-$d" "verdict-kill-$d"
done
fi
rg -c . "$REC"
