#!/usr/bin/env python3
"""Separate twelve-ready-worktree cache cohort; 4 active children, each -j1."""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import shutil
import subprocess
import sys

from matrix_v4 import Workspace, digest, equivalent, parse, report

def main(w, worktrees, records):
    p=w/"cache-pilot"
    harness=Path(__file__).resolve().parent/"measure_v4.py"
    records.mkdir()
    roster=sorted(worktrees.glob("worker-*"))
    assert len(roster)==12 and len(set(x.resolve() for x in roster))==12
    ws=[Workspace("kache",r) for r in roster]
    env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(p/"home"),"LANG":"C.UTF-8",
         "TMPDIR":str(p/"tmp"),"CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),
         "CARGO_INCREMENTAL":"0","KACHE_HOST_CONFIG":"","R1_EDITOR_STATE":"base",
         "KACHE_CACHE_DIR":str(p/"store"),"KACHE_RUNTIME_DIR":str(p/"rt"),
         "KACHE_SOCKET_PATH":str(p/"rt/daemon.sock"),"KACHE_MAX_SIZE":"384MiB"}
    wrap=p/"bin/kache"
    events=p/"rt/events.jsonl"
    def kc(*args):
        return subprocess.run([str(wrap),*args],env=env,stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE,cwd=w/"kache",check=False,timeout=20)
    def counts():
        data=[json.loads(x) for x in events.read_text().splitlines()]
        k=Counter(v["result"] for v in data)
        k["compiler_runs"]=sum(v.get("compiler_runs",0) for v in data)
        return k
    disk=shutil.disk_usage(w).free
    available=int(next(x.split()[1] for x in open("/proc/meminfo") if x.startswith("MemAvailable:")))*1024
    if disk<850*2**20 or available<4.5*2**30:
        raise RuntimeError("insufficient private cold-target or memory headroom for four admitted compilers")
    def worker(block,arm,i):
        folder=p/f"burst-{block}-{arm}-{i}"
        assert not folder.exists()
        argv=[f"{w}/tool/bin/cargo","test","--frozen","--message-format=json","-p","kache-protocol",
              "--lib","--target","x86_64-unknown-linux-musl","-j1","--","--test-threads=1"]
        log=records/f"{block}-{arm}-{i}.log"
        child=env|{"CARGO_TARGET_DIR":str(folder)}
        if arm=="cache": child["RUSTC_WRAPPER"]=str(wrap)
        try:
            m=subprocess.run([sys.executable,str(harness),"--cwd",str(ws[i].repo),
                              "--log",str(log),"--seconds","180","--interval",".1",
                              "--cores","0","1","2","3","--",*argv],env=child,capture_output=True)
            if m.returncode!=0: raise RuntimeError(log.read_text()[-4500:] if log.exists() else str(m.stderr))
            data=json.loads(m.stdout)
            ts,ids,err,arts,_,diag=parse(log.read_text())
            assert len(ids)==9 and not err and "9 passed; 0 failed" in ts[0]
            sel=[Path(x["executable"]) for x in arts if x.get("executable") and x["profile"]["test"]]
            assert len(sel)==1 and sel[0].is_relative_to(folder)
            return data|{"test_names":ids,"error_codes":err,"normalized_errors":diag,
                         "executables":[{"test":"kache_protocol","sha256":digest(sel[0])}],
                         "source_changed_sha256":[digest(ws[i].repo/f) for f in ws[i].spec["files"]],
                         "lock_sha256":ws[i].lock}
        finally:
            if folder.is_dir(): shutil.rmtree(folder)
    def burst(block,arm):
        prior=counts()
        with ThreadPoolExecutor(max_workers=4) as pool:
            pending=[pool.submit(worker,block,arm,i) for i in range(12)]
            data=[x.result() for x in pending]
        after=counts()
        delta={k:after[k]-prior[k] for k in set(prior)|set(after)}
        if arm=="cache":
            assert delta["local_hit"]>=12*24 and delta["compiler_runs"]==0, delta
        else:
            assert not any(delta.values()), delta
        for d in data[1:]:
            equivalent({"first":data[0],"current":d})
        low=min(x["lowest_guest_memavailable_bytes"] for x in data if x["lowest_guest_memavailable_bytes"] is not None)
        if low<2**30:
            raise RuntimeError("guest ran below safety headroom; do not schedule another cohort")
        return {"makespan_ns":max(x["command_end_monotonic_ns"] for x in data) -
                              min(x["command_start_monotonic_ns"] for x in data),
                "by_worker":data,"cache_events_delta":delta,"lowest_guest_available":low}
    try:
        for i in ws: i.state("base")
        rng=random.Random(325430)
        flip=False
        for n in range(1,11):
            flip=rng.choice((True,False)) if n%2 else not flip
            order=["cache","plain"] if flip else ["plain","cache"]
            v={arm:burst(n,arm) for arm in order}
            for x,y in zip(v["cache"]["by_worker"],v["plain"]["by_worker"]):
                equivalent({"cached":x,"plain":y})
            report(records/"samples.jsonl",{"block":n,"scenario":"cold_targets_warm_cache_12ready4admitted",
                                           "order":order,"arms":v,"ready_clients":12,"admission":4})
            print(n,{a:round(x["makespan_ns"]/1e9,3) for a,x in v.items()},flush=True)
    finally:
        for i in ws:i.restore()
        kc("daemon","stop")

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
