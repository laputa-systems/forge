#!/usr/bin/env python3
"""Compare plain Cargo's default dev loop with stock Kache's adaptive behavior."""
from collections import Counter
import json
from pathlib import Path
import random
import subprocess
import sys

from matrix_v4 import Workspace, digest, equivalent, parse, report

OLD="const fn default_transfer_schema() -> u32 {\n    TRANSFER_SCHEMA\n}"
ORACLE="""
#[cfg(test)]
#[test]
fn r1_auto_incremental_edit() {
    let expected: u32 = std::env::var("R1_AUTO_EXPECT").unwrap().parse().unwrap();
    assert_eq!(default_transfer_schema(), expected);
    assert_eq!(TRANSFER_SCHEMA, 5);
}
"""

def main(w,out):
    b=Path(__file__).resolve().parent
    p=w/"cache-pilot"
    ws=Workspace("kache",p/"source-B")
    out.mkdir()
    src=ws.repo/"crates/kache-protocol/src/lib.rs"
    original=src.read_bytes()
    pre=original.decode()+ORACLE
    assert pre.count(OLD)==1
    env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(p/"home"),"TMPDIR":str(p/"tmp"),
         "LANG":"C.UTF-8","CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),
         "KACHE_HOST_CONFIG":"","KACHE_CACHE_DIR":str(p/"store"),"KACHE_RUNTIME_DIR":str(p/"rt"),
         "KACHE_SOCKET_PATH":str(p/"rt/daemon.sock"),"KACHE_MAX_SIZE":"384MiB"}
    log_events=p/"rt/events.jsonl"
    def events():
        return [json.loads(l) for l in log_events.read_text().splitlines()]
    def one(block,arm):
        target=p/f"native-edit-{arm}"
        log=out/f"{block}-{arm}.log"
        runner=env|{"CARGO_TARGET_DIR":str(target),"R1_AUTO_EXPECT":str(5+block)}
        if arm=="kache":
            runner["RUSTC_WRAPPER"]=str(p/"bin/kache")
        before=len(events())
        cmd=[f"{w}/tool/bin/cargo","test","--frozen","--message-format=json","--lib","-p","kache-protocol",
             "--target","x86_64-unknown-linux-musl","-j2","--","--test-threads=1"]
        m=subprocess.run([sys.executable,str(b/"measure_v4.py"),"--cwd",str(ws.repo),"--log",str(log),
                          "--seconds","150","--interval",".05","--cores","0","1","2","3","--",*cmd],
                         env=runner,capture_output=True)
        raw=log.read_text()
        assert m.returncode==0 and m.stdout,raw[-2000:]
        data=json.loads(m.stdout)
        tr,names,err,a,_,diag=parse(raw)
        f=[Path(x["executable"]) for x in a if x.get("executable") and x["profile"]["test"]]
        assert len(names)==9 and not err and len(f)==1 and f[0].is_relative_to(target)
        assert any(n=="r1_auto_incremental_edit" for n in names)
        actual=[a for a in events()[before:] if a.get("crate_name")=="kache_protocol"]
        counts=Counter(x.get("result","unknown") for x in actual)
        reasons=Counter(x.get("miss_reason") or x.get("passthrough_reason") or "unspecified" for x in actual)
        use_auto_dirs=list(target.glob("**/incremental.kache-auto"))
        return data|{"test_names":names,"test_results":tr,"error_codes":err,"normalized_errors":diag,
                     "executables":[{"test":"kache_protocol","sha256":digest(f[0])}],
                     "source_changed_sha256":[digest(src)],"lock_sha256":ws.lock,
                     "observed_root_cache_events":counts,"observed_root_cache_reasons":reasons,
                     "auto_incremental_dir_exists":bool(use_auto_dirs)}
    try:
        rng=random.Random(14503)
        flip=False
        for block in range(11):
            src.write_text(pre if block==0 else pre.replace(OLD,OLD.replace("TRANSFER_SCHEMA","TRANSFER_SCHEMA + "+str(block)),1))
            flip=rng.choice((True,False)) if block%2 else not flip
            order=["kache","plain"] if flip else ["plain","kache"]
            data={a:one(block,a) for a in order}
            equivalent(data)
            report(out/"samples.jsonl",{
                "scenario":"default_dev_seed" if block==0 else "default_dev_unique_edit",
                "block":block,"order":order,"arms":data})
            print(block,{a:round(v["wall_ns"]/1e9,3) for a,v in data.items()},
                  data["kache"]["observed_root_cache_events"],flush=True)
        retained={}
        for arm in ("plain","kache"):
            target=p/f"native-edit-{arm}"
            private=[f for name in ("incremental","incremental.kache-auto") for f in target.glob(f"**/{name}") if f.is_dir()]
            measure=lambda loc:int(subprocess.check_output(["du","-sB1",str(loc)]).split()[0])
            retained[arm]={"total_allocated_bytes":measure(target),
                "private_incremental_bytes_by_kind":{kind:sum(measure(d) for d in private if d.name==kind)
                    for kind in ("incremental","incremental.kache-auto")}}
        (out/"retained-target-bytes.json").write_text(json.dumps(retained,sort_keys=True)+"\n")
    finally:
        src.write_bytes(original)
        subprocess.run([str(p/"bin/kache"),"daemon","stop"],cwd=ws.repo,env=env,
                       stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=20)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
