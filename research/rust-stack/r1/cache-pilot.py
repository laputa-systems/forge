#!/usr/bin/env python3
"""Use the verified, isolated Kache release to show real fresh-target reuse/miss behavior."""
import json
from pathlib import Path
import subprocess
import sys

from matrix_v4 import Workspace, parse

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

def main(w, p, reports):
    setup=w/"kache"
    reports.mkdir(exist_ok=False)
    source={}
    for name in ("A","B"):
        dest=p/f"source-{name}"
        subprocess.run(["git","-C",str(setup),"worktree","add","--detach",str(dest),
                        "9fdff05299498b03ac3aa608e1f20c5d23a52cb0"],check=True)
        source[name]=Workspace("kache",dest)
    wrapper=p/"bin/kache"
    base={"PATH":f"{w}/tool/bin:/usr/bin:/bin", "LANG":"C.UTF-8", "HOME":str(p/"home"),
          "TMPDIR":str(p/"tmp"), "CARGO_HOME":str(w/"cargo-home"),
          "KACHE_CACHE_DIR":str(p/"store"), "KACHE_RUNTIME_DIR":str(p/"rt"),
          "KACHE_SOCKET_PATH":str(p/"rt/daemon.sock"), "KACHE_MAX_SIZE":"384MiB",
          "KACHE_HOST_CONFIG":"", "KACHE_EXPLAIN_MISS":"true", "CARGO_INCREMENTAL":"0",
          "RUSTC":str(w/"tool/bin/rustc"), "KACHE_PROGRESS":"hits"}
    for n in ("home","tmp","store","rt"):
        (p/n).mkdir(exist_ok=False)
    def command(args, env=None, cwd=p, check=True):
        return subprocess.run(args,env=base if env is None else env,cwd=cwd,
                              stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,
                              timeout=180,check=check)
    def stats(label):
        a=command([str(wrapper),"stats","--json"],check=False)
        if a.returncode:
            raise RuntimeError(a.stderr[-1200:])
        config=json.loads(a.stdout)
        values=shallow_numeric(config)
        keys=("hit","miss","pass","build_script","store_failure","transfer","dedup","cache_size","blob_bytes","restore")
        data={k:v for k,v in values.items() if any(q in k.lower() for q in keys)}
        (reports/f"{label}-stats.json").write_text(json.dumps(data,sort_keys=True,indent=2)+"\n")
        return data
    def build(label, tree, state, target, cached):
        ws=source[tree]
        ws.state(state)
        output=p/target
        assert not output.exists(), output
        env=base | {"CARGO_TARGET_DIR":str(output), "R1_EDITOR_STATE":state}
        if cached:
            env["RUSTC_WRAPPER"]=str(wrapper)
        r=command([f"{w}/tool/bin/cargo","test","--frozen","--message-format=json","-p","kache-protocol",
                   "--lib","--target","x86_64-unknown-linux-musl","-j2","--","--test-threads=1"],
                  env,ws.repo,check=False)
        log=r.stdout+r.stderr
        (p/f"{label}.log").write_text(log)
        t,n,e,a,_,_=parse(log)
        assert r.returncode==0 and len(n)==9 and not e and len(t)==1 and "9 passed" in t[0], log[-4500:]
        exe=[Path(x["executable"]) for x in a if x.get("executable") and x["profile"]["test"]]
        assert len(exe)==1 and exe[0].is_relative_to(output)
        elf=subprocess.check_output(["readelf","-l","-d",str(exe[0])], text=True)
        assert "INTERP" not in elf and "(NEEDED)" not in elf
        from matrix_v4 import digest
        return {"tests":n,"elf_sha256":digest(exe[0]),"elf_bytes":exe[0].stat().st_size,
                "static":True,"compiler_wrapper":cached,"state":state,"worktree":tree,
                "cargo_artifacts_rebuilt":sum(not x["fresh"] for x in a)}
    try:
        results={}
        previous={}
        info=command([str(wrapper),"--version"])
        (reports/"release-version.txt").write_text(info.stdout)
        for label,tree,state,target,cached in [
              ("oracle-base","B","base","uncached-base",False),
              ("seed-A","A","base","target-A",True),
              ("same-path-A","A","base","target-A",True),
              ("different-path-B","B","base","target-B",True),
              ("different-path-body-B","B","body","target-B-body",True),
              ("oracle-body","B","body","uncached-body",False)]:
            if label=="same-path-A":
                (p/"target-A").rename(p/"target-A-original")
            results[label]=build(label,tree,state,target,cached)
            if cached:
                after=stats(label)
                results[label]["numeric_counter_diff_from_previous"]={
                    k:v-previous.get(k,0) for k,v in after.items() if previous.get(k,0)!=v}
                previous=after
            if label!="oracle-base":
                assert results[label]["tests"]==results["oracle-base"]["tests"]
            (reports/"native-artifacts.json").write_text(json.dumps(results,sort_keys=True,indent=2)+"\n")
    finally:
        command([str(wrapper),"daemon","stop"],check=False)
        for ws in source.values():
            ws.restore()

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
