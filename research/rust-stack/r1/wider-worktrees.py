#!/usr/bin/env python3
"""Two simultaneous verified real edit loops on the same four guest CPUs."""
from concurrent.futures import ThreadPoolExecutor
import os
import random
import shutil
import subprocess
import time

from matrix_v4 import ARM, Workspace, arguments, equivalent, report, test_command

def main(args):
    origin = Workspace(args.suite, args.repo)
    clients=int(os.getenv("R1_CLIENTS","2"))
    admission=int(os.getenv("R1_ADMIT","2"))
    demand_range = clients==2 and admission==2 or args.suite=="kache" and clients==12 and admission==4
    if not demand_range:
        raise RuntimeError("only the measured two-client scope or guarded twelve-ready Kache scope")
    guest_avail=lambda: int(next(s.split()[1] for s in open("/proc/meminfo") if s.startswith("MemAvailable:")))*1024
    if clients==12:
        # Allow 80MiB/target plus reserve. Admit only four active Cargo processes.
        if shutil.disk_usage(args.output).free < (clients*2*80+640)*2**20 or guest_avail() < 5*2**30:
            raise RuntimeError("insufficient nonshared scratch or memory headroom for twelve ready worktrees")
    sources = args.output / ("worktrees-" + args.suite)
    targets = args.output / ("cohort-" + args.suite)
    sources.mkdir()
    targets.mkdir()
    args.raw.mkdir()
    worktrees = [sources / f"worker-{i:02d}" for i in range(clients)]
    for dest in worktrees:
        subprocess.run(["git", "worktree", "add", "--detach", str(dest), origin.spec["commit"]],
                       cwd=args.repo, check=True)
    ws = [Workspace(args.suite, path) for path in worktrees]
    randomizer = random.Random(args.seed)
    prefix = args.raw / "samples.jsonl"

    def arm_run(block, arm, state):
        for item in ws:
            item.state(state)
        with ThreadPoolExecutor(max_workers=admission) as executor:
            start = time.monotonic_ns()
            jobs = [
                executor.submit(test_command, item, targets / arm / str(i), arm, state,
                                args.raw, f"block{block}-{arm}-{state}-{i}", args, jobs=4//admission)
                for i,item in enumerate(ws)]
            results = [future.result() for future in jobs]
            finish = time.monotonic_ns()
        for other in results[1:]:
            equivalent({"reference":results[0],"current":other})
        if clients==12 and min(x.get("lowest_guest_memavailable_bytes",2**64) for x in results) < 1024**3:
            raise RuntimeError("guest fell under safety headroom; no further cohort admission")
        return {"harness_makespan_ns":finish-start,
                "makespan_ns":max(x["command_end_monotonic_ns"] for x in results) -
                              min(x["command_start_monotonic_ns"] for x in results),
                "jobs":results}

    try:
        cold = {arm:arm_run(0, arm, "base") for arm in ARM}
        report(prefix, {"block":0,"scenario":f"{clients}ready{admission}admitted_cold","order":list(ARM),"arms":cold,"ready_clients":clients,"admission":admission})
        flip = False
        for block in range(1, args.rounds+1):
            flip = randomizer.choice([True,False]) if block % 2 else not flip
            order = list(reversed(ARM)) if flip else list(ARM)
            result = {}
            for arm in order:
                arm_run(block, arm, "base")
                result[arm] = arm_run(block, arm, "body")
            for values in zip(*[x["jobs"] for x in result.values()]):
                equivalent(dict(enumerate(values)))
            report(prefix, {"block":block,"scenario":f"{clients}ready{admission}admitted_body","order":order,"arms":result,"ready_clients":clients,"admission":admission})
            print(args.suite, block, [round(value["makespan_ns"]/1e9,3) for value in result.values()],
                  flush=True)
    finally:
        for item in ws:
            item.restore()

if __name__ == "__main__":
    main(arguments())
