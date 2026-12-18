#!/usr/bin/env python3
"""Larger real Kache engine/libtest edit slice; no daemon launch or unbounded full suite."""
import json
import os
import shutil
import re
from pathlib import Path
import subprocess
import sys

from matrix_v4 import digest, parse

ORACLE = """
#[cfg(test)]
#[test]
fn r1_engine_edit_oracle() {
    let expected = if std::env::var("R1_ENGINE_EDIT").as_deref() == Ok("body") { "42" } else { "~v42" };
    assert_eq!(strip_leading_v("~v42"), expected);
}
"""
ANCHOR = "    if raw.len() > 1 && raw.as_bytes()[0] == b'v' {"
EDIT = """    if raw.len() > 2 && raw.as_bytes()[0] == b'~' && raw.as_bytes()[1] == b'v' {
        raw.split_at(2).1
    } else if raw.len() > 1 && raw.as_bytes()[0] == b'v' {"""

def main(w, out):
    b=Path(__file__).resolve().parent
    p=w/"engine-phase-source"
    out.mkdir()
    if shutil.disk_usage(w).free<1536*2**20:
        raise RuntimeError("insufficient private scratch for two larger engine diagnostic targets")
    commit="9fdff05299498b03ac3aa608e1f20c5d23a52cb0"
    subprocess.run(["git","-C",str(w/"kache"),"worktree","add","--detach",str(p),commit],check=True)
    lock="363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b"
    assert digest(p/"Cargo.lock")==lock
    edit=p/"src/version.rs"
    original=edit.read_bytes()
    initial=original.decode()+ORACLE
    assert initial.count(ANCHOR)==1
    choices={"base":initial,"body":initial.replace(ANCHOR,EDIT,1)}
    scope=["version::r1_engine_edit_oracle","version::tests::only_one_leading_v_is_stripped_and_the_rest_flows_through"]
    env0={"PATH":f"{w}/tool/bin:/usr/bin:/bin", "CARGO_HOME":str(w/"cargo-home"),
          "HOME":str(w/"home"), "RUSTC":str(w/"tool/bin/rustc"), "LANG":"C.UTF-8", "KACHE_HOST_CONFIG":""}
    wrapper=w/"engine-phase-wrapper"
    wrapper.write_text("""#!/bin/sh
compiler=$1; shift
if [ "$1" = --crate-name ] && [ "$2" = kache ]; then
    exec "$compiler" -Ztime-passes -Ztime-passes-format=json "$@"
fi
exec "$compiler" "$@"
""")
    wrapper.chmod(0o755)
    env0["RUSTC_WRAPPER"]=str(wrapper)
    # GNU host and target for this workspace slice; not the shipped musl build.
    arm_vars={"nonincremental":"0","incremental":"1"}
    def run(arm,state,label,diagnose=False):
        if edit.read_text()!=choices[state]:
            edit.write_text(choices[state])
        target=w/("engine-phase-"+arm)
        env=env0 | {"CARGO_TARGET_DIR":str(target),"CARGO_INCREMENTAL":arm_vars[arm],"R1_ENGINE_EDIT":state}
        log=out/(label+".log")
        cmd=[str(w/"tool/bin/cargo"),"test","--frozen","--message-format=json","--lib","-p","kache",
             "--target","x86_64-unknown-linux-gnu","-j1"]
        if diagnose:
            cmd+=["-vv"]
        cmd+=["--","--test-threads=1","version::"]
        if not diagnose:
            assert "--timings" not in cmd
        m=subprocess.run([sys.executable,str(b/"measure_v4.py"),"--cwd",str(p),"--log",str(log),
                          "--seconds","480","--interval",".1","--cores","0","1","2","3","--",*cmd],
                         env=env, capture_output=True)
        assert m.stdout, m.stderr
        (out/(label+".json")).write_bytes(m.stdout)
        result=json.loads(m.stdout)
        contents=log.read_text()
        tests,names,errors,artifacts,_,_=parse(contents)
        if diagnose:
            result["rustc_passes"]=[json.loads(x[1]) for row in contents.splitlines()
                                    if (x:=re.search(r"time: (\{.*\})\s*$",row))]
            assert result["rustc_passes"] and any(x["pass"]=="total" for x in result["rustc_passes"])
        assert m.returncode==0 and names==scope and not errors, (m.returncode,errors,names)
        executable=[Path(a["executable"]) for a in artifacts if a.get("executable") and a["profile"]["test"]]
        assert len(executable)==1 and executable[0].is_relative_to(target)
        result.update({"test_names":names,"test_results":tests,"error_codes":errors,"profile":"test native GNU",
                       "test_elf_sha256":digest(executable[0]),"test_elf_bytes":executable[0].stat().st_size,
                       "source_changed_sha256":digest(edit),"lock_sha256":lock,
                       "cargo_rebuilt_units":sorted(a["target"]["name"] for a in artifacts if not a["fresh"])})
        if state=="body": assert "kache" in result["cargo_rebuilt_units"]
        return result
    try:
        d={}
        for arm in arm_vars:
            run(arm,"base",f"cold-{arm}")
            d[arm]=run(arm,"body",f"profile-{arm}",True)
            (out/"sanitized.json").write_text(json.dumps(d,sort_keys=True,indent=2)+"\n")
        assert d["incremental"]["source_changed_sha256"]==d["nonincremental"]["source_changed_sha256"]
    finally:
        edit.write_bytes(original)

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
