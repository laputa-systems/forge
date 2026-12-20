#!/bin/sh
# Acceptance check for the synthetic provider identity/contract fixture.
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH= cd -- "$here/../../.." && pwd)
mkdir -p "$root/.work/tmp"
tmp=$(mktemp -d "$root/.work/tmp/crabc-check.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
export TMPDIR="$tmp"

CC=${CC:-cc}
CFLAGS="-O2 -Wall -Wextra -Werror"

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

make_manifest() { # OUT HASH VERSION EXTENT
    printf 'provider=copy\nversion=%s\ncopy_extent=%s\nprovider_sha256=%s\n' \
        "$3" "$4" "$2" > "$1"
}

sha_of() {
    sha256sum "$1" | awk '{print $1}'
}

reject() { # NAME MANIFEST PROVIDER OUTPUT
    name=$1
    manifest=$2
    provider=$3
    output=$4
    rm -f "$output"
    if sh "$here/link.sh" "$manifest" "$provider" "$tmp/consumer.o" "$output" \
        >"$tmp/$name.log" 2>&1; then
        cat "$tmp/$name.log" >&2
        fail "negative control accepted: $name"
    fi
    [ ! -e "$output" ] || fail "negative control produced output: $name"
    first=
    IFS= read -r first < "$tmp/$name.log" || true
    printf 'REJECTED %s: %s\n' "$name" "$first"
}

$CC $CFLAGS -c "$here/provider.c" -o "$tmp/provider.o"
$CC $CFLAGS -c "$here/consumer.c" -o "$tmp/consumer.o"

hash=$(sha_of "$tmp/provider.o")
make_manifest "$tmp/manifest" "$hash" "crabc.copy.v1" 16

sh "$here/link.sh" "$tmp/manifest" "$tmp/provider.o" "$tmp/consumer.o" "$tmp/positive"
verified=$("$tmp/positive")
[ "$verified" = "positive: provider copy extent 16 verified" ] ||
    fail "positive runtime verification failed: $verified"
printf 'POSITIVE accepted: %s\n' "$verified"

# 1. Substituted provider: same metadata, different bytes than the manifest hash.
$CC $CFLAGS -DPROVIDER_ALT=1 -c "$here/provider.c" -o "$tmp/provider_alt.o"
[ "$(sha_of "$tmp/provider_alt.o")" != "$hash" ] || fail "substituted provider is byte-identical"
reject substituted-provider "$tmp/manifest" "$tmp/provider_alt.o" "$tmp/out-substituted"

# 2. Edited manifest: contract fact changed while provider bytes still match hash.
while IFS= read -r line; do
    case $line in
        copy_extent=*) printf 'copy_extent=24\n' ;;
        *) printf '%s\n' "$line" ;;
    esac
done < "$tmp/manifest" > "$tmp/manifest_edited"
reject edited-manifest "$tmp/manifest_edited" "$tmp/provider.o" "$tmp/out-edited"

# 3. Version mismatch: manifest hash matches provider bytes, version differs.
$CC $CFLAGS '-DPROVIDER_VERSION="crabc.copy.v2"' -c "$here/provider.c" -o "$tmp/provider_v2.o"
make_manifest "$tmp/manifest_v2" "$(sha_of "$tmp/provider_v2.o")" "crabc.copy.v1" 16
reject version-mismatch "$tmp/manifest_v2" "$tmp/provider_v2.o" "$tmp/out-version"

# 4. Missing manifest.
reject missing-manifest "$tmp/no-such-manifest" "$tmp/provider.o" "$tmp/out-missing"

# 5. Provider violating stated copy extent: manifest hash matches provider bytes,
#    version matches, but the provider declares and copies only 8 bytes.
$CC $CFLAGS -DPROVIDER_EXTENT=8 -c "$here/provider.c" -o "$tmp/provider_extent8.o"
make_manifest "$tmp/manifest_extent8" "$(sha_of "$tmp/provider_extent8.o")" "crabc.copy.v1" 16
reject extent-violation "$tmp/manifest_extent8" "$tmp/provider_extent8.o" "$tmp/out-extent"

# 6. Oversized provider: manifest and provider agree on 24 bytes, but the consumer relies on
#    exactly 16, so a provider that writes past them must not link.
$CC $CFLAGS -DPROVIDER_EXTENT=24 -c "$here/provider.c" -o "$tmp/provider_extent24.o"
make_manifest "$tmp/manifest_extent24" "$(sha_of "$tmp/provider_extent24.o")" "crabc.copy.v1" 24
reject oversized-extent "$tmp/manifest_extent24" "$tmp/provider_extent24.o" "$tmp/out-oversized"

echo "ALL 6 NEGATIVE CONTROLS REJECTED"
