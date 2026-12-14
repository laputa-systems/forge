##! Compare a reused local library with a clean build at the same checkout.
##!
##! Usage: tests/forge_library_cache.xsh FORGE TARGET

use measure

const REUSED = "reused optimized library IR"
const MANIFEST = "[package]\nname=\"local\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[workspace]\n"
const CODE = "#[no_mangle] #[inline(never)] pub extern \"C\" fn answer(x: u32) -> u32 { x + 1 }"

type Cache = {forge: Str, triple: Str, root: Path}

## Builds `project` with the store at `store`, expects `hits` reused libraries, and returns the
## digests of the library's LTO sidecar, rlib and rmeta.
proc build(cache: Cache, project: Path, store: Path, hits: Int) -> Result[List[Str]] {
  let target = fp"{cache.root}/target"
  target.remove()?
  let environment: Map[Str] = {
    CARGO_HOME: f"{cache.root}/cargo",
    FORGE_HOME: f"{cache.root}/home",
    CARGO_TARGET_DIR: target.display(),
    FORGE_TIME: "1",
    FORGE_RELOCATE_WORKSPACE: "0",
    FORGE_STORE: store.display(),
  }
  let argv = [cache.forge, "build", "--release", "--offline", "--target", cache.triple, "-vv"]
  let done = measure.measured(argv, cwd: project, environment: environment)?
  let log = done.stderr.utf8()?
  if done.code != 0 or log.split(REUSED).len() - 1 != hits {
    fail f"expected {hits} reused libraries from a build that succeeds:\n{log}"
  }
  let sidecars = [
    entry.path
    for entry in fs.walk(target, gitignore: false, hidden: true)?
    if entry.path.name().starts_with("liblocal-") and entry.path.name().ends_with(".forge-lto") and "/.forge-ids/" not in entry.path.display()
  ]
  if sidecars.len() != 1 {
    fail f"expected one LTO sidecar, found {sidecars.len()}"
  }
  let sidecar = sidecars[0].display()
  let stem = sidecar.byte_slice(0, length: sidecar.byte_len() - ".forge-lto".byte_len())
  [hash.sha256(fp"{stem}{extension}")?.hex() for extension in [".forge-lto", ".rlib", ".rmeta"]]
}

proc check(cache: Cache) -> Result[Unit] {
  let first = fp"{cache.root}/first"
  fp"{first}/src".mkdir(parents: true)?
  fp"{first}/Cargo.toml".write(MANIFEST)?
  fp"{first}/src/lib.rs".write(CODE)?
  let second = fp"{cache.root}/second-checkout"
  let _ = fs.copy_tree(first, second)?
  let store = fp"{cache.root}/store"
  let _ = build(cache, first, store, 0)?
  let reused = build(cache, second, store, 1)?
  # A whole-unit hit would bypass the backend. An independent store
  # forces rustc to regenerate every output at exactly the same path.
  if reused != build(cache, second, fp"{cache.root}/reference", 0)? {
    fail "the reused library differs from a clean build"
  }
  fp"{second}/src/lib.rs".write(CODE.replace("x + 1", with: "x + 2"))?
  let edited = build(cache, second, store, 0)?
  if edited[0] == reused[0] {
    fail "an edited library kept the old LTO sidecar"
  }
  if edited != build(cache, second, fp"{cache.root}/reference-edited", 0)? {
    fail "the edited library differs from a clean build"
  }
}

if args.len() != 2 {
  eprint "usage: tests/forge_library_cache.xsh FORGE TARGET"
  exit 2
}
let forge = fp"{args[0]}".resolve()?.display()
tempdir directory {
  check(Cache(forge: forge, triple: args[1], root: directory.resolve()?))?
}
