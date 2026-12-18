#!/bin/sh
# usage: exp2-units.sh WT > exp2-units.tsv: rustc units compiled and build scripts run in the traced first step (rotation 0) of each scenario and arm
printf 'rev\tarm\tkind\tname\tcount\n'
for rev in e1 e2c e2f; do for arm in FP FS FSI FW; do
  sh "$(dirname "$0")/units.sh" "$1/.work/lc/e2-0-$rev-$arm/first.strace" | awk -F'\t' -v r=$rev -v a=$arm '{print r "\t" a "\t" $1 "\t" $2 "\t" $3}'
done; done
