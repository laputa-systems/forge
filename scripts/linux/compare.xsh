##! Forge vs LLVM on aarch64 Linux (x86_64 Linux with FORGE_LINUX_ARCH=amd64,
##! emulated: timings are indicative only), from a Mac.
##!
##! Programs are cross-compiled on the host with rustc's LLVM backend and with
##! rustc_codegen_forge (same flags), linked in the Linux container
##! (scripts/linux/cc.sh) and run there. Outputs must be identical; runtimes
##! are the minimum user+system CPU time of N interleaved runs, measured inside
##! the container (native arm64). Compile times are host CPU and wall time of
##! rustc / cargo (the link runs in the container and is not counted in CPU).
##!
##! Single-file programs of a directory:
##!     scripts/xsh/run scripts/linux/compare.xsh [--dir bench/programs] [--runs 5] [--filter nbody]
##! A cargo crate (clean builds, each backend `--builds` times, minimum kept):
##!     scripts/xsh/run scripts/linux/compare.xsh --crate bench/compile/synbench [--run-args FILE...]
##! Arguments that are files are copied where the container sees them.

use measure
use options

type Options = {dir: Str, crate: Str, builds: Int, opt: Str, runs: Int, filter: Str, plugin: Str, run_args: Str}

type Settings = {
  root: Path,
  out: Path,
  tmp: Path,
  target: Str,
  exec: Str,
  linker: Str,
  asset: Path,
  rustc: Str,
  cargo: Str,
}

type Timing = {time: Float?, out: Str, code: Int}

type Pair = {llvm: Timing, forge: Timing, error: Str}

type Compiled = {ok: Bool, cpu: Float, log: Str}

type Row = {name: Str, same: Bool, llvm_run: Float?, forge_run: Float?, llvm_compile: Float, forge_compile: Float, code: Int}

type Built = {binary: Path?, cpu: Float, wall: Float, log: Str}

## Downloads the pinned XSH for the container's platform into the mounted tree.
proc container_runtime(root: Path, triple: Str) -> Result[Path, Error] {
  let rows = [
    line.words()
    for line in fp"{root}/scripts/xsh/xsh-runtime.lock".read_text()?.lines()
    if line.starts_with(f"{triple} ")
  ]
  let row = rows[0]
  let asset = fp"{root}/target-linux/xsh-{row[3]}"
  if !asset.exists() {
    let _ = net.download({url: row[1], dest: asset, fail_status: true, timeout: 120s})?
  }
  asset
}

proc run_pair(settings: Settings, llvm: Path, forge: Path, runs: Int, words: List[Str]) -> Result[Pair] {
  let empty = Timing(time: null, out: "", code: 0)
  let argv = [
    settings.exec,
    "env",
    f"SYNC_XSH_ASSET={settings.asset}",
    "SYNC_XSH_CACHE=/tmp/forge-xsh",
    "sh",
    f"{settings.root}/scripts/xsh/run",
    f"{settings.root}/scripts/linux/timer.xsh",
    f"{runs}",
    "2",
    llvm.display(),
    forge.display(),
    @words,
  ]
  let done = measure.measured(argv)?
  if done.code != 0 {
    return Pair(llvm: empty, forge: empty, error: measure.tail(done.stderr.utf8()?, 1000))
  }
  let timings = json.decode(done.stdout.utf8()?)?.require(List[Timing])?
  Pair(llvm: timings[0], forge: timings[1], error: "")
}

## The bytes a timed binary printed, as text when they are UTF-8.
proc shown(encoded: Str) -> Result[Str] {
  let data = encoded.base64_decode()?
  match data.utf8() {
    Ok(text) => text
    Err(_) => f"<{data.len()} bytes that are not UTF-8>"
  }
}

proc compile_program(settings: Settings, src: Path, out: Path, opt: Str, plugin: Str) -> Result[Compiled] {
  var argv = [settings.rustc, "+nightly"]
  if plugin != "" {
    argv += [f"-Zcodegen-backend={plugin}"]
  }
  argv += [
    "--edition=2021",
    f"-Copt-level={opt}",
    "-Cpanic=abort",
    "-Cdebuginfo=0",
    "--target",
    settings.target,
    "-C",
    f"linker={settings.linker}",
    src.display(),
    "-o",
    out.display(),
  ]
  let done = measure.measured(argv, environment: {TMPDIR: settings.tmp.display()})?
  let log = if done.stderr.is_empty() { done.stdout.utf8()? } else { done.stderr.utf8()? }
  Compiled(ok: done.code == 0, cpu: done.cpu_s, log: measure.tail(log, 3000))
}

pure seconds_text(value: Float?) -> Str {
  if value == null { "-" } else { value.format(3) }
}

proc programs(settings: Settings, options: Options) -> Result[Int] {
  var rows: List[Row] = []
  var bad = 0
  for src in fp"{options.dir}".glob("*.rs")? {
    let name = src.name().byte_slice(0, length: src.name().byte_len() - 3)
    if options.filter != "" and options.filter not in name {
      continue
    }
    let llvm = fp"{settings.out}/{name}.llvm"
    let forge = fp"{settings.out}/{name}.forge"
    let reference = compile_program(settings, src, llvm, options.opt, "")?
    if !reference.ok {
      eprint f"{name}: LLVM compile failed\n{reference.log}"
      continue
    }
    let ours = compile_program(settings, src, forge, options.opt, options.plugin)?
    if !ours.ok {
      eprint f"{name}: FORGE COMPILE FAILED\n{ours.log}"
      bad += 1
      continue
    }
    let pair = run_pair(settings, llvm, forge, options.runs, [])?
    if pair.error != "" {
      eprint f"{name}: run failed: {pair.error}"
      bad += 1
      continue
    }
    let same = pair.llvm.out == pair.forge.out and pair.llvm.code == pair.forge.code
    if !same {
      bad += 1
      fp"{settings.out}/{name}.llvm.txt".write(pair.llvm.out.base64_decode()?)?
      fp"{settings.out}/{name}.forge.txt".write(pair.forge.out.base64_decode()?)?
    }
    rows += [Row(
      name: name,
      same: same,
      llvm_run: pair.llvm.time,
      forge_run: pair.forge.time,
      llvm_compile: reference.cpu,
      forge_compile: ours.cpu,
      code: pair.forge.code,
    )]
  }

  print f"{"program":<16} {"output":<9} {"llvm s":>8} {"forge s":>8} {"forge/llvm":>10}   {"compile llvm":>12} {"forge":>7}"
  var logs = 0.0
  var compared = 0
  var llvm_total = 0.0
  var forge_total = 0.0
  for row in rows {
    let llvm_run = row.llvm_run
    let forge_run = row.forge_run
    var ratio: Float? = null
    if llvm_run != null and forge_run != null and llvm_run > 0.005 {
      ratio = forge_run / llvm_run
    }
    var ratio_text = "nan"
    if ratio != null {
      ratio_text = ratio.format(3)
      if row.same {
        logs += ratio.ln()
        compared += 1
      }
    }
    let status = if row.same { "same" } else { f"DIFF({row.code})" }
    print f"{row.name:<16} {status:<9} {seconds_text(llvm_run):>8} {seconds_text(forge_run):>8} {ratio_text:>10}   {row.llvm_compile.format(2):>12} {row.forge_compile.format(2):>7}"
    llvm_total += row.llvm_compile
    forge_total += row.forge_compile
  }
  if compared > 0 {
    let mean = (logs / compared.float()).exp()
    print f"runtime geomean forge/llvm: {mean.format(3)} over {compared} programs (min of {options.runs} runs)"
  }
  if !rows.is_empty() {
    print f"compile CPU: llvm {llvm_total.format(2)}s, forge {forge_total.format(2)}s ({(llvm_total / forge_total).format(2)}x less with forge)"
  }
  bad
}

proc build_crate(settings: Settings, source: Path, plugin: Str, target_dir: Path) -> Result[Built] {
  target_dir.remove()?
  let linker_name = f"CARGO_TARGET_{settings.target.upper().replace("-", with: "_")}_LINKER"
  var environment: Map[Str] = {TMPDIR: settings.tmp.display()}
  environment[linker_name] = settings.linker
  var unset: List[Str] = ["RUSTFLAGS"]
  if plugin != "" {
    environment["RUSTFLAGS"] = f"-Zcodegen-backend={plugin}"
    unset = []
  }
  var words: List[Str] = []
  for variable in unset {
    words += ["-u", variable]
  }
  for {key, value} in environment {
    words += [f"{key}={value}"]
  }
  let cargo = settings.cargo
  cd (source) {
    run env @words $cargo +nightly fetch -q
  }?
  let argv = [
    cargo,
    "+nightly",
    "build",
    "-q",
    "--release",
    "--target",
    settings.target,
    "--target-dir",
    target_dir.display(),
  ]
  let done = measure.measured(argv, cwd: source, environment: environment, unset: unset)?
  if done.code != 0 {
    return Built(binary: null, cpu: done.cpu_s, wall: done.wall_s, log: measure.tail(done.stderr.utf8()?, 6000))
  }
  Built(binary: fp"{target_dir}/{settings.target}/release/{source.name()}", cpu: done.cpu_s, wall: done.wall_s, log: "")
}

pure head(text: Str, count: Int) -> Str {
  if text.count_chars() > count { text[..count] } else { text }
}

proc compare_crate(settings: Settings, options: Options, words: List[Str]) -> Result[Int] {
  let source = fp"{options.crate}".resolve()?
  let name = source.name()
  var best: Map[Built] = {}
  for _ in range(options.builds) {
    for backend in ["llvm", "forge"] {
      let plugin = if backend == "forge" { options.plugin } else { "" }
      let built = build_crate(settings, source, plugin, fp"{settings.out}/{name}-{backend}")?
      if built.binary == null {
        eprint f"{name}: {backend} build failed\n{built.log}"
        return 1
      }
      var kept: Built = built
      if backend in best {
        let earlier = best[backend]
        kept = Built(
          binary: earlier.binary,
          cpu: if built.cpu < earlier.cpu { built.cpu } else { earlier.cpu },
          wall: if built.wall < earlier.wall { built.wall } else { earlier.wall },
          log: "",
        )
      }
      best[backend] = kept
    }
  }
  var program_args: List[Str] = []
  for word in words {
    let file = fp"{word}"
    var passed = word
    if file.is_file()? and !file.resolve()?.display().starts_with(f"{settings.root}/") {
      let copy = fp"{settings.out}/{file.name()}"
      let _ = fs.copy_file(file, copy, overwrite: true)?
      passed = copy.display()
    }
    program_args += [passed]
  }
  let llvm = best["llvm"]
  let forge = best["forge"]
  let llvm_binary = llvm.binary
  let forge_binary = forge.binary
  if llvm_binary == null or forge_binary == null {
    return 1
  }
  let pair = run_pair(settings, llvm_binary, forge_binary, options.runs, program_args)?
  if pair.error != "" {
    eprint f"{name}: run failed: {pair.error}"
    return 1
  }
  let same = pair.llvm.out == pair.forge.out and pair.llvm.code == pair.forge.code
  let verdict = if same { "same" } else { "DIFFERENT" }
  print f"{name}: output {verdict}: {head(shown(pair.forge.out)?.trim(), 200)}"
  if !same {
    print f"  llvm: {head(shown(pair.llvm.out)?.trim(), 200)}"
  }
  print f"  compile (min of {options.builds} clean builds): llvm {llvm.cpu.format(2)}s CPU / {llvm.wall.format(2)}s wall, forge {forge.cpu.format(2)}s CPU / {forge.wall.format(2)}s wall -> {(llvm.cpu / forge.cpu).format(2)}x less CPU, {(llvm.wall / forge.wall).format(2)}x wall"
  let llvm_time = pair.llvm.time
  let forge_time = pair.forge.time
  if llvm_time != null and forge_time != null and llvm_time != 0.0 and forge_time != 0.0 {
    print f"  runtime (min of {options.runs} runs): llvm {llvm_time.format(3)}s, forge {forge_time.format(3)}s -> forge is {(llvm_time / forge_time).format(2)}x faster"
  }
  if same { 0 } else { 1 }
}

let run_args = options.take_variadic(args, "--run-args")
let script = process.script_path()?.resolve()?
let here = script.parent()
let root = here.parent().parent()
let parsed = options.parse(
  run_args.rest,
  {
    dir: {form: "--dir DIR", default: f"{root}/bench/programs", help: "directory of single-file programs"},
    crate: {form: "--crate CRATE", default: "", help: "cargo crate directory (instead of --dir)"},
    builds: {form: "--builds BUILDS", default: 1},
    opt: {form: "--opt OPT", default: "3"},
    runs: {form: "--runs RUNS", default: 5},
    filter: {form: "--filter FILTER", default: ""},
    plugin: {form: "--plugin PLUGIN", default: f"{root}/target-plugin/release/librustc_codegen_forge.dylib"},
    run_args: {form: "--run-args ARGS", default: "", help: "arguments for the built binary: every word up to the next option"},
  },
  "scripts/linux/compare.xsh",
)?.require(Options)?

let amd64 = env.get_or("FORGE_LINUX_ARCH", "")? == "amd64"
let arch = if amd64 { "x86_64" } else { "aarch64" }
let container = f"{here}/container.sh"
let started = run.capture --text $container up
if !started.status.ok {
  eprint f"scripts/linux/container.sh up failed:\n{started.stderr}"
  exit 1
}
let out = fp"{root}/target-linux/{if amd64 { "compare-amd64" } else { "compare" }}"
out.mkdir(parents: true)?
let tmp = fp"{root}/target-linux/tmp"
tmp.mkdir(parents: true)?
let home = env.get("HOME")?
let settings = Settings(
  root: root,
  out: out,
  tmp: tmp,
  target: f"{arch}-unknown-linux-gnu",
  exec: f"{here}/exec.sh",
  linker: f"{here}/cc.sh",
  asset: container_runtime(root, f"{arch}-unknown-linux-musl")?,
  rustc: f"{home}/.cargo/bin/rustc",
  cargo: f"{home}/.cargo/bin/cargo",
)
let failures = if parsed.crate != "" {
  compare_crate(settings, parsed, run_args.values)?
} else {
  programs(settings, parsed)?
}
exit 1 when failures > 0
