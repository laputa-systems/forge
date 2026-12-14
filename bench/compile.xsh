##! Compile-time benchmark on real crates: cargo build with LLVM vs Forge.
##!
##! For each crate directory (default: bench/compile/synbench) and profile
##! (dev, release), does a clean `cargo build --target <host triple>`
##! with each backend and reports wall time and CPU time (user+sys of cargo and
##! every rustc it spawns). Build scripts and proc-macros are host artifacts and
##! are built by LLVM in both cases (RUSTFLAGS only apply to --target crates).
##!
##! Then runs the produced binaries (with `--run-args`) and checks that both
##! print the same output.
##!
##! Usage: bench/compile.xsh [--crate DIR] [--profiles dev,release] [--run-args ...]

use measure
use options

type Options = {crate: Str, profiles: Str, plugin: Str, run_args: Str}
type Toolchain = {channel: Str}
type ToolchainFile = {toolchain: Toolchain}

type Built = {backend: Str, wall: Float, cpu: Float, run_cpu: Float?, output: Str}

type Ran = {seconds: Float?, output: Str}

proc run_bin(binary: Path, words: List[Str], runs: Int) -> Result[Ran] {
  var best: Float? = null
  var output = ""
  for _ in range(runs) {
    let argv = [binary.display(), @words]
    let done = measure.measured(argv)?
    if done.code != 0 {
      return Ran(seconds: null, output: f"exit {done.code}: {measure.tail(done.stderr.utf8()?, 300)}")
    }
    best = if best == null { done.cpu_s } else if done.cpu_s < best { done.cpu_s } else { best }
    output = done.stdout.utf8()?
  }
  Ran(seconds: best, output: output)
}

pure ratio_text(value: Float?) -> Str {
  if value == null { "-" } else { f"{value.format(3)}s" }
}

let run_args = options.take_variadic(args, "--run-args")
let script = process.script_path()?.resolve()?
let root = script.parent().parent()
let toolchain = toml.read(fp"{root}/rust-toolchain.toml")?.require(ToolchainFile)?.toolchain.channel
let host = measure.measured([f"{env.get("HOME")?}/.cargo/bin/rustc", f"+{toolchain}", "--print", "host-tuple"])?
if host.code != 0 {
  eprint (f"rustc +{toolchain} --print host-tuple failed:\n{host.stderr.utf8()?}")
  exit 1
}
let target = host.stdout.utf8()?.trim()
let plugin_file = if "apple-darwin" in target { "librustc_codegen_forge.dylib" } else { "librustc_codegen_forge.so" }
let parsed = options.parse(
  run_args.rest,
  {
    crate: {form: "--crate CRATE", default: f"{root}/bench/compile/synbench"},
    profiles: {form: "--profiles PROFILES", default: "dev,release"},
    plugin: {form: "--plugin PLUGIN", default: f"{root}/target-plugin/release/{plugin_file}"},
    run_args: {form: "--run-args ARGS", default: "", help: "arguments for the built binary: every word up to the next option"},
  },
  "bench/compile.xsh",
)?.require(Options)?
let cargo = f"{env.get("HOME")?}/.cargo/bin/cargo"
let source = fp"{parsed.crate}".resolve()?
let name = source.name()
let out_root = fp"{root}/bench/out/compile"

print "| crate | profile | backend | wall | CPU | run CPU | output |"
print "|---|---|---|---:|---:|---:|---|"
for profile in parsed.profiles.split(",") {
  var results: List[Built] = []
  for backend in ["llvm", "forge"] {
    let target_dir = fp"{out_root}/{name}-{backend}"
    target_dir.remove()?
    var environment: Map[Str] = {}
    if backend == "forge" {
      environment["RUSTFLAGS"] = f"-Zcodegen-backend={parsed.plugin}"
    }
    var argv = [cargo, f"+{toolchain}", "build", "-q", "--target", target, "--target-dir", target_dir.display()]
    if profile == "release" {
      argv += ["--release"]
    }
    let unset = if backend == "forge" { [] } else { ["RUSTFLAGS"] }
    let prepare = if backend == "forge" { [f"RUSTFLAGS=-Zcodegen-backend={parsed.plugin}"] } else { ["-u", "RUSTFLAGS"] }
    cd (source) {
      run env @prepare $cargo f"+{toolchain}" fetch -q
    }?
    let done = measure.measured(argv, cwd: source, environment: environment, unset: unset)?
    if done.code != 0 {
      let error = done.stderr.utf8()?
      let reason = if error.trim() == "" { "" } else { measure.last_line(measure.tail(error, 4000)) }
      print f"| {name} | {profile} | {backend} | FAILED ({done.wall_s.format(1)}s) | | | {reason} |"
      continue
    }
    let sub = if profile == "dev" { "debug" } else { "release" }
    var ran = Ran(seconds: null, output: "")
    if run_args.present {
      ran = run_bin(fp"{target_dir}/{target}/{sub}/{name}", run_args.values, 3)?
    }
    results += [Built(backend: backend, wall: done.wall_s, cpu: done.cpu_s, run_cpu: ran.seconds, output: ran.output)]
  }
  let llvm = [built for built in results if built.backend == "llvm"]
  let forge = [built for built in results if built.backend == "forge"]
  for built in results {
    let same = if !run_args.present {
      "-"
    } else if !llvm.is_empty() and built.output == llvm[0].output {
      "same"
    } else {
      "DIFFERENT"
    }
    print f"| {name} | {profile} | {built.backend} | {built.wall.format(2)}s | {built.cpu.format(2)}s | {ratio_text(built.run_cpu)} | {same} |"
  }
  if !llvm.is_empty() and !forge.is_empty() {
    let reference = llvm[0]
    let ours = forge[0]
    var runtime = 0.0
    let ours_run = ours.run_cpu
    let reference_run = reference.run_cpu
    if ours_run != null and reference_run != null and ours_run != 0.0 and reference_run != 0.0 {
      runtime = ours_run / reference_run
    }
    print f"| | {profile} | **speedup** | **{(reference.wall / ours.wall).format(2)}x** | **{(reference.cpu / ours.cpu).format(2)}x** | {runtime.format(2)}x runtime | |"
  }
}
