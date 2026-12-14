##! `forge build` vs `cargo build`: cold builds, a second project sharing
##! dependencies, no-op rebuilds and disk use.
##!
##! Every timing is `/usr/bin/time -p` (wall, and user+sys CPU of cargo and all
##! the rustc processes), the minimum of N interleaved runs.
##!
##! Usage: bench/forge_cargo.xsh --forge PATH/forge --plugin PATH/librustc_codegen_forge.dylib
##!                             [--work DIR] [--runs 3]

use measure
use options

const UNSET = ["RUSTFLAGS", "CARGO_TARGET_DIR", "RUSTC_WRAPPER"]

type Options = {forge: Str, plugin: Str, work: Str, runs: Int}

type Timing = {wall: Float, cpu: Float, log: Str}

type Best = {wall: Float, cpu: Float}

type Cost = {cycles: Int, instructions: Int, output: Str}

type Project = {name: Str, source: Path}

type Variant = {name: Str, flags: List[Str], environment: Map[Str]}

proc timed(command: List[Str], cwd: Path, environment: Map[Str]) -> Result[Timing] {
  let argv = ["/usr/bin/time", "-p", @command]
  let done = measure.measured(argv, cwd: cwd, environment: environment, unset: UNSET)?
  let log = done.stderr.utf8()?
  if done.code != 0 {
    eprint f"{command.join(" ")} failed in {cwd.display()}:\n{measure.tail(log, 3000)}"
    exit 1
  }
  var seconds: Map[Float] = {}
  for line in log.lines() {
    let fields = line.fields()
    if fields.len() == 2 and fields[0] in ["real", "user", "sys"] {
      seconds[fields[0]] = fields[1].parse_float()?
    }
  }
  Timing(wall: seconds.get("real")?, cpu: seconds.get("user")? + seconds.get("sys")?, log: log)
}

pure best(samples: List[Timing]) -> Best {
  var wall = samples[0].wall
  var least_cpu = samples[0].cpu
  for sample in samples {
    if sample.wall < wall {
      wall = sample.wall
    }
    if sample.cpu < least_cpu {
      least_cpu = sample.cpu
    }
  }
  Best(wall: wall, cpu: least_cpu)
}

proc counter(log: Str, label: Str) -> Result[Int] {
  for line in log.lines() {
    let fields = line.fields()
    if fields.len() >= 2 and line.trim().ends_with(label) {
      return fields[0].parse_int()
    }
  }
  fail f"no `{label}` line from /usr/bin/time -l"
}

## Minimum cycles and instructions of `binary` (`/usr/bin/time -l`), and its output.
proc run_cost(binary: Path, words: List[Str]) -> Result[Cost] {
  var cycles = -1
  var instructions = -1
  var output = ""
  for _ in range(7) {
    let argv = ["/usr/bin/time", "-l", binary.display(), @words]
    let done = measure.measured(argv)?
    let log = done.stderr.utf8()?
    if done.code != 0 {
      eprint f"{binary.display()} failed: {measure.tail(log, 500)}"
      exit 1
    }
    let cycle_count = counter(log, "cycles elapsed")?
    let instruction_count = counter(log, "instructions retired")?
    cycles = if cycles < 0 or cycle_count < cycles { cycle_count } else { cycles }
    instructions = if instructions < 0 or instruction_count < instructions { instruction_count } else { instructions }
    output = done.stdout.utf8()?
  }
  Cost(cycles: cycles, instructions: instructions, output: output)
}

proc du_kb(directory: Path) -> Result[Int] {
  let listed = run.capture --text du -sk $directory
  listed.stdout.fields()[0].parse_int()
}

pure fmt(sample: Best) -> Str {
  f"{sample.wall.format(2)} s / {sample.cpu.format(2)} s"
}

pure speedup(base: Best, ours: Best) -> Str {
  f"{(base.wall / ours.wall).format(2)}x / {(base.cpu / ours.cpu).format(2)}x"
}

proc copy_project(project: Project, work: Path, to: Str, cargo: Str) -> Result[Path] {
  let dest = fp"{work}/{to}"
  dest.mkdir()?
  fp"{project.source}/Cargo.toml".copy(to: fp"{dest}/Cargo.toml")?
  let _ = fs.copy_tree(fp"{project.source}/src", fp"{dest}/src", follow_symlinks: true)?
  let lock = fp"{work}/{project.name}.lock"
  if lock.exists()? {
    lock.copy(to: fp"{dest}/Cargo.lock")?
  } else {
    cd (dest) {
      run env -u RUSTFLAGS -u CARGO_TARGET_DIR -u RUSTC_WRAPPER $cargo +nightly fetch -q
    }?
    fp"{dest}/Cargo.lock".copy(to: lock)?
  }
  dest
}

proc synbench_input(crates: Path, big: Path) -> Result[Unit] {
  let sources = [entry.path for entry in fs.walk(crates, gitignore: false, hidden: true)? if entry.path.name().ends_with(".rs")]
  var chunks: List[Str] = []
  for source in sources |> sort-by { .display().replace("/", with: "\t") } {
    let parts = source.read_text()?.split("\n")
    for index in range(parts.len()) {
      let last = index == parts.len() - 1
      if last and parts[index] == "" {
        continue
      }
      let line = if last { parts[index] } else { parts[index] + "\n" }
      let start = line.trim()
      if !start.starts_with("//!") and !start.starts_with("#![") {
        chunks += [line]
      }
    }
  }
  big.write(chunks.join(""))?
}

let script = process.script_path()?.resolve()?
let root = script.parent().parent()
let parsed = options.parse(
  args,
  {
    forge: {form: "--forge FORGE", required: true},
    plugin: {form: "--plugin PLUGIN", required: true},
    work: {form: "--work WORK", default: f"{root}/bench/out/forge-cargo"},
    runs: {form: "--runs RUNS", default: 3},
  },
  "bench/forge_cargo.xsh",
)?.require(Options)?
let cargo = f"{env.get("HOME")?}/.cargo/bin/cargo"
let cargo_build = [cargo, "+nightly", "build", "--release"]
let projects = [
  Project(name: "synbench", source: fp"{root}/bench/compile/synbench"),
  Project(name: "realworld", source: fp"{root}/bench/realworld"),
]

fp"{parsed.work}".mkdir(parents: true)?
let work = fp"{parsed.work}".resolve()?
work.remove()?
work.mkdir(parents: true)?
let cargo_env: Map[Str] = {}
let forge_env: Map[Str] = {FORGE_HOME: f"{work}/home", FORGE_BACKEND: parsed.plugin}
let store = fp"{work}/home/store"
let forge = parsed.forge
let forge_build = [forge, "build", "--release"]
let variants = [
  Variant(name: "forge --llvm", flags: ["--llvm"], environment: forge_env),
  Variant(name: "forge --no-store", flags: ["--no-store"], environment: forge_env),
  Variant(name: "forge, FORGE_THREADS=1", flags: [], environment: {FORGE_HOME: f"{work}/home", FORGE_BACKEND: parsed.plugin, FORGE_THREADS: "1"}),
  Variant(name: "forge", flags: [], environment: forge_env),
]

var rows: List[List[Str]] = []
for project in projects {
  let name = project.name
  let cargo_copy = copy_project(project, work, f"{name}-cargo", cargo)?
  let forge_copy = copy_project(project, work, f"{name}-forge", cargo)?
  var cold_cargo: List[Timing] = []
  var cold: Map[List[Timing]] = {}
  for _ in range(parsed.runs) {
    fp"{cargo_copy}/target".remove()?
    cold_cargo += [timed(cargo_build, cargo_copy, cargo_env)?]
    for variant in variants {
      fp"{forge_copy}/target".remove()?
      store.remove()?
      let sample = timed([@forge_build, @variant.flags], forge_copy, variant.environment)?
      cold[variant.name] = (cold.get(variant.name) ?? []) + [sample]
    }
  }
  let base = best(cold_cargo)
  rows += [[f"{name}, cold, cargo", fmt(base), speedup(base, base)]]
  for key in ["forge", "forge, FORGE_THREADS=1", "forge --no-store", "forge --llvm"] {
    let ours = best(cold.get(key)?)
    rows += [[f"{name}, cold, {key}", fmt(ours), speedup(base, ours)]]
  }

  let noop_cargo = best([timed(cargo_build, cargo_copy, cargo_env)? for _ in range(5)])
  let noop_forge = best([timed(forge_build, forge_copy, forge_env)? for _ in range(5)])
  let floor_wall = if noop_forge.wall > 0.005 { noop_forge.wall } else { 0.005 }
  let floor_cpu = if noop_forge.cpu > 0.005 { noop_forge.cpu } else { 0.005 }
  rows += [[f"{name}, no-op rebuild, cargo", fmt(noop_cargo), ""]]
  rows += [[
    f"{name}, no-op rebuild, forge",
    fmt(noop_forge),
    f"{(noop_cargo.wall / floor_wall).format(1)}x / {(noop_cargo.cpu / floor_cpu).format(1)}x",
  ]]

  var words: List[Str] = []
  if name == "synbench" {
    let big = fp"{work}/input.rs"
    synbench_input(fp"{root}/crates", big)?
    words = [big.display()]
  }
  let reference = run_cost(fp"{cargo_copy}/target/release/{name}", words)?
  let ours = run_cost(fp"{forge_copy}/target/release/{name}", words)?
  let verdict = if reference.output == ours.output and reference.output != "" { "identical" } else { "DIFFERENT" }
  rows += [[f"{name}, program output", verdict, ""]]
  rows += [[
    f"{name}, program run, cargo (LLVM)",
    f"{(reference.cycles.float() / 1000000.0).format(0)} M cycles, {(reference.instructions.float() / 1000000.0).format(0)} M instructions",
    "",
  ]]
  rows += [[
    f"{name}, program run, forge",
    f"{(ours.cycles.float() / 1000000.0).format(0)} M cycles, {(ours.instructions.float() / 1000000.0).format(0)} M instructions",
    f"{(reference.cycles.float() / ours.cycles.float()).format(2)}x cycles, {(reference.instructions.float() / ours.instructions.float()).format(2)}x instructions",
  ]]
}

let realworld = projects[1]
var second_cargo: List[Timing] = []
var second_forge: List[Timing] = []
var hits = ""
for index in range(parsed.runs) {
  let cargo_copy = copy_project(realworld, work, f"second-cargo-{index}", cargo)?
  let forge_copy = copy_project(realworld, work, f"second-forge-{index}", cargo)?
  second_cargo += [timed(cargo_build, cargo_copy, cargo_env)?]
  let sample = timed(forge_build, forge_copy, forge_env)?
  second_forge += [sample]
  let lines = [line for line in sample.log.lines() if line.starts_with("forge: ")]
  hits = lines[lines.len() - 1]
}
let base = best(second_cargo)
let ours = best(second_forge)
rows += [["realworld, second project, cargo", fmt(base), "1.00x / 1.00x"]]
rows += [["realworld, second project, forge", fmt(ours), f"{(base.wall / ours.wall).format(1)}x / {(base.cpu / ours.cpu).format(1)}x"]]

print "| build | wall / CPU | speedup vs cargo (wall / CPU) |"
print "|---|---:|---:|"
for row in rows {
  print f"| {row.join(" | ")} |"
}
print ""
print $hits

let count = parsed.runs + 1
var cargo_kb = du_kb(fp"{work}/realworld-cargo/target")?
var targets = [fp"{work}/realworld-forge/target"]
for index in range(parsed.runs) {
  cargo_kb += du_kb(fp"{work}/second-cargo-{index}/target")?
  targets += [fp"{work}/second-forge-{index}/target"]
}
let target_words = [target.display() for target in targets]
let usage = measure.measured([forge, "du", @target_words], environment: forge_env, unset: UNSET)?
print (usage.stdout.utf8()?)
let status = measure.measured([forge, "store", "status"], environment: forge_env, unset: UNSET)?
print (status.stdout.utf8()?)
var forge_kb = 0
for target in targets {
  forge_kb += du_kb(target)?
}
print f"cargo: {count} target dirs of realworld = {(cargo_kb.float() / 1024.0).format(1)} MB (du)"
print f"forge: {count} target dirs of realworld = {(forge_kb.float() / 1024.0).format(1)} MB apparent (du counts clones twice), store = {(du_kb(store)?.float() / 1024.0).format(1)} MB"
work.remove()?
