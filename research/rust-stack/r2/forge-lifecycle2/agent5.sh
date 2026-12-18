#!/bin/sh
# Experiment 5 variant of agent.sh (uses env5.sh): adds arm FSW (store + seed) and NOGIT=1 (agent directory is a git archive, no .git).
# One agent lifecycle. usage: agent.sh WT TAG ARM REV REP BASESTORE STEPS...
#   ARM  FP | FS | FSI | FW (FW = forge worktree seed from $WT/.work/seeds/${SEED:-s-fw}, then --no-store)
#   REV  git branch of $WT/.work/gitrepo (base, e1, e2f, e2c)
#   BASESTORE  pristine store to copy for this agent ('-' = none); SHARED_STORE=dir uses that store directly
#   STEPS  first edit1 edit2 edit3 bad fix (edits are cumulative body edits of kache-protocol execution.rs)
# Env: OUT (tsv, default steps.tsv next to this script), CPUS (default 8-15), EXTRA_RUSTFLAGS, FHOME_DIR,
#      LITBASE (unique edit literal base), KEEP=1 (keep agent dir+store), STRACE_STEPS="first" (trace execve of these)
set -u
WT=$1; TAG=$2; ARM=$3; REV=$4; REP=$5; BASE=$6; shift 6
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
OUT=${OUT:-$HERE/steps.tsv}
CPUS=${CPUS:-8-15}
AG=$WT/.work/agents/$TAG
ST=$WT/.work/stores/$TAG
LOG=$WT/.work/lc/$TAG
LITBASE=${LITBASE:-700000}
P=crates/kache-protocol
export TMPDIR=$WT/.work/tmp
mkdir -p "$LOG" "$TMPDIR" "$WT/.work/stores"
[ -f "$OUT" ] || printf 'tag\trep\tarm\trev\tstep\trc\twall_s\tuser_s\tsys_s\tmaxrss_kb\tload1\ttests_ok\ttests_failed\ttest_sig\tfirst_error\tfirst_span\ttest_launched\tunits_hit\tunits_compiled\tunits_added\textra\n' > "$OUT"
load1() { cut -d' ' -f1 /proc/loadavg; }
row() { # STEP RC TIMEFILE LOGFILE EXTRA
  s=$1; rc=$2; tf=$3; lf=$4; ex=$5
  set -- $(tail -1 "$tf"); w=$1; u=$2; sy=$3; rss=$4
  ok=$(rg -c '^test .* \.\.\. ok$' "$lf" || true); ok=${ok:-0}
  bad=$(rg -c '^test .* \.\.\. FAILED$' "$lf" || true); bad=${bad:-0}
  sig=$(rg '^test .* \.\.\. ' "$lf" | sort | cksum | cut -d' ' -f1)
  err=$(rg -o 'error\[E[0-9]+\]' "$lf" | head -1)
  span=$(rg -o '^\s*--> \S+:[0-9]+:[0-9]+' "$lf" | head -1 | sed 's/^ *--> //')
  launched=no; rg -q '^running [0-9]+ tests?' "$lf" && launched=yes
  sm=$(rg 'forge: [0-9]+ units? from the store' "$lf" | tail -1)
  hit=$(echo "$sm" | sed -n 's/^forge: \([0-9]*\) unit.*/\1/p'); cmp=$(echo "$sm" | sed -n 's/.*, \([0-9]*\) compiled.*/\1/p'); add=$(echo "$sm" | sed -n 's/.*(\([0-9]*\) added.*/\1/p')
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$TAG" "$REP" "$ARM" "$REV" "$s" "$rc" "$w" "$u" "$sy" "$rss" "$L1" "$ok" "$bad" "$sig" "$err" "$span" "$launched" "${hit:--}" "${cmp:--}" "${add:--}" "$ex" >> "$OUT"
}
# store: private copy of the pristine store, or a shared one, or none
case $ARM in FS|FSI|FSW) if [ -n "${SHARED_STORE:-}" ]; then ST=$SHARED_STORE; elif [ "$BASE" != - ]; then rm -rf "$ST"; L1=$(load1); /usr/bin/time -f '%e %U %S %M' -o "$LOG/storecopy.time" cp -a "$BASE" "$ST" > "$LOG/storecopy.log" 2>&1; row storecopy $? "$LOG/storecopy.time" "$LOG/storecopy.log" -; else ST=$WT/.work/stores/$TAG; fi ;; *) ST= ;; esac
L1=$(load1)
( /usr/bin/time -f '%e %U %S %M' -o "$LOG/setup.time" taskset -c "$CPUS" sh -c '
  . "$0"/research/rust-stack/r2/forge-lifecycle2/env5.sh "$0" "$1" "$5"
  if [ "${NOGIT:-0}" = 1 ]; then mkdir -p "$2" && git -C "${GITREPO:-$0/.work/gitrepo}" archive "$3" | tar -x -C "$2" || exit 1; else git -C "${GITREPO:-$0/.work/gitrepo}" worktree add --detach -q "$2" "$3" || exit 1; fi
  if [ "$1" = FW ] || [ "$1" = FSW ]; then (cd "$2" && "$FD"/bin/forge worktree seed "${SEEDDIR:-$0/.work/seeds}"/"$4") || exit 1; fi' "$WT" "$ARM" "$AG" "$REV" "${SEED:-s-fw}" "$ST" ) > "$LOG/setup.log" 2>&1
rc=$?
row setup "$rc" "$LOG/setup.time" "$LOG/setup.log" "-"
[ "$rc" = 0 ] || exit 1
EX=$AG/$P/src/execution.rs
edit() { # edit K: unique cumulative private body edit
  k=$1
  if ! rg -q 'fn r2_probe' "$EX"; then
    sed 's/^        self.protocol_version == EXECUTION_VERSION$/        self.protocol_version == EXECUTION_VERSION \&\& r2_probe() != u64::MAX/; /^pub const EXECUTION_VERSION/a fn r2_probe() -> u64 { 0 }' "$EX" > "$TMPDIR/ex-$TAG.rs" && cp "$TMPDIR/ex-$TAG.rs" "$EX"
  fi
  sed "s/r2_probe() -> u64 { [0-9]* }/r2_probe() -> u64 { $((LITBASE + k)) }/" "$EX" > "$TMPDIR/ex-$TAG.rs" && cp "$TMPDIR/ex-$TAG.rs" "$EX"
}
timed() {
  s=$1; L1=$(load1)
  tr=; case " ${STRACE_STEPS:-} " in *" $s "*) tr=$LOG/$s.strace ;; esac
  ( cd "$AG" && STRACE_OUT=$tr /usr/bin/time -f '%e %U %S %M' -o "$LOG/$s.time" taskset -c "$CPUS" sh -c '. "$0"/research/rust-stack/r2/forge-lifecycle2/env5.sh "$0" "$1" "$2"; FORGE_VERBOSE=1; export FORGE_VERBOSE; [ -n "${FT:-}" ] && export FORGE_TIME=1; [ -z "$STRACE_OUT" ] && unset STRACE_OUT; run_arm' "$WT" "$ARM" "$ST" ) > "$LOG/$s.log" 2>&1
  rc=$?
  row "$s" "$rc" "$LOG/$s.time" "$LOG/$s.log" "-"
  if [ "${INSPECT:-0}" = 1 ]; then inspect "$s" "$tr"; fi
}
# inspect STEP STRACEFILE: state of the incremental directory and, if traced, the kache_protocol rustc flags
inspect() {
  I=$AG/target/x86_64-unknown-linux-musl/debug/incremental
  ptrs=$(ls "$I/.forge-pending" 2>/dev/null | rg -c '\.ptr$' || true); ptrs=${ptrs:-0}
  dirs=$(ls "$I" 2>/dev/null | rg -c . || true); dirs=${dirs:-0}
  kb=$(du -sk "$I" 2>/dev/null | cut -f1); kb=${kb:-0}
  inc=-; rem=-
  if [ -n "${2:-}" ] && [ -f "$2" ]; then
    ln=$(rg '^[0-9]+ +execve\("[^"]*/bin/rustc".*crate-name", "kache_protocol"' "$2" | head -1)
    if [ -z "$ln" ]; then inc=no_rustc; rem=no_rustc; else
      inc=$(echo "$ln" | rg -c 'incremental=' || true); rem=$(echo "$ln" | rg -c 'remap-cwd-prefix' || true); fi
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$TAG" "$ARM" "$1" "$ptrs" "$dirs" "$kb" "${inc:-0}" "${rem:-0}" >> "${INSPECT_OUT:-$HERE/inspect.tsv}"
  # last time-passes block (the crate compiled last): pass durations
  if [ -n "${EXTRA_RUSTFLAGS:-}" ] && rg -q '^time:' "$LOG/$1.log"; then
    n=$(rg -n 'parse_crate$' "$LOG/$1.log" | tail -1 | cut -d: -f1)
    if [ -n "$n" ]; then tail -n +"$n" "$LOG/$1.log" | rg '^time:' | awk -v t="$TAG" -v a="$ARM" -v s="$1" '{x=$2; sub(/;/,"",x); n=$NF; print t "\t" a "\t" s "\t" n "\t" x}' >> "${PASSES_OUT:-$HERE/passes.tsv}"; fi
  fi
}
for s in "$@"; do
  case $s in
    first) timed first ;;
    edit1|edit2|edit3) edit "${s#edit}"; timed "$s" ;;
    bad) printf '\npub fn r2_use_after_move() -> usize {\n    let s = String::from("x");\n    let t = s;\n    s.len() + t.len()\n}\n' >> "$AG/$P/src/lib.rs"; timed bad ;;
    fix) git -C "$AG" show "$REV":"$P/src/lib.rs" > "$AG/$P/src/lib.rs"; timed fix ;;
  esac
done
tk=$(du -sk "$AG/target" | cut -f1); sk=0; [ -n "$ST" ] && sk=$(du -sk "$ST" | cut -f1)
L1=$(load1); echo 0 0 0 0 > "$LOG/td.time"; echo > "$LOG/td.log"
if [ "${KEEP:-0}" != 1 ]; then
  rm -rf "$AG"; git -C "${GITREPO:-$WT/.work/gitrepo}" worktree prune
  [ -z "${SHARED_STORE:-}" ] && [ -n "$ST" ] && rm -rf "$ST"
fi
row teardown 0 "$LOG/td.time" "$LOG/td.log" "target_kb=$tk store_kb=$sk"
