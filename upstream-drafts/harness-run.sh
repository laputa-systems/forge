#!/bin/sh
# run.sh DIR FORGE_ARG TAG
# Builds DIR/Dockerfile with two local substitutions only:
#  - a proxy CA layer after FROM (cloud egress proxy),
#  - the codeload ADD served from `git archive` of the same commit (codeload of
#    0xtlt/forge is refused by this session's proxy).
set -eu
d=$1; forge=$2; tag=$3
sha=${forge##*/}
ctx=$(mktemp -d /tmp/ctx.XXXX)
cp /home/user/repro/ca.crt "$ctx/ca.crt"
git -C /home/user/forge archive --format=tar.gz --prefix="forge-$sha/" "$sha" > "$ctx/forge.tar.gz"
awk '/^FROM /&&!done{print; print "COPY ca.crt /usr/local/share/ca-certificates/ccr.crt\nENV SSL_CERT_FILE=/usr/local/share/ca-certificates/ccr.crt CARGO_HTTP_CAINFO=/usr/local/share/ca-certificates/ccr.crt CURL_CA_BUNDLE=/usr/local/share/ca-certificates/ccr.crt"; done=1; next}
     /^ADD https:\/\/codeload/{print "COPY forge.tar.gz /forge.tar.gz"; next} {print}' "$d/Dockerfile" > "$ctx/Dockerfile"
for f in "$d"/*; do [ "$(basename "$f")" = Dockerfile ] || cp -r "$f" "$ctx/"; done
docker build --progress=plain --network host \
  --build-arg HTTPS_PROXY=http://127.0.0.1:40079 --build-arg https_proxy=http://127.0.0.1:40079 \
  --build-arg NO_PROXY="$NO_PROXY" --build-arg no_proxy="$NO_PROXY" \
  --build-arg FORGE="$forge" -t "$tag" "$ctx"
