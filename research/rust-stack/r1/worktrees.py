#!/usr/bin/env python3
"""Two simultaneous verified real edit loops on the same four guest CPUs."""
from concurrent.futures import ThreadPoolExecutor
import random
import subprocess
import time

from matrix_v4 import ARM, Workspace, arguments, equivalent, report, test_command

def main(args):
    origin = Workspace(args.suite, args.repo)
    sources = args.output / ("worktrees-" + args.suite)
    targets = args.output / ("cohort-" + args.suite)
    sources.mkdir()
    targets.mkdir()
    args.raw.mkdir()
    worktrees = [sources / "worker-a", sources / "worker-b"]
    for dest in worktrees:
        subprocess.run(["git", "worktree", "add", "--detach", str(dest), origin.spec["commit"]],
                       cwd=args.repo, check=True)
    ws = [Workspace(args.suite, path) for path in worktrees]
    randomizer = random.Random(args.seed)
    prefix = args.raw / "samples.jsonl"

    def arm_run(block, arm, state):
        for item in ws:
            item.state(state)
        with ThreadPoolExecutor(max_workers=2) as executor:
            start = time.monotonic_ns()
            jobs = [
                executor.submit(test_command, item, targets / arm / str(i), arm, state,
                                args.raw, f"block{block}-{arm}-{state}-{i}", args, jobs=2)
                for i,item in enumerate(ws)]
            results = [future.result() for future in jobs]
            finish = time.monotonic_ns()
        equivalent(dict(enumerate(results)))
        return {"harness_makespan_ns":finish-start,
                "makespan_ns":max(x["command_end_monotonic_ns"] for x in results) -
                              min(x["command_start_monotonic_ns"] for x in results),
                "jobs":results}

    try:
        cold = {arm:arm_run(0, arm, "base") for arm in ARM}
        report(prefix, {"block":0,"scenario":"2worktree_cold","order":list(ARM),"arms":cold})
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
            report(prefix, {"block":block,"scenario":"2worktree_body","order":order,"arms":result})
            print(args.suite, block, [round(value["makespan_ns"]/1e9,3) for value in result.values()],
                  flush=True)
    finally:
        for item in ws:
            item.restore()

if __name__ == "__main__":
    main(arguments())
