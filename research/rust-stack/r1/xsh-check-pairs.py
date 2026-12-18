#!/usr/bin/env python3
"""Whole XSH root warm type-check diagnostic, not a runnable-binary benchmark."""
from pathlib import Path
import json
import random
import re
import shutil
import subprocess
import sys

from matrix_v4 import digest, parse, report

REV="72e987fc3f01e9fdc62b629a0389040da5b5db96"
LOCK="e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0"
ANCHOR='        None => format!("{program} {version}"),'
EDIT='        None => format!("{program} {version}+r1"),'
INVALID='\n#[allow(dead_code)]\nfn r1_owned_move(s: String) { drop(s); println!("{s}"); }\n'

def main(w,out):
    b=Path(__file__).resolve().parent
    out.mkdir()
    if shutil.disk_usage(w).free < 1536*2**20:
        raise RuntimeError("less than 1.5GiB private workspace space for both root check arms")
    p=w/"xsh-check-source"
    subprocess.run(["git","-C",str(w/"xsh"),"worktree","add","--detach",str(p),REV],check=True)
    assert digest(p/"Cargo.lock")==LOCK
    src=p/"src/version.rs"
    original=src.read_text()
    assert original.count(ANCHOR)==1
    variants={"base":original,"body":original.replace(ANCHOR,EDIT,1),"invalid":original+INVALID}
    wrapper=w/"xsh-check-limit"
    wrapper.write_text("""#!/bin/sh
compiler=$1; shift
if [ "$1" = --crate-name ] && [ "$2" = xsh ]; then
    if [ "${R1_TRACE_XSH-}" = 1 ]; then
        exec "$compiler" -Zunstable-options --jobs-frontend=1 --jobs-backend=1 -Ztime-passes -Ztime-passes-format=json "$@"
    fi
    exec "$compiler" -Zunstable-options --jobs-frontend=1 --jobs-backend=1 "$@"
fi
exec "$compiler" "$@"
""")
    wrapper.chmod(0o755)
    arms={"nonincremental":"0","incremental":"1"}
    def check(arm,state,key,trace=False):
        target=w/f"xsh-check-{arm}"
        env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(w/"home"),"LANG":"C.UTF-8",
             "CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),"RUSTC_WRAPPER":str(wrapper),
             "CARGO_TARGET_DIR":str(target),"CARGO_INCREMENTAL":arms[arm]}
        if trace:
            env["R1_TRACE_XSH"]="1"
        log=out/(key+".log")
        cargo=[str(w/"tool/bin/cargo"),"check","--frozen","--lib","-p","xsh","-j1","--message-format=json"]
        if trace:
            cargo.append("-vv")
        m=subprocess.run([sys.executable,str(b/"measure_v4.py"),"--cwd",str(p),"--log",str(log),
                          "--seconds","500","--interval",".1","--cores","0","1","2","3","--",
                          *cargo],
                         env=env,capture_output=True)
        assert m.stdout,m.stderr
        data=json.loads(m.stdout)
        (out/(key+".json")).write_bytes(m.stdout)
        contents=log.read_text()
        tests,names,error,arts,_,diagnostics=parse(contents)
        assert not tests and not names, "cargo check should not run the product or unit tests"
        root=[a for a in arts if a["target"]["name"]=="xsh"]
        artifacts=[]
        if state=="invalid":
            assert m.returncode!=0 and error==["E0382"] and not root, (m.returncode,error)
        else:
            assert m.returncode==0 and not error, (m.returncode,error)
            assert len(root)==1 and root[0]["fresh"] is False and root[0].get("executable") is None
            files=[Path(f) for f in root[0]["filenames"] if f.endswith(".rmeta")]
            assert files and all(f.is_relative_to(target) for f in files)
            artifacts=[{"role":"xsh_lib_rmeta","sha256":digest(f),"bytes":f.stat().st_size} for f in files]
        assert digest(p/"Cargo.lock")==LOCK
        if trace:
            data["rustc_passes"]=[json.loads(x[1]) for row in contents.splitlines() if
                                  (x:=re.search(r"time: (\{.*\})\s*$",row))]
            assert data["rustc_passes"] and any(x["pass"]=="total" for x in data["rustc_passes"])
        if data.get("lowest_guest_memavailable_bytes",2**64)<1024**3:
            raise RuntimeError("guest crossed 1GiB MemAvailable guard; no further pairs")
        return data|{"state":state,"error_codes":error,"normalized_errors":diagnostics,
                     "cargo_artifacts_rebuilt":sorted(a["target"]["name"] for a in arts if not a["fresh"]),
                     "cargo_artifacts_fresh":sum(a["fresh"] is True for a in arts),
                     "source_changed_sha256":digest(src),"lock_sha256":LOCK,"test_names":[],"checked_artifacts":artifacts}
    def record(s,n,order):
        src.write_text(variants[s])
        result={arm:check(arm,s,f"{n}-{s}-{arm}") for arm in order}
        a,bx=result.values()
        assert a["error_codes"]==bx["error_codes"] and a["normalized_errors"]==bx["normalized_errors"]
        assert a["source_changed_sha256"]==bx["source_changed_sha256"]
        goal="root_check_cold" if n==0 else ("root_check_invalid" if s=="invalid" else "root_check_edit_or_revert")
        report(out/"samples.jsonl",{"scenario":goal,"block":n,"order":order,"direction":s,"arms":result})
        print(n,s,{k:round(v["wall_ns"]/1e9,3) for k,v in result.items()},flush=True)
    try:
        order=list(arms)
        rng=random.Random(905337)
        record("base",0,order)
        flip=False
        for block in range(1,11):
            flip=rng.choice((True,False)) if block%2 else not flip
            record("body" if block%2 else "base",block,list(reversed(order)) if flip else order)
        record("invalid",11,list(reversed(order)))
        retained={}
        for arm in arms:
            t=w/f"xsh-check-{arm}"
            retained[arm]={"allocated_bytes":int(subprocess.check_output(["du","-sB1",str(t)]).split()[0]),
                           "apparent_bytes":int(subprocess.check_output(["du","-sb",str(t)]).split()[0])}
        (out/"retained-target-bytes.json").write_text(json.dumps(retained,sort_keys=True)+"\n")
        # Compiler passes are a separate diagnostic only, not timing samples.
        src.write_text(variants["body"])
        trace={arm:check(arm,"body",f"phase-body-{arm}",trace=True) for arm in order}
        (out/"phases.json").write_text(json.dumps(trace,sort_keys=True)+"\n")
    finally:
        src.write_text(original)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
