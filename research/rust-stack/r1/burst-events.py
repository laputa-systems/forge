#!/usr/bin/env python3
"""Select normal Kache events for the exclusive named twelve-worktree trial."""
from collections import Counter
from pathlib import Path
import json
import sys

def summary(event_log, pairs):
    xs=[json.loads(l) for l in event_log.read_text().splitlines()]
    data=[json.loads(l) for l in pairs.read_text().splitlines()]
    if not data:
        raise ValueError("no observed cohorts")
    # Only queries retain their literal worktree path; actual hit entries can
    # already have their root remapped. The study run reserves this isolated store.
    start=next(i for i,x in enumerate(xs)
               if x.get("result")=="passthrough" and "/worktrees-kache/" in (x.get("root") or ""))
    outputs=[]
    for row in data:
        d=row["arms"]["cache"]["cache_events_delta"]
        expected={k:v for k,v in d.items() if k!="compiler_runs"}
        width=sum(expected.values())
        win=xs[start:start+width]
        start+=width
        outcome=Counter(x["result"] for x in win)
        assert len(win)==width and all(outcome[k]==v for k,v in expected.items())
        assert sum(x.get("compiler_runs",0) for x in win)==d["compiler_runs"]
        metrics={k:sum(x.get(k,0) or 0 for x in win) for k in
                 ("copied_bytes","reflinked_bytes","hardlinked_bytes","restore_copy_cross_device_bytes",
                  "restore_copy_exclusive_bytes","restore_copy_other_bytes","restore_copy_permission_bytes")}
        kind=Counter((x.get("passthrough_reason") or "not-reported").split("|")[0]
                     for x in win if x["result"]=="passthrough")
        outputs.append({"pair":row["block"],"reported_event_counts":outcome,"passthrough_categories":kind,
                        "eligible_compiler_runs":d["compiler_runs"],"restore_reported_bytes":metrics})
    return {"scope":"four-admitted private native test commands, twelve distinct target directories per arm; size counters at wrapper, not physical writes",
            "cohorts":outputs}

if __name__=="__main__":
    print(json.dumps(summary(*map(Path,sys.argv[1:])),sort_keys=True,indent=2))
