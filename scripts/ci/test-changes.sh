#!/bin/sh
# Prove the path filter and the way the result job reads it.
#
#   - scripts/ci/changes.sh maps changed paths to job groups from scripts/ci/changed-paths.txt: prose
#     and tickets run nothing, source, the lockfile, workflows and the table itself run everything, and
#     a path no rule names runs everything;
#   - a pull request's merge commit is diffed against the base it was merged into, a push against the
#     tip it replaced when that tip is its parent and its push run passed, any other event or push
#     runs everything, and a move out of a covered path counts;
#   - verify-needs.sh passes skips only when the filter says so, and fails on anything else;
#   - ci.yml's result job waits for every other job but the archives, and each of them gates on the filter.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
changes="$root/scripts/ci/changes.sh"
verify_needs="$root/scripts/ci/verify-needs.sh"
table="$root/scripts/ci/changed-paths.txt"
scratch=${TMPDIR:-/tmp}/forge-test-changes.$$
trap 'rm -rf "$scratch"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir -p "$scratch"

failures=0
fail() {
  echo "test-changes: $*" >&2
  failures=$((failures + 1))
}

# expect LABEL WANT PATH...: the real table's code group for a change of exactly these paths.
expect() {
  label=$1
  want=$2
  shift 2
  got=$(printf '%s\n' "$@" | "$changes" paths "$table")
  [ "$got" = "code=$want" ] || fail "$label: want code=$want, got $got"
}

expect 'a ticket edit' false TODO.md
expect 'agent instructions' false AGENTS.md
expect 'the architecture and security notes' false ARCHITECTURE.md SECURITY.md
expect 'the readme' false README.md
expect 'the roadmap and charter' false docs/roadmap.md docs/charter.md
expect 'a benchmark note' false bench/frontend-overhead.md
expect 'a crate readme' false crates/forge-opt/README.md
expect 'the setup readme' false setup/README.md
expect 'an agent skill' false .agents/skills/forge-rebase/SKILL.md
expect 'several prose files' false TODO.md docs/roadmap.md README.md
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
expect 'the filter script' true scripts/ci/changes.sh
expect 'the check list' true scripts/ci/checks.txt
expect 'a release script' true scripts/release/buildlib.sh
expect 'a path no rule names' true brand-new-file.xyz
expect 'prose with one source file' true TODO.md crates/forge-tool/src/wrapper.rs
expect 'a path with a space' true 'tests/a dir/sp ace.sh'

# A synthetic table: groups apply by list, - touches none, the first match wins, and nothing named is every group.
cat > "$scratch/two.txt" <<'TABLE'
@groups app site
app/* app   # a comment
site/* site
notes/keep.md app,site
notes/* -
TABLE
two() {
  printf '%s\n' "$@" | "$changes" paths "$scratch/two.txt" | tr '\n' ' '
}
# two_is LABEL WANT PATH: the groups the synthetic table touches for PATH.
two_is() {
  got=$(two "$3")
  [ "$got" = "$2" ] || fail "$1: want $2, got $got"
}
two_is 'an app path' 'app=true site=false ' app/a
two_is 'a site path' 'app=false site=true ' site/a
two_is 'a note' 'app=false site=false ' notes/other.md
two_is 'a kept note' 'app=true site=true ' notes/keep.md
two_is 'an unnamed path' 'app=true site=true ' other

# A malformed table stops the job rather than guessing.
printf '@groups a\nx/* b\n' > "$scratch/undeclared.txt"
printf 'x/* a\n' > "$scratch/nogroups.txt"
printf '@groups a\nx/* a extra\n' > "$scratch/extra.txt"
printf '@groups a\nx/*\n' > "$scratch/bare.txt"
for bad in undeclared nogroups extra bare; do
  if out=$(echo x/y | "$changes" paths "$scratch/$bad.txt" 2>&1); then
    fail "the $bad table was accepted: $out"
  fi
done
if out=$("$changes" paths "$scratch/missing.txt" </dev/null 2>&1); then fail "a missing table was accepted: $out"; fi

# Git: a pull request's merge commit against its base, and the fail-closed paths.
repo="$scratch/repo"
mkdir -p "$repo"
git() { command git -C "$repo" -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false "$@"; }
git init -q -b main
mkdir -p "$repo/src" "$repo/docs"
echo 'fn main() {}' > "$repo/src/main.rs"
echo 'notes' > "$repo/TODO.md"
echo 'doc' > "$repo/docs/roadmap.md"
git add -A
git commit -q -m base

# merge_pr BRANCH starts BRANCH from main; land BRANCH then merges it with a merge commit, as GitHub tests a pull request.
merge_pr() {
  git checkout -q main
  git checkout -q -b "$1"
}
land() {
  git checkout -q main
  git merge -q --no-ff -m "merge $1" "$1"
}
ci() {
  (cd "$repo" && PATH="$scratch/bin:$PATH" GITHUB_REPOSITORY=o/r GITHUB_WORKFLOW_REF=o/r/.github/workflows/ci.yml@refs/heads/main \
    GITHUB_EVENT_NAME=${2:-pull_request} CHANGES_BEFORE=${3:-} "$changes" ci "$table" 2>/dev/null | tr '\n' ' ')
}
# A gh that answers the run lookup for $FAKE_GH_SHA with $FAKE_GH_RUNS (the lines the real --jq prints,
# newest run first) and exits $FAKE_GH_EXIT; it checks that the query names the commit and the workflow.
mkdir -p "$scratch/bin"
cat > "$scratch/bin/gh" <<'GH'
#!/bin/sh
[ "${FAKE_GH_EXIT:-0}" -eq 0 ] || exit "$FAKE_GH_EXIT"
case "$2" in *"head_sha=${FAKE_GH_SHA:-}&event=push"*) ;; *) exit 0 ;; esac
case "$4" in *'select(.path == ".github/workflows/ci.yml")'*) ;; *) exit 0 ;; esac
printf '%s\n' "${FAKE_GH_RUNS:-}"
GH
chmod +x "$scratch/bin/gh"
FAKE_GH_EXIT=0
FAKE_GH_RUNS='completed success'
export FAKE_GH_EXIT FAKE_GH_RUNS FAKE_GH_SHA
# runs LABEL WANT [EVENT [BEFORE]]
runs() {
  got=$(ci "$1" "${3:-pull_request}" "${4:-}")
  [ "$got" = "code=$2 " ] || fail "$1: want code=$2, got $got"
}

merge_pr docs-only
echo more >> "$repo/TODO.md"
echo more >> "$repo/docs/roadmap.md"
git commit -q -am 'docs'
land docs-only
runs 'a docs-only pull request' false
FAKE_GH_SHA=$(git rev-parse HEAD^1)
runs 'the same merge as a push with no previous tip' true push
runs 'the same merge pushed onto the tip it replaced' false push "$FAKE_GH_SHA"
second_parent=$(git rev-parse HEAD^2)
runs 'a push whose previous tip is not its parent' true push "$second_parent"
runs 'a force-push' true push 0000000000000000000000000000000000000000
FAKE_GH_RUNS='completed failure'
runs 'a push onto a tip whose run failed' true push "$FAKE_GH_SHA"
FAKE_GH_RUNS='in_progress null'
runs 'a push onto a tip whose run is still going' true push "$FAKE_GH_SHA"
FAKE_GH_RUNS=$(printf 'completed failure\ncompleted success')
runs 'a push onto a tip whose newest run failed after an older one passed' true push "$FAKE_GH_SHA"
FAKE_GH_RUNS=
runs 'a push onto a tip with no run' true push "$FAKE_GH_SHA"
FAKE_GH_RUNS='completed success'
FAKE_GH_EXIT=1
runs 'a push whose run lookup failed' true push "$FAKE_GH_SHA"
FAKE_GH_EXIT=0

git reset -q --hard HEAD^1
merge_pr source
echo more >> "$repo/src/main.rs"
git commit -q -am 'source'
land source
runs 'a source pull request' true
FAKE_GH_SHA=$(git rev-parse HEAD^1)
runs 'a source merge pushed onto the tip it replaced' true push "$FAKE_GH_SHA"

# Base moves on after the branch was cut: only the branch's own change counts.
git reset -q --hard HEAD^1
git checkout -q -b drifted-branch
echo branch >> "$repo/TODO.md"
git commit -q -am 'docs on the branch'
git checkout -q main
echo main >> "$repo/src/main.rs"
git commit -q -am 'source on main after the branch was cut'
git merge -q --no-ff -m 'merge drifted-branch' drifted-branch
runs 'a docs branch cut before the base gained source' false

# A move out of a covered path lists both sides.
git reset -q --hard HEAD^1
merge_pr move
git mv src/main.rs docs/main.md
git commit -q -m 'move source into docs'
land move
runs 'source moved to docs' true

# A checkout with no merge commit cannot say what changed.
git reset -q --hard HEAD^1
runs 'a pull request checkout without a merge commit' true
got=$(cd "$repo" && "$changes" diff "$table" HEAD HEAD | tr '\n' ' ')
[ "$got" = 'code=false ' ] || fail "an empty diff touches code: $got"
got=$(cd "$repo" && "$changes" diff "$table" no-such-commit HEAD 2>/dev/null | tr '\n' ' ')
[ "$got" = 'code=true ' ] || fail "a failed diff did not run everything: $got"

# verify-needs.sh: a skip passes only when SKIPPED_OK says the filter skipped it.
# needs_is WANT LABEL SKIPPED_OK NEEDS-JSON
needs_is() {
  if SKIPPED_OK=$3 NEEDS=$4 "$verify_needs" >/dev/null 2>&1; then got=pass; else got=fail; fi
  [ "$got" = "$1" ] || fail "$2: want $1, got $got"
}
ok='{"changes":{"result":"success"},"unit":{"result":"success"}}'
skipped='{"changes":{"result":"success"},"unit":{"result":"skipped"}}'
failed='{"changes":{"result":"success"},"unit":{"result":"failure"}}'
cancelled='{"changes":{"result":"success"},"unit":{"result":"cancelled"}}'
bad_filter='{"changes":{"result":"failure"},"unit":{"result":"skipped"}}'
needs_is pass 'all success' false "$ok"
needs_is pass 'all success with the filter on' true "$ok"
needs_is pass 'a filter skip' true "$skipped"
needs_is fail 'a skip with the filter off' false "$skipped"
needs_is fail 'a skip with the filter unset' '' "$skipped"
needs_is fail 'a failure' true "$failed"
needs_is fail 'a cancellation' true "$cancelled"
needs_is fail 'a failed filter with skipped jobs' true "$bad_filter"
needs_is fail 'no jobs' true '{}'

oneline() { printf '%s\n' "$1" | tr '\n' ' '; }

# ci.yml: the result job waits for every other job but the archives, which a release build keeps
# running after the checks are done, and each of the others gates on the filter, except the filter
# itself and the syntax checks, which run on every change.
ci_yml="$root/.github/workflows/ci.yml"
jobs=$(awk '/^jobs:/ { in_jobs = 1; next } in_jobs && /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { sub(/^  /, ""); sub(/:.*/, ""); print }' "$ci_yml")
block() { awk -v job="$1" '$0 == "  " job ":" { on = 1; next } on && /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { exit } on { print }' "$ci_yml"; }
result_block=$(block result)
[ -n "$result_block" ] || fail 'ci.yml has no result job'
needs_list=$(printf '%s\n' "$result_block" | sed -n 's/^    needs: *\[\(.*\)\].*$/\1/p' | tr -d ' ' | tr ',' '\n' | sort)
want=$(printf '%s\n' "$jobs" | awk '$1 != "result" && $1 != "archive"' | sort)
if [ "$needs_list" != "$want" ]; then
    needs_line=$(oneline "$needs_list")
    want_line=$(oneline "$want")
    fail "the result job needs: $needs_line, but the other jobs are: $want_line"
fi
always=$(printf 'if: %s{{ always() }}' '$')
printf '%s\n' "$result_block" | grep -Fq "$always" || fail 'the result job does not run always()'
for job in $jobs; do
    case $job in changes | scripts | result) continue ;; esac
    block "$job" | grep -Fq "needs.changes.outputs.code == 'true'" || fail "$job does not gate on the filter"
done
# No trigger carries a path filter: a workflow a filter skips reports no check at all.
if grep -Eq '^[[:space:]]+paths(-ignore)?:' "$ci_yml"; then fail 'ci.yml filters its triggers by path'; fi

[ "$failures" -eq 0 ] || exit 1
echo 'test-changes: ok'
