# lib.sh: sourced helpers for the R2-B lifecycle replay (POSIX sh). Needs D (this directory).
W=$(cd "$D/../../../.." && pwd)
S=$W/.work
R1=$W/research/rust-stack/r1
TCH=/home/josh/.rustup/toolchains/nightly-2026-11-09-x86_64-unknown-linux-musl
KACHE=/home/josh/.cargo/bin/kache
TARGET=x86_64-unknown-linux-musl
CPUS=${CPUS:-24-27}
# Private toolchain environment. The user's global kache wrapper and cargo shim are bypassed.
export TMPDIR=$S/tmp CARGO_HOME=$S/cargo-home RUSTUP_TOOLCHAIN=nightly-2026-11-09-x86_64-unknown-linux-musl
export PATH=$TCH/bin:/home/josh/.local/bin:/usr/bin:/bin:/usr/local/bin
export RUSTC_WRAPPER=${RUSTC_WRAPPER-} CARGO_BUILD_RUSTC_WRAPPER=
unset CARGO_INCREMENTAL

up() { cut -d' ' -f1 /proc/uptime; }
# literal single-occurrence replace: sub1 FILE OLD NEW
sub1() {
  c=$(rg -cF -e "$2" "$1" 2>/dev/null || true)
  [ "${c:-0}" = 1 ] || { echo "sub1: anchor count ${c:-0} in $1: $2" >&2; return 1; }
  awk -v old="$2" -v new="$3" '{ i=index($0,old); if (i>0) $0=substr($0,1,i-1) new substr($0,i+length(old)); print }' "$1" > "$1.tmp" && mv "$1.tmp" "$1"
}
f_w1a() { echo "$1/crates/kache-protocol/src/lib.rs"; }
f_w1b() { echo "$1/crates/kache-core/src/size.rs"; }
f_w2a() { echo "$1/crates/xsh-codec/src/compression.rs"; }
f_w2b() { echo "$1/crates/xsh-codec/tests/gzip_profile.rs"; }
wl_cwd() { if [ "$1" = w1 ]; then echo "$2"; else echo "$2/crates/xsh-codec"; fi; }

# --- edits. Arguments: dir and old/new state values.
e_body() { # wl dir old new
  if [ "$1" = w1 ]; then sub1 "$(f_w1a "$2")" "TRANSFER_SCHEMA + $3 }" "TRANSFER_SCHEMA + $4 }"
  else sub1 "$(f_w2a "$2")" "(b\".r2g$3\", Codec::Gzip)" "(b\".r2g$4\", Codec::Gzip)"; fi
}
e_shared() { # w1 only: dir old new  (old r0kib means the alias is absent)
  f=$(f_w1b "$1")
  if [ "$2" = r0kib ]; then
    sub1 "$f" 'unit.eq_ignore_ascii_case("kib") => KIB' "unit.eq_ignore_ascii_case(\"kib\") || unit.eq_ignore_ascii_case(\"$3\") => KIB"
  else sub1 "$f" "eq_ignore_ascii_case(\"$2\")" "eq_ignore_ascii_case(\"$3\")"; fi
}
e_iface_w1() { sub1 "$(f_w1a "$1")" 'pub const TRANSFER_SCHEMA: u32 = 5;' 'pub const TRANSFER_SCHEMA: u32 = 6;'; }
e_level() { sub1 "$(f_w2a "$1")" "pub const DEFAULT_LEVEL: i64 = $2;" "pub const DEFAULT_LEVEL: i64 = $3;"; }
e_sig_w2() {
  sub1 "$(f_w2a "$1")" 'pub fn from_suffix(name: &[u8]) -> Option<Self> {' 'pub fn from_suffix<T: AsRef<[u8]>>(name: T) -> Option<Self> {\n        let name = name.as_ref();'
  sub1 "$(f_w2b "$1")" 'let public_signature: fn(&[u8]) -> Option<Codec> = Codec::from_suffix;' 'let public_signature: fn(Vec<u8>) -> Option<Codec> = Codec::from_suffix::<Vec<u8>>;'
  sub1 "$(f_w2b "$1")" 'assert_eq!(public_signature(b"log.tgz"), Some(Codec::Gzip));' 'assert_eq!(public_signature(b"log.tgz".to_vec()), Some(Codec::Gzip));'
}
e_invalid() { # wl dir
  if [ "$1" = w1 ]; then f=$(f_w1a "$2"); else f=$(f_w2a "$2"); fi
  printf '%s\n' '// R2-INVALID-BEGIN' 'fn _r2_invalid(input: String) {' '    drop(input);' '    println!("{input}");' '}' '// R2-INVALID-END' >> "$f"
}
e_repair() { if [ "$1" = w1 ]; then f=$(f_w1a "$2"); else f=$(f_w2a "$2"); fi; sed -i '/R2-INVALID-BEGIN/,/R2-INVALID-END/d' "$f"; }

# initial state of a base kind: sets v unit level
init_state() { # wl basekind
  v=0 unit=r0kib level=6
  case "$2" in
    E1) v=1013 ;;
    E2) if [ "$1" = w1 ]; then unit=r1023kib; fi ;;
  esac
}
