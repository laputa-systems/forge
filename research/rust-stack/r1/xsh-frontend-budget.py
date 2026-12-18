#!/usr/bin/env python3
"""Whole locked GNU XSH metadata: one vs two rustc frontend jobs, Cargo -j1."""
import json
from pathlib import Path
import random
import shutil
import subprocess
import sys

from matrix_v4 import digest,parse,report

REV="72e987fc3f01e9fdc62b629a0389040da5b5db96"
LOCK="e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0"
ANCHOR='        None => format!("{program} {version}"),'
INVALID='\n#[allow(dead_code)]\nfn r1_front_budget_move(s: String) { drop(s); println!("{s}"); }\n'

def main(w,out):
    b=Path(__file__).resolve().parent
    if shutil.disk_usage(w).free<1900*2**20:
        raise RuntimeError("insufficient private target headroom for two pinned root check budgets")
    out.mkdir()
    p=w/"xsh-check-source"
    assert subprocess.check_output(["git","-C",str(p),"rev-parse","HEAD"],text=True).strip()==REV
    assert not subprocess.check_output(["git","-C",str(p),"status","--porcelain"])
    assert digest(p/"Cargo.lock")==LOCK
    src=p/"src/version.rs"
    orig=src.read_text()
    assert orig.count(ANCHOR)==1
    wrapper=w/"xsh-front-budget-wrapper"
    wrapper.write_text("""#!/bin/sh
compiler=$1; shift
if [ "$1" = --crate-name ] && [ "$2" = xsh ]; then
    case "$R1_FRONT_JOBS" in 1|2) ;; *) exit 125;; esac
    printf '%s\\n' "$R1_FRONT_JOBS" >> "$R1_FRONT_WITNESS"
    exec "$compiler" -Zunstable-options --jobs-frontend="$R1_FRONT_JOBS" --jobs-backend=1 "$@"
fi
exec "$compiler" "$@"
""")
    wrapper.chmod(0o755)
    choices={"front_1":"1","front_2":"2"}
    def one(arm,block,state):
        target=w/f"xsh-budget-{arm}"
        log=out/f"block-{block}-{arm}.log"
        side=out/f"block-{block}-{arm}.witness"
        env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(w/"home"),"LANG":"C.UTF-8",
             "CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),"RUSTC_WRAPPER":str(wrapper),
             "CARGO_TARGET_DIR":str(target),"CARGO_INCREMENTAL":"1","R1_FRONT_JOBS":choices[arm],
             "R1_FRONT_WITNESS":str(side)}
        m=subprocess.run([sys.executable,str(b/"measure_v4.py"),"--cwd",str(p),"--log",str(log),
                          "--seconds","450","--interval",".1","--cores","0","1","2","3","--",
                          str(w/"tool/bin/cargo"),"check","--frozen","--lib","-p","xsh","-j1","--message-format=json"],
                         env=env,capture_output=True)
        assert m.stdout,m.stderr
        metrics=json.loads(m.stdout)
        (out/f"block-{block}-{arm}.json").write_bytes(m.stdout)
        tests,names,errors,arts,_,diag=parse(log.read_text())
        assert not names and not tests and side.read_text().split()==[choices[arm]]
        roots=[a for a in arts if a["target"]["name"]=="xsh"]
        outputs=[]
        if state=="invalid":
            assert m.returncode!=0 and errors==["E0382"] and not roots, (m.returncode,errors)
        else:
            assert m.returncode==0 and not errors, (m.returncode,errors)
            assert len(roots)==1 and not roots[0]["fresh"] and roots[0].get("executable") is None
            meta=[Path(x) for x in roots[0]["filenames"] if x.endswith(".rmeta")]
            assert meta and all(x.is_relative_to(target) for x in meta)
            outputs=[{"role":"xsh_lib_rmeta","sha256":digest(x),"bytes":x.stat().st_size} for x in meta]
        assert digest(p/"Cargo.lock")==LOCK
        assert metrics["lowest_guest_memavailable_bytes"]>=1024**3, "guest memory safety headroom exceeded"
        return metrics|{"verified_frontend_jobs":int(choices[arm]),"backend_jobs":1,
                        "source_changed_sha256":digest(src),"lock_sha256":LOCK,"test_names":[],
                        "error_codes":errors,"normalized_errors":diag,"checked_artifacts":outputs,
                        "cargo_artifacts_rebuilt":sorted(a["target"]["name"] for a in arts if not a["fresh"]),
                        "cargo_artifacts_fresh":sum(a["fresh"] is True for a in arts)}
    rng=random.Random(722163)
    flip=False
    try:
        for block in range(12):
            state="cold" if block==0 else ("invalid" if block==11 else "unique_edit")
            txt=orig if block==0 else (orig+INVALID if block==11 else
                orig.replace(ANCHOR,'        None => format!("{program} {version}+r1-budget-'+str(block)+'"),',1))
            src.write_text(txt)
            order=["front_1","front_2"]
            if state=="unique_edit":
                flip=rng.choice((True,False)) if block%2 else not flip
                if flip: order.reverse()
            results={a:one(a,block,state) for a in order}
            a,c=results.values()
            assert a["error_codes"]==c["error_codes"] and a["normalized_errors"]==c["normalized_errors"]
            assert a["source_changed_sha256"]==c["source_changed_sha256"]
            assert a["cargo_artifacts_rebuilt"]==c["cargo_artifacts_rebuilt"]
            report(out/"samples.jsonl",{"scenario":state,"block":block,"order":order,"arms":results})
            print(block,state,{k:round(v["wall_ns"]/1e9,3) for k,v in results.items()},flush=True)
        retained={a:int(subprocess.check_output(["du","-sB1",str(w/f"xsh-budget-{a}")]).split()[0])
                  for a in choices}
        (out/"retained-bytes.json").write_text(json.dumps(retained,sort_keys=True)+"\n")
    finally:
        src.write_text(orig)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
