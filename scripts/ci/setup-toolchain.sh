#!/bin/sh
# Installs a nightly with the components Forge needs, through rustup, in two steps
# so a cache can restore the toolchain directory between them.
#
# Usage: scripts/ci/setup-toolchain.sh resolve | install
#   resolve  reads CHANNEL (empty: the channel of rust-toolchain.toml) and COMPONENTS and
#            writes channel=, pinned= (true when CHANNEL was empty) and key=, a cache key
#            of the two, to $GITHUB_OUTPUT
#   install  reads CHANNEL (resolved), COMPONENTS and PINNED; installs the toolchain,
#            and exports FORGE_TOOLCHAIN to the later steps when PINNED is true
#
# A runner whose cache restored the toolchain finds it installed, so rustup only
# checks the channel manifest.
set -eu

if [ $# -ne 1 ]; then
    echo "usage: $0 resolve|install" >&2
    exit 2
fi

case "$1" in
    resolve)
        channel=${CHANNEL:-}
        pinned=false
        if [ -z "$channel" ]; then
            channel=$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' rust-toolchain.toml)
            pinned=true
        fi
        if [ -z "$channel" ]; then
            echo "setup-toolchain.sh: rust-toolchain.toml names no channel" >&2
            exit 1
        fi
        : "${COMPONENTS:?COMPONENTS is not set}"
        # A cache key cannot hold commas.
        components=$(printf '%s' "$COMPONENTS" | tr , +)
        printf 'channel=%s\npinned=%s\nkey=%s-%s\n' "$channel" "$pinned" "$channel" "$components" >>"$GITHUB_OUTPUT"
        ;;
    install)
        : "${CHANNEL:?CHANNEL is not set}"
        : "${COMPONENTS:?COMPONENTS is not set}"
        if ! command -v rustup >/dev/null 2>&1; then
            curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
            PATH=$HOME/.cargo/bin:$PATH
            export PATH
            echo "$HOME/.cargo/bin" >>"$GITHUB_PATH"
        fi
        rustup toolchain install "$CHANNEL" --profile minimal --component "$COMPONENTS"
        if [ "${PINNED:-false}" = true ]; then
            echo "FORGE_TOOLCHAIN=$CHANNEL" >>"$GITHUB_ENV"
        fi
        rustc "+$CHANNEL" -vV
        ;;
    *)
        echo "usage: $0 resolve|install" >&2
        exit 2
        ;;
esac
