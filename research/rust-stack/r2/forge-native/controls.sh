#!/bin/sh
# Edit/input controls for both arms on the kache-protocol scope.
# usage: controls.sh WORKTREE   (expects .work/src/kache and .work/src/kache-pristine)
set -u
WT=$1
RD=$WT/research/rust-stack/r2/forge-native
SRC=$WT/.work/src/kache
PRI=$WT/.work/src/kache-pristine
LOG=$WT/.work/ctl
OUT=$RD/controls.tsv
mkdir -p "$LOG"
P=crates/kache-protocol
printf 'control\tarm\trc\twall_s\tuser_s\tsys_s\tmaxrss_kb\ttests_ok\ttests_failed\tfirst_error\tfirst_span\ttest_launched\n' > "$OUT"

restore() { cp "$PRI/$P/src/execution.rs" "$SRC/$P/src/execution.rs"; cp "$PRI/$P/src/lib.rs" "$SRC/$P/src/lib.rs"; rm -f "$SRC/$P/build.rs"; }

edit_body() { sed -i 's/^        self.protocol_version == EXECUTION_VERSION$/        EXECUTION_VERSION == self.protocol_version/' "$SRC/$P/src/execution.rs"; }
edit_sig() {
  sed -i 's/pub fn compatible(&self) -> bool {/pub fn compatible(\&self, floor: u32) -> bool {/; s/^        self.protocol_version == EXECUTION_VERSION$/        self.protocol_version == EXECUTION_VERSION \&\& self.protocol_version >= floor/; s/status.compatible()/status.compatible(0)/' "$SRC/$P/src/execution.rs"
}
edit_gen() {
  cat > "$SRC/$P/build.rs" <<'EOF'
fn main() {
    println!("cargo:rerun-if-env-changed=KACHE_R2_GEN");
    let v = std::env::var("KACHE_R2_GEN").unwrap_or_else(|_| "43".into());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("r2_gen.rs");
    std::fs::write(out, format!("pub const R2_GEN: u32 = {v};\n")).unwrap();
}
EOF
  cat >> "$SRC/$P/src/lib.rs" <<'EOF'

include!(concat!(env!("OUT_DIR"), "/r2_gen.rs"));

#[cfg(test)]
mod r2_gen_tests {
    #[test]
    fn generated_value_tracks_the_declared_input() {
        let want = std::env::var("KACHE_R2_GEN").unwrap_or_else(|_| "43".into());
        assert_eq!(super::R2_GEN.to_string(), want);
    }
}
EOF
}
edit_e0382() { printf '\npub fn r2_use_after_move() -> usize {\n    let s = String::from("x");\n    let t = s;\n    s.len() + t.len()\n}\n' >> "$SRC/$P/src/lib.rs"; }

# run one arm; $1 control $2 arm, rest: extra cargo args
run_one() {
  c=$1; a=$2; shift 2
  f=$LOG/$c-$a.log
  ( cd "$SRC" && . "$RD/env.sh" "$WT" "$a" && /usr/bin/time -f '%e %U %S %M' -o "$LOG/$c-$a.time" sh -c '. "$0"/env.sh "$1" "$2"; shift 2; run_arm "$@"' "$RD" "$WT" "$a" "$@" ) > "$f" 2>&1
  rc=$?
  set -- $(tail -1 "$LOG/$c-$a.time")
  ok=$(rg -c '^test .* \.\.\. ok$' "$f" || true); ok=${ok:-0}
  bad=$(rg -c '^test .* \.\.\. FAILED$' "$f" || true); bad=${bad:-0}
  err=$(rg -o 'error\[E[0-9]+\]' "$f" | head -1)
  span=$(rg -o '^\s*--> \S+:[0-9]+:[0-9]+' "$f" | head -1 | sed 's/^ *--> //')
  launched=no; rg -q '^running [0-9]+ tests?' "$f" && launched=yes
  rg '^test .* \.\.\. ' "$f" | sort > "$LOG/$c-$a.tests"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$c" "$a" "$rc" "$1" "$2" "$3" "$4" "$ok" "$bad" "$err" "$span" "$launched" >> "$OUT"
}
both() { c=$1; shift; run_one "$c" llvm "$@"; run_one "$c" forge "$@"; }

restore; unset KACHE_R2_GEN
both c0-noop
edit_body; both c1-body-edit
restore; edit_sig; both c2-signature-edit
restore; both c3-feature-test-support --features test-support
restore; both c3b-feature-off
edit_gen; both c4a-generated-add
export KACHE_R2_GEN=47; both c4b-generated-env-47
unset KACHE_R2_GEN; both c4c-generated-env-unset
restore; edit_e0382; both c5-e0382
restore; both c6-repair
