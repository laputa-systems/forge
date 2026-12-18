#!/usr/bin/env bash
# Executes only the verified public Mitts release's local/offline interface.
set -euo pipefail
w=$1; evidence=$2
p="$w/mitts-admission"; archive="$p/mitts.tar.gz"
mkdir -p "$evidence" "$p"/{workspace/src,vendorbin,home,cargo-home,cache,tmp}
url=https://github.com/alex09x/mitts/releases/download/v0.5.30/mitts-v0.5.30-x86_64-unknown-linux-gnu.tar.gz
curl -fL -sS --retry 1 --max-time 90 "$url" -o "$archive"
printf '%s  %s\n' f1618afbd59c0a2574cb38e725279dad9d6892d2714d8a6414931b71fbde0ed5 "$archive" | sha256sum -c -
# Only copy the exact regular executable, no archive-managed paths or attributes.
python3 -B - "$archive" "$p/vendorbin/mitts" <<'PY'
from pathlib import Path
import shutil
import sys
import tarfile
with tarfile.open(sys.argv[1]) as archive:
    candidates=[m for m in archive.getmembers() if m.name.split("/")[-1]=="mitts"]
    assert len(candidates)==1 and candidates[0].isfile()
    with Path(sys.argv[2]).open("xb") as dst:
        shutil.copyfileobj(archive.extractfile(candidates[0]),dst)
Path(sys.argv[2]).chmod(0o755)
PY
cat > "$p/workspace/Cargo.toml" <<'TOML'
[package]
name = "r1-mitts-admission"
version = "0.0.0"
edition = "2024"
TOML
cat > "$p/workspace/build.rs" <<'RS'
fn main() {
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let data = std::fs::read_to_string("wanted.txt").unwrap();
    let n: u32 = data.trim().parse().unwrap();
    println!("cargo:rerun-if-changed=wanted.txt");
    std::fs::write(path.join("value.rs"), format!("const VALUE: u32 = {n};\n")).unwrap();
}
RS
cat > "$p/workspace/src/lib.rs" <<'RS'
include!(concat!(env!("OUT_DIR"), "/value.rs"));
#[test]
fn generated_value() {
    assert_eq!(VALUE, std::env::var("R1_EXPECT").unwrap().parse::<u32>().unwrap());
}
RS
cd "$p/workspace"
run() {
  # Normal disposable credentials-free env; the donor gets only reviewed local files and toolchain.
  env -i PATH="$w/tool/bin:/usr/bin:/bin" HOME="$p/home" CARGO_HOME="$p/cargo-home" \
     TMPDIR="$p/tmp" LANG=C.UTF-8 RUSTC="$w/tool/bin/rustc" R1_EXPECT="$expect" \
     CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$p/cargo-oracle" MITTS_VERIFY_RESTORE=1 \
     "$@"
}
expect=43
run "$w/tool/bin/cargo" generate-lockfile --offline
run "$p/vendorbin/mitts" --version | tee "$evidence/version.txt"
run "$p/vendorbin/mitts" test --help | grep -E -- '(--locked|--offline|--cache-dir)' > "$evidence/help-scope.txt"
for expect in 43 47; do
  printf '%s\n' "$expect" > wanted.txt
  run "$w/tool/bin/cargo" test --frozen -j1 > "$evidence/cargo-$expect.log" 2>&1
  run "$p/vendorbin/mitts" test --locked --offline --target-dir "$p/mitts-target" --cache-dir "$p/cache" -j1 --verbose > "$evidence/mitts-$expect.log" 2>&1
  grep -F 'test result: ok. 1 passed; 0 failed' "$evidence/cargo-$expect.log"
  grep -F 'test result: ok. 1 passed; 0 failed' "$evidence/mitts-$expect.log"
done
printf '\nfn _negative(s: String) { drop(s); println!("{s}"); }\n' >> src/lib.rs
if run "$p/vendorbin/mitts" test --no-run --locked --offline --target-dir "$p/mitts-target" --cache-dir "$p/cache" -j1 --verbose > "$evidence/mitts-move.log" 2>&1; then
  echo 'unexpected donor acceptance' >&2; exit 1
fi
if run "$w/tool/bin/cargo" test --no-run --frozen -j1 > "$evidence/cargo-move.log" 2>&1; then
  echo 'unexpected Cargo acceptance' >&2; exit 1
fi
grep -F 'E0382' "$evidence/"{mitts,cargo}-move.log
