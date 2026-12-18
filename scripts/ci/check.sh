#!/bin/sh
# Runs one named CI check and records it in the job's receipt only when it passes.
#
# Usage: scripts/ci/check.sh ID -- COMMAND [ARGUMENT...]
#
# Environment:
#   CI_JOB      the job's name, for the receipt file name
#   CI_TARGET   the target the job tests, written next to ID in the receipt
#   RUNNER_TEMP where the receipt directory goes (default /tmp)
#
# The receipt is $RUNNER_TEMP/receipt/$CI_JOB-$CI_TARGET.txt, one "TARGET ID" line
# per passed check. scripts/ci/verify-receipts.sh compares the receipts of all jobs
# with scripts/ci/checks.txt. The command's own exit status is this script's.
set -eu

if [ $# -lt 3 ] || [ "$2" != -- ]; then
    echo "usage: $0 ID -- COMMAND [ARGUMENT...]" >&2
    exit 2
fi
id=$1
shift 2
: "${CI_JOB:?CI_JOB is not set}"
: "${CI_TARGET:?CI_TARGET is not set}"
dir=${RUNNER_TEMP:-/tmp}/receipt
mkdir -p "$dir"

echo "check.sh: $id"
"$@"
printf '%s %s\n' "$CI_TARGET" "$id" >>"$dir/$CI_JOB-$CI_TARGET.txt"
