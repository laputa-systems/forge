#!/bin/sh
# Which backend compiles each unit of a build, whatever the options: the contract
# of --host-macros / --no-host-macros / FORGE_HOST_MACROS (docs/cli.md, "Host code").
#
#   tests/run_forge_unit_backends.sh [path/to/forge] [path/to/librustc_codegen_forge.{dylib,so}]
#
# The unit's backend is the one in its store key (FORGE_KEY_TRACE): the plugin ("forge")
# or "llvm". Three builds of one small workspace (a library, a proc-macro that links it,
# a build script that links it, and a library and a program that use all three), each
# with the option off, on, and unset, by flag and by variable:
#
# * native, unwinding (cargo's default): every unit but the proc-macro is target code: the
#   library (as a dependency, and again as the build script's), the build script, the
#   library and the program. Forge compiles them whatever the option says. Only the
#   proc-macro follows it.
# * native, panic = "abort": the host side compiles without -C panic=abort. Its copy of the
#   library (the one the build script and the proc-macro link) and the proc-macro follow
#   the option; the build script is LLVM's.
# * cross (--target another machine): the same as with abort, for the host side; what has
#   --target is target code.
#
# The option can only be on where the plugin can compile code loaded by rustc: macOS on
# Arm64 and glibc Linux on Arm64 and x86-64. Elsewhere (musl Linux, say) the units it
# governs are LLVM's whatever it says, and asking for it is a note. Works in a temporary
# directory with its own stores; the cross build needs the standard library of its
# target (rustup target add --toolchain <nightly> <triple>) and is skipped without it,
# unless FORGE_REQUIRE_CROSS=1.

set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# The plugin links against the pinned nightly's rustc (rust-toolchain.toml), not whatever nightly is today.
TOOLCHAIN=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")}
case "$(uname -s)" in Darwin) SO_EXT=dylib ;; *) SO_EXT=so ;; esac
FORGE=${1:-$ROOT/target-plugin/release/forge}
export FORGE_BACKEND=${2:-$ROOT/target-plugin/release/librustc_codegen_forge.$SO_EXT}
[ -x "$FORGE" ] || { echo "no forge binary at $FORGE"; exit 2; }
[ -f "$FORGE_BACKEND" ] || { echo "no plugin at $FORGE_BACKEND"; exit 2; }
T=$(mktemp -d "${TMPDIR:-/tmp}/forge-unit-backends.XXXXXX")
T=$(cd "$T" && pwd -P)
export CARGO_INCREMENTAL=0
unset RUSTFLAGS CARGO_TARGET_DIR RUSTC_WRAPPER CARGO_BUILD_RUSTC_WRAPPER FORGE_LTO FORGE_LAZY_LIBS FORGE_STORE FORGE_HOST_MACROS CARGO_PROFILE_RELEASE_PANIC
trap 'rm -rf "$T"' EXIT

# Can the plugin compile host code here? (front.rs, HOST_MACRO_HOST)
case "$(uname -s) $(uname -m)" in
  "Darwin arm64") CAN=1 ;;
  "Linux aarch64" | "Linux x86_64") if getconf GNU_LIBC_VERSION >/dev/null 2>&1; then CAN=1; else CAN=0; fi ;;
  *) CAN=0 ;;
esac
HOST=$(rustc "+$TOOLCHAIN" -vV | sed -n 's/^host: //p')
case "$HOST" in
  x86_64-*) CROSS=aarch64-unknown-linux-musl ;;
  *) CROSS=x86_64-unknown-linux-musl ;;
esac
if rustup target list --installed --toolchain "$TOOLCHAIN" 2>/dev/null | grep -qx "$CROSS"; then CROSS_OK=1; else CROSS_OK=0; fi
# CI installs it, and sets FORGE_REQUIRE_CROSS=1 so that a missing one fails there.
REQUIRE_CROSS=${FORGE_REQUIRE_CROSS:-0}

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

# --- a workspace: a library, a proc-macro and a build script that link it, and what uses them
W=$T/ws
mkdir -p "$W/helper/src" "$W/mac/src" "$W/util/src" "$W/app/src"
cat > "$W/Cargo.toml" <<'EOF'
[workspace]
members = ["helper", "mac", "util", "app"]
default-members = ["app"]
resolver = "2"
EOF
printf '[package]\nname = "helper"\nversion = "0.1.0"\nedition = "2021"\n' > "$W/helper/Cargo.toml"
echo 'pub fn shout(s: &str) -> String { s.to_uppercase() }' > "$W/helper/src/lib.rs"
printf '[package]\nname = "mac"\nversion = "0.1.0"\nedition = "2021"\n\n[lib]\nproc-macro = true\n\n[dependencies]\nhelper = { path = "../helper" }\n' > "$W/mac/Cargo.toml"
cat > "$W/mac/src/lib.rs" <<'EOF'
use proc_macro::TokenStream;
#[proc_macro]
pub fn answer(_: TokenStream) -> TokenStream { helper::shout("42").parse().unwrap() }
EOF
printf '[package]\nname = "util"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\nhelper = { path = "../helper" }\nmac = { path = "../mac" }\n\n[build-dependencies]\nhelper = { path = "../helper" }\n' > "$W/util/Cargo.toml"
cat > "$W/util/build.rs" <<'EOF'
fn main() {
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("gen.rs");
    std::fs::write(out, format!("pub const GENERATED: &str = {:?};\n", helper::shout("gen"))).unwrap();
}
EOF
cat > "$W/util/src/lib.rs" <<'EOF'
include!(concat!(env!("OUT_DIR"), "/gen.rs"));
pub fn answer() -> u32 { mac::answer!() }
EOF
printf '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\nutil = { path = "../util" }\n' > "$W/app/Cargo.toml"
echo 'fn main() { println!("{} {}", util::GENERATED, util::answer()); }' > "$W/app/src/main.rs"
printf '[toolchain]\nchannel = "%s"\n' "$TOOLCHAIN" > "$W/rust-toolchain.toml"
cd "$W" || exit 2

# The backend in the key of each unit of a crate (the plugin, or llvm), one word per unit.
backend_of() { # backend_of <trace dir> <crate>
  for f in "$1/$2"-*; do [ -f "$f" ] && grep -m1 -E '^(forge:|llvm$)' "$f" | sed 's/^forge:.*/forge/'; done | sort | tr '\n' ' ' | sed 's/ $//'
}
# The units of a build, as "<crate>=<backends>": what the table below says.
units() { # units <trace dir>
  for c in helper mac build_script_build util app; do printf '%s=%s;' "$c" "$(backend_of "$1" "$c")"; done
}

# run <mode> <config> <expected units> <expected note: yes|no>
n=0
run() {
  mode=$1; config=$2; want=$3; note=$4
  n=$((n + 1))
  trace=$T/trace-$n
  mkdir -p "$trace"
  export FORGE_HOME=$T/home-$n
  flag=; env_set=
  case "$config" in
    default) ;;
    --no-host-macros | --host-macros) flag=$config ;;
    "FORGE_HOST_MACROS=0 --host-macros") flag=--host-macros; env_set=0 ;;
    FORGE_HOST_MACROS=*) env_set=${config#FORGE_HOST_MACROS=} ;;
  esac
  case "$mode" in
    native-unwind) args="build --release -p app" ;;
    native-abort) args="build --release -p app" ;;
    cross) args="build --release --target $CROSS -p util" ;;
  esac
  # (A flag-only run has no variable at all; the variable is exported only when set.)
  if [ "$mode" = native-abort ]; then export CARGO_PROFILE_RELEASE_PANIC=abort; else unset CARGO_PROFILE_RELEASE_PANIC; fi
  if [ -n "$env_set" ]; then export FORGE_HOST_MACROS=$env_set; else unset FORGE_HOST_MACROS; fi
  # shellcheck disable=SC2086
  log=$(FORGE_KEY_TRACE=$trace CARGO_TARGET_DIR=$T/target-$n $FORGE $args $flag 2>&1); st=$?
  unset FORGE_HOST_MACROS CARGO_PROFILE_RELEASE_PANIC
  check "$mode, $config: the build succeeds" 0 $st
  [ "$st" = 0 ] || echo "$log" | tail -15
  check "$mode, $config: the backend of each unit" "$want" "$(units "$trace")"
  if [ "$note" = yes ]; then
    contains "$mode, $config: the option is only a note on this host" "--host-macros needs a macOS or Linux (glibc) Arm64/x64 host" "$log"
  else
    lacks "$mode, $config: nothing to say about the option" "--host-macros needs" "$log"
  fi
}

# What a build gives to each backend when the option is on (and can be) or not, per mode.
# native-unwind: only the proc-macro follows the option; the build script is Forge's.
# native-abort and cross: the proc-macro and the host side's copy of the library do.
want() { # want <mode> <on: 1|0>
  case "$1:$2" in
    native-unwind:1) echo "helper=forge forge;mac=forge;build_script_build=forge;util=forge;app=forge;" ;;
    native-unwind:0) echo "helper=forge forge;mac=llvm;build_script_build=forge;util=forge;app=forge;" ;;
    native-abort:1) echo "helper=forge forge;mac=forge;build_script_build=llvm;util=forge;app=forge;" ;;
    native-abort:0) echo "helper=forge llvm;mac=llvm;build_script_build=llvm;util=forge;app=forge;" ;;
    cross:1) echo "helper=forge forge;mac=forge;build_script_build=llvm;util=forge;app=;" ;;
    cross:0) echo "helper=forge llvm;mac=llvm;build_script_build=llvm;util=forge;app=;" ;;
  esac
}

modes="native-unwind native-abort"
if [ $CROSS_OK = 1 ]; then
  modes="$modes cross"
elif [ "$REQUIRE_CROSS" != 0 ]; then
  echo "FAIL  the cross build needs the standard library of $CROSS: rustup target add --toolchain $TOOLCHAIN $CROSS"; fails=$((fails + 1))
else
  echo "skip  the cross build: no standard library of $CROSS (rustup target add --toolchain $TOOLCHAIN $CROSS)"
fi
for mode in $modes; do
  # (On: by default where the host can, and when asked for; off: when asked not to.)
  run $mode default "$(want $mode $CAN)" no
  run $mode --no-host-macros "$(want $mode 0)" no
  run $mode FORGE_HOST_MACROS=0 "$(want $mode 0)" no
  if [ $CAN = 1 ]; then note=no; else note=yes; fi
  run $mode --host-macros "$(want $mode $CAN)" $note
  run $mode FORGE_HOST_MACROS=1 "$(want $mode $CAN)" $note
  run $mode "FORGE_HOST_MACROS=0 --host-macros" "$(want $mode $CAN)" $note
done

# The help says the same as the table: the option does not reach a build script, nor
# the units of an unwinding build for this machine but its proc-macros.
help=$($FORGE --help 2>&1 | tr -s ' \n' ' ')
contains "forge --help: build scripts" "Build scripts are LLVM's in those builds." "$help"
contains "forge --help: unwinding builds" "every unit but a proc-macro, build scripts included, is target code: Forge's either way." "$help"

echo
if [ $fails = 0 ]; then echo "all unit backend tests passed"; else echo "$fails FAILED"; exit 1; fi
