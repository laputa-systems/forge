#!/usr/bin/env python3
"""Supported checksum-vendored admission as an isolated second donor experiment."""
from pathlib import Path
import json
import re
import shutil
import subprocess
import sys
import time

from matrix_v4 import digest

REV="9fdff05299498b03ac3aa608e1f20c5d23a52cb0"
LOCK="363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b"
TARGET="x86_64-unknown-linux-musl"

def main(w,out):
    out.mkdir()
    p=w/"mitts-admission"
    q=w/"mitts-vendored-r2"
    if shutil.disk_usage(w).free < 650*2**20:raise RuntimeError("vendor scratch headroom insufficient")
    q.mkdir()
    source=q/"source"
    donor=p/"vendorbin/mitts"
    cargo=w/"tool/bin/cargo"
    subprocess.run(["git","-C",str(w/"kache"),"worktree","add","--detach",str(source),REV],check=True)
    env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(p/"home"),"LANG":"C.UTF-8",
         "RUSTC":str(w/"tool/bin/rustc"),"CARGO_HOME":str(w/"cargo-home"),"TMPDIR":str(p/"tmp"),
         "KACHE_HOST_CONFIG":"","CARGO_INCREMENTAL":"0","MITTS_VERIFY_RESTORE":"1"}
    lock=source/"Cargo.lock"
    assert digest(lock)==LOCK
    config=source/".cargo/config.toml"
    old=config.read_text()
    d={"source_revision":REV,"lock_sha256":LOCK,"target":TARGET,"pinned_rustc":"5b7b37aefcb5b2fba3c2392bc9065b9e4602d494",
       "allowed_build_input_mode":"locked offline Cargo vendor directory only, no donor cache, no wrapper"}
    def emit():
        assert digest(lock)==LOCK
        (out/"vendored-parity.json").write_text(json.dumps(d,sort_keys=True,indent=2)+"\n")
    def run(args,label):
        start=time.monotonic_ns()
        res=subprocess.run(["taskset","-c","0-3",str(args[0]),*args[1:]],cwd=source,env=env,
                           stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=210)
        (out/(label+".log")).write_text(res.stdout)
        return res.returncode,res.stdout,(time.monotonic_ns()-start)/1e9
    d["vendor_initialized"]=False
    vendor=q/"vendor"
    rc,log,lat=run([cargo,"vendor","--locked","--offline","--respect-source-config",str(vendor)],"cargo-vendor")
    d["vendor_stage"]={"exit":rc,"wall_s":lat,
                       "missing_archives":re.findall(r"failed to download \x60([A-Za-z0-9_. -]+)\x60",log)}
    if rc!=0:
        emit()
        return
    d["vendor_initialized"]=True
    d["vendor_stage"].update({"registry_manifest_count":len(list(vendor.glob("*/.cargo-checksum.json"))),
                              "allocated_bytes":int(subprocess.check_output(["du","-sB1",str(vendor)]).split()[0])})
    assert old.count('replace-with = "stuff"')==1
    config.write_text(old.replace('replace-with = "stuff"','replace-with = "r1-vendor"')+
                      f'\n[source.r1-vendor]\ndirectory = {json.dumps(str(vendor))}\n')
    d["private_config_sha256"]=digest(config)
    def one(backend,case):
        target=q/f"{case}-{backend}"
        common=["--locked","--offline","--tests","-p","kache-protocol","--target",TARGET,
                "--target-dir",str(target),"-j1"]
        head=[cargo if backend=="cargo" else donor,"test"]
        options=(["--no-cache","--cache-dir",str(q/f"mitts-source-cache-{case}"),"--verbose"]
                 if backend=="mitts" else ["--verbose"])
        tail=["--no-run"] if case=="drift" else ["--","--test-threads=1"]
        r,l,t=run(head+common+options+tail,f"{case}-{backend}")
        names=sorted(s[1] for v in l.splitlines() if (s:=re.fullmatch(r"test (.*?) \.\.\. ok",v)))
        artifacts=[]
        for f in sorted(target.rglob("*")):
            match=re.fullmatch(r"(kache_protocol|compatibility)(?:-[0-9a-f]+)?",f.name)
            aliases={"kache-protocol-kache_protocol_unit_test":"kache_protocol",
                     "kache-protocol-compatibility":"compatibility"}
            role=match[1] if match else aliases.get(f.name)
            if not role or not f.is_file() or not f.stat().st_mode&0o100:continue
            with f.open("rb") as h:
                if h.read(4)!=b"\x7fELF":continue
            h=subprocess.check_output(["readelf","-W","-h","-l","-d",str(f)],text=True)
            artifacts.append({"role":role,"sha256":digest(f),"bytes":f.stat().st_size,"binary_path_mentioned_in_native_log":str(f) in l,
                              "native_static":"X86-64" in h and "INTERP" not in h and "(NEEDED)" not in h})
        return {"exit":r,"native_test_names":names,"test_summaries":[s for s in l.splitlines() if s.startswith("test result:")],
                "artifacts":artifacts,"wall_s_diagnostic_only":t,"actual_rustc_mentioned":str(w/"tool/bin/rustc") in l,
                "checksum_refusal":bool(re.search(r"checksum.*(?:changed|match)|does not match.*checksum|was modified:.*?\.cargo-checksum\.json",l,re.I|re.S)),
                "network_event_lines":sum(x in l.lower() for x in ("dns failed","updating crates.io index","retrying in")),
                "public_error_classes_only":[k for k,pat in {"unsupported":r"not yet supported|unsupported manifest",
                    "lock":r"lock file.*needs to be updated|missing.*lockfile",
                    "source":r"could not find|failed to download|no matching package|source.*not found",
                    "linker":r"linking with|undefined reference",
                    "compile":r"error\[E\d+\]"}.items() if r and re.search(pat,l,re.I)]}
    try:
        d["base"]={tool:one(tool,"base") for tool in ("cargo","mitts")}
        a,b=d["base"].values()
        d["native_parity"]=a["exit"]==b["exit"]==0 and len(a["native_test_names"])==14 and a["native_test_names"]==b["native_test_names"]
        d["both_static_test_roles"]=all({f["role"] for f in x["artifacts"] if f["native_static"]}==
                                      {"kache_protocol","compatibility"} for x in (a,b))
        emit()
        if not d["native_parity"]: return
        # Benign body comment in a private vendored dependency must not pass a content check.
        candidates=[f for f in vendor.glob("rustc-hash*/src/lib.rs") if f.is_file()]
        assert len(candidates)==1
        x=candidates[0]
        original=x.read_bytes()
        try:
            x.write_bytes(original+b"\n// controlled checksum drift, isolated research copy\n")
            d["drift"]={tool:one(tool,"drift") for tool in ("cargo","mitts")}
        finally:x.write_bytes(original)
        d["both_refuse_benign_checksum_drift"]=all(x["exit"]!=0 and x["checksum_refusal"] and
            not x["native_test_names"] and not x["artifacts"] for x in d["drift"].values())
        emit()
    finally:config.write_text(old)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
