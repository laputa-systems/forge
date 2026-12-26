#!/bin/sh
# Adds the verified Darwin archive of one commit to its published Linux release
# and completes SHA256SUMS, so the release lists all three targets.
#
# Usage: GH_TOKEN=... scripts/release/publish-darwin.sh REPOSITORY SHA TAG DIR
#   DIR  the archive and manifest scripts/release/buildlib.sh wrote on macOS
#
# The release workflow runs this on what its macOS job built. When no macOS runner
# takes that job, build DIR on an Apple Silicon Mac from a clean checkout of SHA and
# run this by hand: the archive is reproducible and passes the same checks.
set -eu

if [ $# -ne 4 ]; then
    echo "usage: $0 REPOSITORY SHA TAG DIR" >&2
    exit 2
fi
repo=$1
sha=$2
tag=$3
dir=$4
here=$(cd "$(dirname "$0")" && pwd)

work=$(mktemp -d)
cleanup() { rm -rf "$work"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM

fail() {
    echo "publish-darwin.sh: $*" >&2
    exit 1
}

"$here/verify-archives.sh" "$dir" "$sha" aarch64-apple-darwin

mkdir "$work/published" "$work/refreshed"
gh release download "$tag" --repo "$repo" --dir "$work/published" \
    --pattern SHA256SUMS --pattern '*-linux-musl.manifest.json'
grep -F -- '-linux-musl.manifest.json' "$work/published/SHA256SUMS" >"$work/linux.sums" || fail "SHA256SUMS of $tag lists no Linux manifest"
(cd "$work/published" && sha256sum -c "$work/linux.sums")

# One commit, one version and one rustc for all three targets.
jq -c '[.source_revision, .version, .sources_lock_sha256, .rustc_commit]' \
    "$dir"/*.manifest.json "$work/published"/*.manifest.json >"$work/builds"
count=$(wc -l <"$work/builds")
[ "$count" -eq 3 ] || fail "$tag does not hold exactly two Linux manifests"
LC_ALL=C sort -u "$work/builds" >"$work/builds.unique"
count=$(wc -l <"$work/builds.unique")
[ "$count" -eq 1 ] || fail "the Darwin archive and the Linux ones come from different builds"

cp "$dir"/*-aarch64-apple-darwin.* "$work/refreshed/"
(cd "$work/refreshed" && sha256sum -- *) >"$work/sums"
grep -v -- '-aarch64-apple-darwin\.' "$work/published/SHA256SUMS" >>"$work/sums"
LC_ALL=C sort -k 2 "$work/sums" >"$work/refreshed/SHA256SUMS"
count=$(wc -l <"$work/refreshed/SHA256SUMS")
[ "$count" -eq 6 ] || fail "the completed SHA256SUMS does not list six files"

# The archive first: a SHA256SUMS that lists it means that it is there.
gh release upload "$tag" --repo "$repo" --clobber "$work/refreshed"/*.tar.xz "$work/refreshed"/*.manifest.json
gh release upload "$tag" --repo "$repo" --clobber "$work/refreshed/SHA256SUMS"
