#!/bin/sh
# Writes DIR/SHA256SUMS over every other file of DIR, sorted by name, and checks it.
#
# Usage: scripts/release/sha256sums.sh DIR
set -eu

if [ $# -ne 1 ]; then
    echo "usage: $0 DIR" >&2
    exit 2
fi
cd "$1"
tmp=$(mktemp "${TMPDIR:-/tmp}/sha256sums.XXXXXX")
cleanup() { rm -f "$tmp"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM
rm -f SHA256SUMS
sums=$(sha256sum -- *)
printf '%s\n' "$sums" | LC_ALL=C sort -k 2 >"$tmp"
mv "$tmp" SHA256SUMS
sha256sum -c SHA256SUMS
