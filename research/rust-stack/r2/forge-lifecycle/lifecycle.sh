#!/bin/sh
# One agent lifecycle for one arm. usage: lifecycle.sh WT ARM ROT
# Appends one row per step to $WT/research/rust-stack/r2/forge-lifecycle/steps.tsv.
# Lifecycle (predeclared in docs/research/r2/forge-lifecycle.md): setup, first test,
# 3 unique private body edits each followed by the test, E0382 edit (diagnostic only),
# repair, test, teardown.
set -u
WT=$1; ARM=$2; ROT=$3
RD=$WT/research/rust-stack/r2/forge-lifecycle
OUT=$RD/steps.tsv
LOG=$WT/.work/lc/$ROT-$ARM
AG=$WT/.work/agents/$ROT-$ARM
CPUS=${CPUS:-8-15}
P=crates/kache-protocol
mkdir -p "$LOG" "$WT/.work/tmp"
[ -f "$OUT" ] || printf 'rot\tarm\tstep\trc\twall_s\tuser_s\tsys_s\tmaxrss_kb\tload1\ttests_ok\ttests_failed\ttest_sig\tfirst_error\tfirst_span\ttest_launched\tunits_hit\tunits_compiled\textra\n' > "$OUT"
case $ARM in FP) ai=1;; FS) ai=2;; FSI) ai=3;; FW) ai=4;; L) ai=5;; *) echo "bad arm" >&2; exit 2;; esac

load1() { cut -d' ' -f1 /proc/loadavg; }

# row STEP RC TIMEFILE LOGFILE EXTRA
row() {
  s=$1; rc=$2; tf=$3; lf=$4; ex=$5
  set -- $(tail -1 "$tf")
  w=$1; u=$2; sy=$3; rss=$4
  ok=$(rg -c '^test .* \.\.\. ok$' "$lf" || true); ok=${ok:-0}
  bad=$(rg -c '^test .* \.\.\. FAILED$' "$lf" || true); bad=${bad:-0}
  sig=$(rg '^test .* \.\.\. ' "$lf" | sort | cksum | cut -d' ' -f1)
  err=$(rg -o 'error\[E[0-9]+\]' "$lf" | head -1)
  span=$(rg -o '^\s*--> \S+:[0-9]+:[0-9]+' "$lf" | head -1 | sed 's/^ *--> //')
  launched=no; rg -q '^running [0-9]+ tests?' "$lf" && launched=yes
  hit=$(rg -o 'forge: ([0-9]+) units? from the store.*, ([0-9]+) compiled' -r '$1' "$lf" | tail -1)
  cmp=$(rg -o 'forge: ([0-9]+) units? from the store.*, ([0-9]+) compiled' -r '$2' "$lf" | tail -1)
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$ROT" "$ARM" "$s" "$rc" "$w" "$u" "$sy" "$rss" "$L1" "$ok" "$bad" "$sig" "$err" "$span" "$launched" "${hit:--}" "${cmp:--}" "$ex" >> "$OUT"
}

# timed STEP: run the checked command in $AG
timed() {
  s=$1; L1=$(load1)
  ( cd "$AG" && /usr/bin/time -f '%e %U %S %M' -o "$LOG/$s.time" taskset -c "$CPUS" sh -c '. "$0"/research/rust-stack/r2/forge-lifecycle/env.sh "$0" "$1"; FORGE_VERBOSE=1; export FORGE_VERBOSE; run_arm' "$WT" "$ARM" ) > "$LOG/$s.log" 2>&1
  rc=$?
  row "$s" "$rc" "$LOG/$s.time" "$LOG/$s.log" "-"
}

# setup: fresh directory from the pinned base export (a git worktree of a private
# throwaway repo, uniform for all arms); FW additionally runs forge worktree seed.
L1=$(load1)
( /usr/bin/time -f '%e %U %S %M' -o "$LOG/setup.time" taskset -c "$CPUS" sh -c '
  . "$0"/research/rust-stack/r2/forge-lifecycle/env.sh "$0" "$1"
  git -C "$0"/.work/gitrepo worktree add --detach -q "$2" || exit 1
  if [ "$1" = FW ]; then (cd "$2" && "$FD"/bin/forge worktree seed "$0"/.work/seeds/seed-fw) || exit 1; fi' "$WT" "$ARM" "$AG" ) > "$LOG/setup.log" 2>&1
rc=$?
row setup "$rc" "$LOG/setup.time" "$LOG/setup.log" "-"
[ "$rc" = 0 ] || exit 1

case $ARM in FS) SD=$WT/.work/store-fs;; FSI) SD=$WT/.work/store-fsi;; *) SD=;; esac
sk0=0; [ -n "$SD" ] && sk0=$(du -sk "$SD" | cut -f1)

base=$((700000 + (ROT * 10 + ai) * 10))
EX=$AG/$P/src/execution.rs
edit() { # edit K: unique private body edit
  k=$1
  if [ "$k" = 1 ]; then
    sed -i 's/^        self.protocol_version == EXECUTION_VERSION$/        self.protocol_version == EXECUTION_VERSION \&\& r2_probe() != u64::MAX/; /^pub const EXECUTION_VERSION/a fn r2_probe() -> u64 { 0 }' "$EX"
  fi
  sed -i "s/r2_probe() -> u64 { [0-9]* }/r2_probe() -> u64 { $((base + k)) }/" "$EX"
}

timed first
edit 1; timed edit1
edit 2; timed edit2
edit 3; timed edit3
printf '\npub fn r2_use_after_move() -> usize {\n    let s = String::from("x");\n    let t = s;\n    s.len() + t.len()\n}\n' >> "$AG/$P/src/lib.rs"
timed bad
cp "$WT/.work/base/$P/src/lib.rs" "$AG/$P/src/lib.rs"
timed fix

# teardown
tk=$(du -sk "$AG/target" | cut -f1)
L1=$(load1)
( /usr/bin/time -f '%e %U %S %M' -o "$LOG/teardown.time" sh -c 'rm -rf "$1" && git -C "$0"/.work/gitrepo worktree prune' "$WT" "$AG" ) > "$LOG/teardown.log" 2>&1
rc=$?
sk1=0; [ -n "$SD" ] && sk1=$(du -sk "$SD" | cut -f1)
row teardown "$rc" "$LOG/teardown.time" "$LOG/teardown.log" "target_kb=$tk store_kb=$sk1 store_delta_kb=$((sk1 - sk0))"
