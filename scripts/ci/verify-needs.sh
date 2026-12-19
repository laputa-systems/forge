#!/bin/sh
# Fails unless every job this job needs succeeded: a failed or cancelled job is as bad as a
# missing one, and so is a skipped one unless SKIPPED_OK is true, which the caller sets when
# the path filter skipped the jobs it gates.
#
# Usage: NEEDS=<toJSON(needs)> [SKIPPED_OK=true] scripts/ci/verify-needs.sh
set -eu

: "${NEEDS:?NEEDS is not set}"
results=$(printf '%s' "$NEEDS" | jq -e -r 'to_entries | if length == 0 then error("no jobs") else . end | .[] | "\(.key) \(.value.result)"')
bad=0
while read -r job result; do
    printf '%-24s %s\n' "$job" "$result"
    if [ "$result" = success ]; then
        continue
    fi
    if [ "$result" = skipped ] && [ "${SKIPPED_OK:-}" = true ]; then
        continue
    fi
    bad=1
done <<RESULTS
$results
RESULTS
if [ "$bad" != 0 ]; then
    echo "verify-needs.sh: a required job did not succeed" >&2
    exit 1
fi
