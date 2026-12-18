"""Closed replay of one trusted Cargo -vv receipt; no general log executor."""
import collections
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys

ROOT_SHA = "9fdff05299498b03ac3aa608e1f20c5d23a52cb0"
LOCK_SHA = "363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b"
TEST_LINE = b"test result: ok. 8 passed; 0 failed; 0 ignored"

def check(condition, context):
    if not condition:
        raise SystemExit(context)

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def files(directory):
    return {str(p.relative_to(directory)): digest(p) for p in directory.rglob("*")
            if p.is_file()}

def child(argv, **kwargs):
    return subprocess.run(argv, check=True, capture_output=True, **kwargs)

def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: replay-kache.py ABSOLUTE_PROBE_DIRECTORY")
    w = Path(sys.argv[1]).resolve()
    repo, target, oracle = [w / name for name in ("kache", "replay-target", "replay-oracle")]
    cargo_home = w / "cargo-home"
    rustc = w / "tool/bin/rustc"
    actor_env = {"PATH": "/usr/bin:/bin", "HOME": str(w / "trace-home")}
    check(child(["git", "rev-parse", "HEAD"], cwd=repo, env=actor_env).stdout.decode().strip() == ROOT_SHA, "wrong source pin")
    check(not child(["git", "status", "--porcelain", "--untracked-files=no"], cwd=repo, env=actor_env).stdout,
          "tracked source changes")
    check(digest(repo / "Cargo.lock") == LOCK_SHA, "wrong lockfile")
    check(target.is_dir() and not oracle.exists(), "expected one fresh Cargo oracle tree")
    check(b"5b7b37aefcb5b2fba3c2392bc9065b9e4602d494" in child([str(rustc), "-vV"], env=actor_env).stdout, "wrong compiler")
    graph = json.loads((w / "kache-graph.json").read_bytes())
    units = collections.Counter(u["mode"] for u in graph["units"])
    check(graph["version"] == 1 and units == {"build": 23, "run-custom-build": 4, "test": 1}, "wrong unit graph")
    log = (w / "actions.vv").read_text()
    check(TEST_LINE.decode() in log, "Cargo test oracle did not pass")
    actions = []
    for line in log.splitlines():
        parsed = re.fullmatch(r"\s*Running `(.*)`", line)
        if not parsed:
            continue
        words = shlex.split(parsed[1])
        i = next(i for i, word in enumerate(words) if not re.match(r"^[A-Za-z_][\w]*=", word))
        env = dict(word.split("=", 1) for word in words[:i])
        argv = words[i:]
        program = Path(argv[0])
        check(program.is_absolute(), "non-absolute program")
        if program == rustc:
            check("--crate-name" in argv and "--out-dir" in argv, "compiler probe, not an action")
            directory = Path(argv[argv.index("--out-dir") + 1])
            check(directory.is_relative_to(target), "external compiler output")
            role = "rustc"
        elif program.is_relative_to(target) and len(argv) == 1 and program.name == "build_script_build":
            check(env.get("CARGO_PKG_NAME") in {"proc-macro2", "quote", "libc", "zmij"}, "unreviewed build script")
            check(Path(env["OUT_DIR"]).is_relative_to(target), "external script output")
            role = "script"
        elif program.is_relative_to(target) and len(argv) == 1 and program.name.startswith("kache_protocol-"):
            role = "test"
        else:
            raise SystemExit(f"unreviewed action: {program}")
        actions.append((role, env, argv))
    check(collections.Counter(role for role, _, _ in actions) == {"rustc": 24, "script": 4, "test": 1}, "missing or extra actions")

    # Move the Cargo artifacts out of reach. All work below writes an empty target tree.
    target.rename(oracle)
    target.mkdir()
    report = []
    for role, env, argv in actions:
        env.update(actor_env)
        # No Cargo on PATH; refuse a subprocess that tries the Cargo env path.
        env.update({"CARGO": str(w / "no-cargo-allowed"), "RUSTC": str(rustc), "CARGO_HOME": str(cargo_home)})
        env.pop("CARGO_MAKEFLAGS", None)  # No Cargo jobserver in this serial replay.
        name = env.get("CARGO_PKG_NAME")
        if role == "rustc":
            out_dir = Path(argv[argv.index("--out-dir") + 1])
            out_dir.mkdir(parents=True, exist_ok=True)
            child(argv, cwd=repo, env=env)
            report.append({"role": role, "package": name, "target": "--target" in argv})
        elif role == "script":
            out_dir = Path(env["OUT_DIR"])
            out_dir.mkdir(parents=True, exist_ok=True)
            cwd = Path(env["CARGO_MANIFEST_DIR"])
            check(cwd.is_relative_to(cargo_home / "registry/src"), "unreviewed build script directory")
            obtained = child(argv, cwd=cwd, env=env)
            expected_dir = oracle / out_dir.relative_to(target)
            check(obtained.stdout == (expected_dir.parent / "run/stdout").read_bytes(), "directive mismatch")
            check(files(out_dir) == files(expected_dir), "different generated input")
            report.append({"role": role, "package": name, "stdout_sha256": hashlib.sha256(obtained.stdout).hexdigest(),
                           "generated_files": files(out_dir)})
        else:
            cwd = Path(env["CARGO_MANIFEST_DIR"])
            check(cwd == repo / "crates/kache-protocol", "wrong test directory")
            obtained = child(argv, cwd=cwd, env=env)
            check(TEST_LINE in obtained.stdout, "replayed binary did not run 8 tests")
            actual = Path(argv[0])
            expected = oracle / actual.relative_to(target)
            check(digest(actual) == digest(expected), "test executable does not match Cargo byte-for-byte")
            report.append({"role": role, "cases": 8, "artifact_sha256": digest(actual)})
    print(json.dumps(report, indent=2))

if __name__ == "__main__":
    main()
