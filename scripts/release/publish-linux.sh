#!/bin/sh
# Tags a commit and publishes its verified Linux archives as a pre-release.
#
# Usage: GH_TOKEN=... scripts/release/publish-linux.sh REPOSITORY SHA TAG DIR
#   DIR  the verified archives, manifests and SHA256SUMS
#
# Fails, creating nothing, when the tag already exists or cannot be checked.
set -eu

if [ $# -ne 4 ]; then
    echo "usage: $0 REPOSITORY SHA TAG DIR" >&2
    exit 2
fi
repo=$1
sha=$2
tag=$3
dir=$4

notes=$(mktemp "${TMPDIR:-/tmp}/notes.XXXXXX")
cleanup() { rm -f "$notes"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM

if response=$(gh api "repos/$repo/git/ref/tags/$tag" 2>&1); then
    echo "publish-linux.sh: tag $tag already exists" >&2
    exit 1
else
    case "$response" in
        *'HTTP 404'*) ;;
        *)
            echo "publish-linux.sh: could not check tag $tag: $response" >&2
            exit 1
            ;;
    esac
fi
gh api "repos/$repo/git/refs" -f "ref=refs/tags/$tag" -f "sha=$sha"
version=$(jq -e -r .version "$dir"/*.manifest.json | sort -u)
pin="\`buildlib tools lock forge $tag\`"
printf 'Forge %s for laputa-systems/buildlib, built from %s.\n\nThe Linux archives come first. The aarch64-apple-darwin archive and the completed SHA256SUMS are added to this release when the macOS build finishes: pin it with %s once SHA256SUMS lists all three targets.\n' \
    "$version" "$sha" "$pin" >"$notes"
gh release create "$tag" --repo "$repo" --target "$sha" --prerelease --verify-tag \
    --title "$tag" --notes-file "$notes" "$dir"/*
