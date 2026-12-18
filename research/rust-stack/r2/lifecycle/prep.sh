#!/bin/sh
# prep.sh: build the pinned base trees under .work/base (refuses to overwrite).
# w1 = kache 9fdff052 export + oracle; w2 = xsh 72e987fc codec scope (.cargo + crates/xsh-codec) + oracle.
# w?-E1 / w?-E2 = base plus an earlier agent's committed edits (two divergent branches).
set -eu
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
B=$S/base; [ ! -e "$B" ] || { echo "base exists: $B" >&2; exit 1; }
mkdir -p "$B/w1" "$B/w2"
cp -R "$S/src/kache/." "$B/w1/"
cp -R "$S/src/xsh/.cargo" "$B/w2/.cargo"; mkdir -p "$B/w2/crates"; cp -R "$S/src/xsh/crates/xsh-codec" "$B/w2/crates/xsh-codec"
# w1 oracle: collapse the 3-line default fn so a body edit is a one-token change, append the oracle test
f=$(f_w1a "$B/w1")
awk '/^const fn default_transfer_schema\(\) -> u32 \{$/ {print "const fn default_transfer_schema() -> u32 { TRANSFER_SCHEMA + 0 }"; skip=2; next} skip>0 {skip--; next} {print}' "$f" > "$f.tmp" && mv "$f.tmp" "$f"
cat >> "$f" <<'EOF'

#[cfg(test)]
#[test]
fn r2_oracle() {
    let v: u32 = std::env::var("R2_V").unwrap().parse().unwrap();
    assert_eq!(default_transfer_schema(), TRANSFER_SCHEMA + v);
    let unit = std::env::var("R2_UNIT").unwrap();
    let parsed = kache_core::size::parse_size(&format!("1{unit}"));
    assert_eq!(parsed, if unit == "r0kib" { None } else { Some(1024) });
}
EOF
rg -c 'TRANSFER_SCHEMA \+ 0 \}' "$f" >/dev/null
# w2 base: one extra suffix r2g0 so edits keep the array length stable
sub1 "$(f_w2a "$B/w2")" 'const SUFFIXES: [(&[u8], Codec); 11]' 'const SUFFIXES: [(&[u8], Codec); 12]'
sub1 "$(f_w2a "$B/w2")" '(b".tgz", Codec::Gzip),' '(b".tgz", Codec::Gzip), (b".r2g0", Codec::Gzip),'
cat >> "$(f_w2b "$B/w2")" <<'EOF'

#[test]
fn r2_oracle() {
    let v = std::env::var("R2_V").unwrap();
    assert_eq!(Codec::from_suffix(format!("log.r2g{v}").as_bytes()), Some(Codec::Gzip));
    let level: i64 = std::env::var("R2_LEVEL").unwrap().parse().unwrap();
    assert_eq!(xsh_codec::DEFAULT_LEVEL, level);
    let public_signature: fn(&[u8]) -> Option<Codec> = Codec::from_suffix;
    assert_eq!(public_signature(b"log.tgz"), Some(Codec::Gzip));
}
EOF
# evolved bases: E1 = three body edits by an earlier agent (V=1013); E2 = a different earlier agent's interface/shared/signature edit
for wl in w1 w2; do
  cp -R "$B/$wl" "$B/$wl-E1"; cp -R "$B/$wl" "$B/$wl-E2"
  e_body $wl "$B/$wl-E1" 0 1013
done
e_iface_w1 "$B/w1-E2"; e_shared "$B/w1-E2" r0kib r1023kib
e_sig_w2 "$B/w2-E2"
mv "$B/w1" "$B/w1-O"; mv "$B/w2" "$B/w2-O"
echo prepared "$B"
