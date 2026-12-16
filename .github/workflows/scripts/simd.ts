import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { strict as assert } from "node:assert";

export function qualify({core}: {core: {info: (line: string) => void}}) {
  const target = "aarch64-unknown-linux-gnu";
  const release = resolve("producer/target/release");
  const plugin = release + "/librustc_codegen_forge.so";
  const output = (file: string, ...args: string[]) => execFileSync(file, args, {encoding: "utf8"}).trim();
  const version = output("rustc", "-vV");
  core.info(version);
  assert.equal(output("uname", "-m"), "aarch64");
  assert(version.includes("host: " + target));
  assert(version.includes("commit-hash: " + readFileSync("producer/setup/rustc.commit", "utf8").trim()));
  core.info(output("sha256sum", release + "/forge", plugin));
  output("diff", "-qr", "upstream/fearless_simd/src", "play/vendor/fearless-simd/src");
  mkdirSync("trace");
  const failures: unknown[] = [];
  for (const backend of ["llvm", "forge"]) {
    const strict = backend === "forge";
    const env = {
      ...process.env,
      CARGO_TARGET_DIR: resolve("out-" + backend),
      FORGE_HOME: resolve("home"),
      FORGE_BACKEND: plugin,
      FORGE_RUSTC: resolve("producer/.github/workflows/scripts/rustc"),
      FORGE_CARGO: output("rustup", "which", "cargo"),
      REAL_RUSTC: output("rustup", "which", "rustc"),
    };
    const test = (cwd: string, ...args: string[]) => {
      core.info(backend + " " + cwd);
      try {
        execFileSync(strict ? release + "/forge" : "cargo",
          ["test", ...(strict ? ["--no-store", "--no-llvm-fallback"] : []),
           "--locked", "--target", target, ...args], {cwd, env, stdio: "inherit"});
      } catch (error) {
        failures.push(error);
      }
    };
    test("play/vendor/oxideav-h264", "--features", "nightly", "--release", "--lib", "--", "deblock_simd_witness", "luma_and_chroma_match_reference_interpolators");
    test("upstream", "--workspace", "--all-features", "--no-fail-fast");
  }
  const seen = new Set<string>();
  let links = 0;
  for (const file of readdirSync("trace")) {
    const args = readFileSync("trace/" + file, "utf8").split("\n");
    if (!args.includes("--target") || args[args.indexOf("--target")+1] !== target ||
        !args.some(arg => arg.startsWith("--emit=") && arg.slice(7).split(",").includes("link"))) continue;
    const name = args[args.indexOf("--crate-name")+1];
    assert.equal(args[0], "1", name);
    assert(args.includes("-Zcodegen-backend=" + plugin), name);
    seen.add(name);
    links++;
  }
  core.info(links + " strict target link invocations: " + [...seen].sort().join(", "));
  if (failures.length) throw new AggregateError(failures, "Consumer qualification failed");
  for (const name of ["tests", "fearless_simd", "oxideav_h264"]) assert(seen.has(name), name);
}
