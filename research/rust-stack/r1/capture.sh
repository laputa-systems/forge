#!/bin/bash
# Frozen single-source experiment. Do not replay untrusted receipts.
set -euo pipefail
w=$1
records=$2
scenario=$3
b=$(cd -- "$(dirname -- "$0")" && pwd -P)
mkdir -p "$records"
p="$w/kache/crates/kache-protocol"
export PATH="/usr/bin:/bin" LANG=C.UTF-8 R1_REPLAY_STATE="$scenario"
unset RUSTFLAGS RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER CARGO_ENCODED_RUSTFLAGS LIBC_BUILD_VERBOSE
extra=()
case "$scenario" in
 changed) extra=(--features test-support); export LIBC_BUILD_VERBOSE=1;;
 base|generated) ;;
 *) exit 2;;
esac
python3 -B "$b/capsule.py" prepare "$w" "$scenario"
restore() {
  (cd "$w/kache" && git show HEAD:crates/kache-protocol/src/lib.rs) > "$p/src/lib.rs"
  rm -- "$p/build.rs" "$p/r1_input.txt"
}
trap restore EXIT
cmd=(env -i PATH="$w/tool/bin:/usr/bin:/bin" HOME="$w/home" LANG=C.UTF-8
    CARGO_HOME="$w/cargo-home" CARGO_TARGET_DIR="$w/resolved-target" RUSTC="$w/tool/bin/rustc" CARGO_INCREMENTAL=0
    R1_REPLAY_STATE="$scenario")
if [[ "$scenario" == changed ]]; then cmd+=(LIBC_BUILD_VERBOSE=1); fi
cmd+=("$w/tool/bin/cargo" test --frozen -p kache-protocol --lib --target x86_64-unknown-linux-musl -j1 "${extra[@]}")
cd "$w/kache"
"${cmd[@]}" -Zunstable-options --unit-graph > "$w/$scenario-graph.json"
taskset -c 0-3 "${cmd[@]}" -vv > "$w/$scenario-actions.vv" 2>&1
python3 -B "$b/capsule.py" seal "$w" "$scenario" > "$records/$scenario-seal.json"
PYTHONPATH="$b" python3 -B - "$w" "$scenario" > "$records/$scenario-refusals.json" <<'PY'
import json
import os
from pathlib import Path
import subprocess
import sys

from capsule import bounds, replay, CRATE

w, scenario = Path(sys.argv[1]),sys.argv[2]
b=bounds(w,scenario)
inode=b["target"].stat().st_ino
rows=[]

def refuses(label, expected):
    try:
        replay(w, scenario)
    except ValueError as e:
        assert expected in str(e), (label,str(e))
        assert b["target"].stat().st_ino == inode and not b["oracle"].exists(), label
        rows.append({"changed":label, "evidence":str(e), "target_inode_unchanged":True})
    else:
        raise RuntimeError(f"{label}: unexpected acceptance")

lock=b["repo"]/"Cargo.lock"
old=lock.read_bytes()
try:
    lock.write_bytes(old+b"\n# controlled R1 lock identity mutation\n")
    refuses("lock bytes", "canonical lock drift")
finally:
    lock.write_bytes(old)

current=os.environ.get("LIBC_BUILD_VERBOSE")
try:
    os.environ["LIBC_BUILD_VERBOSE"]="0" if current=="1" else "1"
    refuses("build-script environment", "changed build-script env scope drift")
finally:
    if current is None:
        os.environ.pop("LIBC_BUILD_VERBOSE")
    else:
        os.environ["LIBC_BUILD_VERBOSE"]=current

input_path=b["repo"]/CRATE/"r1_input.txt"
data=input_path.read_bytes()
try:
    input_path.write_bytes(b"53\n")
    refuses("generated source input", "generated input drift")
finally:
    input_path.write_bytes(data)

p=b["repo"]/"tmp"/"r1-manifest-closure-probe"
p.parent.mkdir(exist_ok=True)
subprocess.run(["git","check-ignore","--quiet",str(p)],cwd=b["repo"],check=True)
p.write_bytes(b"otherwise invisible to Git status")
try:
    refuses("ignored workspace input", "preview identity changed")
finally:
    p.unlink()

graph=b["graph"]
data=graph.read_bytes()
try:
    g=json.loads(data); g["roots"]=[len(g["units"])]
    graph.write_text(json.dumps(g))
    refuses("invalid resolved edge", "invalid graph edge")
finally:
    graph.write_bytes(data)
assert len(rows)==5
print(json.dumps(rows,sort_keys=True))
PY
taskset -c 0-3 python3 -B "$b/capsule.py" run "$w" "$scenario" > "$records/$scenario-replay.json"
mv -- "$w/resolved-target" "$w/$scenario-compiled"
