#!/bin/sh
# FKC-01 vertical slice: Forge provider path against a provider (fake sh stub or real kache).
# usage: SCRATCH=<abs> PKIND=fake|kache PEXE=<provider exe> slice.sh OUTDIR [PHASES]
# Needs $SCRATCH/env.sh (FORGE_STOCK, FORGE_NEW, BID, tgt), fixtures in $SCRATCH/fix and $SCRATCH/ksrc.
set -u
. "$SCRATCH/env.sh"
export PATH=/home/josh/.cargo/bin:$PATH
OUT=$1; PHASES=${2:-fx,kp,neg}
REC=$OUT/slice.tsv
mkdir -p "$OUT"; touch "$REC"
rec() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >>"$REC"; }
now_ms() { awk '{printf "%d", $1 * 1000}' /proc/uptime; }
want() { case ",$PHASES," in *,"$1",*) return 0 ;; esac; return 1; }
rec _ host "load=$(cut -d' ' -f1-3 /proc/loadavg) $(date -u +%FT%TZ) pkind=$PKIND"

# --- provider state ---------------------------------------------------------------------------
pstate() { PS=$SCRATCH/p-$1; export PS; rm -rf "$PS"; mkdir -p "$PS"; . "$SCRATCH/penv-$PKIND.sh" "$PS"; }
pcount() { . "$SCRATCH/pcount-$PKIND.sh"; }   # prints number of stored forge entries

# --- builds ------------------------------------------------------------------------------------
# fxb CASE SRC TARGET STORE USEP [forge flags]: fixture release build; USEP=1 enables the provider.
fxb() {
  _c=$1 _src=$2 _td=$3 _st=$4 _up=$5; shift 5
  case " $* " in *" --llvm "*) _nf= ;; *) _nf=--no-llvm-fallback ;; esac
  case " $* " in *" --no-store "*) _bin=$FORGE_NEW ;; *) _bin=$FORGE_NEW ;; esac
  rm -rf "$_td"; mkdir -p "$_st"
  _t0=$(now_ms)
  ( [ "$_up" = 1 ] || unset FORGE_ARTIFACT_PROVIDER
    cd "$_src" && FORGE_VERBOSE=1 FORGE_STORE=$_st CARGO_TARGET_DIR=$_td $_bin build --release --target $tgt $_nf --no-host-macros "$@" ) >"$OUT/$_c.log" 2>&1
  _rc=$?; _t1=$(now_ms)
  _exe=$_td/$tgt/release/fx-bin
  rec "$_c" rc "$_rc"; rec "$_c" wall_ms "$((_t1 - _t0))"
  rec "$_c" hit_miss "hit=$(rg -c '^forge: +hit ' "$OUT/$_c.log" || echo 0) miss=$(rg -c '^forge: +miss ' "$OUT/$_c.log" || echo 0) warn=$(rg -c '^forge: warning: artifact provider' "$OUT/$_c.log" || echo 0)"
  if [ -f "$_exe" ]; then rec "$_c" exe "$(sha256sum <"$_exe" | cut -c1-16) $(stat -c %s "$_exe")B"; rec "$_c" run "$("$_exe" 2>&1 | head -1)"; else rec "$_c" exe none; fi
  rec "$_c" fstore "$(fd -t f . "$_st" 2>/dev/null | wc -l | tr -d ' ') files, units=$(fd -t f . "$_st/v2/units" 2>/dev/null | wc -l | tr -d ' ') blobs=$(fd -t f . "$_st/v2/blobs" 2>/dev/null | wc -l | tr -d ' ')"
}
exe_of() { echo "$1/$tgt/release/fx-bin"; }
same_exe() { # same_exe LABEL TD_A TD_B
  if cmp -s "$(exe_of "$2")" "$(exe_of "$3")"; then rec "$1" exe_bytes identical; else rec "$1" exe_bytes DIFFER; fi
}

M=$SCRATCH/m
reset() { rm -rf "$M/$1"; mkdir -p "$M/$1"; cp -R "$SCRATCH/fix/." "$M/$1/"; }

if want fx; then
  reset A; reset B
  # oracle: Forge, no store, LTO active, same source path A
  fxb fx-oracle "$M/A" "$M/tO" "$SCRATCH/fs-unused" 0 --no-store
  pstate fx
  fxb fx-seed "$M/A" "$M/tA" "$SCRATCH/fs-seed" 1
  rec fx-seed provider_entries "$(pcount)"
  fxb fx-restore "$M/B" "$M/tB" "$SCRATCH/fs-restore" 1
  rec fx-restore provider_entries "$(pcount)"
  same_exe fx-restore-vs-seed "$M/tA" "$M/tB"; same_exe fx-seed-vs-oracle "$M/tO" "$M/tA"; same_exe fx-restore-vs-oracle "$M/tO" "$M/tB"
fi

# --- kache-protocol --lib tests ---------------------------------------------------------------
# ktest CASE SRC TARGET STORE USEP [forge flags]
ktest() {
  _c=$1 _src=$2 _td=$3 _st=$4 _up=$5; shift 5
  case " $* " in *" --llvm "*) _nf= ;; *) _nf=--no-llvm-fallback ;; esac
  rm -rf "$_td"; mkdir -p "$_st"
  _t0=$(now_ms)
  ( [ "$_up" = 1 ] || unset FORGE_ARTIFACT_PROVIDER
    cd "$_src" && FORGE_VERBOSE=1 FORGE_STORE=$_st CARGO_TARGET_DIR=$_td $FORGE_NEW test --frozen $_nf --no-host-macros \
      -p kache-protocol --lib --target $tgt -j2 "$@" -- --test-threads=1 ) >"$OUT/$_c.log" 2>&1
  _rc=$?; _t1=$(now_ms)
  rec "$_c" rc "$_rc"; rec "$_c" wall_ms "$((_t1 - _t0))"
  rec "$_c" hit_miss "hit=$(rg -c '^forge: +hit ' "$OUT/$_c.log" || echo 0) miss=$(rg -c '^forge: +miss ' "$OUT/$_c.log" || echo 0) warn=$(rg -c '^forge: warning: artifact provider' "$OUT/$_c.log" || echo 0)"
  rec "$_c" result "$(rg -o 'test result: .*' "$OUT/$_c.log" | head -1 | sed 's/; finished in.*//')"
  rg -o '^test [a-z_:0-9]+ \.\.\. [a-z]+' "$OUT/$_c.log" | sort >"$OUT/$_c.tests"
  rec "$_c" tests "$(sha256sum <"$OUT/$_c.tests" | cut -c1-12) n=$(wc -l <"$OUT/$_c.tests" | tr -d ' ')"
  rec "$_c" fstore "$(fd -t f . "$_st" 2>/dev/null | wc -l | tr -d ' ') files"
  ksums "$_td" >"$OUT/$_c.sums"
}
ksums() {
  (cd "$1" && fd -t f -H . . -E fingerprint -E run -E incremental -E '.forge-ids' -E '.forge-fp-scan' -E '*.d' -E '.cargo-*' -E CACHEDIR.TAG -E .rustc_info.json 2>/dev/null \
     | while read -r f; do printf '%s %s\n' "$(printf '%s' "$f" | sed 's/[0-9a-f]\{16\}/<h>/g')" "$(sha256sum "$f" | cut -c1-16)"; done | sort)
}
kcmp() { if cmp -s "$OUT/$1.sums" "$OUT/$2.sums"; then rec "$3" "artifacts($1 vs $2)" "identical n=$(wc -l <"$OUT/$1.sums" | tr -d ' ')"; else rec "$3" "artifacts($1 vs $2)" "DIFFER n=$(diff "$OUT/$1.sums" "$OUT/$2.sums" | rg -c '^<')"; fi
  cmp -s "$OUT/$1.tests" "$OUT/$2.tests" && rec "$3" "tests($1 vs $2)" identical || rec "$3" "tests($1 vs $2)" DIFFER; }

if want kp; then
  rm -rf "$M/KA" "$M/KB"; cp -R "$SCRATCH/ksrc" "$M/KA"; cp -R "$SCRATCH/ksrc" "$M/KB"
  ktest kp-oracle "$M/KA" "$M/ktO" "$SCRATCH/fs-unused" 0 --no-store
  pstate kp
  ktest kp-seed "$M/KA" "$M/ktA" "$SCRATCH/fs-kseed" 1
  rec kp-seed provider_entries "$(pcount)"
  ktest kp-restore "$M/KB" "$M/ktB" "$SCRATCH/fs-krestore" 1
  rec kp-restore provider_entries "$(pcount)"
  kcmp kp-seed kp-restore kp-restore-vs-seed
  kcmp kp-oracle kp-restore kp-restore-vs-oracle
fi

if want ctl; then
  # control: provider on, but its store is empty (proves the hits of kp-restore came from the seeded private store)
  rm -rf "$M/KB"; cp -R "$SCRATCH/ksrc" "$M/KB"
  pstate kp-empty
  ktest kp-control-empty "$M/KB" "$M/ktC" "$SCRATCH/fs-kctl" 1
  rec kp-control-empty provider_entries "$(pcount)"
fi

# --- negative cases (fixture) --------------------------------------------------------------------
negb() { # negb CASE SRC TARGET [forge flags]: fresh forge store, provider on
  _nc=$1 _ns=$2 _nt=$3; shift 3
  fxb "$_nc" "$_ns" "$_nt" "$SCRATCH/fs-$_nc" 1 "$@"
}
oracle_of() { # oracle_of CASE SRC [flags]: --no-store build of SRC, same path
  _oc=$1 _os=$2; shift 2
  fxb "$_oc" "$_os" "$M/tOr-$_oc" "$SCRATCH/fs-unused" 0 --no-store "$@"
}
verdict() { # verdict CASE TD ORACLE_TD
  if cmp -s "$(exe_of "$2")" "$(exe_of "$3")"; then rec "$1" verdict "exe equals oracle"; else rec "$1" verdict "EXE DIFFERS FROM ORACLE"; fi; }
if want neg; then
  reset A; reset B
  # 1 backend not in KACHE_TRUSTED_BACKENDS
  pstate n-trust; ( TRUST=forge:llvm; . "$SCRATCH/penv-$PKIND.sh" "$PS"; negb n-trust "$M/A" "$M/t-n-trust" )
  rec n-trust provider_entries "$(pcount)"
  oracle_of o-trust "$M/A"; verdict n-trust "$M/t-n-trust" "$M/tOr-o-trust"
  # 2 flipped byte in the stored .forge-lto blob; 3 deleted blob (also the rlib)
  for mode in flip delete; do
    pstate "n-$mode"; fxb "n-$mode-seed" "$M/A" "$M/t-n-$mode-seed" "$SCRATCH/fs-n-$mode-seed" 1
    rec "n-$mode" tamper "$(sh "$SCRATCH/ptamper-$PKIND.sh" "$mode" forge-lto 2>&1 | sed "s#$SCRATCH/##")"
    negb "n-$mode" "$M/B" "$M/t-n-$mode"
    verdict "n-$mode" "$M/t-n-$mode" "$M/tOr-o-trust"
  done
  # 4 source edit: same K1, K2 differs => miss, recompile, result equals the oracle of the edited source
  pstate n-edit; fxb n-edit-seed "$M/A" "$M/t-n-edit-seed" "$SCRATCH/fs-n-edit-seed" 1
  reset E; ( cd "$M/E" && sed -i 's/wrapping_mul(31)/wrapping_mul(33)/' fx-lib/src/lib.rs )
  negb n-edit "$M/E" "$M/t-n-edit"; oracle_of o-edit "$M/E"; verdict n-edit "$M/t-n-edit" "$M/tOr-o-edit"
  # 5 --llvm against a Forge-seeded provider: no cross-hit of Forge units
  pstate n-llvm; fxb n-llvm-seed "$M/A" "$M/t-n-llvm-seed" "$SCRATCH/fs-n-llvm-seed" 1
  rec n-llvm entries_before "$(pcount)"
  negb n-llvm "$M/A" "$M/t-n-llvm" --llvm; rec n-llvm entries_after "$(pcount)"
  oracle_of o-llvm "$M/A" --llvm; verdict n-llvm "$M/t-n-llvm" "$M/tOr-o-llvm"
  # 6 compile failure stores nothing
  pstate n-fail; rec n-fail entries_before "$(pcount)"
  reset F; ( cd "$M/F" && sed -i 's/wrapping_mul(31)/wrapping_mul(31u8, 1)/' fx-lib/src/lib.rs )
  negb n-fail "$M/F" "$M/t-n-fail"; rec n-fail entries_after "$(pcount)"
  rec n-fail crates_after "$(. "$SCRATCH/pcrates-$PKIND.sh")"
  rec n-fail diag "$(rg -o 'error(\[E[0-9]+\])?: [^\n]{0,60}' "$OUT/n-fail.log" | head -1)"
fi
