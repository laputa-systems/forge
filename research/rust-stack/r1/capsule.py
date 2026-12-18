"""Seal and normalize one reviewed Kache slice, not a general Cargo receipt API."""
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys

REV = "9fdff05299498b03ac3aa608e1f20c5d23a52cb0"
LOCK = "363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b"
RUST = "5b7b37aefcb5b2fba3c2392bc9065b9e4602d494"
HOST, TARGET = "x86_64-unknown-linux-gnu", "x86_64-unknown-linux-musl"
SCRIPTS = {"proc-macro2", "quote", "libc", "zmij", "kache-protocol"}
CRATE = "crates/kache-protocol"
INPUTS = {"base": b"43\n", "changed": b"43\n", "generated": b"47\n"}
BUILD = b"""
fn main() {
    let source = std::fs::read_to_string("r1_input.txt").unwrap();
    let value: u32 = source.trim().parse().unwrap();
    println!("cargo:rerun-if-changed=r1_input.txt");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("r1_generated.rs"), format!("const R1_GENERATED: u32 = {value};\\n")).unwrap();
}
"""
EXPECTED = b"test result: ok. 9 passed; 0 failed; 0 ignored"
ORACLE = b"""
#[cfg(test)]
include!(concat!(env!("OUT_DIR"), "/r1_generated.rs"));

#[test]
fn r1_replay_body_and_feature_control() {
    let state = std::env::var("R1_REPLAY_STATE").unwrap();
    assert_eq!(default_transfer_schema(), if state == "changed" { 6 } else { 5 });
    assert_eq!(TRANSFER_SCHEMA, 5);
    assert_eq!(cfg!(feature = "test-support"), state == "changed");
    assert_eq!(R1_GENERATED, if state == "generated" { 47 } else { 43 });
}
"""

def require(condition, text):
    if not condition:
        raise ValueError(text)

def json_bytes(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()

def sha(data):
    return hashlib.sha256(data).hexdigest()

def hash_file(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def tree_identity(base, omit_git=False):
    rows = []
    for root, dirs, names in os.walk(base):
        if omit_git and Path(root) == base:
            dirs[:] = [d for d in dirs if d != ".git"]
            names = [n for n in names if n != ".git"]
        for d in dirs:
            require(not (Path(root) / d).is_symlink(), "directory symlink not supported in snapshot")
        for n in names:
            f = Path(root) / n
            require(not f.is_symlink() and f.is_file(), f"non-regular tracked input: {n}")
            rows.append((str(f.relative_to(base)), f.stat().st_mode & 0o777, hash_file(f)))
    return {"files": len(rows), "sha256": sha(json_bytes(sorted(rows)))}

def bounds(w, scenario):
    return {"w": w, "repo": w / "kache", "target": w / "resolved-target",
            "oracle": w / f"{scenario}-oracle", "cargo_home": w / "cargo-home",
            "compiler": w / "tool/bin/rustc", "cargo": w / "tool/bin/cargo",
            "graph": w / f"{scenario}-graph.json", "log": w / f"{scenario}-actions.vv",
            "seal": w / f"{scenario}-seal.json"}

def host_identity(bounds, manifests):
    b = bounds
    # Explicit artifact/tool witness, not a claim of the entire host libc/kernel ABI.
    tool_paths = ["/usr/bin/cc", "/usr/bin/ld", "/usr/bin/as", "/usr/bin/ar",
                  "/lib64/ld-linux-x86-64.so.2", "/lib/x86_64-linux-gnu/libc.so.6"]
    return {"git": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=b["repo"]).decode().strip(),
            "workspace": tree_identity(b["repo"], omit_git=True),
            "registry_sources": {str(p): tree_identity(p) for p in sorted(manifests)},
            "compiler": hash_file(b["compiler"]), "cargo": hash_file(b["cargo"]),
            "sysroot": tree_identity(b["w"] / "tool/lib"),
            "host_tool_material": {p: hash_file(p) for p in tool_paths},
            "host": HOST, "target": TARGET, "cwd": str(b["repo"]),
            "scope_env": {"LIBC_BUILD_VERBOSE": os.environ.get("LIBC_BUILD_VERBOSE"),
                          "compiler_PATH": "/usr/bin:/bin", "cargo_jobs": 1,
                          "cargo_incremental": 0, "locale": "C.UTF-8",
                          "r1_replay_state": os.environ.get("R1_REPLAY_STATE")}}

def fixture_source(repo, scenario):
    path = f"{CRATE}/src/lib.rs"
    source = subprocess.check_output(["git", "show", f"HEAD:{path}"], cwd=repo)
    old = b"const fn default_transfer_schema() -> u32 {\n    TRANSFER_SCHEMA\n}"
    new = b"const fn default_transfer_schema() -> u32 {\n    TRANSFER_SCHEMA + 1\n}"
    require(source.count(old) == 1, "body edit anchor drift")
    return (source.replace(old, new) if scenario == "changed" else source) + ORACLE

def verify_source(b, scenario):
    repo = b["repo"]
    require(subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo).decode().strip() == REV,
            "unexpected source pin")
    require(hash_file(repo / "Cargo.lock") == LOCK, "canonical lock drift")
    status = subprocess.check_output(["git", "status", "--porcelain=v1", "--untracked-files=all"], cwd=repo)
    path = f"{CRATE}/src/lib.rs"
    expected_status = {f" M {path}", f"?? {CRATE}/build.rs", f"?? {CRATE}/r1_input.txt"}
    require(set(status.decode().splitlines()) == expected_status, "unsupported working-tree changes")
    require((repo / path).read_bytes() == fixture_source(repo, scenario), "body edit source drift")
    require((repo / CRATE / "build.rs").read_bytes() == BUILD, "build-script source drift")
    require((repo / CRATE / "r1_input.txt").read_bytes() == INPUTS[scenario], "generated input drift")
    require(os.getenv("LIBC_BUILD_VERBOSE") == ("1" if scenario == "changed" else None),
            "changed build-script env scope drift")
    require(os.getenv("R1_REPLAY_STATE") == scenario, "selected semantic test state drift")

def repo_graph(b):
    g = json.loads(b["graph"].read_bytes())
    require(g["version"] == 1 and len(g["units"]) == 30 and len(g["roots"]) == 1, "wrong graph schema")
    require(Counter(u["mode"] for u in g["units"]) == {"build":24,"run-custom-build":5,"test":1},
            "unit modes do not match the selected scope")
    seen = set()
    stack = set()
    def visit(i):
        require(isinstance(i, int) and 0 <= i < len(g["units"]) and i not in stack,
                "invalid graph edge")
        if i not in seen:
            stack.add(i)
            for d in g["units"][i]["dependencies"]:
                visit(d["index"])
            stack.remove(i)
            seen.add(i)
    visit(g["roots"][0])
    require(len(seen) == len(g["units"]), "upstream plan has unreachable units")
    return g

def rust_features(argv):
    return sorted(str(x).split('"')[1] for flag, x in zip(argv, argv[1:])
                  if flag == "--cfg" and re.fullmatch(r'feature="[^"]+"', x))

def action_candidates(b, g, env, argv):
    program = Path(argv[0])
    manifest = Path(env.get("CARGO_MANIFEST_DIR", ""))
    require(manifest.is_absolute(), "unknown manifest directory")
    deps_root = b["cargo_home"] / "registry/src"
    require(manifest.is_relative_to(b["repo"]) or manifest.is_relative_to(deps_root),
            "unreviewed action manifest directory")
    if program == b["compiler"]:
        require("--crate-name" in argv and "--out-dir" in argv, "missing compiler action identity")
        outdir = Path(argv[argv.index("--out-dir")+1])
        require(outdir.resolve().is_relative_to(b["target"]), "compiler output outside selected target")
        name = argv[argv.index("--crate-name")+1]
        triple = argv[argv.index("--target")+1] if "--target" in argv else None
        require(triple in (None, TARGET), "unexpected compiler platform")
        features = rust_features(argv)
        mode = "test" if "--test" in argv else "build"
        ids = [i for i,u in enumerate(g["units"]) if u["platform"] == triple and u["mode"] == mode
               and u["target"]["name"].replace("-","_") == name
               and sorted(u["features"]) == features
               and Path(u["target"]["src_path"]).is_relative_to(manifest)]
        require(len(ids) == 1, f"compile action does not bind one unit: {name} {triple} {mode} {features}")
        source = g["units"][ids[0]]["target"]["src_path"]
        actual_cwd = b["repo"] if manifest.is_relative_to(b["repo"]) else manifest
        require(any(arg.endswith(".rs") and (actual_cwd / arg).resolve() == Path(source).resolve()
                    for arg in argv[1:]), "compiler source path drift")
        for key,value in zip(argv,argv[1:]):
            if key in ("--extern","-L") and "=" in value:
                path = Path(value.split("=",1)[1])
                require(path.is_absolute() and path.resolve().is_relative_to(b["target"]), "non-local dependent compiler input")
        return "rustc", ids[0], manifest
    require(program.resolve().is_relative_to(b["target"]) and len(argv) == 1, "unknown executor action")
    if program.name == "build_script_build":
        require(env.get("CARGO_PKG_NAME") in SCRIPTS and env.get("HOST") == HOST
                and env.get("TARGET") in (HOST, TARGET), "unexpected script source/target")
        out = Path(env["OUT_DIR"])
        require(out.resolve().is_relative_to(b["target"]), "script output outside selected target")
        matches = [i for i,u in enumerate(g["units"]) if u["mode"] == "run-custom-build"
                   and (u["platform"] or HOST) == env["TARGET"]
                   and Path(u["target"]["src_path"]).is_relative_to(manifest)]
        require(len(matches) == 1, "script action did not bind one unit")
        return "script", matches[0], manifest
    require(program.name.startswith("kache_protocol-") and manifest == b["repo"] / "crates/kache-protocol",
            "unexpected test executable")
    return "test", None, manifest

def parse_receipt(b, g):
    actions, manifests = [], set()
    contents = b["log"].read_text()
    require(EXPECTED.decode() in contents, "no passing native receipt")
    for line in contents.splitlines():
        m = re.fullmatch(r"\s*Running `(.*)`", line)
        if not m:
            continue
        parts = shlex.split(m[1])
        i = next(i for i,w in enumerate(parts) if not re.match(r"^[A-Za-z_][\w]*=",w))
        env, argv = dict(w.split("=",1) for w in parts[:i]), parts[i:]
        role, node, manifest = action_candidates(b, g, env, argv)
        if manifest.is_relative_to(b["cargo_home"] / "registry/src"):
            manifests.add(manifest)
        cwd = b["repo"] if role == "rustc" and manifest.is_relative_to(b["repo"]) else manifest
        # Cargo invoked registry crates with absolute source paths. Recording package cwd is narrower.
        actions.append({"role":role, "unit":node, "cwd":str(cwd), "argv":argv, "env":env})
    require(Counter(x["role"] for x in actions) == {"rustc":25,"script":5,"test":1}, "unexpected action counts")
    require(actions[-1]["role"] == "test" and sorted(a["unit"] for a in actions[:-1]) == list(range(30)),
            "actions do not biject with the planned units")
    done = set()
    for a in actions[:-1]:
        require({d["index"] for d in g["units"][a["unit"]]["dependencies"]}.issubset(done),
                "serial receipt does not topologically respect declared units")
        done.add(a["unit"])
    return actions, manifests

def capsule(w, scenario):
    b = bounds(w, scenario)
    verify_source(b, scenario)
    require(not (w / "no-cargo-allowed").exists(), "unexpected nested Cargo command")
    g = repo_graph(b)
    actions, manifests = parse_receipt(b, g)
    require(all(a["env"].get("RUSTC_WRAPPER","") == "" for a in actions), "unexpected wrapped compiler action")
    require(all(not any(arg.startswith("@") for arg in a["argv"][1:]) for a in actions), "unqualified response file")
    material = host_identity(b, manifests)
    chain = {}
    by_unit = {}
    for a in actions:
        i = a["unit"]
        deps = sorted(chain[d["index"]] for d in g["units"][i]["dependencies"]) if i is not None else [chain[g["roots"][0]]]
        key = sha(json_bytes(["KACHE_R1_PREVIEW_UNQUALIFIED", material, a, deps]))
        if i is not None:
            chain[i] = key
        by_unit[str(i)] = key
    return {"schema":2, "unit_graph":hash_file(b["graph"]), "action_receipt":hash_file(b["log"]),
            "material":material, "keys":by_unit, "counts":dict(Counter(a["role"] for a in actions))}, actions

def replay(w, scenario):
    b = bounds(w, scenario)
    require(b["target"].is_dir() and not b["oracle"].exists(), "expected one untouched Cargo output")
    seal = json.loads(b["seal"].read_bytes())
    after, actions = capsule(w, scenario)
    require(after == seal, "preview identity changed; do not reuse receipt")
    # Every gate above precedes changes to the action destination.
    b["target"].rename(b["oracle"])
    b["target"].mkdir()
    receipts = []
    for a in actions:
        role, argv, cwd = a["role"], a["argv"], a["cwd"]
        env = a["env"] | {"PATH":"/usr/bin:/bin", "LANG":"C.UTF-8", "HOME":str(w/"home"),
                          "CARGO":str(w/"no-cargo-allowed"), "RUSTC":str(b["compiler"]),
                          "CARGO_HOME":str(b["cargo_home"])}
        env.pop("CARGO_MAKEFLAGS",None)
        env["R1_REPLAY_STATE"] = scenario
        if after["material"]["scope_env"]["LIBC_BUILD_VERBOSE"] is not None:
            env["LIBC_BUILD_VERBOSE"] = after["material"]["scope_env"]["LIBC_BUILD_VERBOSE"]
        else:
            env.pop("LIBC_BUILD_VERBOSE",None)
        if role == "rustc":
            Path(argv[argv.index("--out-dir")+1]).mkdir(parents=True,exist_ok=True)
        if role == "script":
            out = Path(env["OUT_DIR"])
            out.mkdir(parents=True,exist_ok=True)
        p = subprocess.run(argv,cwd=cwd,env=env,capture_output=True)
        require(p.returncode == 0, f"{role} {a['unit']} failed: {p.stderr[-2000:].decode(errors='replace')}")
        if role == "script":
            ref = b["oracle"] / out.relative_to(b["target"])
            require(p.stdout == (ref.parent/"run/stdout").read_bytes(), "script directive mismatch")
            require(tree_identity(out) == tree_identity(ref), "generated inputs differ")
            receipts.append({"unit":a["unit"], "script":env["CARGO_PKG_NAME"],
                             "stdout_sha256":sha(p.stdout), "generated":tree_identity(out)})
        if role == "test":
            file = Path(argv[0])
            expected = b["oracle"] / file.relative_to(b["target"])
            require(EXPECTED in p.stdout and hash_file(file) == hash_file(expected),"native result or bytes differ")
            elf = subprocess.check_output(["readelf", "-l", "-d", str(file)], text=True)
            require("INTERP" not in elf and "(NEEDED)" not in elf, "binary is not static")
            names = sorted(m[1] for line in p.stdout.decode().splitlines()
                           if (m := re.fullmatch(r"test (.*?) \.\.\. ok", line)))
            oracle_names = sorted(m[1] for line in b["log"].read_text().splitlines()
                                  if (m := re.fullmatch(r"test (.*?) \.\.\. ok", line)))
            require(len(names) == 9 and names == oracle_names, "mismatched native test IDs")
            receipts.append({"test_cases":names,"binary_sha256":hash_file(file),"static_no_interp_needed":True})
    final, _ = capsule(w,scenario)
    require(after == final, "source, tools or inputs moved during replay")
    return {"scenario":scenario,"counts":after["counts"],"unit_graph":after["unit_graph"],
            "key_portability":"absolute-local study, no cache applied", "receipts":receipts}

def main():
    tool, root, scenario = sys.argv[1:]
    w = Path(root).resolve()
    require(scenario in INPUTS,"unknown scenario")
    b = bounds(w,scenario)
    if tool == "prepare":
        repo = b["repo"]
        require(not subprocess.check_output(["git", "status", "--porcelain=v1", "--untracked-files=all"], cwd=repo),
                "prepare needs an exact clean tree")
        require(subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo).decode().strip() == REV
                and hash_file(repo / "Cargo.lock") == LOCK, "wrong fixture checkout")
        for name, body in [("build.rs", BUILD), ("r1_input.txt", INPUTS[scenario])]:
            with (repo / CRATE / name).open("xb") as f:
                f.write(body)
        (repo / CRATE / "src/lib.rs").write_bytes(fixture_source(repo, scenario))
        result = {"scenario": scenario}
    elif tool == "seal":
        require(not b["seal"].exists(),"seal already exists")
        value, _ = capsule(w,scenario)
        b["seal"].write_bytes(json_bytes(value))
        result = {"seal_sha256":hash_file(b["seal"]),"counts":value["counts"],"keys":len(value["keys"])}
    elif tool == "run":
        result = replay(w,scenario)
    else:
        raise ValueError("expected seal or run")
    print(json.dumps(result,sort_keys=True))
if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        raise SystemExit(str(error))
