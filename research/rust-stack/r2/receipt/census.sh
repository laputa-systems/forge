#!/bin/sh
# Census of every file a build command creates, renames, removes or reads.
# usage: census.sh ARM OUTDIR TARGET_DIR [STORE_DIR HOME_DIR] -- COMMAND...
# The caller sets the environment of the arm. Raw strace (it holds environment
# values) stays in OUTDIR; only the reduced, root-normalized TSVs are meant to be kept.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
arm=$1 out=$2 target=$3
shift 3
store=
fhome=
if [ "$1" != -- ]; then store=$1 fhome=$2; shift 2; fi
shift
mkdir -p "$out"
snap() { # snap LABEL DIR...
  label=$1; shift
  for d in "$@"; do
    [ -n "$d" ] && [ -d "$d" ] || continue
    fd --hidden --no-ignore -t f -t l . "$d" -X stat -c '%s %h %n' 2>/dev/null
  done | sort -k3 >"$out/$arm.$label.list" || true
}
snap before "$target" "$store" "$fhome"
strace -f -qq -s 512 -v -e trace=%file,%process -o "$out/$arm.strace" "$@" >"$out/$arm.stdout" 2>"$out/$arm.stderr"
rc=$?
snap after "$target" "$store" "$fhome"
roots="TARGET=$target;TMP=${TMPDIR:-/nonexistent};STORE=$store;FHOME=$fhome;HOME=$HOME"
awk -f "$here/strace-writes.awk" -v "roots=$roots" "$out/$arm.strace" | sort | uniq -c | sort -k2,2 -k3,3 -k4,4 >"$out/$arm.fsops.tsv"
# environment variable NAMES passed to exec'd processes (values never written)
rg -o '"[A-Za-z_][A-Za-z0-9_]*=' "$out/$arm.strace" | tr -d '="' | sort | uniq -c | sort -rn >"$out/$arm.envnames.txt" || true
echo "$arm rc=$rc"
