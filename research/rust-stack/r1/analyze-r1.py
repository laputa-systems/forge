#!/usr/bin/env python3
"""Recompute descriptive paired statistics from sanitized R1 JSONL."""
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median
import argparse
import json

def describe(xs):
    xs=sorted(xs)
    if not xs:
        return None
    def q(f):
        pos=f*(len(xs)-1)
        lo=int(pos)
        hi=min(lo+1,len(xs)-1)
        return round(xs[lo]+(xs[hi]-xs[lo])*(pos-lo),6)
    return {"min":q(0),"q25":q(.25),"median":q(.5),"q75":q(.75),"max":q(1)}

def workers(arm):
    return arm.get("jobs",arm.get("by_worker",[arm]))

def metrics(arm):
    ws=workers(arm)
    return {
        "wall_s":arm.get("makespan_ns",arm.get("wall_ns"))/1e9,
        "waited_cpu_s":sum(w["user_cpu_s"]+w["system_cpu_s"] for w in ws),
        "max_one_group_sampled_rss_mib":max(w["peak_sampled_group_rss_bytes"] for w in ws)/2**20,
        "lowest_guest_available_mib":min(w["lowest_guest_memavailable_bytes"] for w in ws)/2**20,
        "workers":len(ws),
    }

def identity(arm):
    return [(w.get("lock_sha256"),w.get("source_changed_sha256"),
             w.get("test_names"),w.get("error_codes"),w.get("normalized_errors"))
            for w in workers(arm)]

def snapshot(rows, reference, treatment):
    pairs=defaultdict(list)
    for row in rows:
        pairs[row["scenario"]].append(row)
    results={}
    for scenario, rs in pairs.items():
        first=Counter(r["order"][0] for r in rs)
        if set(first)-{reference,treatment}:
            raise ValueError(f"unexpected arms: {first}")
        before,after=zip(*[(metrics(r["arms"][reference]),metrics(r["arms"][treatment])) for r in rs])
        ratios=[b["wall_s"]/a["wall_s"] for a,b in zip(before,after)]
        n=len(rs)
        by_order={o:describe([v for r,v in zip(rs,ratios) if r["order"][0]==o]) for o in first}
        ids_match=all(identity(r["arms"][reference])==identity(r["arms"][treatment]) for r in rs)
        results[scenario]={"paired_n":n,"first_arm_counts":dict(first),"identity_matches":ids_match,
            "substantive_wins":sum(x<1 for x in ratios) if n>1 else None,
            "timing_label":"descriptive, sequential n=1 control" if n==1 else "balanced paired blocks; do not treat workers as replicate pairs",
            "paired_wall_treatment_over_reference":describe(ratios) if n>1 else None,
            "paired_wall_ratio_by_first_arm":by_order if n>1 else None,
            "arms":{a:{k:describe([v[k] for v in arr]) for k in arr[0]}
                    for a,arr in ((reference,before),(treatment,after))}}
    return results

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("path",type=Path)
    ap.add_argument("reference",default="nonincremental",nargs="?")
    ap.add_argument("treatment",default="incremental",nargs="?")
    a=ap.parse_args()
    print(json.dumps(snapshot([json.loads(x) for x in a.path.read_text().splitlines()],
                              a.reference,a.treatment),sort_keys=True,indent=2))
