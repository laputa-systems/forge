#!/usr/bin/env python3
"""Independently check stock Kache invalidates a real-package generated source."""
from collections import Counter
import json
from pathlib import Path
import shutil
import subprocess
import sys

from capsule import BUILD, CRATE, INPUTS, REV, fixture_source, hash_file
from matrix_v4 import parse

def main(w,out):
    out.mkdir()
    p=w/"cache-pilot"
    checkout=w/"generated-cache-source"
    subprocess.run(["git","-C",str(w/"kache"),"worktree","add","--detach",str(checkout),REV],check=True)
    c=checkout/CRATE
    tracked=c/"src/lib.rs"
    original=tracked.read_bytes()
    tracked.write_bytes(fixture_source(checkout,"base"))
    (c/"build.rs").write_bytes(BUILD)
    env0={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(p/"home"),"LANG":"C.UTF-8","TMPDIR":str(p/"tmp"),
          "CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),"CARGO_INCREMENTAL":"0",
          "KACHE_CACHE_DIR":str(p/"store"),"KACHE_RUNTIME_DIR":str(p/"rt"),"KACHE_SOCKET_PATH":str(p/"rt/daemon.sock"),
          "KACHE_HOST_CONFIG":"","KACHE_MAX_SIZE":"384MiB"}
    def events():
        return [json.loads(l) for l in (p/"rt/events.jsonl").read_text().splitlines()]
    try:
        d={}
        for phase,state,cached in (("seed","base",True),("restore","base",True),
                                   ("changed-generated","generated",True),("plain-generated","generated",False)):
            (c/"r1_input.txt").write_bytes(INPUTS[state])
            dest=w/("generated-cache-"+phase)
            assert not dest.exists()
            env=env0|{"CARGO_TARGET_DIR":str(dest),"R1_REPLAY_STATE":state}
            if cached: env["RUSTC_WRAPPER"]=str(p/"bin/kache")
            before=len(events())
            try:
                res=subprocess.run([f"{w}/tool/bin/cargo","test","--frozen","--message-format=json",
                                    "-p","kache-protocol","--lib","--target","x86_64-unknown-linux-musl","-j2",
                                    "--","--test-threads=1"],cwd=checkout,env=env,capture_output=True,
                                   text=True,timeout=180)
                raw=res.stdout+res.stderr
                (out/(phase+".log")).write_text(raw)
                t,n,e,a,bs,_=parse(raw)
                assert res.returncode==0 and len(n)==9 and not e and "9 passed" in t[0],raw[-4200:]
                f=[Path(x["executable"]) for x in a if x.get("executable") and x["profile"]["test"]]
                assert len(f)==1 and f[0].is_relative_to(dest)
                step=events()[before:]
                outcomes=Counter(x["result"] for x in step)
                changed_names=Counter(x.get("crate_name","unknown") for x in step if x["result"]=="miss")
                files=list(dest.glob("**/out/r1_generated.rs"))
                assert len(files)==1
                assert files[0].read_text()==f"const R1_GENERATED: u32 = {int(INPUTS[state])};\n"
                d[phase]={"fixture_value":int(INPUTS[state]),"native_test_names":n,"elf_sha256":hash_file(f[0]),
                          "generated_sha256":hash_file(files[0]),"event_outcomes":outcomes,
                          "selected_miss_units":changed_names}
                if phase=="restore":
                    assert outcomes["local_hit"]>=28 and d["seed"]["elf_sha256"]==d[phase]["elf_sha256"]
                if phase=="changed-generated":
                    assert outcomes["miss"]>=1 and d["seed"]["elf_sha256"]!=d[phase]["elf_sha256"]
                (out/"results.json").write_text(json.dumps(d,sort_keys=True,indent=2)+"\n")
            finally:
                if dest.is_dir():shutil.rmtree(dest)
        assert d["changed-generated"]["native_test_names"]==d["plain-generated"]["native_test_names"]
        assert d["changed-generated"]["generated_sha256"]==d["plain-generated"]["generated_sha256"]
    finally:
        tracked.write_bytes(original)
        (c/"build.rs").unlink()
        (c/"r1_input.txt").unlink()
        subprocess.run([str(p/"bin/kache"),"daemon","stop"],cwd=checkout,env=env0,
                       stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=20)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
