#!/usr/bin/env python3
"""Scoped rustc pass attribution on each already-warmed real protocol arm."""
import json
from pathlib import Path
import re
import subprocess
import sys

from matrix_v4 import Workspace, ARM

def main(w,dest):
    b=Path(__file__).resolve().parent
    dest.mkdir()
    ws=Workspace("kache",w/"kache")
    wrap=w/"profile-r1-rustc"
    wrap.write_text("""#!/bin/sh
compiler=$1
shift
if [ "${1-}" = --crate-name ] && [ "${2-}" = kache_protocol ]; then
    exec "$compiler" -Ztime-passes -Ztime-passes-format=json "$@"
fi
exec "$compiler" "$@"
""")
    wrap.chmod(0o755)
    d={}
    try:
        for arm in ARM:
            rows={}
            env={"PATH":f"{w}/tool/bin:/usr/bin:/bin","HOME":str(w/"home"),
                 "CARGO_HOME":str(w/"cargo-home"),"RUSTC":str(w/"tool/bin/rustc"),
                 "RUSTC_WRAPPER":str(wrap),"LANG":"C.UTF-8","CARGO_INCREMENTAL":ARM[arm],
                 "CARGO_TARGET_DIR":str(w/"matrix-v4/target-kache"/arm)}
            for state in ("base","body"):
                ws.state(state)
                log=dest/f"{arm}-{state}.log"
                cmd=[str(w/"tool/bin/cargo"),"test","--frozen","-vv","-p","kache-protocol",
                     "--lib","--target","x86_64-unknown-linux-musl","-j2","--","--test-threads=1"]
                m=subprocess.run([sys.executable, str(b/"measure_v4.py"),"--cwd",str(ws.repo),"--log",str(log),
                                  "--seconds","90","--interval",".1","--cores","0","1","2","3","--",*cmd],
                                 capture_output=True,env=env|{"R1_EDITOR_STATE":state})
                assert m.returncode==0 and m.stdout, (m.stdout,m.stderr)
                data=log.read_text()
                assert "test result: ok. 9 passed; 0 failed" in data
                passes=[json.loads(x[1]) for row in data.splitlines() if
                        (x:=re.search(r"time: (\{.*\})\s*$",row))]
                assert passes and any(x["pass"]=="total" for x in passes)
                rows[state]={"run":json.loads(m.stdout),"passes":passes}
            d[arm]=rows
            (dest/"sanitized.json").write_text(json.dumps(d,sort_keys=True,indent=2)+"\n")
    finally:
        ws.restore()

if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
