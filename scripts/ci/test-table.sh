#!/bin/sh
# Prove the real path table scripts/ci/changed-paths.txt: prose and tickets run nothing; source, the lockfile,
# workflows, the table itself and a path no rule names run everything.
#
#   CI_FILTER=PATH/TO/buildlib/ci-filter/run scripts/ci/test-table.sh
#
# CI_FILTER is buildlib's ci-filter entry, which runs on the same pinned XSH runtime as the action. The scripts
# job takes it from the `entry` output of the action step that locates the filter. Outside CI a missing
# CI_FILTER skips the test, with a notice; in CI it fails.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
table="$root/scripts/ci/changed-paths.txt"

if [ -z "${CI_FILTER:-}" ]; then
  if [ -n "${CI:-}" ]; then
    echo "test-table: CI_FILTER is not set" >&2
    exit 2
  fi
  echo "test-table: skipped; set CI_FILTER to buildlib's ci-filter/run to run it"
  exit 0
fi

failures=0
fail() {
  echo "test-table: $*" >&2
  failures=$((failures + 1))
}

# expect LABEL WANT PATH...: the code group the real table gives a change of exactly these paths.
expect() {
  label=$1
  want=$2
  shift 2
  got=$("$CI_FILTER" paths "$table" "$@") || { fail "$label: the filter failed"; return; }
  first=$(printf '%s\n' "$got" | head -n 1)
  [ "$first" = "code=$want" ] || fail "$label: want code=$want, got $got"
}

expect 'a ticket edit' false work/tickets/ABC-1.json
expect 'a decision edit' false work/decisions/abc-1-choice.json
expect 'agent instructions' false AGENTS.md
expect 'the architecture and security notes' false ARCHITECTURE.md SECURITY.md
expect 'the readme' false README.md
expect 'the roadmap and charter' false docs/roadmap.md docs/charter.md
expect 'a benchmark note' false bench/frontend-overhead.md
expect 'a crate readme' false crates/forge-opt/README.md
expect 'the setup readme' false setup/README.md
expect 'an agent skill' false .agents/skills/forge-rebase/SKILL.md
expect 'several prose files' false work/tickets/ABC-1.json docs/roadmap.md README.md
expect 'no paths' false
expect 'a crate source file' true crates/forge-tool/src/wrapper.rs
expect 'a data file a crate includes' true crates/rustc_codegen_forge/src/simd/avx512_link_names.txt
expect 'a crate test' true crates/forge-tool/tests/audit_deps.rs
expect 'an end-to-end test script' true tests/run_forge_lazy_libs.sh
expect 'a benchmark program' true bench/programs/sieve.rs
expect 'the lockfile' true Cargo.lock
expect 'the root manifest' true Cargo.toml
expect 'a crate manifest' true crates/forge-tool/Cargo.toml
expect 'the toolchain pin' true rust-toolchain.toml
expect 'the source pins' true sources.lock.json
expect 'the setup action' true setup/run
expect 'the rustc commit pin' true setup/rustc.commit
expect 'a license the archives ship' true LICENSE-MIT
expect 'the ci workflow' true .github/workflows/ci.yml
expect 'the release workflow' true .github/workflows/buildlib-release.yml
expect 'the tool lock' true .github/tools.lock.json
expect 'a composite action' true .github/actions/receipt/action.yml
expect 'the filter table' true scripts/ci/changed-paths.txt
expect 'a CI script' true scripts/ci/check.sh
expect 'the check list' true scripts/ci/checks.txt
expect 'a release script' true scripts/release/buildlib.sh
expect 'a path no rule names' true brand-new-file.xyz
expect 'prose with one source file' true work/tickets/ABC-1.json crates/forge-tool/src/wrapper.rs
expect 'a path with a space' true 'tests/a dir/sp ace.sh'

[ "$failures" -eq 0 ] || exit 1
echo 'test-table: ok'
