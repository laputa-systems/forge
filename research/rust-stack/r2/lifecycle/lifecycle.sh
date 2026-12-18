#!/bin/sh
# lifecycle.sh: one agent lifecycle. Usage:
#   lifecycle.sh ARM WL JOBS BLOCK COND ROOT OUT AGENTSPEC
# AGENTSPEC = id:basekind:len  (a01:O:long, a05:E1:short, seed:O:seed). ARM P|K|S; K and S expect
# the caller (block.sh) to have exported RUSTC_WRAPPER and the private KACHE_* names.
# Steps: arrive(copy)+first test, body1..3, invalid(E0382), repair, shared/interface edit (long only), teardown.
set -u
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
ARM=$1 WL=$2 JOBS=$3 BLOCK=$4 COND=$5 ROOT=$6 OUT=$7 SPEC=$8
AG=${SPEC%%:*}; rest=${SPEC#*:}; BK=${rest%%:*}; LEN=${rest#*:}
n=0; case $AG in a[0-9]*) n=$(echo "$AG" | sed 's/^a0*//');; esac
AGD=$ROOT/$AG; SRC=$AGD/src; TGT=$AGD/target; CWD=$(wl_cwd "$WL" "$SRC")
mkdir -p "$S/logs"; ROWS=$OUT/steps.tsv
init_state "$WL" "$BK"
EVF=${KACHE_RUNTIME_DIR:-/nonexistent}/events.jsonl
ev_n() { if [ "$ARM" = P ]; then echo 0; else rg -cF -e "$SRC" "$EVF" 2>/dev/null || echo 0; fi; }

row() { # step exit wall_ms user sys rss_mb rebuilt fresh ntest nfail errs sig evb eva t0 t1 note
  printf '%s\n' "$COND	$ARM	$WL	$BLOCK	$AG	$BK	$LEN	$JOBS	$*" | tr '|' ' ' >> "$ROWS"
}
step_test() { # name expect(ok|fail)
  name=$1; expect=$2
  log=$S/logs/$COND-$ARM-$WL-$BLOCK-$AG-$name.log
  export R2_V=$v R2_UNIT=$unit R2_LEVEL=$level CARGO_TARGET_DIR=$TGT
  if [ "$WL" = w1 ]; then set -- -p kache-protocol --lib; else set -- --lib --tests; fi
  evb=$(ev_n); t0=$(up)
  python3 -B "$R1/measure.py" --cwd "$CWD" --log "$log" --seconds 900 --interval 0.2 -- \
    cargo test --frozen --message-format=json --target $TARGET -j"$JOBS" "$@" -- --test-threads=1 > "$log.m" 2>/dev/null || true
  t1=$(up); eva=$(ev_n)
  m=$(jaq -r '[.exit_code,(.wall_ns/1000000|floor),.user_cpu_s,.system_cpu_s,((.peak_sampled_group_rss_bytes/1048576)|floor)]|@tsv' "$log.m" 2>/dev/null) || m="-1 0 0 0 0"
  set -- $m; ec=$1 wall=$2 usr=$3 sys=$4 rss=$5
  ntest=$(rg -c '^test .* \.\.\. ok$' "$log" || true); ntest=${ntest:-0}
  nfail=$(rg -c '^test .* \.\.\. FAILED$' "$log" || true); nfail=${nfail:-0}
  nh=$(rg -o '^test (\S+) \.\.\. (ok|FAILED|ignored)$' -r '$1:$2' "$log" | sort | sha256sum | cut -c1-12)
  rebuilt=$(rg '^\{"reason":"compiler-artifact"' "$log" | jaq -r 'select(.fresh==false)|.target.name' 2>/dev/null | wc -l | tr -d ' ')
  fresh=$(rg '^\{"reason":"compiler-artifact"' "$log" | jaq -r 'select(.fresh==true)|.target.name' 2>/dev/null | wc -l | tr -d ' ')
  errs=$(rg '^\{"reason":"compiler-message"' "$log" | jaq -r '.message|select(.level=="error" and .code!=null)|.code.code+"@"+([.spans[]|select(.is_primary)|.file_name+":"+(.line_start|tostring)]|join(","))' 2>/dev/null | sort -u | tr '\n' ',')
  errs=${errs:--}
  if [ "$expect" = ok ]; then good=0; [ "$ec" = 0 ] && [ "$nfail" = 0 ] && [ "$ntest" -ge 9 ] && good=1
  else good=0; [ "$ec" != 0 ] && [ "$ntest" = 0 ] && good=1; fi
  row "$name	$ec	$wall	$usr	$sys	$rss	$rebuilt	$fresh	$ntest	$nfail	$errs	$ec/$ntest/$nfail/$nh/$errs	$evb	$eva	$t0	$t1	expect=$expect,good=$good"
}

# --- arrival: copy the pinned base export into a fresh worktree with a fresh target
rm -rf "$AGD"; mkdir -p "$AGD"
log=$S/logs/$COND-$ARM-$WL-$BLOCK-$AG-arrive.log; ta=$(up)
python3 -B "$R1/measure.py" --cwd "$AGD" --log "$log" --seconds 300 --interval 0.2 -- cp -R "$S/base/$WL-$BK" "$SRC" > "$log.m" 2>/dev/null || true
m=$(jaq -r '[.exit_code,(.wall_ns/1000000|floor),.user_cpu_s,.system_cpu_s]|@tsv' "$log.m"); set -- $m
row "arrive	$1	$2	$3	$4	0	0	0	0	0	-	-	0	0	$ta	$(up)	-"
step_test first ok
if [ "$LEN" != seed ]; then
  v1=$((2000+n*10+1)); v2=$((2000+n*10+2)); v3=$((2000+n*10+3))
  e_body "$WL" "$SRC" $v $v1; v=$v1; step_test body1 ok
  if [ "$LEN" = long ]; then
    e_body "$WL" "$SRC" $v $v2; v=$v2; step_test body2 ok
    e_body "$WL" "$SRC" $v $v3; v=$v3; step_test body3 ok
    e_invalid "$WL" "$SRC"; step_test invalid fail
    e_repair "$WL" "$SRC"; step_test repair ok
    if [ "$WL" = w1 ]; then nu=r$((2000+n*10+6))kib; e_shared "$SRC" $unit $nu; unit=$nu
    else nl=$((7+n%3)); e_level "$SRC" $level $nl; level=$nl; fi
    step_test shared ok
  fi
fi
# --- teardown
tk=$(du -sk "$TGT" 2>/dev/null | cut -f1); sk=$(du -sk "$SRC" | cut -f1); t0=$(up)
rm -rf "$AGD"
row "teardown	0	0	0	0	0	0	0	0	0	-	-	0	0	$t0	$(up)	target_kb=$tk,src_kb=$sk"
