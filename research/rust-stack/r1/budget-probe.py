#!/usr/bin/env python3
"""Counterfactual: change only Cargo's unit job budget on one fixed four-CPU guest."""
import random
from pathlib import Path
import sys

from matrix_v4 import Workspace, arguments, equivalent, report, test_command

def main(args):
    assert args.suite=="codec"
    ws=Workspace(args.suite,args.repo)
    args.raw.mkdir()
    target=args.output/"job-budget-codec"
    target.mkdir()
    out=args.raw/"samples.jsonl"
    rng=random.Random(args.seed)
    arms={"j2":2,"j4":4}

    def run(arm,state,label,diagnose=False):
        ws.state(state)
        row=test_command(ws,target/arm,"incremental",state,args.raw,label,args,
                         jobs=arms[arm],diagnose=diagnose)
        row["cargo_jobs"]=arms[arm]
        return row
    try:
        init={arm:run(arm,"base",f"cold-{arm}") for arm in arms}
        equivalent(init)
        report(out,{"scenario":"job_budget_cold","block":0,"order":list(arms),"arms":init})
        flip=False
        for block in range(1,args.rounds+1):
            flip=rng.choice((True,False)) if block%2 else not flip
            order=list(reversed(arms)) if flip else list(arms)
            results={}
            for arm in order:
                run(arm,"base",f"reset-{block}-{arm}")
                results[arm]=run(arm,"body",f"edit-{block}-{arm}")
            equivalent(results)
            if results["j2"]["cargo_artifacts_rebuilt"]!=results["j4"]["cargo_artifacts_rebuilt"]:
                raise RuntimeError("job budget changed the executed unit selection")
            report(out,{"scenario":"job_budget_body","block":block,"order":order,"arms":results})
            print(block,{k:round(v["wall_ns"]/1e6,3) for k,v in results.items()},flush=True)
        for arm in arms:
            run(arm,"base",f"diag-reset-{arm}")
            run(arm,"body",f"diag-body-{arm}",True)
    finally:
        ws.restore()

if __name__=="__main__":
    main(arguments())
