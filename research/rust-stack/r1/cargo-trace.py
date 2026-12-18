#!/usr/bin/env python3
"""Parse pinned Cargo's native build-analysis JSONL; emit no paths or raw environment."""
from collections import Counter
import json
from pathlib import Path
import sys

def extract(path):
    unit={}
    last_blocker={}
    roots=[]
    meta={}
    recorded=Counter()
    shared_counts=Counter()
    one_off={}
    for line in path.read_text().splitlines():
        row=json.loads(line)
        reason=row["reason"]
        recorded[reason]+=1
        if reason=="build-started":
            meta={k:row.get(k) for k in ("host","jobs","num_cpus","profile","rustc_version","rustc_version_verbose")}
            continue
        if reason.startswith("resolution-") or reason.startswith("unit-graph-"):
            one_off[reason]=row["elapsed"]
            continue
        if reason=="unit-registered":
            i=row["index"]
            unit[i]={"target":row["target"],"mode":row["mode"],"platform":row["platform"],
                     "features":row.get("features",[]),"deps":row.get("dependencies",[]),
                     "sections":{}}
            if row.get("requested",False):
                roots.append(i)
            continue
        i=row["index"]
        u=unit[i]
        if reason=="unit-fingerprint":
            u["fresh"]=row["status"]
            cause=row.get("cause")
            if isinstance(cause,dict):
                u["diagnostic_reason_only"]=cause.get("reason")
        elif reason=="unit-peak-memory":
            u["peak_waited_child_rss_bytes"]=row["bytes"]
        elif reason in ("unit-section-started","unit-section-finished"):
            u["sections"].setdefault(row["section"],{})[reason.removeprefix("unit-section-")]=row["elapsed"]
        elif reason in ("unit-started", "unit-rmeta-finished", "unit-finished"):
            name={"unit-started":"start","unit-rmeta-finished":"rmeta","unit-finished":"finish"}[reason]
            u[name]=row["elapsed"]
            for d in row.get("unblocked",[]):
                if i not in unit[d]["deps"]:
                    raise ValueError("unexpected unlock dependency")
                if d in last_blocker:
                    raise ValueError("multiple recorded final unlockers")
                last_blocker[d]=(i,name,row["elapsed"])
                shared_counts[name]+=1
        else:
            raise ValueError(f"unsupported Cargo event {reason}")
    dirty=[i for i,u in unit.items() if "start" in u]
    terminal=max(dirty,key=lambda i:unit[i].get("finish",-1))
    totals=[0.0,0.0]
    chain=[]
    i,end=terminal,unit[terminal]["finish"]
    while True:
        u=unit[i]
        added=(i,u["target"],u["start"],end,end-u["start"])
        assert added[4]>=0, (i,end,u["start"])
        totals[0]+=added[4]
        chain.append(added)
        if i not in last_blocker:
            initial=u["start"]
            break
        parent, release_event, release=last_blocker[i]
        if parent not in dirty:
            initial=u["start"]
            break
        delay=u["start"]-release
        assert delay>=-0.001,(i,delay)
        totals[1]+=delay
        i,end=parent,release
    return {"qualifier":"observed scheduler's last-dependency trace; not a comparative theoretical optimum",
            "event_counts":recorded,"unblock_counts":shared_counts,"toolchain":meta,"phases":one_off,
            "roots":roots,"total_units":len(unit),"executed_units":len(dirty),
            "fingerprints":Counter(u.get("fresh","unknown") for u in unit.values()),
            "last_finish_s":unit[terminal]["finish"],"attribution_chain":list(reversed(chain)),
            "chain_running_seconds":totals[0],"chain_queue_seconds":totals[1],
            "before_first_recorded_chain_start_s":initial,"units":unit}

if __name__=="__main__":
    print(json.dumps(extract(Path(sys.argv[1])),sort_keys=True))
