#!/bin/sh
# Builds one Linux release archive in the pinned Alpine image: the musl host
# scripts/release/buildlib.sh needs, in a copy of the checkout owned by the
# container's root.
#
# Usage: scripts/release/build-in-alpine.sh TARGET OUT_DIR IMAGE [RUSTUP_DIR]
#   IMAGE      the Alpine image, pinned by digest
#   RUSTUP_DIR a directory that holds the container's rustup home between runs, so the
#              pinned nightly is installed once; created when it is missing
#
# Run from the repository root. buildlib.sh still checks the channel manifest
# against sources.lock.json and the rustc commit on every run.
set -eu

if [ $# -lt 3 ] || [ $# -gt 4 ]; then
    echo "usage: $0 TARGET OUT_DIR IMAGE [RUSTUP_DIR]" >&2
    exit 2
fi
target=$1
out=$2
image=$3
rustup_dir=${4:-}

mkdir -p "$out"
set -- -v "$PWD:/checkout:ro" -v "$PWD/$out:/out"
if [ -n "$rustup_dir" ]; then
    mkdir -p "$rustup_dir"
    set -- "$@" -v "$rustup_dir:/root/.rustup"
fi
status=0
docker run --rm "$@" "$image" \
    sh -c 'cp -R /checkout /src && sh /src/scripts/release/buildlib.sh "$1" /out' sh "$target" || status=$?
# The container wrote as root: hand the files back, so the runner can cache and upload them.
uid=$(id -u)
gid=$(id -g)
owner=$uid:$gid
sudo chown -R "$owner" "$out"
if [ -n "$rustup_dir" ]; then
    sudo chown -R "$owner" "$rustup_dir"
fi
exit "$status"
