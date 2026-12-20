//! Independent soundness review counterexamples for FRG-8 (base 718206d3).
//!
//! Each test is written to fail on the reviewed code if the optimization it
//! names is unsound: the test checks the IR shape and/or runs the interpreter
//! before and after the pass.

use forge_interp::{Val, check_refines, run_outcome};
use forge_ir::parse::parse_module;
use forge_ir::print::function_to_string;
use forge_ir::verify::verify_module;

use crate::*;

fn parse(src: &str) -> Module {
    let m = parse_module(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    verify_module(&m).unwrap_or_else(|e| panic!("input does not verify: {e}"));
    m
}

fn text(m: &Module, name: &str) -> String {
    let id = m.decls.func_by_name(name).unwrap();
    match m.body(id) {
        Some(f) => function_to_string(f, Some(&m.decls)),
        None => String::from("<removed>"),
    }
}

fn attr_passes(src: &str, list: &[&str]) -> Module {
    let mut m = parse(src);
    let decls = m.decls.clone();
    let table = crate::fnattr::solve_module(&m.bodies, &decls).unwrap();
    let cx = PassCtx {
        decls: &decls,
        level: OptLevel::O2,
        attrs: Some(crate::fnattr::AttrView { table: &table, hidden: None }),
    };
    for b in m.bodies.iter_mut().flatten() {
        for p in list {
            run_pass(p, b, &cx);
            forge_ir::verify::verify_function(b, Some(&decls))
                .unwrap_or_else(|e| panic!("{p}: {e}\n{b}"));
        }
    }
    m
}

fn check_runs(src: &str, m: &Module, runs: &[(&str, Vec<Val>)]) {
    let orig = parse(src);
    for (name, args) in runs {
        let id = orig.decls.func_by_name(name).unwrap();
        let a = run_outcome(&orig, id, args, 1_000_000);
        let b = run_outcome(m, id, args, 1_000_000);
        check_refines(&a, &b).unwrap_or_else(|e| panic!("{name}({args:?}): {e}\n{m}"));
    }
}

/// The canonical read-only leaf used by the copy-elision tests: it only reads
/// the 16 bytes reachable through its pointer argument, so the inferred
/// summary marks that argument `readonly` and `nocapture`.
const READ_LEAF: &str = r#"
func @leaf(i64) -> i64 local noinline {
block0(v0: i64):
  v1 = load.i64 notrap v0
  v2 = load.i64 notrap v0+8
  v3 = iadd v1, v2
  return v3
}
"#;

/// Defect (copy elision): the source memory is written after the first fill
/// load and before the first fill store. `elide_readonly_call_copy_once` only
/// scans stores from the first fill store to the call, so it removes the fill
/// and passes the (now modified) source pointer to @leaf.
#[test]
fn review_readonly_call_copy_source_written_between_load_and_first_fill() {
    let src = format!(
        r#"{READ_LEAF}
func @caller(i64) -> i64 export {{
  ss0 = slot 16 align 8
block0(v0: i64):
  v1 = stack_addr ss0
  v2 = load.i64 notrap v0
  v3 = iconst.i64 99
  store v3, v0
  store v2, v1
  v4 = load.i64 notrap v0+8
  store v4, v1+8
  v5 = call @leaf(v1)
  return v5
}}
func @entry(i64, i64) -> i64 export {{
  ss0 = slot 16 align 8
block0(v0: i64, v1: i64):
  v2 = stack_addr ss0
  store v0, v2
  store v1, v2+8
  v3 = call @caller(v2)
  return v3
}}
"#
    );
    let m = attr_passes(&src, &["memcpyopt", "dce"]);
    check_runs(&src, &m, &[("entry", vec![Val::i64(7), Val::i64(9)])]);
    let t = text(&m, "caller");
    assert!(
        t.contains("call @leaf(v1)") && t.contains("store v2, v1"),
        "copy elided although v0 was written after v2 was loaded:\n{t}"
    );
}

/// Defect (copy elision): the callee writes the source memory through another
/// argument. The summary `readonly(arg0)` only says the callee does not store
/// through arg0; passing the source pointer as arg0 makes it alias the
/// mutable arg1, so a write through arg1 becomes visible to the read of arg0.
#[test]
fn review_readonly_call_copy_callee_writes_source_through_other_arg() {
    let src = r#"
func @leaf(i64, i64) -> i64 local noinline {
block0(v0: i64, v1: i64):
  v2 = iconst.i64 99
  store v2, v1
  v3 = load.i64 notrap v0
  v4 = load.i64 notrap v0+8
  v5 = iadd v3, v4
  return v5
}
func @caller(i64, i64) -> i64 export {
  ss0 = slot 16 align 8
block0(v0: i64, v1: i64):
  v2 = stack_addr ss0
  v3 = load.i64 notrap v0
  store v3, v2
  v4 = load.i64 notrap v0+8
  store v4, v2+8
  v5 = call @leaf(v2, v1)
  return v5
}
func @entry(i64, i64) -> i64 export {
  ss0 = slot 16 align 8
block0(v0: i64, v1: i64):
  v2 = stack_addr ss0
  store v0, v2
  store v1, v2+8
  v3 = call @caller(v2, v2)
  return v3
}
"#;
    let m = attr_passes(src, &["memcpyopt", "dce"]);
    check_runs(src, &m, &[("entry", vec![Val::i64(7), Val::i64(9)])]);
    let t = text(&m, "caller");
    assert!(
        t.contains("call @leaf(v2, v1)") && t.contains("store v3, v2"),
        "copy elided although the callee writes the source via arg1:\n{t}"
    );
}

/// Defect (copy elision): the callee writes the source memory through a
/// global symbol, while its argument is still inferred `readonly`.
#[test]
fn review_readonly_call_copy_callee_writes_source_global() {
    let src = r#"
data @g local data align 8 = "\07\00\00\00\00\00\00\00\09\00\00\00\00\00\00\00"
func @leaf(i64) -> i64 local noinline {
block0(v0: i64):
  v1 = symbol_addr @g
  v2 = iconst.i64 99
  store v2, v1
  v3 = load.i64 notrap v0
  v4 = load.i64 notrap v0+8
  v5 = iadd v3, v4
  return v5
}
func @caller(i64) -> i64 export {
  ss0 = slot 16 align 8
block0(v0: i64):
  v1 = stack_addr ss0
  v2 = load.i64 notrap v0
  store v2, v1
  v3 = load.i64 notrap v0+8
  store v3, v1+8
  v4 = call @leaf(v1)
  return v4
}
func @entry() -> i64 export {
block0:
  v0 = symbol_addr @g
  v1 = call @caller(v0)
  return v1
}
"#;
    let m = attr_passes(src, &["memcpyopt", "dce"]);
    check_runs(src, &m, &[("entry", vec![])]);
    let t = text(&m, "caller");
    assert!(
        t.contains("call @leaf(v1)") && t.contains("store v2, v1"),
        "copy elided although the callee writes the source global:\n{t}"
    );
}
