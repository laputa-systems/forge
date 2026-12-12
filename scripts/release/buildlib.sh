#!/bin/sh
# Builds, smoke-tests and packages the Forge archive that laputa-systems/buildlib
# installs (`buildlib tools lock forge <tag>`). The archive holds the `forge`
# executable and the codegen backend built for one rustc nightly:
#
#   forge-<version>-<target>/bin/forge
#   forge-<version>-<target>/lib/librustc_codegen_forge.so   (.dylib on macOS)
#
# A consumer points FORGE_BACKEND at the backend; `forge setup` is not needed.
# The nightly comes from sources.lock.json, and <version> is the workspace
# version with that nightly's date, for example 0.2.0.nightly20261109, because
# the backend loads only into that exact rustc.
#
# The musl Linux archives are built on a musl host, as in
# scripts/ci/musl-host.sh: its rustc links musl dynamically, so the backend is
# a shared library built with crt-static off, and `forge` is a static
# executable.
#
# The glibc Linux archives are built on a glibc host. Their backend links the
# glibc rustc's librustc_driver, and their `forge` is a glibc executable too:
# `forge` takes the host it serves from the target it was built for, and a
# musl `forge` refuses a glibc rustc ("the Forge plugin requires a
# x86_64-unknown-linux-musl host"). The release builds them in an old glibc
# image, so they run on that glibc and newer; README.md names the oldest.
#
# Usage: scripts/release/buildlib.sh TARGET OUT_DIR
#   TARGET   x86_64-unknown-linux-musl, aarch64-unknown-linux-musl,
#            x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
#            aarch64-apple-darwin or x86_64-apple-darwin
#   OUT_DIR  receives <name>.tar.xz and <name>.manifest.json
set -eu

if [ $# -ne 2 ]; then
    echo "usage: $0 TARGET OUT_DIR" >&2
    exit 2
fi
target=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

case "$target" in
    x86_64-unknown-linux-musl | aarch64-unknown-linux-musl) plugin=librustc_codegen_forge.so ;;
    x86_64-unknown-linux-gnu | aarch64-unknown-linux-gnu) plugin=librustc_codegen_forge.so ;;
    aarch64-apple-darwin | x86_64-apple-darwin) plugin=librustc_codegen_forge.dylib ;;
    *) echo "buildlib.sh: unsupported target $target" >&2; exit 2 ;;
esac

if command -v apk >/dev/null 2>&1; then
    apk add --no-cache binutils curl gcc git musl-dev tar xz
elif command -v apt-get >/dev/null 2>&1; then
    # A bare Debian or Ubuntu image, as the glibc release builds use.
    for tool in curl gcc git objdump readelf xz; do
        if ! command -v "$tool" >/dev/null 2>&1; then
            DEBIAN_FRONTEND=noninteractive apt-get update -q
            DEBIAN_FRONTEND=noninteractive apt-get install -qy --no-install-recommends \
                binutils ca-certificates curl gcc git libc6-dev xz-utils
            break
        fi
    done
fi
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
        sh -s -- -y --profile minimal --default-toolchain none --no-modify-path
fi
PATH=$HOME/.cargo/bin:$PATH
export PATH

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}
# GNU tar writes the reproducible archive; macOS runners have it as gtar.
tar=tar
if command -v gtar >/dev/null 2>&1; then tar=gtar; fi
if ! "$tar" --version 2>/dev/null | grep -q 'GNU tar'; then
    echo "buildlib.sh: needs GNU tar" >&2
    exit 1
fi

# The pinned nightly, checked against the digest of its channel manifest.
# sources.lock.json has one input, written one key per line.
lock_field() {
    sed -n "s/^ *\"$1\": \"\(.*\)\",\{0,1\}$/\1/p" "$ROOT/sources.lock.json"
}
toolchain=$(lock_field version)
manifest_url=$(lock_field url)
manifest_sha=$(lock_field sha256)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl --proto '=https' --tlsv1.2 -sSfL "$manifest_url" -o "$work/channel.toml"
if [ "$(sha256 "$work/channel.toml")" != "$manifest_sha" ]; then
    echo "buildlib.sh: $manifest_url does not match sources.lock.json" >&2
    exit 1
fi
rustup toolchain install "$toolchain" --profile minimal --component rustc-dev,llvm-tools,rust-src
RUSTUP_TOOLCHAIN=$toolchain
export RUSTUP_TOOLCHAIN

host=$(rustc -vV | sed -n 's/^host: //p')
if [ "$host" != "$target" ]; then
    echo "buildlib.sh: rustc's host is $host, not $target" >&2
    exit 1
fi
rustc_commit=$(rustc -vV | sed -n 's/^commit-hash: //p')

# Reproducible paths and timestamps: the archive depends on the commit, the
# nightly and the target, not on where or when it was built.
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
export SOURCE_DATE_EPOCH
cargo_home=${CARGO_HOME:-$HOME/.cargo}
remap="--remap-path-prefix=$ROOT=/forge --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$work=/work"

plugin_flags=$remap
case "$target" in *-linux-musl) plugin_flags="-C target-feature=-crt-static $remap" ;; esac
RUSTFLAGS=$plugin_flags cargo build --locked --release -p rustc_codegen_forge --target-dir "$work/plugin"
RUSTFLAGS=$remap cargo build --locked --release -p forge-tool --target-dir "$work/cli"
# The newest glibc symbol version either file needs: the archive's floor.
glibc=
case "$target" in
    *-linux-musl)
        if readelf -l "$work/cli/release/forge" | grep -q INTERP; then
            echo "buildlib.sh: forge is not a static executable" >&2
            exit 1
        fi
        ;;
    *-linux-gnu)
        glibc=$(objdump -T "$work/cli/release/forge" "$work/plugin/release/$plugin" |
            grep -o 'GLIBC_[0-9][0-9.]*[0-9]' | sed 's/^GLIBC_//' | sort -u -t . -k 1,1n -k 2,2n -k 3,3n | tail -n 1)
        if [ -z "$glibc" ]; then
            echo "buildlib.sh: found no glibc symbol versions in forge or the backend" >&2
            exit 1
        fi
        echo "buildlib.sh: the archive needs glibc $glibc or newer"
        ;;
esac

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
version=$version.$(printf '%s' "$toolchain" | sed 's/^nightly-\([0-9]*\)-\([0-9]*\)-\([0-9]*\)$/nightly\1\2\3/')
name=forge-$version-$target
stage=$work/stage/$name
mkdir -p "$stage/bin" "$stage/lib"
cp "$work/cli/release/forge" "$stage/bin/forge"
cp "$work/plugin/release/$plugin" "$stage/lib/$plugin"
cp LICENSE-APACHE LICENSE-MIT "$stage/"
{
    printf '# Forge %s (%s)\n\n' "$version" "$target"
    printf 'Built from laputa-systems/forge at %s with rustc %s (%s).\n\n' "$(git rev-parse HEAD)" "$rustc_commit" "$toolchain"
    printf 'Set FORGE_BACKEND to lib/%s in this directory and run bin/forge with\n' "$plugin"
    printf 'the same rustc, for example RUSTUP_TOOLCHAIN=%s forge build.\n' "$toolchain"
    printf 'The backend loads only into that rustc.\n'
    if [ -n "$glibc" ]; then
        printf '\nBoth files need glibc %s or newer.\n' "$glibc"
    fi
} >"$stage/README.md"

# Smoke test through FORGE_BACKEND, the way buildlib consumers run Forge, with
# no LLVM fallback.
mkdir -p "$work/hello/src"
printf '[package]\nname = "hello"\nversion = "0.1.0"\nedition = "2024"\n' >"$work/hello/Cargo.toml"
cat >"$work/hello/src/main.rs" <<'RUST'
use std::collections::BTreeMap;

fn fib(n: u64) -> u64 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}

fn main() {
    let v: Vec<u64> = (0..30).map(fib).collect();
    let hex: BTreeMap<u64, String> = v.iter().map(|x| (*x, format!("{x:x}"))).collect();
    println!("{} {}", v.iter().sum::<u64>(), hex.len());
}
RUST
(
    export FORGE_BACKEND="$stage/lib/$plugin" FORGE_HOME="$work/home"
    "$stage/bin/forge" doctor
    cd "$work/hello"
    "$stage/bin/forge" build --release --no-llvm-fallback
    test "$(./target/release/hello)" = "1346268 29"
)

# A reproducible archive: sorted entries owned by 0:0, stamped with the commit
# time, compressed at one fixed xz preset.
find "$stage" -type d -exec chmod 755 {} +
find "$stage" -type f -exec chmod 644 {} +
chmod 755 "$stage/bin/forge" "$stage/lib/$plugin"
(cd "$work/stage" && "$tar" --sort=name --format=posix \
    --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime \
    --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
    -cf - "$name") | xz -9e -T1 >"$out/$name.tar.xz"

files=$(cd "$stage" && find . -type f | sed 's|^\./||' | LC_ALL=C sort | while read -r f; do
    printf '    "%s": "%s",\n' "$f" "$(sha256 "$stage/$f")"
done | sed '$ s/,$//')
cat >"$out/$name.manifest.json" <<JSON
{
  "schema_version": 1,
  "product": "forge",
  "version": "$version",
  "target": "$target",
  "source_revision": "$(git rev-parse HEAD)",
  "sources_lock_sha256": "$(sha256 "$ROOT/sources.lock.json")",
  "toolchain": "$toolchain",
  "rustc_commit": "$rustc_commit",
  "archive_sha256": "$(sha256 "$out/$name.tar.xz")",
  "files": {
$files
  }
}
JSON
echo "buildlib.sh: wrote $out/$name.tar.xz"
