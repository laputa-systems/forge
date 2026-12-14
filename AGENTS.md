# Laputa Forge fork

This fork exists to dogfood Forge on the fleet's Rust workloads, starting with
XSH, and to supply a reproducible fleet-owned compiler backend. Keep changes
small and upstreamable where practical. Workload evidence beats synthetic wins.

- **Toolchain:** keep the fleet release/setup on its approved exact rustc pin
  (currently nightly-2026-11-09, musl rustc commit in `setup/rustc.commit`).
  Upstream's development pin may differ; advancing it does not advance the
  fleet pin. Build and run the plugin against the exact host rustc variant.
- **Distribution:** keep the Buildlib lock, reusable setup action, release
  asset layout and per-platform digests. The Linux release lane uses owned
  musl inputs; do not substitute upstream or glibc payloads. Keep released
  CLI static-musl checks separate from the backend's intentional shared
  plugin ABI. Don't repin downstream projects during a fork refresh.
- **Qualification:** smoke a real no-fallback build on the pinned toolchain
  and preserve the freestanding x86-64 opt-in/default-refusal controls. Record
  native x86-64, arm64 and supported macOS evidence separately; don't count
  cross-compilation as native runtime qualification.
- **Asterinas:** LLVM remains its reference and default. The Forge opt-in is
  compiler dogfood. Exhaustive native compiler-builtins archive work is
  parked at [the verified review checkpoint](https://github.com/laputa-systems/forge/commit/0feb2d653ea9dd4a120f48ec6eecec519dd8ea10).
  Do not make it a prerequisite for Laputa, XSH or Crabc integration.
- **Trimmings:** omit the Shopify storefront benchmark, its dispatch job,
  harness hooks and benchmark-specific fixtures, Nix/mise and upstream
  installers, branding assets, and upstream stable/nightly release automation.
  Only Buildlib publishes fleet artifacts. Run the broad upstream rustc suite
  on demand, not on a fork cron. Keep generic Wasm, ABI and
  optimizer correctness tests and fixes, even if an upstream benchmark
  motivated them. Record new trimmings here once justified; don't strip
  upstream product code or tests just because it isn't a current fleet use case.

For upstream updates use the [forge-rebase skill](.agents/skills/forge-rebase/SKILL.md).
