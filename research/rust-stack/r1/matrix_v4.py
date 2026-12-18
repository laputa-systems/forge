"""Matched research matrix for two pinned real library slices, not fleet CI."""
import argparse
import hashlib
import json
from pathlib import Path
import os
import random
import re
import subprocess
import sys
import time

ARM = {"nonincremental": "0", "incremental": "1"}
SUITES = {
    "kache": {
        "commit": "9fdff05299498b03ac3aa608e1f20c5d23a52cb0",
        "lock": "363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b",
        "cwd": "", "package": "kache-protocol", "target": "x86_64-unknown-linux-musl",
        "args": ["--lib"],
        "feature": ["--features", "test-support"],
        "files": ["crates/kache-protocol/src/lib.rs", "crates/kache-core/src/size.rs"],
        "states": ["no_op", "body", "interface", "shared", "feature", "invalid", "repair"],
    },
    "codec": {
        "commit": "72e987fc3f01e9fdc62b629a0389040da5b5db96",
        "lock": "0f011275e921e433930d2ac2208d0dd1abb8a5d4aa66765f75a5ab1c4dfe5838",
        "cwd": "crates/xsh-codec", "package": "xsh-codec", "target": "x86_64-unknown-linux-gnu",
        "args": ["--lib", "--tests"],
        "feature": ["--no-default-features", "--features", "gzip-miniz"],
        "files": ["crates/xsh-codec/src/compression.rs", "crates/xsh-codec/tests/gzip_profile.rs"],
        "states": ["no_op", "body", "interface", "feature", "invalid", "repair"],
    },
}
KACHE_ORACLE = """
#[cfg(test)]
#[test]
fn r1_protocol_edit_oracle() {
    let state = std::env::var("R1_EDITOR_STATE").unwrap();
    assert_eq!(default_transfer_schema(), if state == "body" || state == "interface" { 6 } else { 5 });
    assert_eq!(TRANSFER_SCHEMA, if state == "interface" { 6 } else { 5 });
    assert_eq!(kache_core::size::parse_size("1rkib"), if state == "shared" { Some(1024) } else { None });
    assert_eq!(cfg!(feature = "test-support"), state == "feature");
}
"""
CODEC_ORACLE = """
#[test]
fn r1_codec_edit_oracle() {
    let state = std::env::var("R1_EDITOR_STATE").unwrap();
    assert_eq!(Codec::from_suffix(b"log.r1gzip"), if state == "body" { Some(Codec::Gzip) } else { None });
    assert_eq!(xsh_codec::DEFAULT_LEVEL, if state == "interface" { 7 } else { 6 });
    assert_eq!(cfg!(feature = "full"), state != "feature");
}
"""
INVALID = """
fn _r1_invalid(input: String) {
    drop(input);
    println!("{input}");
}
"""

def demand(cond, msg):
    if not cond:
        raise RuntimeError(msg)

def replace_once(content, old, new):
    demand(content.count(old) == 1, f"expected exactly one mutation anchor: {old}")
    return content.replace(old, new, 1)

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def json_lines(log):
    for line in log.splitlines():
        if line.startswith("{"):
            try:
                yield json.loads(line)
            except json.JSONDecodeError:
                pass  # JSON-like text from an unrelated tool is not a Cargo message.

class Workspace:
    def __init__(self, name, repo):
        self.name, self.repo, self.spec = name, repo, SUITES[name]
        self.cwd = repo / self.spec["cwd"]
        status = subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=all"], cwd=repo)
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo).decode().strip()
        demand(head == self.spec["commit"] and not status, "experiment needs a fresh exact checkout")
        if "lock" in self.spec:
            demand(digest(self.cwd / "Cargo.lock") == self.spec["lock"], "unexpected lockfile")
        self.lock = digest(self.cwd / "Cargo.lock")
        self.originals = {p: (repo / p).read_bytes() for p in self.spec["files"]}

    def state(self, state):
        self.state_name = state
        f1, f2 = self.spec["files"]
        a, b = [self.originals[f].decode() for f in (f1, f2)]
        if self.name == "kache":
            a += KACHE_ORACLE
            if state == "body":
                a = replace_once(a, "const fn default_transfer_schema() -> u32 {\n    TRANSFER_SCHEMA\n}",
                                 "const fn default_transfer_schema() -> u32 {\n    TRANSFER_SCHEMA + 1\n}")
            elif state == "interface":
                a = replace_once(a, "pub const TRANSFER_SCHEMA: u32 = 5;", "pub const TRANSFER_SCHEMA: u32 = 6;")
            elif state == "shared":
                b = replace_once(b, 'unit.eq_ignore_ascii_case("kib") => KIB',
                                 'unit.eq_ignore_ascii_case("kib") || unit.eq_ignore_ascii_case("rkib") => KIB')
        else:
            b += CODEC_ORACLE
            if state == "body":
                a = replace_once(a, 'const SUFFIXES: [(&[u8], Codec); 11]', 'const SUFFIXES: [(&[u8], Codec); 12]')
                a = replace_once(a, '(b".tgz", Codec::Gzip),', '(b".tgz", Codec::Gzip), (b".r1gzip", Codec::Gzip),')
            elif state == "interface":
                a = replace_once(a, "pub const DEFAULT_LEVEL: i64 = 6;", "pub const DEFAULT_LEVEL: i64 = 7;")
        if state == "invalid":
            a += INVALID
        for key, text in ((f1, a), (f2, b)):
            p = self.repo / key
            if p.read_text() != text:
                p.write_text(text)

    def restore(self):
        for key, raw in self.originals.items():
            p = self.repo / key
            if p.read_bytes() != raw:
                p.write_bytes(raw)

def parse(log):
    timers = [l for l in log.splitlines() if l.startswith("test result:")]
    cases = sorted(m[1] for l in log.splitlines() if (m := re.fullmatch(r"test (.*?) \.\.\. ok", l)))
    cargo = list(json_lines(log))
    errors = sorted({m["message"]["code"]["code"] for m in cargo
                     if m.get("reason") == "compiler-message" and m["message"].get("level") == "error"
                     and m["message"].get("code")})
    artifacts = [a for a in cargo if a.get("reason") == "compiler-artifact"]
    normalized = sorted(
        (m["message"]["code"]["code"], m["message"]["message"],
         sorted((Path(s["file_name"]).name, s["line_start"], s["column_start"], s["line_end"], s["column_end"])
                for s in m["message"]["spans"] if s["is_primary"]))
        for m in cargo if m.get("reason") == "compiler-message"
        and m["message"].get("level") == "error" and m["message"].get("code"))
    return timers, cases, errors, artifacts, [m for m in cargo if m.get("reason") == "build-script-executed"], normalized

def test_command(ws, target, arm, state, cwdout, basename, args, jobs=2, diagnose=False):
    log = cwdout / (basename + ".log")
    console = cwdout / (basename + ".json")
    env = {"PATH": f"{args.tool.parent}:/usr/bin:/bin", "HOME": str(args.home),
           "TMPDIR": str(args.tmp), "LANG": "C.UTF-8",
           "CARGO_HOME": str(args.cargo_home), "RUSTC": str(args.rustc),
           "CARGO_TARGET_DIR": str(target), "CARGO_INCREMENTAL": ARM[arm],
           "R1_EDITOR_STATE": state}
    cmd = [str(args.tool), "test", "--frozen", "--message-format=json", "-p", ws.spec["package"],
           "--target", ws.spec["target"], "-j", str(jobs), *ws.spec["args"]]
    if state == "feature":
        cmd += ws.spec["feature"]
    if diagnose:
        cmd += ["-Zsection-timings", "-Zmem-stats", "-Zbuild-analysis",
                "--config", "build.analysis.enabled=true", "--timings"]
    cmd += ["--", "--test-threads=1"]
    measure = [sys.executable, str(args.measure), "--cwd", str(ws.cwd), "--log", str(log),
               "--seconds", "180", "--interval", ".05", "--cores", "0", "1", "2", "3", "--", *cmd]
    p = subprocess.run(measure, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    console.write_bytes(p.stdout)
    demand(p.stdout, f"monitor failed: {p.stderr.decode(errors='replace')}")
    outcome = json.loads(p.stdout)
    tests, cases, errors, artifacts, scripts, diagnostics = parse(log.read_text())
    miss_names = sorted(a["target"]["name"] for a in artifacts if a["fresh"] is False)
    executables = []
    for a in artifacts:
        if a.get("executable") and a["profile"]["test"]:
            exe = Path(a["executable"])
            demand(exe.is_relative_to(target), "test executable outside arm-owned directory")
            executables.append({"test": a["target"]["name"], "size": exe.stat().st_size, "sha256": digest(exe)})
    outcome.update({"test_results": tests, "test_names": cases, "error_codes": errors,
                    "cargo_artifacts_fresh": sum(a["fresh"] is True for a in artifacts),
                    "cargo_artifacts_rebuilt": miss_names,
                    "build_script_receipts": len(scripts), "normalized_errors": diagnostics,
                    "executables": sorted(executables, key=lambda e: e["test"]),
                    "source_changed_sha256": [digest(ws.repo / f) for f in ws.spec["files"]],
                    "lock_sha256": digest(ws.cwd / "Cargo.lock")})
    if state == "invalid":
        demand(outcome["exit_code"] != 0 and errors == ["E0382"] and not tests and not executables,
               f"negative control differs {basename}; exit {outcome['exit_code']}, diagnostic {errors}")
    else:
        demand(outcome["exit_code"] == 0 and tests and cases and not errors
               and any("r1_" in case and "oracle" in case for case in cases),
               f"tests missing or failed {basename}: {outcome['exit_code']} {tests} {errors}")
        for result in tests:
            demand("0 failed" in result and "0 filtered out" in result, f"test scope changed: {result}")
        if state == "no_op":
            demand(not miss_names, f"not a no-op: {miss_names}")
        elif state in {"body", "interface", "shared"}:
            demand(ws.spec["package"].replace("-", "_") in [n.replace("-", "_") for n in miss_names],
                   f"real edit did not compile {basename}: {miss_names}")
            if state == "shared":
                demand("kache_core" in miss_names, f"shared crate did not recompile: {miss_names}")
    demand(outcome["lock_sha256"] == ws.lock, "lock drift")
    return outcome

def report(out, row):
    with out.open("a") as f:
        f.write(json.dumps(row, sort_keys=True) + "\n")
        f.flush()

def equivalent(data):
    a, b = data.values()
    demand(a["test_names"] == b["test_names"] and a["error_codes"] == b["error_codes"]
           and a["normalized_errors"] == b["normalized_errors"],
           "different test identities or refusal class")
    demand(a["source_changed_sha256"] == b["source_changed_sha256"] and a["lock_sha256"] == b["lock_sha256"],
           "different measured source or lock")
    demand([x["test"] for x in a["executables"]] == [x["test"] for x in b["executables"]],
           "different executable selection")

def run(args):
    ws = Workspace(args.suite, args.repo)
    args.raw.mkdir()
    variant = args.output / f"target-{args.suite}"
    variant.mkdir()
    q = args.raw / "samples.jsonl"
    generator = random.Random(args.seed)
    try:
        ws.state("base")
        initial = {}
        cold_order = list(ARM)
        generator.shuffle(cold_order)
        for arm in cold_order:
            initial[arm] = test_command(ws, variant / arm, arm, "base", args.raw,
                                        f"cold-{arm}", args)
        equivalent(initial)
        report(q, {"block": 0, "scenario": "prefetched_sources_cold", "order": cold_order, "arms": initial})
        # Feature activation is timed once from an empty feature-specific compilation state,
        # then we measure returning to an already warmed feature selection separately.
        ws.state("feature")
        activated = {arm: test_command(ws, variant / arm, arm, "feature", args.raw,
                                       f"feature-first-{arm}", args) for arm in reversed(cold_order)}
        equivalent(activated)
        report(q, {"block": 0, "scenario": "feature_first_activation", "order": list(reversed(cold_order)), "arms": activated})
        # Each block permutes scenarios; each scenario has AB/BA balanced over two-block chunks.
        orders = {scenario: [generator.randrange(2) for _ in range((args.rounds + 1) // 2)]
                  for scenario in ws.spec["states"]}
        for n in range(args.rounds):
            states = ws.spec["states"].copy()
            generator.shuffle(states)
            for state in states:
                direction = orders[state][n // 2] ^ (n % 2)
                order = list(ARM) if direction == 0 else list(reversed(ARM))
                results = {}
                for arm in order:
                    ws.state("base")
                    test_command(ws, variant / arm, arm, "base", args.raw,
                                 f"reset-{n + 1}-{state}-{arm}", args)
                    measured = state
                    if state == "repair":
                        ws.state("invalid")
                        test_command(ws, variant / arm, arm, "invalid", args.raw,
                                     f"repair-control-{n + 1}-{arm}", args)
                        measured = "body"
                    ws.state(measured)
                    results[arm] = test_command(ws, variant / arm, arm, measured, args.raw,
                                                f"observed-{n + 1}-{state}-{arm}", args)
                equivalent(results)
                report(q, {"block": n + 1, "scenario": state, "order": order, "arms": results})
                print(args.suite, n + 1, state,
                      *(round(results[x]["wall_ns"] / 1e6, 3) for x in ARM), flush=True)
        # Separate timed diagnostic out-of-band, with no performance ratio asserted.
        for arm in ARM:
            ws.state("base")
            test_command(ws, variant / arm, arm, "base", args.raw, f"diag-reset-{arm}", args)
            ws.state("body")
            test_command(ws, variant / arm, arm, "body", args.raw, f"diag-body-{arm}", args, diagnose=True)
    finally:
        ws.restore()

def arguments():
    p = argparse.ArgumentParser()
    for a in ("measure", "repo", "tool", "rustc", "home", "tmp", "cargo-home", "output", "raw"):
        p.add_argument(f"--{a}", required=True, type=Path)
    p.add_argument("--suite", choices=SUITES, required=True)
    p.add_argument("--rounds", type=int, default=10)
    p.add_argument("--seed", type=int, default=267183)
    return p.parse_args()

if __name__ == "__main__":
    run(arguments())
