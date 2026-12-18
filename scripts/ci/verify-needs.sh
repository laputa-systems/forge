#!/bin/sh
# Fails unless every job this job needs succeeded: a failed, cancelled or skipped
# job is as bad as a missing one.
#
# Usage: NEEDS=<toJSON(needs)> scripts/ci/verify-needs.sh
set -eu

: "${NEEDS:?NEEDS is not set}"
results=$(printf '%s' "$NEEDS" | jq -e -r 'to_entries | if length == 0 then error("no jobs") else . end | .[] | "\(.key) \(.value.result)"')
bad=0
while read -r job result; do
    printf '%-24s %s\n' "$job" "$result"
    if [ "$result" != success ]; then
        bad=1
    fi
done <<RESULTS
$results
RESULTS
if [ "$bad" != 0 ]; then
    echo "verify-needs.sh: a required job did not succeed" >&2
    exit 1
fi
