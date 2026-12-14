##! Crate corpus: popular crates from the local cargo registry, built with LLVM
##! and with the Forge backend, outputs compared.
##!
##! Two kinds of entries:
##!
##! * cases/<name>.rs   a small program calling the main API of one or more
##!                     crates. Its first lines list the dependencies:
##!                         //! deps: serde = { version = "1", features = ["derive"] }
##!                         //! deps: serde_json = "1"
##!                     Both builds run; stdout and the exit status must match.
##! * sweep.txt         one crate per line (`name` or `name = <toml value>`):
##!                     a program that only depends on the crate. This checks
##!                     that Forge can compile the whole crate (every
##!                     non-generic function, its build script and proc macros).
##!
##! Everything is built offline, in release mode with panic=abort, in one target
##! dir per backend. Without --host-llvm the Forge build also compiles build
##! scripts and proc macros with Forge (they then run inside cargo and rustc).
##!
##! usage: scripts/xsh/run tests/corpus/run.xsh [--sweep] [--cases] [--host-llvm] [--keep] [-j N] [name ...]
##!   default: cases and sweep; names select entries of either kind.
##! environment: PLUGIN (Forge backend dylib), OUT (work dir, default target-corpus),
##!   SWEEP (another crate list in place of sweep.txt)
##!
##! Result per entry: ok | COMPILE (Forge cannot build it) | MISMATCH (output
##! differs) | skip (LLVM cannot build it either: not in the registry cache, or a
##! broken case). Exit status 1 if any entry is COMPILE or MISMATCH. The table is
##! also written to $OUT/report.md, build logs to $OUT/logs/.

use measure

enum Kind: Str { Case = "case", Sweep = "sweep" }

enum Verdict: Str { Passed = "ok", Skipped = "skip", CannotCompile = "COMPILE", Mismatched = "MISMATCH" }

type Entry = {kind: Kind, name: Str, deps: Str, source: Str}

type Settings = {here: Path, out: Path, plugin: Str, cargo: Str, host: Str, host_llvm: Bool, jobs: Int}

type Outcome = {kind: Kind, name: Str, result: Verdict, detail: Str}

type Build = {code: Int, log: Str}

type Ran = {code: Int?, stdout: Bytes}

pure manifest(package: Str, deps: Str) -> Str {
  f"[package]\nname = \"{package}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dependencies]\n{deps}\n\n[profile.release]\npanic = \"abort\"\ndebug = false\n"
}

proc entries(here: Path, want_cases: Bool, want_sweep: Bool, names: List[Str]) -> Result[List[Entry]] {
  var found: List[Entry] = []
  if want_cases {
    let cases = [entry.path for entry in fs.children(fp"{here}/cases", ordered: true)? if entry.name.ends_with(".rs")]
    for file in cases {
      let source = file.read_text()?
      let deps = [line.byte_slice(10) for line in source.split("\n") if line.starts_with("//! deps: ") and line.byte_len() > 10]
      let name = file.name()
      found += [Entry(kind: Case, name: name.byte_slice(0, length: name.byte_len() - 3), deps: deps.join("\n"), source: source)]
    }
  }
  if want_sweep {
    let sweep = fp"{env.get_or("SWEEP", f"{here}/sweep.txt")?}"
    for raw in sweep.read_text()?.lines() {
      let line = raw.split("#")[0].trim()
      if line == "" {
        continue
      }
      let parts = line.split("=", maxsplit: 1)
      let name = parts[0].trim()
      let spec = if parts.len() > 1 and parts[1].trim() != "" { parts[1].trim() } else { "\"*\"" }
      found += [Entry(kind: Sweep, name: name, deps: f"{name} = {spec}", source: "fn main() {\n    println!(\"ok\");\n}\n")]
    }
  }
  if !names.is_empty() {
    found = [entry for entry in found if entry.name in names]
  }
  found
}

proc build(settings: Settings, package_dir: Path, backend: Str) -> Result[Build] {
  var argv = [
    settings.cargo,
    "+nightly",
    "build",
    "--release",
    "--offline",
    "-q",
    "-j",
    f"{settings.jobs}",
    "--target-dir",
    f"{settings.out}/{backend}",
  ]
  if settings.host_llvm {
    argv += ["--target", settings.host]
  }
  var environment: Map[Str] = {}
  var unset = ["RUSTC_WRAPPER"]
  if backend == "forge" {
    environment["RUSTFLAGS"] = f"-Zcodegen-backend={settings.plugin}"
  } else {
    unset += ["RUSTFLAGS"]
  }
  let done = measure.measured(argv, cwd: package_dir, environment: environment, unset: unset)?
  Build(code: done.code, log: done.stderr.utf8()?)
}

pure clip(text: Str) -> Str {
  if text.count_chars() > 230 { text[..230] } else { text }
}

## The first error that is not cargo's summary, on one line.
proc first_error(log: Str) -> Result[Str] {
  let registry = regex.compile("^--> .*/registry/src/[^/]+/")?
  let lines = log.lines()
  for index in range(lines.len()) {
    let line = lines[index]
    if line.starts_with("error") and "could not compile" not in line and "aborting due to" not in line {
      var location = ""
      for next in [index + 1, index + 2] {
        if location == "" and next < lines.len() and lines[next].trim().starts_with("-->") {
          location = registry.replace(lines[next].trim(), with: "")
        }
      }
      let suffix = if location == "" { "" } else { f"  [{location}]" }
      return clip(line + suffix)
    }
  }
  for line in lines {
    if "panicked at" in line or "signal:" in line or "SIGSEGV" in line {
      return clip(line)
    }
  }
  clip(if lines.is_empty() { "?" } else { lines[lines.len() - 1] })
}

pure exit_text(code: Int?) -> Str {
  if code == null { "timeout" } else { f"{code}" }
}

proc run_binary(binary: Path, cwd: Path) -> Result[Ran] {
  match measure.measured([binary.display()], cwd: cwd, timeout: 120s) {
    Ok(done) => Ran(code: done.code, stdout: done.stdout)
    Err(is Timeout) => Ran(code: null, stdout: b"")
    Err(error) => return Err(error)
  }
}

proc check_entry(settings: Settings, entry: Entry) -> Result[Outcome] {
  let kind = entry.kind
  let name = entry.name
  let out = settings.out
  let package = f"corpus-{name}".replace("_", with: "-").lower()
  let package_dir = fp"{out}/pkgs/{name}"
  fp"{package_dir}/src".mkdir(parents: true)?
  fp"{package_dir}/Cargo.toml".write(manifest(package, entry.deps))?
  fp"{package_dir}/src/main.rs".write(entry.source)?

  let reference = build(settings, package_dir, "llvm")?
  fp"{out}/logs/{name}.llvm.log".write(reference.log)?
  if reference.code != 0 {
    return Ok(Outcome(kind: kind, name: name, result: Skipped, detail: first_error(reference.log)?))
  }
  let ours = build(settings, package_dir, "forge")?
  fp"{out}/logs/{name}.forge.log".write(ours.log)?
  if ours.code != 0 {
    return Ok(Outcome(kind: kind, name: name, result: CannotCompile, detail: first_error(ours.log)?))
  }
  let sub = if settings.host_llvm { f"{settings.host}/release" } else { "release" }
  let left = run_binary(fp"{out}/llvm/{sub}/{package}", out)?
  let right = run_binary(fp"{out}/forge/{sub}/{package}", out)?
  if left.code != right.code or left.stdout != right.stdout {
    fp"{out}/logs/{name}.llvm.out".write(left.stdout)?
    fp"{out}/logs/{name}.forge.out".write(right.stdout)?
    let detail = f"exit {exit_text(left.code)} vs {exit_text(right.code)}, stdout {left.stdout.len()} vs {right.stdout.len()} bytes (logs/{name}.*.out)"
    return Ok(Outcome(kind: kind, name: name, result: Mismatched, detail: detail))
  }
  let detail = if kind == Case { f"{left.stdout.len()} bytes of output, exit {exit_text(left.code)}" } else { "" }
  Outcome(kind: kind, name: name, result: Passed, detail: detail)
}

var words = args
var jobs = cpu.count()
if "-j" in words {
  var at = 0
  while words[at] != "-j" {
    at += 1
  }
  jobs = words[at + 1] as Int
  words = [@words[..at], @words[at + 2..]]
}
let flags = [word for word in args if word.starts_with("--")]
let names = [word for word in words if !word.starts_with("-")]
let both = "--sweep" not in flags and "--cases" not in flags

let script = process.script_path()?.resolve()?
let root = script.parent().parent().parent()
let here = fp"{root}/tests/corpus"
let out = fp"{env.get_or("OUT", f"{root}/target-corpus")?}"
let home = env.get("HOME")?
let rustc = f"{home}/.cargo/bin/rustc"
let version = run.text $rustc +nightly -vV
let host = [line.byte_slice(6) for line in version.lines() if line.starts_with("host: ")][0]

let todo = entries(here, both or "--cases" in flags, both or "--sweep" in flags, names)?
fp"{out}/logs".mkdir(parents: true)?
let settings = Settings(
  here: here,
  out: out.resolve()?,
  plugin: env.get_or("PLUGIN", f"{root}/target-plugin/release/librustc_codegen_forge.dylib")?,
  cargo: f"{home}/.cargo/bin/cargo",
  host: host,
  host_llvm: "--host-llvm" in flags,
  jobs: if jobs / 2 > 2 { jobs / 2 } else { 2 },
)

var results: List[Outcome] = []
var next = 0
while next < todo.len() {
  let end = if next + 2 < todo.len() { next + 2 } else { todo.len() }
  let pair = todo[next..end] |> par-map(jobs: 2) { |entry| check_entry(settings, entry) }
  for checked in pair {
    let outcome = checked?
    results += [outcome]
    print f"{outcome.kind:<5} {outcome.name:<24} {outcome.result:<8} {outcome.detail}"
    io.flush_stdout()?
  }
  next = end
}

let ok = [r for r in results if r.result == Passed].len()
let compile = [r for r in results if r.result == CannotCompile].len()
let mismatch = [r for r in results if r.result == Mismatched].len()
let skipped = [r for r in results if r.result == Skipped].len()
let summary = f"{ok}/{results.len() - skipped} ok, {compile} cannot compile, {mismatch} output mismatch ({skipped} skipped: LLVM cannot build them here)"
var report = [f"# Forge crate corpus\n\n{summary}\n\n| kind | entry | result | detail |\n|---|---|---|---|\n"]
for r in results {
  report += [f"| {r.kind} | {r.name} | {r.result} | {r.detail.replace("|", with: "/")} |\n"]
}
fp"{out}/report.md".write(report.join(""))?
print $summary
if "--keep" not in flags {
  for directory in ["llvm", "forge", "pkgs"] {
    let _ = try { fp"{out}/{directory}".remove() }
  }
}
exit 1 when compile > 0 or mismatch > 0
