#!/bin/sh
# usage: units.sh STRACEFILE -> "rustc<TAB>crate<TAB>count" (units compiled by rustc through the wrapper) and
# "build_script_run<TAB>package<TAB>count" (build script executables executed). Reads an execve strace.
rg -o '^[0-9]+ +execve\("[^"]*/bin/rustc", \[[^]]*\]' "$1" | rg -v -- '-vV|--print' | rg -o 'crate-name", "[^"]+"' | sed 's/crate-name", "//; s/"$//' | sort | uniq -c | awk '{print "rustc\t" $2 "\t" $1}'
rg -o 'execve\("[^"]*/build/[^/"]+/[0-9a-f]+/out/build_script_build"' "$1" | sed 's|.*/build/\([^/]*\)/.*|\1|' | sort | uniq -c | awk '{print "build_script_run\t" $2 "\t" $1}'
