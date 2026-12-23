#!/bin/sh
# Prove ci.yml's wiring: the result job waits for every other job but the archives, always runs and reports its
# needs, each job gates on the path filter, and a push that relies on a pull request run skips only jobs that run
# must have passed. The filter, the aggregator and the lookup are buildlib's ci-filter and ci-reuse actions, which
# its own tests prove.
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
# The jobs a reused run skips, the skips the result job then allows, the receipts it takes from that run and the
# jobs the lookup requires are one set.
reused_jobs=''
want_required='CI result'
for job in $jobs; do
  job_block=$(block "$job")
  printf '%s\n' "$job_block" | grep -Fq "needs.changes.outputs.reused == ''" || continue
  reused_jobs="$reused_jobs $job"
  name=$(printf '%s\n' "$job_block" | sed -n 's/^    name: \(.*\) (${{ matrix\.target }})$/\1/p')
  targets=$(printf '%s\n' "$job_block" | sed -n 's/^            target: //p')
  for target in $targets; do
    want_required=$(printf '%s\n%s (%s)' "$want_required" "$name" "$target")
  done
done
reused_jobs=${reused_jobs# }
[ -n "$reused_jobs" ] || fail 'no job is skipped when a pull request run passed the tree'
allowed=$(printf '%s\n' "$result_block" | sed -n "s/.*needs\.changes\.outputs\.reused != '' && '\([^']*\)'.*/\1/p")
[ "$allowed" = "$reused_jobs" ] || fail "a reused run skips: $reused_jobs, but the result job allows: $allowed"
receipts=$(printf '%s\n' "$result_block" | sed -n 's/^ *pattern: receipt-{\(.*\)}-\*$/\1/p' | tr ',' ' ')
[ "$receipts" = "$reused_jobs" ] || fail "a reused run skips: $reused_jobs, but the result job takes the receipts of: $receipts"
changes_block=$(block changes)
required=$(printf '%s\n' "$changes_block" | awk '/^          require: \|$/ { on = 1; next } on && !/^            / { exit } on { sub(/^ */, ""); print }' | sort)
want_required=$(printf '%s\n' "$want_required" | sort)
if [ "$required" != "$want_required" ]; then
  required_line=$(oneline "$required")
  want_line=$(oneline "$want_required")
  fail "the lookup requires: $required_line, but a reused run stands for: $want_line"
fi
# No trigger carries a path filter: a workflow a filter skips reports no check at all.
if grep -Eq '^[[:space:]]+paths(-ignore)?:' "$ci_yml"; then fail 'ci.yml filters its triggers by path'; fi

[ "$failures" -eq 0 ] || exit 1
echo 'test-ci-jobs: ok'
