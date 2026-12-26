#!/bin/sh
# End-to-end test of what 'forge build --release' does when a library's
# whole-program module (lib<name>.forge-lto) is damaged in a target directory
# cargo holds fresh: the executable must not link without whole-program LTO and
# without a word. forge finds a missing, a cut short, an extended and a changed
# module before cargo runs, says so, and has cargo compile that library and what
# depends on it again, and nothing else: the program is the one a clean build
# makes. A module damaged after that check fails the link, naming the crate and
# the file, and the next build repairs it. Where no module is expected there is
# nothing to report: a library LLVM compiled ('--llvm'), and a build with the
# mode off ('FORGE_LTO=0'), whose damaged module is not read.
#
#   tests/run_forge_lto_sidecar.sh [path/to/forge] [path/to/librustc_codegen_forge.{dylib,so}]
#
# Apple Arm64 and Linux x86-64/Arm64 hosts. Works in a temporary directory with
# its own store; builds with --no-store so that the target directory is what
# the executable links.

set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# The plugin links against the pinned nightly's rustc (rust-toolchain.toml), not whatever nightly is today.
TOOLCHAIN=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")}
case "$(uname -s)" in Darwin) SO_EXT=dylib ;; *) SO_EXT=so ;; esac
FORGE=${1:-$ROOT/target-plugin/release/forge}
export FORGE_BACKEND=${2:-$ROOT/target-plugin/release/librustc_codegen_forge.$SO_EXT}
[ -x "$FORGE" ] || { echo "no forge binary at $FORGE"; exit 2; }
[ -f "$FORGE_BACKEND" ] || { echo "no plugin at $FORGE_BACKEND"; exit 2; }
TRIPLE=$(rustc "+$TOOLCHAIN" -vV | sed -n 's/^host: //p')
T=$(mktemp -d "${TMPDIR:-/tmp}/forge-lto-sidecar.XXXXXX")
T=$(cd "$T" && pwd -P)
export FORGE_HOME=$T/home
export CARGO_INCREMENTAL=0
export CARGO_TERM_COLOR=never # The output is read by its text; CI asks cargo for color.
unset RUSTFLAGS CARGO_TARGET_DIR RUSTC_WRAPPER CARGO_BUILD_RUSTC_WRAPPER FORGE_LTO FORGE_LAZY_LIBS FORGE_STORE FORGE_HOST_MACROS
trap 'rm -rf "$T"' EXIT

fails=0
check() { # check <name> <expected> <actual>
  if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: expected '$2', got '$3'"; fails=$((fails + 1)); fi
}
contains() { # contains <name> <needle> <haystack>
  case "$3" in *"$2"*) echo "ok    $1" ;; *) echo "FAIL  $1: '$2' not in: $3"; fails=$((fails + 1)) ;; esac
}
lacks() { # lacks <name> <needle> <haystack>
  case "$3" in *"$2"*) echo "FAIL  $1: '$2' in: $3"; fails=$((fails + 1)) ;; *) echo "ok    $1" ;; esac
}

# A library with a build script (its output is generated code) and an
# executable that links it: the shape of the research fixture whose damaged
# module went unnoticed. Around them a library the first one uses (fx-base), one
# that uses it (fx-mid), and one that does neither (fx-side).
W=$T/ws
mkdir -p "$W/fx-lib/src" "$W/fx-bin/src"
for lib in fx-base fx-mid fx-side; do
  mkdir -p "$W/$lib/src"
  printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n' "$lib" > "$W/$lib/Cargo.toml"
done
printf '\n[dependencies]\nfx-lib = { path = "../fx-lib" }\n' >> "$W/fx-mid/Cargo.toml"
echo '#[inline(never)] pub fn base(n: u64) -> u64 { n.rotate_left(9) ^ 77 }' > "$W/fx-base/src/lib.rs"
echo '#[inline(never)] pub fn mid(n: u64) -> u64 { fx_lib::compute(n) ^ 9 }' > "$W/fx-mid/src/lib.rs"
echo '#[inline(never)] pub fn side(n: u64) -> u64 { n.rotate_left(3) }' > "$W/fx-side/src/lib.rs"
cat > "$W/Cargo.toml" <<'EOF'
[workspace]
members = ["fx-base", "fx-lib", "fx-mid", "fx-side", "fx-bin"]
resolver = "2"

[profile.release]
opt-level = 2
EOF
printf '[toolchain]\nchannel = "%s"\n' "$TOOLCHAIN" > "$W/rust-toolchain.toml"
cat > "$W/fx-lib/Cargo.toml" <<'EOF'
[package]
name = "fx-lib"
version = "0.1.0"
edition = "2021"
build = "build.rs"

[dependencies]
fx-base = { path = "../fx-base" }
EOF
cat > "$W/fx-lib/build.rs" <<'EOF'
use std::{env, fs, path::PathBuf};
fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("gen.rs");
    fs::write(out, "pub const GEN: u64 = 7;\n").unwrap();
}
EOF
cat > "$W/fx-lib/src/lib.rs" <<'EOF'
include!(concat!(env!("OUT_DIR"), "/gen.rs"));
#[inline(never)]
pub fn compute(n: u64) -> u64 {
    let mut acc = GEN;
    for i in 0..n { acc = acc.wrapping_mul(31).wrapping_add(i ^ 5); }
    fx_base::base(acc)
}
EOF
cat > "$W/fx-bin/Cargo.toml" <<'EOF'
[package]
name = "fx-bin"
version = "0.1.0"
edition = "2021"

[dependencies]
fx-lib = { path = "../fx-lib" }
fx-mid = { path = "../fx-mid" }
fx-side = { path = "../fx-side" }
EOF
# FX_REMOVE: a file to remove while cargo runs.
cat > "$W/fx-bin/build.rs" <<'EOF'
fn main() {
    println!("cargo:rerun-if-env-changed=FX_REMOVE");
    if let Some(file) = std::env::var_os("FX_REMOVE") { std::fs::remove_file(file).unwrap(); }
}
EOF
cat > "$W/fx-bin/src/main.rs" <<'EOF'
fn main() { println!("fx tag=a compute={} {}", fx_lib::compute(1000), fx_side::side(fx_mid::mid(5))); }
EOF
cd "$W" || exit 2

# build <target dir> [forge options]: the release build, with the per-crate timings of
# the whole-program step on stderr; the output is in $log, the exit status in $st.
build() {
  dir=$1; shift
  log=$(FORGE_TIME=1 CARGO_TARGET_DIR=$dir $FORGE build --release --target "$TRIPLE" --no-store "$@" 2>&1); st=$?
}
# edit: a new executable to link, nothing else changed.
n=0
edit() { n=$((n + 1)); sed -i.bak "s/tag=[a-z0-9]*/tag=e$n/" "$W/fx-bin/src/main.rs"; rm -f "$W/fx-bin/src/main.rs.bak"; }
# program <target dir>: the executable as cargo's own output; unlink <target dir>
# removes it, so that the same sources are linked again.
program() { find "$1/$TRIPLE/release/build/fx-bin" -type f -path '*/out/fx_bin' | head -1; }
unlink() { rm -f "$(program "$1")" "$1/$TRIPLE/release/fx-bin"; }
# compiled: the crates cargo compiled in the last build, in the order of their names.
compiled() { printf '%s\n' "$log" | sed -n 's/^ *Compiling \([^ ]*\) .*/\1/p' | sort | tr '\n' ' '; }
same() { if cmp -s "$1" "$2"; then echo same; else echo different; fi; }
# module <target dir>: the library's module.
module() { find "$1/$TRIPLE/release/build/fx-lib" -name 'libfx_lib-*.forge-lto' | head -1; }
# damage <module> <kind>
damage() {
  case "$2" in
    missing) rm -f "$1" ;;
    truncated) size=$(wc -c < "$1"); head -c $((size / 2)) "$1" > "$1.new" && mv "$1.new" "$1" ;;
    extended) printf '\n' >> "$1" ;;
    changed)
      size=$(wc -c < "$1"); at=$((size * 3 / 4))
      byte=$(od -An -tu1 -j "$at" -N1 "$1" | tr -d ' ')
      printf "$(printf '\\%03o' $(( (byte + 128) % 256 )))" | dd of="$1" bs=1 seek="$at" conv=notrunc 2>/dev/null ;;
  esac
}
whole() { case "$1" in *"whole program of 5 crates"*) echo whole ;; *) echo not-whole ;; esac; }

# Twice: for the whole workspace, whose libraries keep their native code and
# record their module, and for the executable alone, whose libraries leave their
# native code to the link and name their module in a stub.
for libraries in native deferred; do
  D=$T/target-$libraries
  case "$libraries" in native) select=--workspace ;; deferred) select=-pfx-bin ;; esac
  # The build whose module is intact: whole-program LTO, the control.
  build "$D" $select
  check "$libraries: the first build succeeds" 0 $st
  check "$libraries: the first build links the program whole" whole "$(whole "$log")"
  M=$(module "$D")
  [ -f "$M" ] || { echo "FAIL  no module of fx-lib in $D"; exit 1; }
  stub=$(grep -c __forge_deferred_native_code_ "${M%.forge-lto}.rlib")
  check "$libraries: the library's native code" "$libraries" "$([ "$stub" = 0 ] && echo native || echo deferred)"
  cp "$M" "$T/module.intact"; cp "$M" "$T/module.intact.$libraries"
  cp "$D/$TRIPLE/release/fx-bin" "$T/fx-bin.clean"
  contains "$libraries: the library runs" "tag=" "$("$D/$TRIPLE/release/fx-bin")"
  unlink "$D"; build "$D" $select
  check "$libraries: over intact modules only the program is linked again" "fx-bin " "$(compiled)"
  check "$libraries: and is the same" same "$(same "$T/fx-bin.clean" "$D/$TRIPLE/release/fx-bin")"
  lacks "$libraries: nothing about a module" "whole-program module" "$log"

  for kind in missing truncated extended changed; do
    damage "$M" "$kind"; unlink "$D"
    build "$D" $select
    t="$libraries, $kind module"
    check "$t: the build succeeds" 0 $st
    contains "$t: the note names the crate" "the whole-program module of crate \`fx_lib\` is" "$log"
    contains "$t: the note names the file" "$M" "$log"
    check "$t: compiled again are the library and its dependents" "fx-bin fx-lib fx-mid " "$(compiled)"
    check "$t: the program is linked whole" whole "$(whole "$log")"
    check "$t: the module is back" same "$(same "$T/module.intact" "$M")"
    check "$t: the program is the clean build's" same "$(same "$T/fx-bin.clean" "$D/$TRIPLE/release/fx-bin")"
    build "$D" $select
    check "$t: the next build has nothing to do" "0 " "$st $(compiled)"
    lacks "$t: the next build says nothing" "whole-program module" "$log"
  done
done

# A module that goes while cargo runs: the plugin stops the link, and the next
# build repairs the library. (In the directory of the libraries with native code:
# cargo runs again by itself for a deferred one.)
D=$T/target-native
M=$(module "$D")
edit
log=$(FX_REMOVE=$M FORGE_TIME=1 CARGO_TARGET_DIR=$D $FORGE build --release --target "$TRIPLE" --no-store --workspace 2>&1); st=$?
check "module removed during the build: the build fails" 101 $st
contains "module removed during the build: the message names the module and the crate" "FORGE_LTO: the whole-program module of crate \`fx_lib\` is missing" "$log"
contains "module removed during the build: the message names the file" "$M" "$log"
check "module removed during the build: the program is not linked whole" not-whole "$(whole "$log")"
build "$D" --workspace
check "module removed during the build: the next build succeeds" 0 $st
contains "module removed during the build: the next build says why" "the crate will be compiled again" "$log"
check "module removed during the build: the program is linked whole" whole "$(whole "$log")"
check "module removed during the build: the module is back" same "$(same "$T/module.intact.native" "$M")"

# Where no module is expected, nothing is reported: the library is LLVM's ...
D2=$T/target-llvm
build "$D2" --llvm
check "--llvm: the build succeeds" 0 $st
lacks "--llvm: nothing about a module" "whole-program module" "$log"
edit; build "$D2" --llvm
check "--llvm: after an edit only the program is compiled again" "fx-bin " "$(compiled)"
# ... or the mode is off for the build, over a module that is damaged.
D3=$T/target-off
build "$D3"
M3=$(module "$D3"); damage "$M3" changed; edit
log=$(FORGE_LTO=0 FORGE_TIME=1 CARGO_TARGET_DIR=$D3 $FORGE build --release --target "$TRIPLE" --no-store 2>&1); st=$?
check "FORGE_LTO=0 over a damaged module: the build succeeds" 0 $st
lacks "FORGE_LTO=0 over a damaged module: nothing about a module" "whole-program module" "$log"
check "FORGE_LTO=0 over a damaged module: no whole-program step" not-whole "$(whole "$log")"
contains "FORGE_LTO=0 over a damaged module: the program runs" "tag=e" "$("$D3/$TRIPLE/release/fx-bin")"

echo
if [ $fails = 0 ]; then echo "all LTO module tests passed"; else echo "$fails FAILED"; exit 1; fi
