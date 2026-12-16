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

Active work and its status are in the [roadmap](docs/roadmap.md).

For upstream updates use the [forge-rebase skill](.agents/skills/forge-rebase/SKILL.md).
