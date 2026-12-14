//! Indirect sibling tail call (`call_indirect` in tail position) codegen tests.

use forge_codegen::{CodegenContext, CompiledFunction, Triple};
use forge_ir::parse::parse_module;

fn compile(triple: &str, ir: &str, name: &str) -> CompiledFunction {
    let m = parse_module(ir).unwrap();
    forge_ir::verify::verify_module(&m).unwrap();
    let (_, f) = m.defined_funcs().find(|(_, f)| f.name == name).unwrap();
    let isa = forge_x86_64::isa(Triple::parse(triple).unwrap());
    isa.compile_function(&m.decls, f, &mut CodegenContext::default()).unwrap()
}

/// True if `code` contains an indirect `jmp *%r64` (`FF /4`, mod=11).
fn has_jmp_reg(code: &[u8]) -> bool {
    code.windows(2).any(|w| w[0] == 0xff && (w[1] & 0xf8) == 0xe0)
}

/// True if `code` contains an indirect `jmp` through memory (`FF /4`,
/// mod=00/01/10), with or without REX.
fn has_jmp_mem(code: &[u8]) -> bool {
    code.windows(2).any(|w| w[0] == 0xff && (w[1] >> 3) & 7 == 4 && w[1] >> 6 != 3)
}

/// True if `code` contains `mov r11, [mem]` (`4C/4D 8B /3`, mod=00/01/10).
fn has_load_r11(code: &[u8]) -> bool {
    code.windows(3).any(|w| (w[0] & 0xfe) == 0x4c && w[1] == 0x8b && (w[2] >> 3) & 7 == 3 && w[2] >> 6 != 3)
}

/// True if `code` contains an indirect `call *%r64` (`FF /2`, mod=11).
fn has_call_reg(code: &[u8]) -> bool {
    code.windows(2).any(|w| w[0] == 0xff && (w[1] & 0xf8) == 0xd0)
}

/// True if `code` ends with `jmp *%r11` (`41 FF E3`).
fn ends_with_jmp_r11(code: &[u8]) -> bool {
    code.len() >= 3 && code[code.len() - 3] == 0x41
        && code[code.len() - 2] == 0xff
        && code[code.len() - 1] == 0xe3
}

/// True if `code` ends with `add rsp, imm8; jmp *%r` (`48 83 C4 ib`, then
/// `FF /4` on a register): the epilogue of an ELF frame without a frame
/// record (a function that only tail-calls).
fn ends_with_add_rsp_jmp_reg(code: &[u8]) -> bool {
    let n = code.len();
    n >= 6 && code[n - 2] == 0xff && (code[n - 1] & 0xf8) == 0xe0 && code[n - 6..n - 2].starts_with(&[0x48, 0x83, 0xc4])
}

#[test]
fn leaf_indirect_tail_call() {
    let ir = r#"
func @dispatch(i64, i64, i64) -> i8 zext export {
  sig0 = (i64, i64, i64) -> i8 zext
block0(ip: i64, sp: i64, acc: i64):
  k = iconst.i64 8
  next_ip = iadd ip, k
  fp = load.i64 next_ip
  r = call_indirect sig0, fp(next_ip, sp, acc)
  nn = nonnull.i8 r
  return nn
}
"#;
    // The target is the one use of a load: the jump reads it, `jmp [rdi+8]`
    // (`FF 67 08`) after `add rdi, 8`, or through the copy of `ip`.
    for triple in ["x86_64-unknown-linux-gnu", "x86_64-unknown-linux-musl"] {
        let cf = compile(triple, ir, "dispatch");
        assert!(has_jmp_mem(&cf.code), "{triple}: expected jmp [mem]: {:02x?}", cf.code);
        assert!(!has_jmp_reg(&cf.code), "{triple}: the load should fold into the jump: {:02x?}", cf.code);
        assert!(!has_call_reg(&cf.code), "{triple}: unexpected call *%r: {:02x?}", cf.code);
    }
}

#[test]
fn a_target_read_before_a_store_or_used_twice_stays_in_a_register() {
    // A store between the load and the call may change what it read; a
    // second use needs the value in a register anyway.
    for body in [
        "  fp = load.i64 next_ip\n  store acc, sp\n  r = call_indirect sig0, fp(next_ip, sp, acc)",
        "  fp = load.i64 next_ip\n  r = call_indirect sig0, fp(next_ip, fp, acc)",
    ] {
        let ir = format!(
            "func @dispatch(i64, i64, i64) -> i64 export {{\n  sig0 = (i64, i64, i64) -> i64\nblock0(ip: i64, sp: i64, acc: i64):\n  k = iconst.i64 8\n  next_ip = iadd ip, k\n{body}\n  return r\n}}\n"
        );
        let cf = compile("x86_64-unknown-linux-gnu", &ir, "dispatch");
        assert!(has_jmp_reg(&cf.code), "{body}: expected jmp *%r: {:02x?}", cf.code);
        assert!(!has_jmp_mem(&cf.code), "{body}: unexpected jmp [mem]: {:02x?}", cf.code);
    }
}

#[test]
fn a_target_addressed_by_a_restored_register_is_read_before_the_epilogue() {
    // `p` is live across an earlier call, so it lives in a callee-saved
    // register that the epilogue restores: the target is loaded into r11
    // first (`mov r11, [p]; ...; jmp r11`).
    let ir = r#"
decl @helper(i64) -> i64 import
func @saved_base(i64, i64) -> i64 export {
  sig0 = (i64, i64) -> i64
block0(p: i64, x: i64):
  y = call @helper(x)
  fp = load.i64 p
  r = call_indirect sig0, fp(y, x)
  return r
}
"#;
    let cf = compile("x86_64-unknown-linux-gnu", ir, "saved_base");
    assert!(ends_with_jmp_r11(&cf.code), "expected jmp *%r11 last: {:02x?}", cf.code);
    assert!(has_load_r11(&cf.code), "expected the target read into r11: {:02x?}", cf.code);
    assert!(!has_jmp_mem(&cf.code), "the epilogue restores the base: {:02x?}", cf.code);
    assert!(!has_call_reg(&cf.code), "unexpected call *%r: {:02x?}", cf.code);
}

#[test]
fn callee_saved_target_preserved_across_epilogue_via_r11() {
    // `fp` is live across an earlier call, so regalloc places it in a
    // callee-saved register; emission must copy it to `r11` before `epilogue()`
    // restores callee-saved registers and emit `jmp *%r11`.
    let ir = r#"
decl @helper(i64) -> i64 import
func @saved_target(i64, i64) -> i64 export {
  ss0 = slot 4096 align 16
  sig0 = (i64, i64) -> i64
block0(fp: i64, x: i64):
  z = iconst.i64 0
  c = icmp eq x, z
  brif c, block1, block2
block1:
  p = stack_addr ss0
  store x, p
  return z
block2:
  y = call @helper(x)
  r = call_indirect sig0, fp(y, x)
  return r
}
"#;
    let cf = compile("x86_64-unknown-linux-gnu", ir, "saved_target");
    assert!(has_jmp_reg(&cf.code), "expected jmp *%r: {:02x?}", cf.code);
    assert!(!has_call_reg(&cf.code), "unexpected call *%r: {:02x?}", cf.code);
    assert!(ends_with_jmp_r11(&cf.code), "callee-saved target should be copied to r11 before epilogue: {:02x?}", cf.code);
}

#[test]
fn escaping_stack_addr_prevents_indirect_tail_call() {
    let ir = r#"
func @escapes(i64, i64) -> i64 export {
  ss0 = slot 16 align 8
  sig0 = (i64, i64) -> i64
block0(fp: i64, x: i64):
  p = stack_addr ss0
  store x, p
  r = call_indirect sig0, fp(p, x)
  return r
}
"#;
    let cf = compile("x86_64-unknown-linux-gnu", ir, "escapes");
    assert!(has_call_reg(&cf.code), "escaping stack_addr must keep call *%r: {:02x?}", cf.code);
    assert!(!has_jmp_reg(&cf.code), "escaping stack_addr must not emit jmp *%r: {:02x?}", cf.code);
}

#[test]
fn a_target_read_through_a_stack_address_is_read_before_the_epilogue() {
    // A stack slot's address reaching the load in a plain register (a
    // block parameter or a select) is no register the epilogue restores, yet `pop rbp; jmp [rax]` would read the freed frame: the
    // target is loaded first and the jump goes through a register.
    let block_param = r#"
func @f(i64, i64) -> i64 export {
  ss0 = slot 8 align 8
  ss1 = slot 8 align 8
  sig0 = (i64, i64) -> i64
block0(t: i64, x: i64):
  p = stack_addr ss0
  q = stack_addr ss1
  store t, p
  store t, q
  z = iconst.i64 0
  c = icmp ne x, z
  brif c, block1, block2
block1:
  jump block3(p)
block2:
  jump block3(q)
block3(a: i64):
  fp = load.i64 a
  r = call_indirect sig0, fp(x, x)
  return r
}
"#;
    let select = r#"
func @f(i64, i64) -> i64 export {
  ss0 = slot 8 align 8
  ss1 = slot 8 align 8
  sig0 = (i64, i64) -> i64
block0(t: i64, x: i64):
  p = stack_addr ss0
  q = stack_addr ss1
  store t, p
  store t, q
  z = iconst.i64 0
  c = icmp ne x, z
  a = select c, p, q
  fp = load.i64 a
  r = call_indirect sig0, fp(x, x)
  return r
}
"#;
    for (what, ir) in [("block param", block_param), ("select", select)] {
        let cf = compile("x86_64-unknown-linux-gnu", ir, "f");
        assert!(!has_call_reg(&cf.code), "{what}: expected a tail call: {:02x?}", cf.code);
        assert!(!has_jmp_mem(&cf.code), "{what}: jmp [mem] after the epilogue reads the freed frame: {:02x?}", cf.code);
        // A function that only tail-calls has no frame record.
        assert!(ends_with_add_rsp_jmp_reg(&cf.code), "{what}: expected the target in a register before the epilogue's `jmp *%r`: {:02x?}", cf.code);
    }
}

#[test]
fn a_displaced_target_is_jumped_through_memory() {
    let ir = r#"
decl @helper(i64) -> i64 import
func @framed(i64, i64) -> i64 export {
  sig0 = (i64, i64) -> i64
block0(p: i64, x: i64):
  y = call @helper(p)
  k = iconst.i64 8
  a = iadd y, k
  fp = load.i64 a
  r = call_indirect sig0, fp(x, x)
  return r
}
"#;
    let cf = compile("x86_64-unknown-linux-gnu", ir, "framed");
    assert!(has_jmp_mem(&cf.code), "expected jmp [mem]: {:02x?}", cf.code);
    assert!(!has_load_r11(&cf.code), "unexpected load into r11: {:02x?}", cf.code);
}
