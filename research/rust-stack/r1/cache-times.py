#!/usr/bin/env python3
"""Warm immutable-cache vs plain Cargo on fresh targets, separate from incremental timings."""
import json
from pathlib import Path
import random
import shutil
import subprocess
import sys

def shallow_numeric(value,prefix=()):
    if not isinstance(value,dict):
        return {}
    out={}
    for name,v in value.items():
        p=(*prefix,name)
        if isinstance(v,(float,int)) and not isinstance(v,bool):
            out[".".join(p)]=v
        elif len(p)<4 and isinstance(v,dict):
            out.update(shallow_numeric(v,p))
    return out
from matrix_v4 import Workspace, digest, parse, report, equivalent

def main(w, out):
    b=Path(__file__).resolve().parent
    p=w/"cache-pilot"
    out.mkdir()
    ws=Workspace("kache",p/"source-B")
    wrapper=p/"bin/kache"
    wenv={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(p/"home"),
          "LANG":"C.UTF-8","TMPDIR":str(p/"tmp"),"CARGO_HOME":str(w/"cargo-home"),
          "RUSTC":str(w/"tool/bin/rustc"),"CARGO_INCREMENTAL":"0","KACHE_HOST_CONFIG":""}
    kenv=wenv|{"KACHE_CACHE_DIR":str(p/"store"),"KACHE_RUNTIME_DIR":str(p/"rt"),
              "KACHE_SOCKET_PATH":str(p/"rt/daemon.sock"),"KACHE_MAX_SIZE":"384MiB",
              "KACHE_EXPLAIN_MISS":"true"}
    def kc(*args, check=True):
        return subprocess.run([str(wrapper),*args],env=kenv,cwd=ws.repo,capture_output=True,
                              check=check,timeout=30,text=True)
    def stats():
        # This guest refused an explicit daemon endpoint. The unmodified
        # wrapper's stock local-store path emitted these ordinary receipts.
        from collections import Counter
        events=[json.loads(x) for x in (p/"rt/events.jsonl").read_text().splitlines()]
        by=Counter(e["result"] for e in events)
        return {"local_hits":by["local_hit"],"misses":by["miss"],"passthroughs":by["passthrough"],
                "compiler_runs":sum(e.get("compiler_runs",0) for e in events),
                "restored_bytes":sum(e.get("reflinked_bytes",0)+e.get("hardlinked_bytes",0)+e.get("copied_bytes",0)
                                     for e in events if e["result"]=="local_hit")}
    def daemon_cpu():
        try:
            obj=json.loads(kc("daemon","status","--json").stdout)
            fields=shallow_numeric(obj)
            pids=[v for k,v in fields.items() if isinstance(v,int) and k.split(".")[-1] in ("daemon_pid","pid")]
            for pid in pids:
                proc=Path("/proc")/str(pid)
                if (proc/"exe").resolve()!=p/"bin/kache-engine":
                    continue
                raw=(proc/"stat").read_text().split(") ",1)[1].split()
                return {"pid":pid,"start":int(raw[19]),"cpu_jiffies":int(raw[11])+int(raw[12])}
        except (OSError,ValueError,subprocess.SubprocessError,IndexError):
            return None
        return None
    def build(arm,block,state):
        ws.state(state)
        where=p/(f"timed-{block}-{arm}")
        assert not where.exists()
        log=out/(f"{block}-{arm}.log")
        cached=arm=="cached"
        env=(kenv|{"RUSTC_WRAPPER":str(wrapper)} if cached else wenv) | {
            "CARGO_TARGET_DIR":str(where),"R1_EDITOR_STATE":state}
        before=stats() if cached else {}
        daemon_before=daemon_cpu() if cached else None
        cmd=[str(w/"tool/bin/cargo"),"test","--frozen","--message-format=json","--lib",
             "-p","kache-protocol","--target","x86_64-unknown-linux-musl","-j2"]
        if state=="feature":
            cmd+=ws.spec["feature"]
        cmd+=["--","--test-threads=1"]
        m=subprocess.run([sys.executable,str(b/"measure_v4.py"),"--cwd",str(ws.repo),"--log",str(log),
                          "--seconds","150","--interval",".05","--cores","0","1","2","3","--",*cmd],
                         env=env,capture_output=True)
        if m.returncode!=0:
            raise RuntimeError(log.read_text()[-3000:] if log.exists() else m.stderr)
        a=json.loads(m.stdout)
        daemon_after=daemon_cpu() if cached else None
        test_results,test_names,error_codes,artifacts,_,diagnostics=parse(log.read_text())
        assert len(test_names)==9 and len(test_results)==1 and not error_codes and "9 passed" in test_results[0]
        files=[Path(x["executable"]) for x in artifacts if x.get("executable") and x["profile"]["test"]]
        assert len(files)==1 and files[0].is_relative_to(where)
        a.update({"test_names":test_names,"test_results":test_results,"error_codes":error_codes,
                  "normalized_errors":diagnostics,"source_changed_sha256":[digest(ws.repo/f) for f in ws.spec["files"]],
                  "lock_sha256":digest(ws.repo/"Cargo.lock"),
                  "executables":[{"test":"kache_protocol","sha256":digest(files[0]),"size":files[0].stat().st_size}],
                  "cargo_compiler_artifacts_fresh":sum(x["fresh"] is True for x in artifacts)})
        if cached:
            after=stats()
            a["cache_events_delta"]={k:v-before.get(k,0) for k,v in after.items()}
            if state=="base":
                assert a["cache_events_delta"].get("local_hits",0)>=24, a["cache_events_delta"]
            if state=="feature":
                assert a["cache_events_delta"].get("misses",0)>=1, a["cache_events_delta"]
            if daemon_before and daemon_after and all(daemon_before[k]==daemon_after[k] for k in ("pid","start")):
                a["observed_daemon_cpu_jiffies"]=daemon_after["cpu_jiffies"]-daemon_before["cpu_jiffies"]
        # Excludes grading, stats and scratch disposal from the measured edit loop.
        shutil.rmtree(where)
        return a
    try:
        status=json.loads(kc("daemon","status","--json").stdout)
        (out/"daemon-status-minimal.json").write_text(json.dumps({
            "daemon_running":status.get("daemon_running"),"service_installed":status.get("service_installed"),
            "mode":"stock wrapper / local store; explicit endpoint start was denied"
        },sort_keys=True)+"\n")
        rng=random.Random(128904)
        flip=False
        for block in range(1,11):
            flip=rng.choice((True,False)) if block%2 else not flip
            order=["cached","plain"] if flip else ["plain","cached"]
            data={arm:build(arm,block,"base") for arm in order}
            equivalent(data)
            report(out/"samples.jsonl",{"block":block,"order":order,"scenario":"fresh_target_warm_store","arms":data})
            print(block,{k:round(v["wall_ns"]/1e9,3) for k,v in data.items()},flush=True)
        order=["plain","cached"]
        case={arm:build(arm,"feature","feature") for arm in order}
        equivalent(case)
        report(out/"feature-invalidation.jsonl",{"order":order,"scenario":"new_feature","arms":case})
    finally:
        ws.restore()
        kc("daemon","stop",check=False)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
