//! Unwind tables: C++ exceptions thrown through Forge-compiled frames must
//! unwind correctly and restore callee-saved registers, and landing pads
//! (`invoke` / `landingpad`) must run as cleanups and as catch handlers.

mod common;

/// Targets whose landing pads these tests run: Itanium LSDAs.
fn landing_pads(t: &str) -> bool {
    t.starts_with("aarch64") || t.starts_with("arm64") || t.starts_with("x86_64")
}

#[test]
fn exceptions_unwind_through_forge_frames() {
    require_cc!();
    // @outer keeps many values live across the call (callee-saved x19-x28 and
    // d8-d15), has a large frame, and calls @middle, which calls the C++
    // thrower. The C++ caller checks that its own callee-saved state survives.
    let n = 14;
    let nf = 10;
    let mut ir = String::from("decl @thrower(i64) -> i64 import\n");
    ir += "func @middle(i64) -> i64 export {\n  ss0 = slot 5000 align 16\nblock0(a: i64):\n  p = stack_addr ss0\n  store a, p+4992\n  r = call @thrower(a)\n  l = load.i64 p+4992\n  s = iadd r, l\n  return s\n}\n";
    ir += "func @outer(i64, f64) -> i64 export {\nblock0(a: i64, fa: f64):\n";
    for k in 0..n {
        ir += &format!("  k{k} = iconst.i64 {}\n  x{k} = imul a, k{k}\n", k + 3);
    }
    for k in 0..nf {
        ir += &format!("  fk{k} = fconst.f64 {:#x}\n  f{k} = fmul fa, fk{k}\n", (k as f64 + 0.5).to_bits());
    }
    ir += "  r = call @middle(a)\n";
    let mut prev = "r".to_string();
    for k in 0..n {
        ir += &format!("  s{k} = iadd {prev}, x{k}\n");
        prev = format!("s{k}");
    }
    let mut fp = "fa".to_string();
    for k in 0..nf {
        ir += &format!("  g{k} = fadd {fp}, f{k}\n");
        fp = format!("g{k}");
    }
    ir += &format!("  gi = ftos_sat.i64 {fp}\n  res = iadd {prev}, gi\n  return res\n}}\n");
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include <stdexcept>
extern "C" int64_t outer(int64_t, double);
extern "C" int64_t thrower(int64_t a) {
  if (a == 13) throw std::runtime_error("boom");
  return a * 2;
}
__attribute__((noinline)) static int64_t work(int64_t a) {
  // Values live across the call in callee-saved registers of this frame.
  volatile int64_t v1 = a * 3, v2 = a * 5;
  double d1 = a * 0.5, d2 = a * 0.25;
  int64_t r1 = v1 + 7, r2 = v2 + 11;
  try {
    int64_t r = outer(a, 2.0);
    return r;
  } catch (const std::exception &e) {
    std::printf("caught %s %lld %lld %.2f %.2f\n", e.what(), (long long)(r1 + v1), (long long)(r2 + v2), d1 + 1, d2 + 1);
    return -1;
  }
}
int main() {
  int64_t ok = work(5);
  std::printf("%lld\n", (long long)ok);
  work(13);
  std::printf("%lld\n", (long long)work(6));
  return 0;
}
"#;
    let out = common::run_cpp("unwind", &ir, cpp);
    // outer(5, 2.0): r = middle(5) = thrower(5) + 5 = 15; + sum x_k (5*(k+3))
    let sx: i64 = (0..n).map(|k| 5 * (k as i64 + 3)).sum();
    let g: f64 = (0..nf).fold(2.0, |acc, k| acc + 2.0 * (k as f64 + 0.5));
    let want5 = 15 + sx + g as i64;
    let sx6: i64 = (0..n).map(|k| 6 * (k as i64 + 3)).sum();
    let want6 = 18 + sx6 + g as i64;
    assert_eq!(out, format!("{want5}\ncaught boom 85 141 7.50 4.25\n{want6}\n"));
}

#[test]
fn landing_pads_clean_up_and_catch() {
    require_cc!();
    let t = common::test_triple();
    if !landing_pads(&t) {
        eprintln!("skipping: no landing pads on {t}");
        return;
    }
    // @cleanup has a cleanup pad (notes a value that lives across the call,
    // then resumes); @catcher catches what comes out of @cleanup. Without a
    // declared personality the object names `rust_eh_personality`, which
    // the driver forwards to the C++ personality: the LSDA is the common
    // Itanium format (cleanup = action 0, catch-all = a null type entry).
    let ir = r#"
unwind
decl @thrower(i64) -> i64 import
decl @note(i64) import nounwind
decl @_Unwind_Resume(ptr) import cold
decl @__cxa_begin_catch(ptr) -> ptr import nounwind
decl @__cxa_end_catch() import nounwind
func @cleanup(i64) -> i64 export {
block0(v0: i64):
  v1 = iconst.i64 100
  v2 = iadd v0, v1
  v3 = call @thrower(v0)
  invoke block1, unwind block2
block1:
  v4 = iadd v3, v2
  return v4
block2: cold
  v5 = landingpad
  call @note(v2)
  call @_Unwind_Resume(v5)
  trap 1
}
func @catcher(i64) -> i64 export {
block0(v0: i64):
  v1 = iconst.i64 1000
  v2 = iadd v0, v1
  v3 = call @cleanup(v0)
  invoke block1, catch block2
block1:
  return v3
block2: cold
  v5 = landingpad
  v6 = call @__cxa_begin_catch(v5)
  call @__cxa_end_catch()
  call @note(v2)
  v7 = iconst.i64 -1
  return v7
}
"#;
    let cpp = r#"
#include <cstdio>
#include <cassert>
#include <cstdint>
#include <stdexcept>
#include "forge-test-personality.h"
extern "C" int64_t cleanup(int64_t);
extern "C" int64_t catcher(int64_t);
extern "C" void note(int64_t v) {
  // Bound cleanup activity so a repeated unwind cannot hang the test.
  static int calls = 0;
  assert(++calls <= 3);
  std::printf("note %lld\n", (long long)v);
}
extern "C" int64_t thrower(int64_t a) {
  if (a == 13) throw std::runtime_error("boom");
  return a * 2;
}
int main() {
  std::printf("%lld\n", (long long)catcher(5));
  std::printf("%lld\n", (long long)catcher(13));
  try {
    cleanup(13);
  } catch (const std::exception &e) {
    std::printf("caught %s\n", e.what());
  }
  std::printf("%lld\n", (long long)catcher(6));
  return 0;
}
"#;
    let want = "115\nnote 113\nnote 1013\n-1\nnote 113\ncaught boom\n118\n";
    assert_eq!(common::run_cpp("landingpad", ir, cpp), want);
    // Exercise scheduling across invokes without also inlining a cleanup
    // into a catch handler (a separate inlining transform).
    let noinline = ir.replace("-> i64 export {", "-> i64 export noinline {");
    assert_eq!(common::run_lang("landingpad2", &noinline, cpp, forge::OptLevel::O2, "cpp"), want, "O2");
    // Inlined cleanups must forward their exception to the local catcher
    // instead of asking the unwinder to resume this frame again.
    let inlined = ir.replace("-> i64 export {", "-> i64 export alwaysinline {");
    for (tag, opt) in [
        ("landinginline1", forge::OptLevel::O1),
        ("landinginline2", forge::OptLevel::O2),
        ("landinginline3", forge::OptLevel::O3),
    ] {
        assert_eq!(common::run_lang(tag, &inlined, cpp, opt, "cpp"), want, "{tag}");
    }
}

/// With unwinding, a function that never returns may still unwind into its
/// caller's landing pads: its declaration is not `noreturn`. What tells
/// that nothing runs after its call is the `trap 1` that follows
/// (`unreachable_traps`): neither that trap nor a jump to it takes code
/// (`no_trap_after_noreturn`), and the unwinder still finds the frame and
/// its landing pad from a return address that is the next block's, or
/// the end of the function.
#[test]
fn no_code_after_a_call_that_only_unwinds() {
    require_cc!();
    let t = common::test_triple();
    if !landing_pads(&t) {
        eprintln!("skipping: no landing pads on {t}");
        return;
    }
    // @plain: the call is the last instruction of the function. @padded:
    // the call has a cleanup pad, and its normal edge leads to the trap.
    let ir = r#"
unwind
no_trap_after_noreturn
unreachable_traps
decl @thrower(i64) import
decl @note(i64) import nounwind
decl @_Unwind_Resume(ptr) import cold
func @plain(i64) -> i64 export {
block0(v0: i64):
  brif v0, block2, block1
block1:
  v1 = iconst.i64 7
  return v1
block2: cold
  call @thrower(v0)
  trap 1
}
func @padded(i64) -> i64 export {
block0(v0: i64):
  v1 = iconst.i64 100
  v2 = iadd v0, v1
  brif v0, block1, block4
block4:
  return v2
block1: cold
  call @thrower(v0)
  invoke block2, unwind block3
block2: cold
  trap 1
block3: cold
  v5 = landingpad
  call @note(v2)
  call @_Unwind_Resume(v5)
  trap 1
}
"#;
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include <stdexcept>
#include "forge-test-personality.h"
extern "C" int64_t plain(int64_t);
extern "C" int64_t padded(int64_t);
extern "C" void note(int64_t v) { std::printf("note %lld\n", (long long)v); }
extern "C" void thrower(int64_t a) { throw std::runtime_error(a == 13 ? "boom" : "bang"); }
int main() {
  std::printf("%lld %lld\n", (long long)plain(0), (long long)padded(0));
  const int64_t as[] = {13, 5};
  for (int64_t a : as) {
    try { plain(a); } catch (const std::exception &e) { std::printf("plain: caught %s\n", e.what()); }
    try { padded(a); } catch (const std::exception &e) { std::printf("padded: caught %s\n", e.what()); }
  }
  return 0;
}
"#;
    let want = "7 100\nplain: caught boom\nnote 113\npadded: caught boom\nplain: caught bang\nnote 105\npadded: caught bang\n";
    assert_eq!(common::run_cpp("onlyunwinds", ir, cpp), want);
    assert_eq!(common::run_lang("onlyunwinds2", ir, cpp, forge::OptLevel::O2, "cpp"), want, "O2");
    let dis = common::disasm_ir(ir);
    if !dis.is_empty() {
        // @padded keeps the one trap block its normal edge names; no
        // other call is followed by a trap, and none by a jump.
        assert!(dis.matches("brk").count() <= 1, "no trap after the calls:\n{dis}");
        assert_eq!(dis.matches("\tb\t").count(), 0, "no jump after the calls:\n{dis}");
    }
}

#[test]
fn promoted_stack_fields_keep_the_exception_on_shared_cleanup_edges() {
    require_cc!();
    let t = common::test_triple();
    if !landing_pads(&t) {
        return;
    }
    // The first two calls need field store-backs on their unwind edges;
    // the third follows an escape and enters the same pad directly.
    let ir = r#"
unwind
decl @thrower(i64) -> i64 import
decl @note_mem(ptr) import nounwind
decl @_Unwind_Resume(ptr) import cold
func @shared(i64, i64) -> i64 export {
  ss0 = slot 8 align 8
block0(v0: i64, v1: i64):
  v2 = stack_addr ss0
  store v0, v2
  v3 = call @thrower(v0)
  invoke block1, unwind block3
block1:
  store v1, v2
  v4 = call @thrower(v1)
  invoke block2, unwind block3
block2:
  call @note_mem(v2)
  v5 = call @thrower(v1)
  invoke block4, unwind block3
block4:
  v6 = load.i64 v2
  return v6
block3: cold
  v7 = landingpad
  call @note_mem(v2)
  call @_Unwind_Resume(v7)
  trap 1
}
"#;
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include <stdexcept>
#include "forge-test-personality.h"
extern "C" int64_t shared(int64_t, int64_t);
extern "C" int64_t thrower(int64_t a) {
  if (a & 1) throw std::runtime_error("boom");
  return a;
}
extern "C" void note_mem(const int64_t *p) { std::printf("field %lld\n", (long long)*p); }
int main() {
  const int64_t args[][2] = {{13, 2}, {2, 17}, {2, 4}};
  for (auto &a : args) {
    try { std::printf("result %lld\n", (long long)shared(a[0], a[1])); }
    catch (const std::exception &e) { std::printf("caught %s\n", e.what()); }
  }
}
"#;
    let want = "field 13\ncaught boom\nfield 17\ncaught boom\nfield 4\nresult 4\n";
    for (tag, opt) in [("sharedpad0", forge::OptLevel::O0), ("sharedpad1", forge::OptLevel::O1),
                       ("sharedpad2", forge::OptLevel::O2), ("sharedpad3", forge::OptLevel::O3)] {
        assert_eq!(common::run_lang(tag, ir, cpp, opt, "cpp"), want, "{tag}");
    }
}

#[test]
fn outlined_cold_calls_unwind_with_the_callers_stack_storage() {
    require_cc!();
    let t = common::test_triple();
    if !landing_pads(&t) {
        return;
    }
    let mut ir = String::from("unwind\ndecl @fail_mem(ptr) import cold\ndecl @note_mem(ptr) import nounwind\ndecl @_Unwind_Resume(ptr) import cold\n");
    for n in 0..3 {
        ir += &format!(r#"
func @cold{n}(i64, i64, i64) -> i64 export {{
  ss0 = slot 32 align 8
block0(v0: i64, v1: i64, v2: i64):
  brif v0, block1, block2
block1:
  return v1
block2: cold
  v3 = stack_addr ss0
  v4 = iconst.i64 11
  v5 = iadd v1, v4
  v6 = imul v1, v2
  v7 = isub v2, v4
  v8 = bxor v1, v2
  store v5, v3
  store v6, v3+8
  store v7, v3+16
  store v8, v3+24
  call @fail_mem(v3)
  invoke block3, unwind block4
block3:
  trap 1
block4: cold
  v9 = landingpad
  call @note_mem(v3)
  call @_Unwind_Resume(v9)
  trap 1
}}
"#);
    }
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include <stdexcept>
#include "forge-test-personality.h"
extern "C" int64_t cold0(int64_t, int64_t, int64_t), cold1(int64_t, int64_t, int64_t), cold2(int64_t, int64_t, int64_t);
extern "C" void note_mem(const int64_t *p) {
  std::printf("fields %lld %lld %lld %lld\n", (long long)p[0], (long long)p[1], (long long)p[2], (long long)p[3]);
}
extern "C" void fail_mem(const int64_t *p) { note_mem(p); throw std::runtime_error("outlined"); }
int main() {
  int64_t (*fs[])(int64_t, int64_t, int64_t) = {cold0, cold1, cold2};
  for (auto f : fs) {
    std::printf("hot %lld\n", (long long)f(1, 5, 7));
    try { f(0, 5, 7); }
    catch (const std::exception &e) { std::printf("caught %s\n", e.what()); }
  }
}
"#;
    let want = "hot 5\nfields 16 35 -4 2\nfields 16 35 -4 2\ncaught outlined\n".repeat(3);
    for (tag, opt) in [("coldoutline2", forge::OptLevel::O2), ("coldoutline3", forge::OptLevel::O3)] {
        assert_eq!(common::run_lang(tag, &ir, cpp, opt, "cpp"), want, "{tag}");
    }
}

#[test]
fn a_call_between_protected_calls_still_unwinds_to_its_caller() {
    require_cc!();
    let t = common::test_triple();
    if !landing_pads(&t) { return; }
    let ir = r#"
unwind
decl @step(i64, i64) import
decl @note() import nounwind
decl @_Unwind_Resume(ptr) import cold
func @three(i64) export {
block0(v0: i64):
  v1 = iconst.i64 1
  call @step(v0, v1)
  invoke block1, unwind block3
block1:
  v2 = iconst.i64 2
  call @step(v0, v2)
  v3 = iconst.i64 3
  call @step(v0, v3)
  invoke block2, unwind block3
block2:
  return
block3: cold
  e = landingpad
  call @note()
  call @_Unwind_Resume(e)
  trap 1
}
"#;
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include "forge-test-personality.h"
extern "C" void three(int64_t);
extern "C" void step(int64_t chosen, int64_t step) { if (step == chosen) throw 1; }
extern "C" void note() { std::printf("cleanup "); }
int main() {
    for (int i = 1; i <= 3; ++i) {
        try { three(i); } catch (int) { std::printf("caught %d\n", i); }
    }
}
"#;
    assert_eq!(common::run_cpp("unprotected_gap", ir, cpp), "cleanup caught 1\ncaught 2\ncleanup caught 3\n");
}

#[test]
fn shrink_wrapped_frames_execute_and_unwind_cleanly() {
    require_cc!();
    // `@guarded` has a frameless early exit (`bloom == 0`), a shared void/value
    // exit path, a loop header after an early exit, and a throwing slow path
    // that saves callee-saved registers. Tests both fast-path execution and
    // C++ exception unwinding through the deferred-prologue frame.
    let ir = r#"
decl @thrower(i64, i64) -> i64 import
func @guarded(i64, i64, i64) -> i64 export {
block0(a: i64, b: i64, bloom: i64):
  brif bloom, block_body, block_ret
block_ret:
  z = iconst.i64 0
  return z
block_body:
  r1 = call @thrower(a, b)
  r2 = call @thrower(r1, a)
  s = iadd r2, b
  return s
}
func @loop_guarded(i64, i64) -> i64 export {
block0(n: i64, acc: i64):
  z = iconst.i64 0
  brif n, block_loop(z, acc), block_early
block_early:
  return acc
block_loop(i: i64, sum: i64):
  v = call @thrower(i, sum)
  ns = iadd sum, v
  one = iconst.i64 1
  ni = iadd i, one
  more = icmp ult ni, n
  brif more, block_loop(ni, ns), block_exit
block_exit:
  return ns
}
"#;
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include <stdexcept>
extern "C" int64_t guarded(int64_t, int64_t, int64_t);
extern "C" int64_t loop_guarded(int64_t, int64_t);
extern "C" int64_t thrower(int64_t a, int64_t b) {
  if (a == 13) throw std::runtime_error("sw-boom");
  return a + b + 1;
}
__attribute__((noinline)) static int64_t driver(int64_t a, int64_t b, int64_t bloom) {
  volatile int64_t keep1 = a * 7 + 3;
  volatile int64_t keep2 = b * 11 + 5;
  try {
    int64_t r = guarded(a, b, bloom);
    return r + keep1 - (a * 7 + 3) + keep2 - (b * 11 + 5);
  } catch (const std::exception &e) {
    std::printf("caught %s %lld %lld\n", e.what(), (long long)keep1, (long long)keep2);
    return -1;
  }
}
int main() {
  std::printf("%lld %lld\n", (long long)driver(13, 4, 0), (long long)driver(5, 4, 1));
  driver(13, 4, 1);
  std::printf("%lld %lld\n", (long long)loop_guarded(0, 77), (long long)loop_guarded(3, 10));
  return 0;
}
"#;
    // guarded(13, 4, 0) -> 0 (early exit, never calls thrower!)
    // guarded(5, 4, 1) -> r1 = 5+4+1 = 10; r2 = 10+5+1 = 16; s = 16+4 = 20
    // guarded(13, 4, 1) -> throws; keep1 = 94, keep2 = 49
    // loop_guarded(0, 77) -> 77
    // loop_guarded(3, 10):
    //   i=0, sum=10 -> v=11, ns=21
    //   i=1, sum=21 -> v=23, ns=44
    //   i=2, sum=44 -> v=47, ns=91
    let out = common::run_cpp("shrink_wrap_unwind", ir, cpp);
    assert_eq!(out, "0 20\ncaught sw-boom 94 49\n77 91\n");
}

/// `@teardown` takes the same panic path (`@fail`, which does not return)
/// in its normal code and in the cleanup of its first call, as tokio's
/// `CurrentThread::shutdown` does with a failed `RefCell::borrow_mut`
/// (#1199). The call of `@fail` unwinds to a cleanup that does some work,
/// so it stays an `invoke`. `merged`: one block for both, as tail merging
/// leaves them; otherwise a copy each, which tail merging merges at O2.
fn teardown_ir(merged: bool) -> String {
    let cleanup_panic = if merged { "block2" } else { "block8" };
    let mut ir = format!(
        "unwind
decl @thrower(i64) -> i64 import
decl @note(i64) import nounwind
decl @fail(i64) import cold
decl @_Unwind_Resume(ptr) import cold
func @teardown(i64, i64) -> i64 export noinline {{
block0(v0: i64, v1: i64):
  v2 = call @thrower(v0)
  invoke block1, unwind block4
block1:
  brif v1, block2, block3
block2: cold
  v10 = iconst.i64 7
  call @fail(v10)
  invoke block6, unwind block7
block3:
  return v2
block4: cold
  v3 = landingpad
  call @note(v0)
  brif v1, {cleanup_panic}, block5(v3)
block5(v4: ptr): cold
  call @_Unwind_Resume(v4)
  trap 1
block6: cold
  trap 1
block7: cold
  v5 = landingpad
  jump block11(v5)
block11(v13: ptr): cold
  call @note(v1)
  jump block5(v13)
"
    );
    if !merged {
        ir += "block8: cold
  v11 = iconst.i64 7
  call @fail(v11)
  invoke block9, unwind block10
block9: cold
  trap 1
block10: cold
  v12 = landingpad
  jump block11(v12)
";
    }
    ir += "}\n";
    ir
}

/// A cleanup that continues in the normal code's panic path runs it to its
/// end, and the
/// normal code's own call of it still unwinds through its pad.
#[test]
fn a_cleanup_runs_the_panic_path_it_shares_with_normal_code() {
    require_cc!();
    let t = common::test_triple();
    if !landing_pads(&t) {
        eprintln!("skipping: no landing pads on {t}");
        return;
    }
    let cpp = r#"
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <stdexcept>
#include "forge-test-personality.h"
extern "C" int64_t teardown(int64_t, int64_t);
static bool exit_in_fail;
extern "C" void note(int64_t v) { std::printf("note %lld\n", (long long)v); }
extern "C" int64_t thrower(int64_t a) {
  if (a == 13) throw std::runtime_error("boom");
  return a * 2;
}
extern "C" void fail(int64_t v) {
  std::printf("fail %lld\n", (long long)v);
  if (exit_in_fail) {
    std::fflush(stdout);
    std::exit(0);
  }
  throw std::runtime_error("fail");
}
int main(int argc, char **) {
  if (argc > 1) {
    // The cleanup of the first call takes the panic path: `fail` ends the
    // program there (an exception would leave the cleanup). Without a
    // handler, unwinding would terminate before running the cleanup.
    exit_in_fail = true;
    try {
      teardown(13, 1);
    } catch (...) {
    }
    std::printf("returned\n");
    return 1;
  }
  const int64_t cases[][2] = {{5, 0}, {13, 0}, {5, 1}};
  for (auto &c : cases) {
    try {
      std::printf("%lld\n", (long long)teardown(c[0], c[1]));
    } catch (const std::exception &e) {
      std::printf("caught %s\n", e.what());
    }
  }
  return 0;
}
"#;
    for merged in [true, false] {
        let ir = teardown_ir(merged);
        for (k, opt) in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3].into_iter().enumerate() {
            let tag = format!("teardown{}{k}", if merged { "_merged" } else { "" });
            let driver = common::build_driver(&tag, &ir, cpp, opt, "cpp");
            assert_eq!(driver.run(&[]), "10\nnote 13\ncaught boom\nfail 7\nnote 1\ncaught fail\n", "{tag}");
            assert_eq!(driver.run(&["cleanup"]), "note 13\nfail 7\n", "{tag}");
        }
    }
}

<<<<<<< HEAD
||||||| 81cc71ec
/// `@teardown` for `x86_64-pc-windows-msvc`, on any host: its cleanup
/// funclet gets a copy of the panic path it shares with the normal code
/// (#1199: "cleanup code continues in the function's normal code"), and
/// the function's unwind info names `__CxxFrameHandler3`.
#[test]
fn msvc_cleanup_funclets_copy_the_panic_path_they_share() {
    let test = "msvc_cleanup_funclets_copy_the_panic_path_they_share";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for merged in [true, false] {
        for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
            let m = forge::ir::parse::parse_module(&teardown_ir(merged)).unwrap();
            let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
            let obj = forge::compile_module(m, &opts).unwrap_or_else(|e| panic!("merged {merged}, {opt:?}: {e}"));
            let file = object::File::parse(&*obj).unwrap();
            let named = |r: &object::Relocation, name: &str| {
                let RelocationTarget::Symbol(s) = r.target() else { return false };
                file.symbol_by_index(s).ok().and_then(|s| s.name().ok()) == Some(name)
            };
            let relocs = |prefix: &str, name: &str| {
                file.sections()
                    .filter(|s| s.name().is_ok_and(|n| n.starts_with(prefix)))
                    .flat_map(|s| s.relocations().collect::<Vec<_>>())
                    .filter(|(_, r)| named(r, name))
                    .count()
            };
            // The normal code's call and the cleanup funclet's copy.
            assert_eq!(relocs(".text", "fail"), 2, "merged {merged}, {opt:?}");
            assert_eq!(relocs(".xdata", "__CxxFrameHandler3"), 1, "merged {merged}, {opt:?}");
        }
    }
}

=======
/// `@teardown` for `x86_64-pc-windows-msvc`, on any host: its cleanup
/// funclet gets a copy of the panic path it shares with the normal code
/// (#1199: "cleanup code continues in the function's normal code"), and
/// the function's unwind info names `__CxxFrameHandler3`.
#[test]
fn msvc_cleanup_funclets_copy_the_panic_path_they_share() {
    let test = "msvc_cleanup_funclets_copy_the_panic_path_they_share";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for merged in [true, false] {
        for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
            let m = forge::ir::parse::parse_module(&teardown_ir(merged)).unwrap();
            let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
            let obj = forge::compile_module(m, &opts).unwrap_or_else(|e| panic!("merged {merged}, {opt:?}: {e}"));
            let file = object::File::parse(&*obj).unwrap();
            let named = |r: &object::Relocation, name: &str| {
                let RelocationTarget::Symbol(s) = r.target() else { return false };
                file.symbol_by_index(s).ok().and_then(|s| s.name().ok()) == Some(name)
            };
            let relocs = |prefix: &str, name: &str| {
                file.sections()
                    .filter(|s| s.name().is_ok_and(|n| n.starts_with(prefix)))
                    .flat_map(|s| s.relocations().collect::<Vec<_>>())
                    .filter(|(_, r)| named(r, name))
                    .count()
            };
            // The normal code's call and the cleanup funclet's copy.
            assert_eq!(relocs(".text", "fail"), 2, "merged {merged}, {opt:?}");
            assert_eq!(relocs(".xdata", "__CxxFrameHandler3"), 1, "merged {merged}, {opt:?}");
        }
    }
}

/// #1705: the parent and a catch handler share a cleanup that resumes
/// into a terminate pad. Exercise the full MSVC pipeline on any host.
#[test]
fn msvc_parent_and_handler_share_a_resume() {
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "msvc_parent_and_handler_share_a_resume"])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let ir = r#"
unwind
personality @rust_eh_personality
decl @rust_eh_personality() import
decl @work() import
decl @recover() import
decl @fail() import
decl @guard() import nounwind
decl @stop() import nounwind
decl @_Unwind_Resume(i64) import cold
func @execute(i64) export nounwind {
block0(v0: i64):
  brif v0, block1, block4
block1:
  call @work()
  invoke block3, catch block2
block2: cold
  v1 = landingpad
  call @recover()
  invoke block3, unwind block5
block3:
  return
block4: cold
  call @fail()
  invoke block8, unwind block6
block5: cold
  v2 = landingpad
  jump block7(v2)
block6: cold
  v3 = landingpad
  jump block7(v3)
block7(v5: i64): cold
  call @guard()
  call @_Unwind_Resume(v5)
  invoke block8, catch block9
block8: cold
  trap 1
block9: cold
  v4 = landingpad
  call @stop()
  trap 1
}
"#;
    let cpp = r#"
#include <cstdio>
#include <cstdlib>
#include <cstdint>
extern "C" void execute(int64_t);
extern "C" void work() { throw 1; }
extern "C" void recover() { std::puts("recover"); throw 2; }
extern "C" void fail() { std::puts("fail"); throw 3; }
extern "C" void guard() { std::puts("guard"); }
extern "C" void stop() { std::puts("stop"); std::exit(0); }
int main(int argc, char **) {
  execute(argc - 1);
  return 1;
}
"#;
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
        let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
        let obj = common::compile_ir_with(ir, &opts);
        let file = object::File::parse(&*obj).unwrap();
        let xdata = file.section_by_name(".xdata").unwrap();
        assert!(
            xdata.relocations().any(|(_, r)| {
                let RelocationTarget::Symbol(s) = r.target() else { return false };
                file.symbol_by_index(s).unwrap().name() == Ok("__CxxFrameHandler3")
            }),
            "{opt:?}"
        );
        assert!(!file.symbols().any(|s| s.name() == Ok("_Unwind_Resume")), "{opt:?}");
        if msvc() && common::have_cc() {
            let driver = common::link_objects("msvc_shared_resume", vec![obj], cpp, "cpp");
            assert_eq!(driver.run(&[]), "fail\nguard\nstop\n", "{opt:?}");
            assert_eq!(driver.run(&["catch"]), "recover\nguard\nstop\n", "{opt:?}");
        }
    }
}

/// For `x86_64-pc-windows-msvc`, on any host: a body with a cleanup inlined
/// under a call whose pad is a terminate pad (a function that cannot
/// unwind) keeps its cleanup a cleanup, inside the try block of that pad.
/// Before, the cleanup became a catch handler that resumes ("a catch
/// handler resumes unwinding").
#[test]
fn msvc_cleanups_inlined_under_a_catching_call_stay_cleanups() {
    let test = "msvc_cleanups_inlined_under_a_catching_call_stay_cleanups";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let ir = "unwind
decl @work(i64) import
decl @note(i64) import nounwind
decl @drop_it(i64) import
decl @cannot_unwind() import cold noreturn
decl @_Unwind_Resume(ptr) import cold
func @guarded(i64) local alwaysinline {
block0(v0: i64):
  call @work(v0)
  invoke block1, unwind block2
block1:
  call @note(v0)
  return
block2: cold
  v1 = landingpad
  call @drop_it(v0)
  call @_Unwind_Resume(v1)
  trap 1
}
func @hook(i64) export noinline {
block0(v0: i64):
  call @guarded(v0)
  invoke block1, catch block2
block1:
  return
block2: cold
  v1 = landingpad
  call @cannot_unwind()
  trap 1
}
";
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
        let m = forge::ir::parse::parse_module(ir).unwrap();
        let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
        let obj = forge::compile_module(m, &opts).unwrap_or_else(|e| panic!("{opt:?}: {e}"));
        let file = object::File::parse(&*obj).unwrap();
        let named = |r: &object::Relocation, name: &str| {
            let RelocationTarget::Symbol(s) = r.target() else { return false };
            file.symbol_by_index(s).ok().and_then(|s| s.name().ok()) == Some(name)
        };
        let relocs = |prefix: &str, name: &str| {
            file.sections()
                .filter(|s| s.name().is_ok_and(|n| n.starts_with(prefix)))
                .flat_map(|s| s.relocations().collect::<Vec<_>>())
                .filter(|(_, r)| named(r, name))
                .count()
        };
        // `guarded` is inlined: its cleanup runs in a funclet of `hook`.
        assert_eq!(relocs(".text", "guarded"), 0, "{opt:?}");
        assert!(!file.symbols().any(|s| s.name() == Ok("guarded")), "{opt:?}");
        assert_eq!(relocs(".text", "work"), 1, "{opt:?}");
        assert!(relocs(".text", "drop_it") >= 1, "{opt:?}");
        assert!(relocs(".xdata", "__CxxFrameHandler3") >= 1, "{opt:?}");
    }
}

/// For `x86_64-pc-windows-msvc`, on any host: a catch-all pad that does not
/// read the exception but continues (swallowing the exception and jumping back
/// to normal code) is not a terminate pad. Cleanups inlined under it must still
/// be promoted to catch handlers rather than failing with
/// "a catch handler is reached from cleanup code".
#[test]
fn msvc_cleanups_inlined_under_a_swallow_catch_pad() {
    let test = "msvc_cleanups_inlined_under_a_swallow_catch_pad";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let ir = "unwind
decl @work(i64) import
decl @note(i64) import nounwind
decl @drop_it(i64) import
decl @_Unwind_Resume(ptr) import cold
func @guarded(i64) local alwaysinline {
block0(v0: i64):
  call @work(v0)
  invoke block1, unwind block2
block1:
  call @note(v0)
  return
block2: cold
  v1 = landingpad
  call @drop_it(v0)
  call @_Unwind_Resume(v1)
  trap 1
}
func @hook(i64) export noinline {
block0(v0: i64):
  call @guarded(v0)
  invoke block1, catch block2
block1:
  return
block2: cold
  v1 = landingpad
  jump block1
}
";
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
        let m = forge::ir::parse::parse_module(ir).unwrap();
        let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
        let obj = forge::compile_module(m, &opts).unwrap_or_else(|e| panic!("{opt:?}: {e}"));
        let file = object::File::parse(&*obj).unwrap();
        let named = |r: &object::Relocation, name: &str| {
            let RelocationTarget::Symbol(s) = r.target() else { return false };
            file.symbol_by_index(s).ok().and_then(|s| s.name().ok()) == Some(name)
        };
        let relocs = |prefix: &str, name: &str| {
            file.sections()
                .filter(|s| s.name().is_ok_and(|n| n.starts_with(prefix)))
                .flat_map(|s| s.relocations().collect::<Vec<_>>())
                .filter(|(_, r)| named(r, name))
                .count()
        };
        // `guarded` is inlined into `hook`, and `hook` builds valid MSVC EH.
        assert_eq!(relocs(".text", "guarded"), 0, "{opt:?}");
        assert!(!file.symbols().any(|s| s.name() == Ok("guarded")), "{opt:?}");
        assert_eq!(relocs(".text", "work"), 1, "{opt:?}");
        assert!(relocs(".text", "drop_it") >= 1, "{opt:?}");
        assert!(relocs(".xdata", "__CxxFrameHandler3") >= 1, "{opt:?}");
    }
}

/// For `x86_64-pc-windows-msvc`, on any host: a catch-all pad that does not
/// read the exception or return, but whose own block contains an `invoke`
/// (such as a nested try inside `catch (...)`), is not a dead end after
/// `split_unwind_edges`. `wineh` treats sibling unwind edges into it as a
/// join, so it must not be treated as a terminate pad.
#[test]
fn msvc_cleanups_inlined_under_a_term_pad_with_invoke() {
    let test = "msvc_cleanups_inlined_under_a_term_pad_with_invoke";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let ir = "unwind
decl @work(i64) import
decl @log() import
decl @note(i64) import nounwind
decl @drop_it(i64) import
decl @cannot_unwind() import cold noreturn
decl @_Unwind_Resume(ptr) import cold
func @guarded(i64) local alwaysinline {
block0(v0: i64):
  call @work(v0)
  invoke block1, unwind block2
block1:
  call @note(v0)
  return
block2: cold
  v1 = landingpad
  call @drop_it(v0)
  call @_Unwind_Resume(v1)
  trap 1
}
func @hook(i64) export noinline {
block0(v0: i64):
  call @guarded(v0)
  invoke block1, catch block2
block1:
  return
block2: cold
  v1 = landingpad
  call @log()
  invoke block3, catch block4
block3: cold
  call @cannot_unwind()
  trap 1
block4: cold
  v2 = landingpad
  jump block3
}
";
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
        let m = forge::ir::parse::parse_module(ir).unwrap();
        let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
        let obj = forge::compile_module(m, &opts).unwrap_or_else(|e| panic!("{opt:?}: {e}"));
        let file = object::File::parse(&*obj).unwrap();
        let named = |r: &object::Relocation, name: &str| {
            let RelocationTarget::Symbol(s) = r.target() else { return false };
            file.symbol_by_index(s).ok().and_then(|s| s.name().ok()) == Some(name)
        };
        let relocs = |prefix: &str, name: &str| {
            file.sections()
                .filter(|s| s.name().is_ok_and(|n| n.starts_with(prefix)))
                .flat_map(|s| s.relocations().collect::<Vec<_>>())
                .filter(|(_, r)| named(r, name))
                .count()
        };
        assert_eq!(relocs(".text", "guarded"), 0, "{opt:?}");
        assert!(!file.symbols().any(|s| s.name() == Ok("guarded")), "{opt:?}");
        assert_eq!(relocs(".text", "work"), 1, "{opt:?}");
        assert!(relocs(".text", "drop_it") >= 1, "{opt:?}");
        assert!(relocs(".xdata", "__CxxFrameHandler3") >= 1, "{opt:?}");
    }
}

/// For `x86_64-pc-windows-msvc`, on any host: once a terminate pad has been
/// used to keep an inlined cleanup unpromoted, inlining another callee with an
/// `invoke` into that handler later in the same function would turn the pad
/// into a non-dead-end and invalidate the already-committed IR.
#[test]
fn msvc_committed_terminate_pad_blocks_inlining_into_handler() {
    let test = "msvc_committed_terminate_pad_blocks_inlining_into_handler";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let ir = "unwind
decl @work(i64) import
decl @note(i64) import nounwind
decl @drop_it(i64) import
decl @cannot_unwind() import cold noreturn
decl @_Unwind_Resume(ptr) import cold
func @guarded(i64) local alwaysinline {
block0(v0: i64):
  call @work(v0)
  invoke block1, unwind block2
block1:
  call @note(v0)
  return
block2: cold
  v1 = landingpad
  call @drop_it(v0)
  call @_Unwind_Resume(v1)
  trap 1
}
func @helper(i64) local alwaysinline {
block0(v0: i64):
  call @work(v0)
  invoke block1, unwind block2
block1:
  call @note(v0)
  return
block2: cold
  v1 = landingpad
  call @drop_it(v0)
  call @_Unwind_Resume(v1)
  trap 1
}
func @hook(i64) export noinline {
block0(v0: i64):
  call @guarded(v0)
  invoke block1, catch block2
block1:
  call @guarded(v0)
  invoke block3, catch block2
block3:
  return
block2: cold
  v1 = landingpad
  call @helper(v0)
  call @cannot_unwind()
  trap 1
}
";
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _, RelocationTarget};
    for opt in [forge::OptLevel::O0, forge::OptLevel::O1, forge::OptLevel::O2, forge::OptLevel::O3] {
        let m = forge::ir::parse::parse_module(ir).unwrap();
        let opts = forge::CompileOptions { triple: "x86_64-pc-windows-msvc".to_string(), opt_level: opt, verify: true, threads: 1, ..Default::default() };
        let obj = forge::compile_module(m, &opts).unwrap_or_else(|e| panic!("{opt:?}: {e}"));
        let file = object::File::parse(&*obj).unwrap();
        let named = |r: &object::Relocation, name: &str| {
            let RelocationTarget::Symbol(s) = r.target() else { return false };
            file.symbol_by_index(s).ok().and_then(|s| s.name().ok()) == Some(name)
        };
        let relocs = |prefix: &str, name: &str| {
            file.sections()
                .filter(|s| s.name().is_ok_and(|n| n.starts_with(prefix)))
                .flat_map(|s| s.relocations().collect::<Vec<_>>())
                .filter(|(_, r)| named(r, name))
                .count()
        };
        // `guarded` is inlined under the terminate pad, while `helper` stays a
        // call inside the committed terminate pad rather than breaking it.
        assert_eq!(relocs(".text", "guarded"), 0, "{opt:?}");
        assert!(!file.symbols().any(|s| s.name() == Ok("guarded")), "{opt:?}");
        assert!(relocs(".text", "helper") >= 1, "{opt:?}");
        assert!(relocs(".xdata", "__CxxFrameHandler3") >= 1, "{opt:?}");
    }
}

>>>>>>> upstream/main
/// A weak function defined in two objects links once, and a strong
/// definition overrides both, with the platform's linker.
#[test]
fn weak_functions_link_across_objects() {
    require_cc!();
    let module = |ret: i64, caller: &str| {
        format!(
            "func @wf() -> i64 weak {{\nblock0:\n  v = iconst.i64 {ret}\n  return v\n}}\n\
             func @{caller}() -> i64 export {{\nblock0:\n  r = call @wf()\n  return r\n}}\n"
        )
    };
    let objects = || {
        let o = forge::OptLevel::O0;
        vec![common::compile_ir(&module(1, "call_a"), o), common::compile_ir(&module(3, "call_b"), o)]
    };
    let driver = |strong: &str| {
        format!(
            "#include <stdio.h>\n#include <stdint.h>\nint64_t call_a(void);\nint64_t call_b(void);\n{strong}\n\
             int main(void) {{\n  printf(\"%lld %lld\\n\", (long long)call_a(), (long long)call_b());\n  return 0;\n}}\n"
        )
    };
    let out = common::link_objects("weak-weak", objects(), &driver(""), "c").run(&[]);
    assert!(out == "1 1\n" || out == "3 3\n", "one weak body for both callers: {out}");
    let out = common::link_objects("strong-weak", objects(), &driver("int64_t wf(void) { return 2; }"), "c").run(&[]);
    assert_eq!(out, "2 2\n", "the strong definition overrides the weak ones");
}
