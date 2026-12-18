#!/bin/sh
# run-all.sh: the predeclared campaign, strictly serial. Log to $S/campaign.log.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
export CPUS
{
sh "$D/run.sh" single w1 10
sh "$D/run.sh" cohort w1 10 1 4
sh "$D/run.sh" single w2 10
sh "$D/run.sh" cohort w2 5 1 4
sh "$D/run.sh" cohort w1 3 2 2
sh "$D/run.sh" cohort w1 3 4 1
echo campaign-complete
} >> "$S/campaign.log" 2>&1
