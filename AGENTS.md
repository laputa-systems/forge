# Laputa Forge fork

Read the [Forge Fork Charter](docs/charter.md) before design or priority decisions.

Dogfood Forge on fleet Rust workloads, starting with XSH. Prefer narrow
upstreamable fixes with evidence from real workloads.

- Keep Buildlib as the sole publisher and keep the approved rustc pin and
  setup contract. Linux artifacts use fleet-owned musl inputs: the CLI is
  static, the backend is a shared plugin tied to the exact host rustc.
- Keep the current Linux and Apple Silicon macOS support floor. Do not
  restore Windows, Wasm, Android, Intel macOS, other Apple targets, stable
  toolchains, upstream distribution, or the retired Docker/dist/cross/S3
  commands. Keep the XSH ports. No Shopify benchmark, Nix/mise, or branding.
- For compiler changes, require relevant targeted regressions and a real
  no-target-fallback consumer check. Distinguish native platform execution
  from cross-compilation. Keep freestanding x86-64 opt-in and default refusal.
- Forge qualification and integration are on the XSH/Asterinas critical path.
  Close the required native compiler-builtins archive and consumer gates.
  LLVM remains the differential/rollback reference and current default until
  promotion is qualified. Do not repin consumers merely to refresh the fork.

## Releasing

A green `CI` run on a `main` push releases that exact commit as `release-<sha>` through
`.github/workflows/buildlib-release.yml`, even after `main` has moved on. Buildlib's `release-gate`
decides: `.github/workflows/ci.yml` must have passed on the commit and the tag must be free. The builds
take up to two hours, so the workflow runs one release at a time and keeps only the newest waiting run;
a commit superseded while it waits is not released. The Linux archives, their manifests and
`SHA256SUMS` publish first. A later job adds the Darwin archive and manifest and refreshes
`SHA256SUMS` on the same release; until it finishes, the release has no Darwin asset, and a Darwin
failure leaves the Linux release in place. Rerun the failed jobs of that run to add the Darwin archive.
`gh workflow run buildlib-release.yml` on `main` is the exception path for the head of `main` when its
release did not start automatically; it needs the same passing `CI` run and every other run of that commit
passing too. Do not tag releases by hand.

Active work and its status are in the [roadmap](docs/roadmap.md).

For upstream updates use the [forge-rebase skill](.agents/skills/forge-rebase/SKILL.md).
