#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
[ "$#" -ge 4 ] && [ "$#" -le 5 ]
case "$4" in
  __extendhftf2) source=extend.rs; digest=82b75236b606cf9ebb77c4f01e6c286d2f57f33982419059f9ce899db548df57;;
  __trunctfhf2) source=trunc.rs; digest=fbdadf09d196b263b9ce77b390912c7d8e8c9dab88239ca389d438bb105b1dfa;;
  *) exit 2;;
esac
prefix=/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins
printf '%s  %s\n' "$digest" "$prefix/src/float/$source" | sha256sum -c -
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
exec bash "$here/../asterinas-binary128-width/typed-inventory.sh" "$@"
