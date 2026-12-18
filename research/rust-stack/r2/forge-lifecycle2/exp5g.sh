#!/bin/sh
# Experiment 5g: a registry dependency whose build script compiles C (fixture-bsfix: libsqlite3-sys =0.39.1 "bundled").
# usage: exp5g.sh WT NREPS. Prepares a private git repo of the fixture, a store and a seed checkout built WITH the store
# (and a warm FORGE_HOME native-cache), and a seed checkout built with --no-store; then per rep the cells
#   g1 FP, cold fhome | g2 FW (no-store seed), cold fhome | g3 FS populated store, cold fhome (native cache not restored)
#   g4 FS populated store, warm fhome | g5 FSW populated store + store-built seed, cold fhome
set -u
WT=$1; N=$2
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
FX=$WT/.work/fixture
export GITREPO=$FX/repo SEEDDIR=$FX/seeds OUT=$HERE/exp5g-steps.tsv CPUS=${CPUS:-0-7} INSPECT=0 PKGARGS=--lib STRACE_STEPS=first
UNITS=$HERE/exp5g-units.tsv
[ -f "$UNITS" ] || printf 'tag\tcell\tkind\tname\tcount\n' > "$UNITS"
prep() { # NAME ARM STORE FHOME
  git -C "$GITREPO" worktree add --detach -q "$FX/seeds/$1" base && ( cd "$FX/seeds/$1" && taskset -c "$CPUS" sh -c '. "$0"/research/rust-stack/r2/forge-lifecycle2/env5.sh "$0" "$1" "$2"; FORGE_VERBOSE=1; run_arm' "$WT" "$2" "$3" ) > "$FX/prep-$1.log" 2>&1
}
if [ ! -d "$GITREPO/.git" ]; then
  rm -rf "$FX"; mkdir -p "$GITREPO/src" "$FX/seeds"
  cp "$HERE"/fixture-bsfix/Cargo.toml "$HERE"/fixture-bsfix/Cargo.lock "$GITREPO"/
  cp "$HERE"/fixture-bsfix/src/lib.rs "$GITREPO/src/"
  printf 'target\n' > "$GITREPO/.gitignore"
  ( cd "$GITREPO" && git init -q && git add -A && git -c user.name=r -c user.email=r@r commit -qm fx && git branch -M base )
  FHOME_DIR=$FX/fhome-warm prep s-store FS "$FX/store" "$FX/fhome-warm"
  FHOME_DIR=$FX/fhome-seedn prep s-nostore FP "" ""
fi
cell() { # CELL ARM FHOME [VAR=VAL ...]
  c=$1; arm=$2; fh=$3; shift 3
  tag=x5g-$c-$i
  case $arm in FP|FW) bs=-;; *) bs=$FX/store;; esac
  env FHOME_DIR="$fh" "$@" LITBASE=1 sh "$HERE/agent5.sh" "$WT" "$tag" "$arm" base "$i" "$bs" first || echo "cell $c rep $i failed" >> "$WT/.work/run5.log"
  [ -f "$WT/.work/lc/$tag/first.strace" ] && { sh "$HERE/units.sh" "$WT/.work/lc/$tag/first.strace" | awk -F'\t' -v t="$tag" -v c="$c" '{print t "\t" c "\t" $1 "\t" $2 "\t" $3}' >> "$UNITS"
    n=$(rg -c 'execve\("[^"]*/(clang|cc|gcc)"' "$WT/.work/lc/$tag/first.strace" || true); printf '%s\t%s\tclang_exec\t-\t%s\n' "$tag" "$c" "${n:-0}" >> "$UNITS"; }
  rm -rf "$WT/.work/lc/$tag/first.strace" "$FX/fh-$tag"
}
i=1
while [ "$i" -le "$N" ]; do
  case $(( i % 5 )) in 0) o="g1 g2 g3 g4 g5";; 1) o="g3 g4 g5 g1 g2";; 2) o="g5 g1 g2 g3 g4";; 3) o="g2 g3 g4 g5 g1";; *) o="g4 g5 g1 g2 g3";; esac
  for c in $o; do
    case $c in
      g1) cell g1 FP "$FX/fh-x5g-g1-$i";;
      g2) cell g2 FW "$FX/fh-x5g-g2-$i" SEED=s-nostore;;
      g3) cell g3 FS "$FX/fh-x5g-g3-$i";;
      g4) cell g4 FS "$FX/fhome-warm";;
      g5) cell g5 FSW "$FX/fh-x5g-g5-$i" SEED=s-store;;
    esac
  done
  i=$((i + 1))
done
