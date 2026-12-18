#!/bin/bash
# Get a bounded liveness/compatibility read on the already-locked real Kache graph.
set -euo pipefail
w=$1; out=$2
mkdir -p "$out"
python3 -B - "$w" "$out" <<'DISK_SIZE'
import json,subprocess,sys
from pathlib import Path
w,out=map(Path,sys.argv[1:])
r={}
for arm in ("nonincremental","incremental"):
 p=w/("engine-"+arm)
 if p.is_dir():
  r[arm]={"allocated_bytes":int(subprocess.check_output(["du","-sB1",str(p)]).split()[0]),
          "apparent_bytes":int(subprocess.check_output(["du","-sb",str(p)]).split()[0])}
(out/"larger-engine-retained-target-bytes.json").write_text(json.dumps(r,sort_keys=True)+"\n")
DISK_SIZE
p="$w/mitts-admission"
b="$p/vendorbin/mitts"
cd "$w/kache"
actual=$(sha256sum Cargo.lock | awk '{print $1}')
test "$actual" = 363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b
cd "$w/kache"
run() {
  env -i PATH="$w/tool/bin:/usr/bin:/bin" HOME="$p/home" LANG=C.UTF-8 RUSTC="$w/tool/bin/rustc" \
     CARGO_HOME="$w/cargo-home" TMPDIR="$p/tmp" MITTS_VERIFY_RESTORE=1 \
     taskset -c 0-3 timeout 135 "$b" "$@"
}
run explain --help > "$out/help.txt"

# Explain has no equivalently locked/static-target flags in this release.
# Test actually does; inspect controls, run an equivalent real target, and retain failure evidence.
run test --help > "$out/test-help.txt"
for flag in --locked --offline --target --tests --no-cache; do
  if ! grep -Fq -- "$flag" "$out/test-help.txt"; then
    printf 'missing exact control on test: %s\n' "$flag" > "$out/result.txt"
    exit 2
  fi
done
case_options=(--locked --offline -p kache-protocol --target x86_64-unknown-linux-musl --tests -j1)

ref_status=0; donor_status=0
env -i PATH="$w/tool/bin:/usr/bin:/bin" HOME="$p/home" LANG=C.UTF-8 RUSTC="$w/tool/bin/rustc" \
     CARGO_HOME="$w/cargo-home" TMPDIR="$p/tmp" KACHE_HOST_CONFIG="" CARGO_INCREMENTAL=0 \
     CARGO_TARGET_DIR="$p/real-cargo-target" taskset -c 0-3 timeout 155 \
     "$w/tool/bin/cargo" test "${case_options[@]}" -- --test-threads=1 > "$out/real-cargo.log" 2>&1 || ref_status=$?
run test "${case_options[@]}" --no-cache --target-dir "$p/real-mitts-target" --verbose -- --test-threads=1 \
     > "$out/real-mitts.log" 2>&1 || donor_status=$?
python3 -B - "$out" "$ref_status" "$donor_status" "$p" "$w" <<'PY'
import hashlib,json,re,subprocess,sys
from pathlib import Path
out=Path(sys.argv[1])
def shape(name,ec):
    s=(out/f"real-{name}.log").read_text(errors="replace").splitlines()
    tests=[m[1] for l in s if (m:=re.fullmatch(r"test (.*?) \.\.\. ok",l))]
    causes=[]
    joined="\n".join(s)
    for key,pattern in {
        "unknown-option":r"unexpected argument|invalid value",
        "missing-local-index-or-package":r"could not be found|no matching package|missing source|unable to update",
        "offline-refusal":r"offline|frozen",
        "lock-refusal":r"lock file .*needs to be updated|failed to read lockfile",
        "libc-or-linker":r"linking with|undefined reference|target may not be installed",
        "unsupported":r"unsupported|unimplemented",
        "compiler-error":r"error\[E[0-9]{4}\]",
    }.items():
        if ec!=0 and re.search(pattern,joined,re.I):causes.append(key)
    target=Path(sys.argv[4])/f"real-{name}-target"
    artifacts=[]
    for file in sorted(target.rglob("*")):
        match=re.fullmatch(r"(kache_protocol|compatibility)(?:-[0-9a-f]+)?",file.name)
        if not match or not file.is_file() or not file.stat().st_mode&0o100:
            continue
        with file.open("rb") as stream:
            if stream.read(4)!=b"\x7fELF":continue
            stream.seek(0)
            content_sha256=hashlib.file_digest(stream,"sha256").hexdigest()
        info=subprocess.run(["readelf","-W","-h","-l","-d",str(file)],check=True,capture_output=True,text=True).stdout
        artifacts.append({"role":match[1],"sha256":content_sha256,"bytes":file.stat().st_size,
                          "posix_x86_64":"X86-64" in info,"no_pt_interp":"INTERP" not in info,
                          "no_dt_needed":"(NEEDED)" not in info})
    return {"exit":ec,"passing_native_test_names":sorted(tests),"test_artifacts":artifacts,
            "configured_rustc_mentioned_in_verbose_trace":str(Path(sys.argv[5])/"tool/bin/rustc") in joined,
            "passing_native_test_count":len(tests),"test_summaries":[l for l in s if l.startswith("test result:")],
            "error_codes":sorted(set(re.findall(r"error\[(E[0-9]{4})\]",joined))),
            "cause_categories_not_diagnosis":causes,
            "gnu_host_target_selection":"explicit x86_64-unknown-linux-musl target",
            "build_cache":"none"}
a,b=shape("cargo",int(sys.argv[2])),shape("mitts",int(sys.argv[3]))
result={"scope":"locked offline exact unmodified real kache-protocol with integration tests, two private targets",
        "checkout":"9fdff05299498b03ac3aa608e1f20c5d23a52cb0",
        "rustc":"5b7b37aefcb5b2fba3c2392bc9065b9e4602d494",
        "mitts":"v0.5.30, direct commands observed; no independent checker",
        "contract":{"explain_has_complete_flags":all(x in (out/"help.txt").read_text() for x in ("--locked","--offline","--target")),
                    "both_native_outputs_completed":a["exit"]==b["exit"]==0,
                    "both_have_static_elf_test_artifacts":all(
                        {x["role"] for x in arm["test_artifacts"] if x["posix_x86_64"] and x["no_pt_interp"] and x["no_dt_needed"]}
                        == {"kache_protocol","compatibility"} for arm in (a,b)),
                    "native_test_names_equal":bool(a["passing_native_test_names"]) and a["passing_native_test_names"]==b["passing_native_test_names"]},
        "cargo":a,"mitts":b}
(out/"native-parity.json").write_text(json.dumps(result,sort_keys=True,indent=2)+"\n")
print(json.dumps({k:result[k] for k in ("contract",)},sort_keys=True))
PY
test "$(sha256sum Cargo.lock | awk '{print $1}')" = "$actual"
test -z "$(git status --porcelain)"
