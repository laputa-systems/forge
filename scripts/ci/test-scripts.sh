#!/bin/sh
# Tests the CI and release scripts offline, with fixtures instead of GitHub:
#
#   check.sh, verify-receipts.sh, plugin-scripts.sh   the receipts that prove
#       every CI check ran exactly once, including a missing, a duplicated and a failed check
#   ci-run.sh, verify-archives.sh, sha256sums.sh, publish-{linux,darwin}.sh  the promotion of the
#       archives a green CI run built, including a wrong commit, a tampered archive and an
#       existing tag
#   archives-built.sh   a run the path filter left without archives, which releases nothing
#
# Usage: scripts/ci/test-scripts.sh   (from anywhere; needs jq, GNU tar and xz)
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
cleanup() { rm -rf "$work"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM

passed=0
note() { passed=$((passed + 1)); printf 'ok   %s\n' "$1"; }
die() { printf 'FAIL %s\n' "$1" >&2; exit 1; }

# expect_ok NAME COMMAND... and expect_fail NAME COMMAND...: a command's exit status,
# with its output kept for the failure message.
expect_ok() {
    name=$1
    shift
    if ! "$@" >"$work/out" 2>&1; then
        cat "$work/out" >&2
        die "$name: expected success"
    fi
    note "$name"
}
expect_fail() {
    name=$1
    shift
    if "$@" >"$work/out" 2>&1; then
        cat "$work/out" >&2
        die "$name: expected failure"
    fi
    note "$name"
}
expect_message() {
    # expect_message NAME TEXT: the last command's output contains TEXT
    if ! grep -q -F -- "$2" "$work/out"; then
        cat "$work/out" >&2
        die "$1: output lacks: $2"
    fi
}

# --- check.sh and the receipts ---------------------------------------------

export CI_JOB=job CI_TARGET=x86_64-unknown-linux-gnu RUNNER_TEMP="$work/runner"
mkdir -p "$RUNNER_TEMP"
expect_ok "check.sh records a passing check" "$ROOT/scripts/ci/check.sh" first -- true
expect_fail "check.sh passes the failing status on" "$ROOT/scripts/ci/check.sh" second -- false
expect_fail "check.sh needs a command" "$ROOT/scripts/ci/check.sh" third
recorded=$(cat "$RUNNER_TEMP/receipt/job-x86_64-unknown-linux-gnu.txt")
[ "$recorded" = "x86_64-unknown-linux-gnu first" ] || die "the receipt holds exactly the passing check"
note "check.sh leaves no receipt for a failing check"

checks=$work/checks.txt
cat >"$checks" <<'CHECKS'
# comment
unit	all	-
fma	x86_64	-
neon	aarch64	-
CHECKS
receipts=$work/receipts
mkdir -p "$receipts"
printf 'x86_64-unknown-linux-gnu unit\nx86_64-unknown-linux-gnu fma\n' >"$receipts/a.txt"
printf 'aarch64-unknown-linux-gnu unit\naarch64-unknown-linux-gnu neon\n' >"$receipts/b.txt"
verify() { "$ROOT/scripts/ci/verify-receipts.sh" "$checks" "$receipts" x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; }
expect_ok "every check once on both targets" verify

printf 'x86_64-unknown-linux-gnu unit\n' >"$receipts/a.txt"
expect_fail "a missing check fails" verify
expect_message "a missing check fails" "missing check fma"
printf 'x86_64-unknown-linux-gnu unit\nx86_64-unknown-linux-gnu fma\n' >"$receipts/a.txt"
printf 'x86_64-unknown-linux-gnu fma\n' >"$receipts/c.txt"
expect_fail "a check run twice fails" verify
expect_message "a check run twice fails" "duplicate check fma"
printf 'x86_64-unknown-linux-gnu zzz\n' >"$receipts/c.txt"
expect_fail "a check outside the list fails" verify
expect_message "a check outside the list fails" "unexpected check zzz"
rm "$receipts/c.txt" "$receipts/b.txt"
expect_fail "a target without receipts fails" verify
rm -rf "$receipts"
expect_fail "no receipt directory fails" verify

# --- plugin-scripts.sh, on a copy of the layout it runs in -----------------

repo=$work/repo
mkdir -p "$repo/scripts/ci" "$repo/tests"
cp "$ROOT/scripts/ci/check.sh" "$ROOT/scripts/ci/plugin-scripts.sh" "$repo/scripts/ci/"
cat >"$repo/scripts/ci/checks.txt" <<'CHECKS'
script:run_a.sh	all	-
script:run_b.sh	x86_64	TARGET
script:run_c.sh	aarch64	TARGET
unit	all	-
CHECKS
for t in run_a.sh run_b.sh run_c.sh; do
    cat >"$repo/tests/$t" <<'TEST'
#!/bin/sh
test -n "$PLUGIN"
printf '%s %s\n' "$(basename "$0")" "$TARGET" >>"$RAN"
TEST
    chmod +x "$repo/tests/$t"
done
rm -rf "$RUNNER_TEMP/receipt"
plugin_scripts() { (cd "$repo" && RAN="$work/ran" CI_TARGET=x86_64-unknown-linux-gnu FORGE_TOOLCHAIN=t scripts/ci/plugin-scripts.sh x86_64 x86_64-unknown-linux-gnu /plugin.so); }
expect_ok "plugin-scripts runs this arch's scripts" plugin_scripts
ran=$(cat "$work/ran")
[ "$ran" = "run_a.sh 
run_b.sh x86_64-unknown-linux-gnu" ] || die "plugin-scripts ran exactly run_a (without TARGET) and run_b"
note "plugin-scripts skips the other arch and passes TARGET only where listed"
printf '#!/bin/sh\nexit 1\n' >"$repo/tests/run_a.sh"
expect_fail "plugin-scripts fails when a script fails" plugin_scripts
grep -q 'script:run_b.sh' "$RUNNER_TEMP/receipt/job-x86_64-unknown-linux-gnu.txt" || die "a later script still ran after a failure"
note "plugin-scripts runs the rest after a failure"

# --- the promotion of CI's archives ---------------------------------------

rev=0123456789abcdef0123456789abcdef01234567
version=0.2.1.nightly20261109
make_archive() { # DIR TARGET REVISION
    stage=$work/stage-$2
    name=forge-$version-$2
    rm -rf "$stage"
    mkdir -p "$stage/$name/bin" "$stage/$name/lib" "$1"
    printf 'forge for %s\n' "$2" >"$stage/$name/bin/forge"
    printf 'plugin for %s\n' "$2" >"$stage/$name/lib/librustc_codegen_forge.so"
    (cd "$stage" && tar --sort=name --owner=0 --group=0 --numeric-owner -cf - "$name") | xz -1 >"$1/$name.tar.xz"
    archive_sum=$(sha256sum "$1/$name.tar.xz")
    files=$(cd "$stage/$name" && for f in bin/forge lib/librustc_codegen_forge.so; do
        s=$(sha256sum "$f")
        printf '%s %s\n' "$f" "${s%% *}"
    done | jq -R -s 'split("\n") | map(select(length > 0) | split(" ") | {(.[0]): .[1]}) | add')
    jq -n --arg version "$version" --arg target "$2" --arg rev "$3" --arg sum "${archive_sum%% *}" --argjson files "$files" \
        '{schema_version: 1, product: "forge", version: $version, target: $target, source_revision: $rev,
          archive_sha256: $sum, files: $files}' >"$1/$name.manifest.json"
}
x86=x86_64-unknown-linux-musl
arm=aarch64-unknown-linux-musl
fresh() { rm -rf "$work/dist"; make_archive "$work/dist" "$x86" "$rev"; make_archive "$work/dist" "$arm" "$rev"; }
verify_dist() { "$ROOT/scripts/release/verify-archives.sh" "$work/dist" "$rev" "$x86" "$arm"; }
fresh
expect_ok "verify-archives accepts CI's archives" verify_dist

fresh
make_archive "$work/dist" x86_64-unknown-linux-musl ffffffffffffffffffffffffffffffffffffffff
expect_fail "verify-archives rejects another commit" verify_dist
fresh
rm "$work/dist/"*aarch64*.tar.xz
expect_fail "verify-archives rejects a missing archive" verify_dist
fresh
printf 'x' >"$work/dist/stray"
expect_fail "verify-archives rejects an extra file" verify_dist
fresh
printf 'tampered' >>"$work/dist/forge-$version-x86_64-unknown-linux-musl.tar.xz"
expect_fail "verify-archives rejects a tampered archive" verify_dist
fresh
jq '.files["bin/forge"] = "0000000000000000000000000000000000000000000000000000000000000000"' \
    "$work/dist/forge-$version-aarch64-unknown-linux-musl.manifest.json" >"$work/m.json"
cp "$work/m.json" "$work/dist/forge-$version-aarch64-unknown-linux-musl.manifest.json"
expect_fail "verify-archives rejects a file hash the manifest does not hold" verify_dist
fresh
jq '.version = "9.9.9"' "$work/dist/forge-$version-aarch64-unknown-linux-musl.manifest.json" >"$work/m.json"
cp "$work/m.json" "$work/dist/forge-$version-aarch64-unknown-linux-musl.manifest.json"
expect_fail "verify-archives rejects a manifest that renames its archive" verify_dist

fresh
expect_ok "sha256sums writes and checks SHA256SUMS" "$ROOT/scripts/release/sha256sums.sh" "$work/dist"
sum_lines=$(wc -l <"$work/dist/SHA256SUMS")
[ "$((sum_lines))" = 4 ] || die "SHA256SUMS lists the four files"
expect_ok "verify-archives ignores SHA256SUMS" verify_dist
note "SHA256SUMS lists the archives and manifests"

# A fake gh answers the calls of ci-run.sh, publish-linux.sh and publish-darwin.sh from fixtures.
bin=$work/bin
mkdir -p "$bin"
cat >"$bin/gh" <<'GH'
#!/bin/sh
echo "gh $*" >>"$GH_LOG"
case "$1 $2" in
    "api repos/o/r/actions/runs/7") cat "$GH_FIXTURES/run-7.json" ;;
    "api repos/o/r/actions/runs/8") cat "$GH_FIXTURES/run-8.json" ;;
    "api repos/o/r/actions/workflows/ci.yml/runs?"*) cat "$GH_FIXTURES/runs.json" ;;
    "api repos/o/r/actions/runs/7/artifacts?per_page=100") cat "$GH_FIXTURES/artifacts-7.json" ;;
    "api repos/o/r/git/ref/tags/"*)
        if [ -f "$GH_FIXTURES/tag-exists" ]; then echo '{"ref":"x"}'; else echo "gh: Not Found (HTTP 404)" >&2; exit 1; fi
        ;;
    "api repos/o/r/git/refs") ;;
    "release create") ;;
    "release download") while [ "$1" != --dir ]; do shift; done; cp "$GH_FIXTURES/release/"* "$2/" ;;
    "release upload") for f in "$@"; do case "$f" in */*.*|*/SHA256SUMS) cp "$f" "$GH_FIXTURES/uploaded/" ;; *) ;; esac; done ;;
    *) echo "fake gh: unexpected call: $*" >&2; exit 1 ;;
esac
GH
chmod +x "$bin/gh"
fixtures=$work/fixtures
mkdir -p "$fixtures"
export GH_LOG="$work/gh.log" GH_FIXTURES="$fixtures"
run_json() { # ID CONCLUSION EVENT SHA BRANCH REPOSITORY PATH
    jq -n --argjson id "$1" --arg c "$2" --arg e "$3" --arg sha "$4" --arg b "$5" --arg r "$6" --arg p "$7" \
        '{id: $id, conclusion: $c, event: $e, head_sha: $sha, head_branch: $b, path: $p, run_started_at: "2026-12-18T00:00:00Z", head_repository: {full_name: $r}}'
}
artifacts() { # EXPIRED
    jq -n --argjson expired "$1" '{artifacts: [{name: "release-x86_64-unknown-linux-musl", expired: false}, {name: "release-aarch64-unknown-linux-musl", expired: $expired}]}'
}
good=$(run_json 7 success push "$rev" main o/r .github/workflows/ci.yml)
printf '%s\n' "$good" >"$fixtures/run-7.json"
artifacts false >"$fixtures/artifacts-7.json"
ci_run() { PATH="$bin:$PATH" REPOSITORY=o/r SHA="$rev" DEFAULT_BRANCH=main RUN_ID="${1:-}" "$ROOT/scripts/release/ci-run.sh" "$x86" "$arm"; }

expect_ok "ci-run accepts the run that triggered the release" ci_run 7
printed=$(cat "$work/out")
[ "$printed" = 7 ] || die "ci-run prints the run id"
older=$(run_json 5 success push "$rev" main o/r .github/workflows/ci.yml)
printf '{"workflow_runs": [%s, %s]}\n' "$older" "$good" >"$fixtures/runs.json"
expect_ok "ci-run finds the green run for a commit when dispatched" ci_run
note "ci-run names the newest green run"
run_json 7 failure push "$rev" main o/r .github/workflows/ci.yml >"$fixtures/run-7.json"
expect_fail "ci-run rejects a failed run" ci_run 7
run_json 7 success pull_request "$rev" main o/r .github/workflows/ci.yml >"$fixtures/run-7.json"
expect_fail "ci-run rejects a pull request run" ci_run 7
run_json 7 success push ffffffffffffffffffffffffffffffffffffffff main o/r .github/workflows/ci.yml >"$fixtures/run-7.json"
expect_fail "ci-run rejects a run of another commit" ci_run 7
run_json 7 success push "$rev" topic o/r .github/workflows/ci.yml >"$fixtures/run-7.json"
expect_fail "ci-run rejects a run of another branch" ci_run 7
run_json 7 success push "$rev" main fork/r .github/workflows/ci.yml >"$fixtures/run-7.json"
expect_fail "ci-run rejects a run of a fork" ci_run 7
run_json 7 success push "$rev" main o/r .github/workflows/other.yml >"$fixtures/run-7.json"
expect_fail "ci-run rejects another workflow" ci_run 7
printf '%s\n' "$good" >"$fixtures/run-7.json"
artifacts true >"$fixtures/artifacts-7.json"
expect_fail "ci-run rejects an expired archive" ci_run 7
expect_message "ci-run rejects an expired archive" "release-aarch64-unknown-linux-musl"
printf '{"workflow_runs": []}\n' >"$fixtures/runs.json"
expect_fail "ci-run finds nothing when no run is green" ci_run

built() { PATH="$bin:$PATH" REPOSITORY=o/r RUN_ID="$1" "$ROOT/scripts/release/archives-built.sh"; }
artifacts false >"$fixtures/artifacts-7.json"
expect_ok "archives-built finds the archives of a run" built 7
out=$(cat "$work/out")
[ "$out" = true ] || die "archives-built prints true for a run with archives"
printf '{"artifacts": [{"name": "release-x86_64-unknown-linux-musl", "expired": true}]}\n' >"$fixtures/artifacts-7.json"
expect_ok "archives-built says false when the archives expired" built 7
out=$(cat "$work/out")
[ "$out" = false ] || die "archives-built prints false for expired archives"
printf '{"artifacts": [{"name": "receipt-unit-x86_64-unknown-linux-gnu", "expired": false}]}\n' >"$fixtures/artifacts-7.json"
expect_ok "archives-built says false for a run the filter skipped" built 7
out=$(cat "$work/out")
[ "$out" = false ] || die "archives-built prints false for a run with receipts only"
printf '{"artifacts": []}\n' >"$fixtures/artifacts-7.json"
expect_ok "archives-built says false for a run with no artifacts" built 7
out=$(cat "$work/out")
[ "$out" = false ] || die "archives-built prints false for a run with no artifacts"
expect_fail "archives-built fails when the lookup fails" built 8

publish() { PATH="$bin:$PATH" "$ROOT/scripts/release/publish-linux.sh" o/r "$rev" "release-$rev" "$work/dist"; }
: >"$GH_LOG"
expect_ok "publish-linux tags and releases a free tag" publish
grep -q "gh release create release-$rev --repo o/r --target $rev --prerelease --verify-tag" "$GH_LOG" || die "the release is created with the tag, target and pre-release flags"
grep -q "refs/tags/release-$rev" "$GH_LOG" || die "the tag is created"
note "publish-linux creates the tag and the pre-release"
: >"$GH_LOG"
: >"$fixtures/tag-exists"
expect_fail "publish-linux refuses an existing tag" publish
if grep -q 'release create' "$GH_LOG"; then die "nothing is created when the tag exists"; fi
note "publish-linux creates nothing for an existing tag"

mac=aarch64-apple-darwin
linux_release() { # the Linux release as published: its SHA256SUMS and manifests
    fresh
    "$ROOT/scripts/release/sha256sums.sh" "$work/dist" >"$work/out"
    rm -rf "$fixtures/release" "$fixtures/uploaded" "$work/darwin"
    mkdir "$fixtures/release" "$fixtures/uploaded"
    cp "$work/dist/SHA256SUMS" "$work/dist/"*.manifest.json "$fixtures/release/"
}
publish_darwin() { PATH="$bin:$PATH" "$ROOT/scripts/release/publish-darwin.sh" o/r "$rev" "release-$rev" "$work/darwin"; }
uploads_nothing() {
    uploaded=$(ls "$fixtures/uploaded")
    [ -z "$uploaded" ] || die "$1 uploads nothing"
}
linux_release
make_archive "$work/darwin" "$mac" "$rev"
: >"$GH_LOG"
expect_ok "publish-darwin completes the Linux release" publish_darwin
sum_lines=$(wc -l <"$fixtures/uploaded/SHA256SUMS")
[ "$((sum_lines))" = 6 ] || die "the completed SHA256SUMS lists six files"
cp "$work/dist/"*-linux-musl.* "$fixtures/uploaded/"
(cd "$fixtures/uploaded" && sha256sum -c SHA256SUMS >"$work/out") || die "the completed SHA256SUMS matches the three archives and manifests"
last=$(tail -n 1 "$GH_LOG")
case "$last" in *"/SHA256SUMS") ;; *) die "SHA256SUMS is uploaded last" ;; esac
note "publish-darwin uploads the archive, then the SHA256SUMS of all three targets"
rm "$fixtures/uploaded/"*
cp "$work/dist/SHA256SUMS" "$fixtures/release/"
expect_ok "publish-darwin runs again on the same release" publish_darwin
linux_release
make_archive "$work/darwin" "$mac" ffffffffffffffffffffffffffffffffffffffff
expect_fail "publish-darwin rejects another commit" publish_darwin
uploads_nothing "publish-darwin with another commit"
linux_release
make_archive "$work/darwin" "$mac" "$rev"
jq '.rustc_commit = "other"' "$work/darwin/forge-$version-$mac.manifest.json" >"$work/m.json"
cp "$work/m.json" "$work/darwin/forge-$version-$mac.manifest.json"
expect_fail "publish-darwin rejects another rustc" publish_darwin
expect_message "publish-darwin rejects another rustc" "different builds"
uploads_nothing "publish-darwin with another rustc"
linux_release
make_archive "$work/darwin" "$mac" "$rev"
rm "$fixtures/release/"*aarch64*.manifest.json
expect_fail "publish-darwin rejects an incomplete Linux release" publish_darwin
uploads_nothing "publish-darwin on an incomplete Linux release"

printf 'test-scripts.sh: %s checks passed\n' "$passed"
