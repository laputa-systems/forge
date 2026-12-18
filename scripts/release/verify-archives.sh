#!/bin/sh
# Verifies the release archives of one commit before they are promoted: one archive
# and one manifest per target and nothing else, each manifest naming this commit,
# its target and the archive's own hash, and each archive holding exactly the
# files, with the hashes, its manifest lists.
#
# Usage: scripts/release/verify-archives.sh DIR SHA TARGET...
set -eu

if [ $# -lt 3 ]; then
    echo "usage: $0 DIR SHA TARGET..." >&2
    exit 2
fi
dir=$1
sha=$2
shift 2
targets=$*

work=$(mktemp -d)
cleanup() { rm -rf "$work"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM

fail() {
    echo "verify-archives.sh: $*" >&2
    exit 1
}

# The manifest of each target, found by name; the archive has the same stem.
: >"$work/expected"
for target in $targets; do
    count=0
    found=
    for m in "$dir"/forge-*-"$target".manifest.json; do
        if [ -f "$m" ]; then
            count=$((count + 1))
            found=$m
        fi
    done
    [ "$count" = 1 ] || fail "$target: expected one manifest in $dir, found $count"
    stem=${found%.manifest.json}
    stem=${stem##*/}
    printf '%s\n%s\n' "$stem.manifest.json" "$stem.tar.xz" >>"$work/expected"
done

# Nothing else: SHA256SUMS is written after this check, by the release job.
ls "$dir" >"$work/listing"
: >"$work/present"
while read -r entry; do
    if [ "$entry" != SHA256SUMS ]; then
        printf '%s\n' "$entry" >>"$work/present"
    fi
done <"$work/listing"
LC_ALL=C sort "$work/expected" >"$work/expected.sorted"
LC_ALL=C sort "$work/present" >"$work/present.sorted"
cmp -s "$work/expected.sorted" "$work/present.sorted" || fail "$dir does not hold exactly the archives and manifests of: $targets"

: >"$work/versions"
for target in $targets; do
    for m in "$dir"/forge-*-"$target".manifest.json; do manifest=$m; done
    name=${manifest%.manifest.json}
    archive=$name.tar.xz
    name=${name##*/}
    sum=$(sha256sum "$archive")
    sum=${sum%% *}
    jq -e --arg sha "$sum" --arg rev "$sha" --arg target "$target" --arg name "$name" \
        '.schema_version == 1 and .product == "forge" and .archive_sha256 == $sha
         and .source_revision == $rev and .target == $target
         and ("forge-" + .version + "-" + .target) == $name' "$manifest" >/dev/null ||
        fail "$target: manifest does not match the archive, the commit $sha or its name"
    jq -r .version "$manifest" >>"$work/versions"

    # The archive's files are the manifest's files, with the same hashes.
    mkdir "$work/$target"
    tar -xJf "$archive" -C "$work/$target"
    (cd "$work/$target/$name" && find . -type f) >"$work/$target.found"
    sed 's|^\./||' "$work/$target.found" | LC_ALL=C sort >"$work/$target.files"
    jq -r '.files | keys[]' "$manifest" | LC_ALL=C sort >"$work/$target.listed"
    cmp -s "$work/$target.files" "$work/$target.listed" || fail "$target: the archive's files differ from the manifest's"
    jq -r '.files | to_entries[] | "\(.value)  \(.key)"' "$manifest" >"$work/$target.sums"
    (cd "$work/$target/$name" && sha256sum -c "$work/$target.sums" >/dev/null) || fail "$target: a file's hash differs from the manifest's"
done
LC_ALL=C sort -u "$work/versions" >"$work/versions.unique"
version_count=$(wc -l <"$work/versions.unique")
[ "$((version_count))" = 1 ] || fail "the targets disagree on the version"
echo "verify-archives.sh: $targets verified for $sha"
