##! Compare Forge against LLVM on the benchmark programs (CPU time).
##!
##! For every program in bench/programs:
##!   * compile with rustc's LLVM backend and with rustc_codegen_forge (same flags),
##!   * check that both binaries print identical output,
##!   * report compile time and runtime (best of N runs).
##!
##! Usage: bench/run.xsh [--opt 3] [--runs 3] [--filter nbody] [--plugin PATH] [--json out.json]

use measure
use options

type Options = {opt: Str, runs: Int, filter: Str, plugin: Str, json: Str, dir: Str, sysroot: Str}

type Compiled = {binary: Path?, seconds: Float, error: Str}

type Ran = {seconds: Float?, output: Str}

enum RowStatus: Str {
  Passed = "ok",
  CompileFailed = "forge compile failed",
  Crashed = "forge binary crashed",
  Mismatched = "OUTPUT MISMATCH",
}

type Toolchain = {channel: Str}
type ToolchainFile = {toolchain: Toolchain}

type Row = {name: Str, status: RowStatus, error: Str, llvm_compile: Float, llvm_run: Float?, forge_compile: Float, forge_run: Float?, ran_forge: Bool}

proc compile_one(rustc: Str, toolchain: Str, src: Path, out: Path, opt: Str, plugin: Str, sysroot: Str) -> Result[Compiled] {
  var argv = [rustc, f"+{toolchain}"]
  if plugin != "" {
    argv += [f"-Zcodegen-backend={plugin}"]
    if sysroot != "" {
      argv += ["--sysroot", sysroot]
    }
  }
  argv += [f"-Copt-level={opt}", "-Cpanic=abort", "-Cdebuginfo=0", src.display(), "-o", out.display()]
  let done = measure.measured(argv, timeout: 600s)?
  if done.code != 0 {
    let text = if done.stderr.is_empty() { done.stdout.utf8()? } else { done.stderr.utf8()? }
    return Compiled(binary: null, seconds: done.cpu_s, error: measure.tail(text, 3000))
  }
  Compiled(binary: out, seconds: done.cpu_s, error: "")
}

proc best_run(binary: Path, runs: Int) -> Result[Ran] {
  var best: Float? = null
  var output = ""
  for _ in range(runs) {
    let done = measure.measured([binary.display()], timeout: 600s)?
    if done.code != 0 {
      return Ran(seconds: null, output: f"exit {done.code}: {measure.tail(done.stderr.utf8()?, 500)}")
    }
    output = done.stdout.utf8()?
    best = if best == null { done.cpu_s } else if done.cpu_s < best { done.cpu_s } else { best }
  }
  Ran(seconds: best, output: output)
}

pure head(text: Str, count: Int) -> Str {
  if text.count_chars() > count { text[..count] } else { text }
}

pure as_json(row: Row) -> Map[Any] {
  var out: Map[Any] = {name: row.name, llvm_compile: row.llvm_compile, llvm_run: row.llvm_run, forge_compile: row.forge_compile, status: row.status}
  if row.ran_forge {
    out["forge_run"] = row.forge_run
  }
  if row.error != "" {
    out["error"] = row.error
  }
  out
}

let script = process.script_path()?.resolve()?
let root = script.parent().parent()
let rustc = f"{env.get("HOME")?}/.cargo/bin/rustc"
let toolchain = toml.read(fp"{root}/rust-toolchain.toml")?.require(ToolchainFile)?.toolchain.channel
let reported = measure.measured([rustc, f"+{toolchain}", "-vV"])?
if reported.code != 0 {
  eprint (f"rustc +{toolchain} -vV failed:\n{reported.stderr.utf8()?}")
  exit 1
}
let version = reported.stdout.utf8()?
let plugin_file = if "apple-darwin" in version { "librustc_codegen_forge.dylib" } else { "librustc_codegen_forge.so" }
let parsed = options.parse(
  args,
  {
    opt: {form: "--opt OPT", default: "3"},
    runs: {form: "--runs RUNS", default: 3},
    filter: {form: "--filter FILTER", default: ""},
    plugin: {form: "--plugin PLUGIN", default: f"{root}/target-plugin/release/{plugin_file}"},
    json: {form: "--json JSON", default: ""},
    dir: {form: "--dir DIR", default: f"{root}/bench/programs", help: "directory of single-file programs"},
    sysroot: {form: "--sysroot SYSROOT", default: "", help: "std for Forge's builds (scripts/forge-sysroot.sh)"},
  },
  "bench/run.xsh",
)?.require(Options)?
let out_dir = fp"{root}/bench/out"
out_dir.mkdir(parents: true)?

var rows: List[Row] = []
for src in fp"{parsed.dir}".glob("*.rs")? {
  let name = src.name().byte_slice(0, length: src.name().byte_len() - 3)
  if parsed.filter != "" and parsed.filter not in name {
    continue
  }
  let llvm = compile_one(rustc, toolchain, src, fp"{out_dir}/{name}.llvm", parsed.opt, "", "")?
  guard let llvm_bin = llvm.binary else {
    eprint f"{name}: LLVM compile failed\n{llvm.error}"
    continue
  }
  let forge = compile_one(rustc, toolchain, src, fp"{out_dir}/{name}.forge", parsed.opt, parsed.plugin, parsed.sysroot)?
  let reference = best_run(llvm_bin, parsed.runs)?
  var status: RowStatus = Passed
  var error = ""
  var forge_run: Float? = null
  var ran_forge = false
  if forge.binary == null {
    status = CompileFailed
    error = measure.last_line(forge.error)
    eprint f"--- {name}: forge compile failed:\n{forge.error}"
  } else {
    let ours = best_run(fp"{out_dir}/{name}.forge", parsed.runs)?
    forge_run = ours.seconds
    ran_forge = true
    if ours.seconds == null {
      status = Crashed
      error = ours.output
    } else if ours.output != reference.output {
      status = Mismatched
      error = f"llvm={json.encode(head(reference.output, 200))?} forge={json.encode(head(ours.output, 200))?}"
    }
  }
  rows += [Row(
    name: name,
    status: status,
    error: error,
    llvm_compile: llvm.seconds,
    llvm_run: reference.seconds,
    forge_compile: forge.seconds,
    forge_run: forge_run,
    ran_forge: ran_forge,
  )]
  let extra = if error == "" { "" } else { f" ({head(error, 160)})" }
  eprint f"{name:>14}: {status}{extra}"
}

print ""
print "| program | status | compile LLVM | compile Forge | speedup | run LLVM | run Forge | Forge/LLVM |"
print "|---|---|---:|---:|---:|---:|---:|---:|"
for row in rows {
  guard let llvm_run = row.llvm_run else {
    eprint f"{row.name}: the LLVM binary did not run"
    exit 1
  }
  var ratio = "-"
  var shown = "None"
  if row.forge_run != null {
    let ours = row.forge_run
    shown = f"{ours.format(3)}s"
    if ours != 0.0 and llvm_run != 0.0 {
      ratio = f"{(ours / llvm_run).format(2)}x"
    }
  }
  let speedup = if row.status == Passed { f"{(row.llvm_compile / row.forge_compile).format(2)}x" } else { "-" }
  print f"| {row.name} | {row.status} | {row.llvm_compile.format(2)}s | {row.forge_compile.format(2)}s | {speedup} | {llvm_run.format(3)}s | {shown} | {ratio} |"
}
if parsed.json != "" {
  fp"{parsed.json}".write(json.encode([as_json(row) for row in rows], pretty: true)?)?
}
