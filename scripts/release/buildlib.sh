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
# Linux archives are built on a musl host, as in scripts/ci/musl-host.sh: its
# rustc links musl dynamically, so the backend is a shared library built with
# crt-static off, and `forge` is a static executable.
#
# The Darwin archive is built on macOS, or on Linux arm64 in the emulated macOS of
# laputa-systems/action-macos-27-emulated. The plugin cannot be cross-compiled: rustc's own
# crates name the macOS builds of their proc macros by hash, which only a macOS rustc loads.
#
# Usage: scripts/release/buildlib.sh TARGET OUT_DIR
#   TARGET   x86_64-unknown-linux-musl, aarch64-unknown-linux-musl or aarch64-apple-darwin
#   OUT_DIR  receives <name>.tar.xz and <name>.manifest.json
#
# Environment:
#   MACOS27  that action's launcher, needed to build the Darwin archive on Linux
set -eu

if [ "$#" -eq 4 ] && [ "$1" = --runtime ]; then
    target=$2
    work=$3
    stage=$4
    root=$(cd "$(dirname "$0")/../.." && pwd)
    export PLUGIN="$stage/lib/librustc_codegen_forge.so" TARGET="$target"
    export FORGE_TOOLCHAIN=nightly-2026-11-09
    export RUSTUP_TOOLCHAIN=$FORGE_TOOLCHAIN
    test "$(rustc --print host-tuple)" = "$target"
    test "$(rustc -vV | awk '/^commit-hash:/ {print $2}')" = "$(cat "$root/setup/rustc.commit")"
    cmp "$root/setup/crabc.commit" "$CRABC/commit"
    mkdir "$stage/runtime"
    cp "$CRABC/commit" "$stage/runtime/crabc.commit"
    cp -R "$CRABC/licenses" "$stage/runtime/"
    (cd "$stage" && sha256sum lib/librustc_codegen_forge.so runtime/crabc.commit >runtime/SHA256SUMS)
    for profile in crabc-abort crabc-unwind; do
        product="$stage/runtime/$profile"
        mkdir "$product"
        for attempt in first second; do
            out="$work/$profile-$attempt"
            "$root/scripts/forge-sysroot.sh" "$out" "$profile"
            (
                cd "$out"
                sha256sum crabc/* lib/rustlib/"$target"/lib/* >SHA256SUMS
            )
            if [ "$attempt" = first ]; then
                mv "$out/crabc" "$out/lib" "$out/SHA256SUMS" "$product/"
            else
                cmp "$out/SHA256SUMS" "$product/SHA256SUMS"
            fi
        done
    done
    exit 0
fi

# The guest has the pinned compiler on PATH but no git or rustup.
if [ "$#" -eq 4 ] && [ "$1" = --compile ]; then
    shift
target=$1
work=$2
stage=$3
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
case "$target" in
    *-apple-darwin) plugin=librustc_codegen_forge.dylib ;;
    *) plugin=librustc_codegen_forge.so ;;
esac

host=$(rustc -vV | sed -n 's/^host: //p')
if [ "$host" != "$target" ]; then
    echo "buildlib.sh: rustc's host is $host, not $target" >&2
    exit 1
fi
rustc_commit=$(rustc -vV | sed -n 's/^commit-hash: //p')
expected_rustc_commit=$(cat "$ROOT/setup/rustc.commit")
if [ "$rustc_commit" != "$expected_rustc_commit" ]; then
    echo "buildlib.sh: rustc commit $rustc_commit does not match $expected_rustc_commit" >&2
    exit 1
fi

cargo_home=${CARGO_HOME:-$HOME/.cargo}
remap="--remap-path-prefix=$ROOT=/forge --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$work=/work"

# The plugin and forge are built with the same flags and one set of dependency features,
# so they share every library they have in common. On musl those flags turn crt-static
# off, as a shared library needs, and only the forge executable itself turns it back on.
static=
case "$target" in
    *-linux-musl)
        remap="-C target-feature=-crt-static $remap"
        static=-Ctarget-feature=+crt-static
        ;;
esac
RUSTFLAGS=$remap
CARGO_UNSTABLE_FEATURE_UNIFICATION=true
CARGO_RESOLVER_FEATURE_UNIFICATION=workspace
export RUSTFLAGS CARGO_UNSTABLE_FEATURE_UNIFICATION CARGO_RESOLVER_FEATURE_UNIFICATION
cargo build --locked --release -p rustc_codegen_forge --target-dir "$work/build"
cargo rustc --locked --release -p forge-tool --bin forge --target-dir "$work/build" -- ${static:+"$static"}
unset RUSTFLAGS CARGO_UNSTABLE_FEATURE_UNIFICATION CARGO_RESOLVER_FEATURE_UNIFICATION
case "$target" in
    *-linux-musl)
        if readelf -l "$work/build/release/forge" | grep -q INTERP; then
            echo "buildlib.sh: forge is not a static executable" >&2
            exit 1
        fi
        ;;
esac

mkdir -p "$stage/bin" "$stage/lib"
cp "$work/build/release/forge" "$stage/bin/forge"
cp "$work/build/release/$plugin" "$stage/lib/$plugin"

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
    result=$(./target/release/hello)
    test "$result" = "1346268 29"
)
    exit 0
fi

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
    aarch64-apple-darwin) plugin=librustc_codegen_forge.dylib ;;
    *) echo "buildlib.sh: unsupported target $target" >&2; exit 2 ;;
esac
emulated=
if [ "$target" = aarch64-apple-darwin ] && [ "$(uname -s)" != Darwin ]; then
    emulated=1
    if [ -z "${MACOS27:-}" ]; then
        echo "buildlib.sh: set MACOS27 to build $target on $(uname -s)" >&2
        exit 2
    fi
fi

if command -v apk >/dev/null 2>&1; then
    apk add --no-cache binutils curl gcc git musl-dev tar xz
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
set -- --profile minimal --component rustc-dev,llvm-tools,rust-src
if [ -n "$emulated" ]; then
    toolchain_dir=${RUSTUP_HOME:-$HOME/.rustup}/toolchains/$toolchain-$target
    rustup toolchain install "$toolchain-$target" --force-non-host "$@"
else
    rustup toolchain install "$toolchain" "$@"
    RUSTUP_TOOLCHAIN=$toolchain
    export RUSTUP_TOOLCHAIN
fi

# Reproducible timestamps: with the path maps of the compiler, the archive depends on the
# commit, the nightly and the target, not on where or when it was built.
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
export SOURCE_DATE_EPOCH
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
version=$version.$(printf '%s' "$toolchain" | sed 's/^nightly-\([0-9]*\)-\([0-9]*\)-\([0-9]*\)$/nightly\1\2\3/')
name=forge-$version-$target
stage=$work/stage/$name

# A text stub for a library that rustc_driver, which the plugin loads, already links:
# the linker needs the name, and no symbol of it.
stub() {
    mkdir -p "$(dirname "$sdk/$1")"
    printf -- '--- !tapi-tbd\ntbd-version: 4\ntargets: [ arm64-macos ]\ninstall-name: "/%s"\n...\n' "$2" >"$sdk/$1.tbd"
}

# The emulated macOS has no Xcode. The toolchain's own rust-lld links, Zig compiles the C
# dependencies, and Zig's libSystem stub stands in for Apple's SDK. The action pins Zig.
compile_emulated() {
    cross=$(cd "$(dirname "$MACOS27")/../toolchain" && pwd)
    sh "$cross/verify_zig.sh" aarch64-macos "$work"
    for d in "$work"/zig-aarch64-macos-*; do zig=$d; done
    sdk=$work/sdk
    mkdir -p "$sdk/usr/lib"
    for lib in System c m; do cp "$zig/lib/libc/darwin/libSystem.tbd" "$sdk/usr/lib/lib$lib.tbd"; done
    cp "$cross/darwin-stubs/usr/lib/libiconv.tbd" "$sdk/usr/lib/"
    stub usr/lib/libobjc usr/lib/libobjc.A.dylib
    stub usr/lib/libz usr/lib/libz.1.dylib
    stub usr/lib/libc++ usr/lib/libc++.1.dylib
    stub System/Library/Frameworks/Foundation.framework/Foundation \
        System/Library/Frameworks/Foundation.framework/Versions/C/Foundation

    # The guest sees this machine's files under this directory.
    guest=/Volumes/SystemRoot
    (cd "$work" && "$MACOS27" shell --timeout 5400 -- /usr/bin/env \
        PATH="$guest$toolchain_dir/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
        SOURCE_DATE_EPOCH="$SOURCE_DATE_EPOCH" SDKROOT="$guest$sdk" \
        CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=rust-lld \
        CC="$guest$cross/zigcc" AR="$guest$toolchain_dir/lib/rustlib/$target/bin/llvm-ar" \
        ZIG="$guest$zig/zig" ZIG_TARGET=aarch64-macos.11.0 \
        ZIG_GLOBAL_CACHE_DIR="$guest$work/zig-cache" ZIG_LOCAL_CACHE_DIR="$guest$work/zig-cache" \
        /bin/sh "$guest$ROOT/scripts/release/buildlib.sh" --compile "$target" "$guest$work" "$guest$stage")
}

if [ -n "$emulated" ]; then
    compile_emulated
else
    scripts/release/buildlib.sh --compile "$target" "$work" "$stage"
fi
rustc_commit=$(cat "$ROOT/setup/rustc.commit")

if [ "$plugin" = librustc_codegen_forge.so ]; then
    scripts/release/buildlib.sh --runtime "$target" "$work" "$stage"
    mkdir -p "$stage/scripts/linux"
    cp scripts/linux/crabc-abort-link.sh scripts/linux/crabc-abort-elf.awk "$stage/scripts/linux/"
fi
cp LICENSE-APACHE LICENSE-MIT "$stage/"
{
    printf '# Forge %s (%s)\n\n' "$version" "$target"
    printf 'Built from laputa-systems/forge at %s with rustc %s (%s).\n\n' "$(git rev-parse HEAD)" "$rustc_commit" "$toolchain"
    printf 'Set FORGE_BACKEND to lib/%s in this directory and run bin/forge with\n' "$plugin"
    printf 'the same rustc, for example RUSTUP_TOOLCHAIN=%s forge build.\n' "$toolchain"
    printf 'The backend loads only into that rustc.\n'
    if [ -d "$stage/runtime" ]; then
        printf 'Linux runtime profiles are in runtime/crabc-abort and runtime/crabc-unwind.\n'
        printf 'Verify runtime/SHA256SUMS here and SHA256SUMS inside each profile.\n'
    fi
} >"$stage/README.md"

# A reproducible archive: sorted entries owned by 0:0, stamped with the commit
# time, compressed at one fixed xz preset in blocks of a fixed size, which give the same
# bytes for any number of threads above one.
find "$stage" -type d -exec chmod 755 {} +
find "$stage" -type f -exec chmod 644 {} +
chmod 755 "$stage/bin/forge" "$stage/lib/$plugin"
if [ -d "$stage/runtime" ]; then chmod 755 "$stage/scripts/linux/crabc-abort-link.sh"; fi
(cd "$work/stage" && "$tar" --sort=name --format=posix \
    --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime \
    --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
    -cf "$work/$name.tar" "$name")
xz -9e -T4 --block-size=16MiB <"$work/$name.tar" >"$out/$name.tar.xz"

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
