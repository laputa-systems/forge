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
`.github/workflows/buildlib-release.yml`, even after `main` has moved on. CI builds the two Linux
archives for every commit it tests (`archive` jobs, `scripts/release/buildlib.sh` in the pinned Alpine
image) and keeps them as artifacts of a push run; the release does not rebuild them. Buildlib's
`release-gate` decides: `.github/workflows/ci.yml` must have passed on the commit and the tag must be
free. The release then takes the archives of that green run, checks each manifest against its archive,
the commit and the files inside (`scripts/release/verify-archives.sh`), and publishes the Linux archives,
their manifests and `SHA256SUMS` within about a minute. Only the Darwin archive is built at release time,
after the Linux release, on one macOS runner at a time with only the newest waiting build kept. It adds
the Darwin archive and manifest and refreshes `SHA256SUMS` on the same release; until it finishes, or if
it is superseded or fails, the release has no Darwin asset and the Linux release stays. Rerun the failed
jobs of that run to add the Darwin archive. Archive artifacts expire after 14 days; a release after that
needs the CI run's `archive` jobs rerun first. `gh workflow run buildlib-release.yml` on `main` is the
exception path for the head of `main` when its release did not start automatically; it needs the same
passing `CI` run and every other run of that commit passing too. Do not tag releases by hand.

CI runs on every change, and its `changes` job maps the paths a change touches to job groups from the
one table `scripts/ci/changed-paths.txt` (Buildlib's `ci-filter` action, `mode: changes`). A change that touches only prose, such as
`TODO.md`, `docs/*.md` or `.agents/**`, runs no build, test or archive job and passes `CI result`, so it
releases nothing (the release finds no archives in the run and stops); the next change to code releases.
Workflows, the table, scripts, manifests, the lockfile and the pins run everything, and so does a path
no rule names. A push to `main` is filtered only when its first parent is the event's `before` commit and
that commit's push run of CI passed, so a filtered push cannot turn a red `main` green; any other push runs
everything. Dispatching a release for a head commit whose run was filtered fails the gate for want of archives.

A push whose exact tree already passed in its pull request skips the `unit`, `lint`, `backend-scripts` and
`backend-lto` jobs (Buildlib's `ci-reuse` action). `CI result` names the run it relies on and checks that run's
receipts for those jobs beside its own. The other jobs run again, because `smoke` resolves unlocked crates and
takes the artifacts of `backend-cli` and `backend-1109`, `musl-host` uses an unpinned image and packages, and the
release takes the push run's archives. A merge that is not a merge commit, a base that moved after the pull request
run, or a record older than 3 days runs everything.

CI's `CI result` job is the one to require: it fails on any failed or cancelled job of the checks, on a
skipped one unless the filter skipped them, and, when they ran, unless the receipts of both Linux targets
hold every check of `scripts/ci/checks.txt` exactly once. A new check goes into that file and runs through `scripts/ci/check.sh`. The `archive`
jobs are not among its needs, so the result is ready when the checks are; the run, which the release
waits for, completes when the archives do, and a failed archive job fails the run and so the release.
`scripts/ci/test-scripts.sh` tests these scripts and the release promotion offline.

Active work and its status are in the [roadmap](docs/roadmap.md).

For upstream updates use the [forge-rebase skill](.agents/skills/forge-rebase/SKILL.md).
