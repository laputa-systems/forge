#!/bin/sh
# Prints true when a CI run holds release archives, and false when it holds none: a run
# whose path filter skipped the archive jobs, because its change touched only prose.
#
# Usage: scripts/release/archives-built.sh
#
# Environment:
#   GH_TOKEN    reads this repository's Actions artifacts
#   REPOSITORY  owner/name
#   RUN_ID      the CI run that triggered the release
#
# A failed lookup fails the script, so a release is never started on a guess.
set -eu

: "${REPOSITORY:?REPOSITORY is not set}"
: "${RUN_ID:?RUN_ID is not set}"

artifacts=$(gh api "repos/$REPOSITORY/actions/runs/$RUN_ID/artifacts?per_page=100" </dev/null)
if printf '%s' "$artifacts" | jq -e 'any(.artifacts[]; (.name | startswith("release-")) and .expired == false)' >/dev/null; then
    echo true
else
    echo false
fi
