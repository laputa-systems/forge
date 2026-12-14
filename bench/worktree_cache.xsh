##! Measure two Forge builds against two locked checkouts of the same package.
##!
##! Pass the directories containing each forge binary and its matching plugin.
##! The words after `--` are a Cargo build or bench command, e.g.
##!     -- build --release --target aarch64-apple-darwin
##! Results are JSON lines. The optional network counts cover Cargo HTTP
##! diagnostics visible on stderr. A private registry's access log also sees
##! requests from subprocesses whose stderr a driver captures.
##! Pass --clone to also measure an independent third checkout with an empty
##! target and the populated shared store. The benchmark creates temporary
##! Cargo home, Forge store and target directories below --work.

use measure
use options

const COMMAND_HELP = "The words after -- are the Cargo command to measure, for example: -- build --release"
const PLACED = ["--target-dir", "--artifact-dir", "--out-dir", "--manifest-path"]

type Options = {
  before: Str,
  after: Str,
  first: Str,
  second: Str,
  work: Str,
  clone: Str,
  runs: Int,
  verify: Bool,
  network: Bool,
  precreate_seed_target: Bool,
}

type Forge = {label: Str, forge: Path, backend: Path}

type Phase = {name: Str, checkout: Path, target: Str}

type Plan = {work: Path, checkouts: List[Path], command: List[Str], network: Bool, precreate: Bool}

proc forge_in(label: Str, directory: Str) -> Result[Forge] {
  let resolved = fp"{directory}".resolve()?
  let extension = if system.uname()?.sysname == "Darwin" { "dylib" } else { "so" }
  Forge(label: label, forge: fp"{resolved}/forge", backend: fp"{resolved}/librustc_codegen_forge.{extension}")
}

proc files_below(root: Path) -> Result[List[Path]] {
  if !root.exists()? {
    return []
  }
  [entry.path for entry in fs.walk(root, gitignore: false, hidden: true)? if entry.kind == "file"]
}

proc total_bytes(files: List[Path]) -> Result[Int] {
  var total = 0
  for file in files {
    total += file.metadata()?.size
  }
  total
}

## The programs Cargo left in the release directories of `target`.
proc release_programs(target: Path) -> Result[List[Path]] {
  var profiles = [fp"{target}/release"]
  for entry in fs.children(target, ordered: true)? {
    if entry.kind == "dir" {
      profiles += [fp"{entry.path}/release"]
    }
  }
  var programs: List[Path] = []
  for profile in profiles {
    if !profile.exists()? {
      continue
    }
    for entry in fs.children(profile, ordered: true)? {
      if entry.kind == "file" and entry.executable and "." not in entry.name {
        programs += [entry.path]
      }
    }
  }
  programs
}

## Runs every phase with one Forge and returns the digests of each phase's executables.
proc measure_variant(plan: Plan, variant: Forge, round: Int) -> Result[Map[Map[Str]]] {
  let cargo = fp"{plan.work}/cargo"
  let store = fp"{plan.work}/store"
  var environment: Map[Str] = {
    CARGO_HOME: cargo.display(),
    FORGE_STORE: store.display(),
    FORGE_BACKEND: variant.backend.display(),
    FORGE_HOME: f"{plan.work}/forge-home",
    CCACHE_DIR: f"{plan.work}/ccache",
  }
  if plan.network {
    environment["CARGO_HTTP_DEBUG"] = "true"
    environment["CARGO_LOG"] = "network=debug"
  }
  var phases = [
    Phase(name: "cold", checkout: plan.checkouts[0], target: "target"),
    Phase(name: "warm", checkout: plan.checkouts[0], target: "target"),
    Phase(name: "second", checkout: plan.checkouts[1], target: "second-target"),
    Phase(name: "noop", checkout: plan.checkouts[1], target: "second-target"),
  ]
  if plan.checkouts.len() == 3 {
    phases += [Phase(name: "clone", checkout: plan.checkouts[2], target: "clone-target")]
  }
  var digests: Map[Map[Str]] = {}
  for phase in phases {
    let target = fp"{plan.work}/{phase.target}"
    if plan.precreate and phase.name in ["cold", "warm"] and !target.exists()? {
      target.mkdir()?
    }
    if phase.name != "cold" {
      environment["CARGO_NET_OFFLINE"] = "true"
    }
    environment["CARGO_TARGET_DIR"] = target.display()
    let argv = [variant.forge.display(), @plan.command]
    let done = measure.measured(argv, cwd: phase.checkout, environment: environment)?
    let log = done.stderr.utf8()?
    if done.code != 0 {
      for line in (done.stdout.utf8()? + log).lines() {
        if "http-debug:" not in line {
          eprint $line
        }
      }
      exit done.code
    }
    let archives = [file for file in files_below(fp"{cargo}/registry/cache")? if file.name().ends_with(".crate")]
    let summaries = rx"(?m)^forge: \d+ units? from the store[^\r\n]*".find(log)
    var programs = release_programs(target)?
    for found in rx"(?m)Executable [^\n]* \([^\n]+\)\r?$".find(log) {
      let named = rx"\(([^\n]+)\)\r?$".captures(found.text)[1]
      programs += [if named.starts_with("/") { fp"{named}" } else { fp"{phase.checkout}/{named}" }]
    }
    var executables: Map[Str] = {}
    for program in programs {
      let prefix = f"{target}/"
      let full = program.display()
      let name = if full.starts_with(prefix) { full.byte_slice(prefix.byte_len()) } else { full }
      executables[name] = hash.sha256(program)?.hex()
    }
    digests[phase.name] = executables
    var row: Map[Any] = {
      run: round,
      variant: variant.label,
      phase: phase.name,
      wall_s: done.wall_s,
      cpu_s: done.cpu_s,
      store_bytes: total_bytes(files_below(store)?)?,
      cargo_bytes: total_bytes(files_below(cargo)?)?,
      archives: archives.len(),
      archive_bytes: total_bytes(archives)?,
      summary: if summaries.is_empty() { "" } else { summaries[summaries.len() - 1].text },
      executables: executables,
    }
    if plan.network {
      let gets = rx"http-debug: > GET [^\r\n]*".find(log)
      var lengths: List[Int] = []
      for found in rx"(?i)http-debug: < content-length: \d+".find(log) {
        lengths += [rx"(\d+)$".captures(found.text)[1].parse_int()?]
      }
      var content = 0
      for length in lengths {
        content += length
      }
      row["http_gets"] = gets.len()
      row["http2_gets"] = [get for get in gets if "HTTP/2" in get.text].len()
      row["content_lengths"] = lengths.len()
      row["response_content_bytes"] = content
    }
    print (json.encode(row)?)
    if phase.name == "cold" {
      target.remove()?
      store.remove()?
      fp"{plan.work}/forge-home".remove()?
      fp"{plan.work}/ccache".remove()?
    }
  }
  digests
}

pure usage_error(message: Str) -> Str {
  f"bench/worktree_cache.xsh: {message}"
}

var split = args.len()
for index in range(args.len()) {
  if args[index] == "--" {
    split = index
    break
  }
}
if "--help" in args[..split] or "-h" in args[..split] {
  print $COMMAND_HELP
}
let parsed = options.parse(
  args[..split],
  {
    before: {form: "--before DIR", required: true, help: "required: the baseline forge and its plugin"},
    after: {form: "--after DIR", required: true, help: "required: the changed forge and its plugin"},
    first: {form: "--first DIR", required: true, help: "required: the first checkout"},
    second: {form: "--second DIR", required: true, help: "required: a second checkout of the same package"},
    work: {form: "--work DIR", required: true, help: "required: where the temporary stores and targets go"},
    clone: {form: "--clone DIR", default: "", help: "independent third checkout for a fresh-target build"},
    runs: {form: "--runs RUNS", default: 3, help: "rounds of both variants (default 3)"},
    verify: {form: "--verify", default: false, help: "require matching executable hashes per checkout and phase"},
    network: {form: "--network", default: false, help: "count HTTP GETs and reported response content lengths"},
    precreate_seed_target: {form: "--precreate-seed-target", default: false, help: "create the empty first-checkout target before starting Cargo"},
  },
  "bench/worktree_cache.xsh",
)?.require(Options)?
var command = if split < args.len() { args[split + 1..] } else { [] }
if command.is_empty() or command[0] not in ["build", "bench"] or parsed.runs < 1 {
  eprint (usage_error("supply a build or bench command after -- and a positive run count"))
  exit 2
}
if "--" in command or [word for word in command if word.split("=")[0] in PLACED].len() > 0 {
  eprint (usage_error("the benchmark selects both the checkout and output directories"))
  exit 2
}
if "--locked" not in command {
  command += ["--locked"]
}
var checkouts = [fp"{parsed.first}".resolve()?, fp"{parsed.second}".resolve()?]
if parsed.clone != "" {
  checkouts += [fp"{parsed.clone}".resolve()?]
}
let names = [checkout.display() for checkout in checkouts]
var distinct = true
for index in range(names.len()) {
  if names[index] in names[..index] or !fp"{names[index]}/Cargo.toml".exists()? {
    distinct = false
  }
}
if !distinct {
  eprint (usage_error("supply distinct package or workspace directories"))
  exit 2
}
let variants = [forge_in("before", parsed.before)?, forge_in("after", parsed.after)?]
for variant in variants {
  if !variant.forge.exists()? or !variant.backend.exists()? {
    eprint (usage_error("each Forge directory must contain the executable and its backend"))
    exit 2
  }
}
fp"{parsed.work}".mkdir(parents: true)?
# Both variants reuse the same absolute paths below this newly made directory.
let root = fp"{fp"{parsed.work}".resolve()?}/forge-cache-{time.now()}"
root.mkdir()?
defer {
  root.remove()?
}
let plan = Plan(
  work: fp"{root}/run",
  checkouts: checkouts,
  command: command,
  network: parsed.network,
  precreate: parsed.precreate_seed_target,
)
for round in range(parsed.runs) {
  var reference: Map[Map[Str]] = {}
  let order = if round % 2 == 0 { variants } else { [variants[1], variants[0]] }
  for variant in order {
    plan.work.mkdir()?
    let digests = measure_variant(plan, variant, round + 1)?
    if parsed.verify {
      for {key, value} in digests {
        if value.is_empty() {
          eprint (usage_error(f"no release executable to verify in {key}"))
          exit 1
        }
        if key in reference and reference.get(key)? != value {
          eprint (usage_error(f"executable hashes differ in run {round + 1}, {key}"))
          exit 1
        }
      }
      reference = digests
    }
    plan.work.remove()?
  }
}
