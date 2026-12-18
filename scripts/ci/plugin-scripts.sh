#!/bin/sh
# Runs the "script:" checks of scripts/ci/checks.txt that apply to one target, each
# through scripts/ci/check.sh, and fails after the last if any failed.
#
# Usage: scripts/ci/plugin-scripts.sh ARCH TARGET PLUGIN
#   ARCH    x86_64 or aarch64
#   TARGET  the target triple, passed to the tests that take TARGET
#   PLUGIN  the release backend the tests compile with
#
# Run from the repository root with FORGE_TOOLCHAIN, CI_JOB and CI_TARGET set.
set -eu

if [ $# -ne 3 ]; then
    echo "usage: $0 ARCH TARGET PLUGIN" >&2
    exit 2
fi
arch=$1
target=$2
plugin=$3
checks=${CHECKS:-scripts/ci/checks.txt}

failed=0
while read -r id line_arch env_kind; do
    case "$id" in script:*) ;; *) continue ;; esac
    if [ "$line_arch" != all ] && [ "$line_arch" != "$arch" ]; then
        continue
    fi
    name=${id#script:}
    # The freestanding target is a rustup component of the pinned nightly.
    if [ "$name" = run_x86_none.sh ]; then
        if ! rustup target add --toolchain "$FORGE_TOOLCHAIN" x86_64-unknown-none </dev/null; then
            failed=1
            continue
        fi
    fi
    case "$env_kind" in
        TARGET) set -- env "PLUGIN=$plugin" "TARGET=$target" ;;
        -) set -- env "PLUGIN=$plugin" ;;
        *)
            echo "plugin-scripts.sh: $checks: unknown ENV $env_kind for $id" >&2
            exit 2
            ;;
    esac
    if ! scripts/ci/check.sh "$id" -- "$@" "tests/$name" </dev/null; then
        echo "plugin-scripts.sh: $id failed" >&2
        failed=1
    fi
done <"$checks"
exit "$failed"
