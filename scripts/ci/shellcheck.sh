#!/bin/sh
# Runs shellcheck over the CI and release scripts. Scripts written for the CI and
# release machinery also pass --enable=check-extra-masked-returns; buildlib.sh and
# musl-host.sh predate it and keep the plain check they always had.
#
# Usage: scripts/ci/shellcheck.sh   (from the repository root)
set -eu

set --
for f in scripts/ci/*.sh scripts/release/*.sh; do
    case "$f" in
        scripts/release/buildlib.sh | scripts/ci/musl-host.sh) ;;
        *) set -- "$@" "$f" ;;
    esac
done
shellcheck --shell=sh --enable=check-extra-masked-returns "$@"
shellcheck --shell=sh scripts/release/buildlib.sh scripts/ci/musl-host.sh
