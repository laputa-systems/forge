#!/usr/bin/env python3
"""Matched native Kache linker intervention using the same pinned Rust toolchain."""
import json
from pathlib import Path
import random
import subprocess
import sys

from matrix_v4 import Workspace,digest,equivalent,parse,report

def main(w, raw):
    raw.mkdir()
    b=Path(__file__).resolve().parent
    source=w/"linker-kache-source-r3"
    subprocess.run(["git","-C",str(w/"kache"),"worktree","add","--detach",str(source),
                    Workspace("kache",w/"kache").spec["commit"]],check=True)
    ws=Workspace("kache",source)
    rustlib=w/"tool/lib/rustlib/x86_64-unknown-linux-gnu/bin"
    lld=rustlib/"rust-lld"
    assert lld.is_file()
    raw_command=[str(lld),"-flavor","gnu","--version"]
    receipt={"gnu_compiler_driver":{"banner":subprocess.check_output(["/usr/bin/cc","--version"],
                                           text=True).splitlines()[0],"sha256":digest(Path("/usr/bin/cc"))},
             "gnu_ld":{"banner":subprocess.check_output(["/usr/bin/ld","--version"],
                                           text=True).splitlines()[0],"sha256":digest(Path("/usr/bin/ld"))},
             "toolchain_lld":{"banner":subprocess.check_output(raw_command,text=True).strip(),"sha256":digest(lld)}}
    (raw/"linkers.json").write_text(json.dumps(receipt,sort_keys=True)+"\n")
    arm_flags={"cargo_default":"-Zunstable-options", "direct_lld":f"-Zunstable-options -Clinker={lld} -Clinker-flavor=gnu-lld"}
    env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(w/"home"),"LANG":"C.UTF-8","TMPDIR":str(w/"matrix-tmp"),
         "CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),"CARGO_INCREMENTAL":"1"}
    def run(arm,state,tag,diagnose=False):
        ws.state(state)
        target=w/f"linker-kache-{arm}"
        e=env|{"CARGO_TARGET_DIR":str(target),"R1_EDITOR_STATE":state}
        flags=arm_flags[arm]
        if diagnose:
            e["CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER"]=str(w/"linker-kache-trace")
        if flags:
            e["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"]=flags
        args=[str(w/"tool/bin/cargo"),"test","--frozen","--message-format=json",
              "-p","kache-protocol","--lib","--target","x86_64-unknown-linux-musl","-j2"]
        if diagnose: args.append("-vv")
        args+=["--","--test-threads=1"]
        path=raw/f"{tag}.log"
        done=subprocess.run([sys.executable,str(b/"measure_v4.py"),"--cwd",str(source),"--log",str(path),
                             "--seconds","120","--interval",".1","--cores","0","1","2","3","--",*args],
                            env=e,capture_output=True)
        assert done.stdout,done.stderr
        data=json.loads(done.stdout)
        (raw/f"{tag}.json").write_bytes(done.stdout)
        contents=path.read_text()
        tests,names,errors,arts,_,diag=parse(contents)
        assert done.returncode==0 and len(names)==9 and not errors and "9 passed; 0 failed" in tests[0]
        exe=[Path(a["executable"]) for a in arts if a.get("executable") and a["profile"]["test"]]
        assert len(exe)==1 and exe[0].is_relative_to(target)
        header=subprocess.check_output(["readelf","-W","-h","-l","-d",str(exe[0])],text=True)
        assert "X86-64" in header and "INTERP" not in header and "(NEEDED)" not in header
        link={"cc_console_lines":sum('"cc"' in line and "--as-needed" in line for line in contents.splitlines()),
              "rust_lld_console_lines":sum("rust-lld" in line and "--as-needed" in line for line in contents.splitlines())}
        return data|{"test_names":names,"test_results":tests,"error_codes":errors,"normalized_errors":diag,
                     "executables":[{"test":"kache_protocol","sha256":digest(exe[0]),"bytes":exe[0].stat().st_size,
                                     "no_pt_interp":True,"no_dt_needed":True}],
                     "source_changed_sha256":[digest(source/f) for f in ws.spec["files"]],
                     "lock_sha256":digest(source/"Cargo.lock"),"optional_link_trace_counts":link}
    arms=list(arm_flags)
    rng=random.Random(12873)
    flip=False
    try:
        for n in range(11):
            flip=rng.choice((True,False)) if n%2 else not flip
            order=list(reversed(arms)) if flip else arms
            sample={}
            for arm in order:
                if n>0:
                    run(arm,"base",f"reset-{n}-{arm}")
                sample[arm]=run(arm,"body" if n else "base",f"{n}-{arm}")
            equivalent(sample)
            assert all(s["lock_sha256"]==ws.lock for s in sample.values())
            report(raw/"samples.jsonl",{"block":n,"scenario":"prefetched_cold" if n==0 else "body",
                                       "order":order,"arms":sample})
            print(n,{arm:round(a["wall_ns"]/1e9,3) for arm,a in sample.items()},flush=True)
        trace=w/"linker-kache-trace"
        trace.write_text("""#!/bin/sh
compiler=$1; shift
if [ "$1" = --crate-name ] && [ "$2" = kache_protocol ]; then
  exec "$compiler" --print link-args "$@"
fi
exec "$compiler" "$@"
""")
        trace.chmod(0o755)
        for arm in arms:
            run(arm,"base",f"trace-reset-{arm}")
        d={a:run(a,"body",f"trace-{a}",True) for a in arms}
        (raw/"trace.json").write_text(json.dumps({a:v["optional_link_trace_counts"] for a,v in d.items()},
                                                    sort_keys=True)+"\n")
    finally:
        ws.restore()

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
