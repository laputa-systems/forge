#!/bin/sh
# Prove ci.yml's wiring: the result job waits for every other job but the archives, always runs and reports its
# needs, and each job gates on the path filter. The filter and the aggregator are buildlib's ci-filter action,
# which its own tests prove.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
failures=0
fail() {
  echo "test-ci-jobs: $*" >&2
  failures=$((failures + 1))
}

oneline() { printf '%s\n' "$1" | tr '\n' ' '; }

# The result job waits for every other job but the archives, which a release build keeps running after the
# checks are done, and each of the others gates on the filter, except the filter itself and the syntax checks,
# which run on every change.
ci_yml="$root/.github/workflows/ci.yml"
jobs=$(awk '/^jobs:/ { in_jobs = 1; next } in_jobs && /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { sub(/^  /, ""); sub(/:.*/, ""); print }' "$ci_yml")
block() { awk -v job="$1" '$0 == "  " job ":" { on = 1; next } on && /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { exit } on { print }' "$ci_yml"; }
result_block=$(block result)
[ -n "$result_block" ] || fail 'ci.yml has no result job'
needs_list=$(printf '%s\n' "$result_block" | sed -n 's/^    needs: *\[\(.*\)\].*$/\1/p' | tr -d ' ' | tr ',' '\n' | sort)
want=$(printf '%s\n' "$jobs" | awk '$1 != "result" && $1 != "archive"' | sort)
if [ "$needs_list" != "$want" ]; then
  needs_line=$(oneline "$needs_list")
  want_line=$(oneline "$want")
  fail "the result job needs: $needs_line, but the other jobs are: $want_line"
fi
always=$(printf 'if: %s{{ always() }}' '$')
printf '%s\n' "$result_block" | grep -Fq "$always" || fail 'the result job does not run always()'
printf '%s\n' "$result_block" | grep -Fq 'toJSON(needs)' || fail 'the result job does not report its needs'
for job in $jobs; do
  case $job in changes | scripts | result) continue ;; esac
  block "$job" | grep -Fq "needs.changes.outputs.code == 'true'" || fail "$job does not gate on the filter"
done
# No trigger carries a path filter: a workflow a filter skips reports no check at all.
if grep -Eq '^[[:space:]]+paths(-ignore)?:' "$ci_yml"; then fail 'ci.yml filters its triggers by path'; fi

[ "$failures" -eq 0 ] || exit 1
echo 'test-ci-jobs: ok'
