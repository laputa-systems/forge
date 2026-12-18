#!/bin/sh
# Finds the green CI run on a push to the default branch that built the release
# archives of one commit, and fails when there is none or when the run has no
# unexpired archive for a target.
#
# Usage: scripts/release/ci-run.sh TARGET...
#
# Environment:
#   GH_TOKEN        reads this repository's Actions runs
#   REPOSITORY      owner/name
#   SHA             the commit being released
#   DEFAULT_BRANCH  the branch whose pushes are released
#   RUN_ID          optional: the run that triggered the release; without it, the newest
#                   green push run of .github/workflows/ci.yml for SHA
#   GITHUB_OUTPUT   optional: receives run_id=<id>
#
# The run must be a successful push run of .github/workflows/ci.yml for SHA on the
# default branch of REPOSITORY itself, and must hold an unexpired artifact
# release-TARGET for each TARGET. Prints the run's id.
set -eu

if [ $# -lt 1 ]; then
    echo "usage: $0 TARGET..." >&2
    exit 2
fi
: "${REPOSITORY:?REPOSITORY is not set}"
: "${SHA:?SHA is not set}"
: "${DEFAULT_BRANCH:?DEFAULT_BRANCH is not set}"
run_id=${RUN_ID:-}

# A run is accepted only when every field the release depends on matches.
accept="select(.conclusion == \"success\" and .event == \"push\" and .head_sha == \$sha
    and .head_branch == \$branch and .path == \".github/workflows/ci.yml\"
    and .head_repository.full_name == \$repo)"

if [ -n "$run_id" ]; then
    run=$(gh api "repos/$REPOSITORY/actions/runs/$run_id")
    filter="$accept | .id"
else
    run=$(gh api "repos/$REPOSITORY/actions/workflows/ci.yml/runs?head_sha=$SHA&event=push&status=success&per_page=30")
    filter="[.workflow_runs[] | $accept] | sort_by(.run_started_at) | last | .id"
fi
if ! id=$(printf '%s' "$run" | jq -e -r --arg sha "$SHA" --arg branch "$DEFAULT_BRANCH" --arg repo "$REPOSITORY" "$filter"); then
    echo "ci-run.sh: no green push CI run of $SHA on $DEFAULT_BRANCH" >&2
    exit 1
fi

artifacts=$(gh api "repos/$REPOSITORY/actions/runs/$id/artifacts?per_page=100")
for target in "$@"; do
    if ! printf '%s' "$artifacts" | jq -e --arg name "release-$target" \
        'any(.artifacts[]; .name == $name and .expired == false)' >/dev/null; then
        echo "ci-run.sh: CI run $id has no unexpired artifact release-$target; rerun its archive jobs" >&2
        exit 1
    fi
done
if [ -n "${GITHUB_OUTPUT:-}" ]; then
    printf 'run_id=%s\n' "$id" >>"$GITHUB_OUTPUT"
fi
printf '%s\n' "$id"
