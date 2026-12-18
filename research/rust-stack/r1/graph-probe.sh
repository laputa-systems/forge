#!/bin/bash
set -euo pipefail
w=$1; reports=$2
b=$(cd -- "$(dirname -- "$0")" && pwd -P)
p="$b/graph"
t=release-6a280348856ab3ca20af7116034a0bb32a655b4c
asset="xsh-$t-x86_64-linux-musl"
mkdir -p "$reports" "$w/graph-tools"
bin="$w/graph-tools/xsh"
if [ ! -s "$bin" ]; then
  curl -fsSL --retry 1 --max-time 90 "https://github.com/laputa-systems/xsh/releases/download/$t/$asset" -o "$bin"
fi
printf '%s  %s\n' 241d52ebe3e6bab0287579552ef517ff98336e8739910205b1671fe85d773a4b "$bin" | sha256sum -c -
chmod +x "$bin"
test "$(git hash-object "$p/check_graph.xsh")" = 71e2ca3728c83f7b27f7cc486d0518fb391696ba
"$bin" --version > "$reports/xsh-version.txt"
cd "$p"
for case in base changed generated; do
  "$bin" preview-buildlib-graph.xsh -- "$w/capsule/$case-graph.json" > "$reports/kache-$case.json"
done
python3 -B - "$w/capsule/base-graph.json" "$w/graph-tools" <<'PY'
import json
from pathlib import Path
import sys
base,p=map(Path,sys.argv[1:])
for label in ("bad-edge","cycle"):
    doc=json.loads(base.read_text())
    root=doc["roots"][0]
    bad={"index":len(doc["units"]) if label=="bad-edge" else root}
    doc["units"][root]["dependencies"].append(bad)
    (p/f"{label}.json").write_text(json.dumps(doc)+"\n")
PY
for bad in bad-edge cycle; do
  if "$bin" preview-buildlib-graph.xsh -- "$w/graph-tools/$bad.json" > "$reports/$bad.log" 2>&1; then
    echo "$bad: unexpected graph acceptance" >&2; exit 1
  fi
done
grep -F 'unit edge outside declared graph' "$reports/bad-edge.log"
grep -F 'task dependency cycle' "$reports/cycle.log"
