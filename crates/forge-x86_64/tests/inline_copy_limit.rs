use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use forge_codegen::{CompiledFunction, Triple};

const LENS: [u32; 7] = [129, 152, 168, 232, 255, 256, 257];
const FEATURES: &str = "avx2";

fn copy_ir(name: &str, n: u32, with_ymm: bool) -> String {
    let touch = if with_ymm { "  t = load.v256 s\n  store t, d\n" } else { "" };
    format!(
        "func @{name}(i64, i64) export target_features \"{FEATURES}\" {{\nblock0(d: i64, s: i64):\n{touch}  n = iconst.i64 {n}\n  memcpy d, s, n\n  return\n}}\n"
    )
}

fn compile_named(ir: &str, name: &str) -> CompiledFunction {
    let module = forge_ir::parse::parse_module(ir).unwrap_or_else(|e| panic!("{e}\n{ir}"));
    forge_ir::verify::verify_module(&module).unwrap_or_else(|e| panic!("{e}\n{ir}"));
    let isa = forge_x86_64::isa(Triple::parse("x86_64-unknown-linux-gnu").unwrap());
    let (_, body) = module.defined_funcs().find(|(_, f)| f.name == name).unwrap();
    isa.compile_function(&module.decls, body, &mut Default::default()).unwrap_or_else(|e| panic!("{e:?}\n{ir}"))
}

fn count(code: &[u8], bytes: &[u8]) -> usize {
    code.windows(bytes.len()).filter(|w| *w == bytes).count()
}

fn has_vzeroupper_before_call(cf: &CompiledFunction) -> bool {
    let vz = cf.code.windows(3).position(|w| w == [0xC5, 0xF8, 0x77]);
    let call = cf.relocs.iter().map(|r| r.offset as usize).min();
    matches!((vz, call), (Some(v), Some(c)) if v < c)
}

#[test]
fn avx_copies_over_128_bytes_use_ymm_with_clean_upper_halves() {
    let plain_128 = compile_named(&copy_ir("p128", 128, false), "p128");
    assert!(plain_128.relocs.is_empty());
    assert_eq!(count(&plain_128.code, &[0xC5, 0xF8, 0x77]), 0);
    let plain_129 = compile_named(&copy_ir("p129", 129, false), "p129");
    assert!(plain_129.relocs.is_empty());
    assert_eq!(count(&plain_129.code, &[0xC5, 0xF8, 0x77]), 1);
    let plain_256 = compile_named(&copy_ir("p256", 256, false), "p256");
    assert!(plain_256.relocs.is_empty());
    let plain_257 = compile_named(&copy_ir("p257", 257, false), "p257");
    assert!(!plain_257.relocs.is_empty());
    let ymm_256 = compile_named(&copy_ir("y256", 256, true), "y256");
    assert!(ymm_256.relocs.is_empty());
    let ymm_257 = compile_named(&copy_ir("y257", 257, true), "y257");
    assert!(!ymm_257.relocs.is_empty());
}

#[test]
fn copy_then_call_emits_vzeroupper_before_the_call() {
    let ir = format!(
        "decl @sink(i64) -> i64 import\nfunc @copy_then_call(i64, i64) -> i64 export target_features \"{FEATURES}\" {{\nblock0(d: i64, s: i64):\n  n = iconst.i64 152\n  memcpy d, s, n\n  z = iconst.i64 1\n  r = call @sink(s)\n  y = iadd r, z\n  return y\n}}\n"
    );
    let cf = compile_named(&ir, "copy_then_call");
    assert!(has_vzeroupper_before_call(&cf), "{:02x?} {:?}", cf.code, cf.relocs);
    assert!(count(&cf.code, &[0xC5, 0xF8, 0x77]) >= 2);
}

#[test]
fn copies_execute_with_guards_in_plain_and_ymm_functions() {
    let mut ir = String::new();
    let mut cases: Vec<(String, u32)> = Vec::new();
    for n in LENS {
        for (with_ymm, tag) in [(false, "plain"), (true, "ymm")] {
            let name = format!("cp_{n}_{tag}");
            ir += &copy_ir(&name, n, with_ymm);
            cases.push((name, n));
        }
    }
    let module = forge_ir::parse::parse_module(&ir).unwrap_or_else(|e| panic!("{e}\n{ir}"));
    forge_ir::verify::verify_module(&module).unwrap_or_else(|e| panic!("{e}\n{ir}"));
    let triple = Triple::parse("x86_64-unknown-linux-gnu").unwrap();
    let isa = forge_x86_64::isa(triple.clone());
    let mut ctx = forge_codegen::CodegenContext::default();
    let mut compiled = Vec::new();
    let mut funcs = Vec::new();
    for (id, f) in module.defined_funcs() {
        let cf = isa.compile_function(&module.decls, f, &mut ctx).unwrap_or_else(|e| panic!("{e:?}"));
        compiled.push((f.name.clone(), cf.clone()));
        funcs.push((id, cf));
    }
    for (name, n) in &cases {
        let cf = &compiled.iter().find(|(s, _)| s == name).unwrap().1;
        assert_eq!(cf.relocs.is_empty(), *n <= 256, "{name}: {:?}", cf.relocs);
        if *n <= 256 {
            assert!(count(&cf.code, &[0xC5, 0xF8, 0x77]) >= 1, "{name}");
        }
    }
    let object = forge_object::write_object(&triple, &module.decls, &funcs, &forge_object::ObjectOptions::default()).unwrap();
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return;
    }
    let mut c = String::from("#include <stdio.h>\n#include <stdint.h>\n#include <string.h>\n");
    for (name, _) in &cases {
        writeln!(c, "void {name}(uint8_t *, const uint8_t *);").unwrap();
    }
    c += r#"
static int check(void (*fn)(uint8_t *, const uint8_t *), int n, const char *name) {
  uint8_t src[512], dst[512];
  for (int i = 0; i < 512; i++) src[i] = (uint8_t)(i * 37 + 11);
  memset(dst, 0xa5, sizeof dst);
  fn(dst + 64, src + 64);
  for (int i = 0; i < 64; i++) {
    if (dst[i] != 0xa5) {
      printf("%s: before guard byte %d = %02x\n", name, i, dst[i]);
      return 1;
    }
  }
  for (int i = 0; i < n; i++) {
    if (dst[64 + i] != src[64 + i]) {
      printf("%s: byte %d = %02x, not %02x\n", name, i, dst[64 + i], src[64 + i]);
      return 1;
    }
  }
  for (int i = 64 + n; i < 512; i++) {
    if (dst[i] != 0xa5) {
      printf("%s: after guard byte %d = %02x\n", name, i, dst[i]);
      return 1;
    }
  }
  for (int i = 0; i < 512; i++) {
    if (src[i] != (uint8_t)(i * 37 + 11)) {
      printf("%s: source byte %d changed\n", name, i);
      return 1;
    }
  }
  return 0;
}
int main(void) {
  int bad = 0;
"#;
    for (name, n) in &cases {
        writeln!(c, "  bad |= check({name}, {n}, \"{name}\");").unwrap();
    }
    c += "  if (!bad) puts(\"ok\");\n  return bad;\n}\n";
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let [o, s, exe] = ["o", "c", "exe"].map(|e| dir.join(format!("x64-inline-copy-limit.{e}")));
    std::fs::write(&o, object).unwrap();
    std::fs::write(&s, c).unwrap();
    let built = Command::new("cc").args(["-w", "-O1"]).arg(&s).arg(&o).arg("-o").arg(&exe).output().expect("cc");
    assert!(built.status.success(), "cc failed: {}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(&exe).output().expect("running test program");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text == "ok\n", "{}\n{text}{}", out.status, String::from_utf8_lossy(&out.stderr));
    for f in [o, s, exe] {
        let _ = std::fs::remove_file(f);
    }
}
