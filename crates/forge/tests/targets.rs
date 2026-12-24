//! Target selection: every supported triple produces its own object format,
//! and anything else is refused with an error (never compiled with another
//! platform's conventions). These tests only write objects, so they run on
//! any host.

const IR: &str = r#"
decl @ext(i64) -> i64 import
data @tl local tls align 8 = "\07\00\00\00\00\00\00\00"
func @f(i64) -> i64 export {
block0(v0: i64):
  v1 = tls_addr @tl
  v2 = load.i64 v1
  v3 = call @ext(v2)
  v4 = iadd v3, v0
  return v4
}
"#;

fn compile(triple: &str) -> Result<Vec<u8>, forge::Error> {
    let m = forge::ir::parse::parse_module(IR).unwrap();
    let opts = forge::CompileOptions { triple: triple.to_string(), verify: true, threads: 1, ..Default::default() };
    forge::compile_module(m, &opts)
}

#[test]
fn darwin_writes_macho() {
    for t in ["aarch64-apple-darwin", "arm64-apple-macosx11.0.0"] {
        let obj = compile(t).unwrap();
        assert_eq!(&obj[..4], [0xcf, 0xfa, 0xed, 0xfe], "{t}");
    }
}

#[test]
fn deferred_optimization_uses_target_architecture() {
    let module = forge::ir::parse::parse_module(IR).unwrap();
    let unix = [("x86_64-unknown-linux-gnu", true), ("aarch64-apple-darwin", false)];
    for (triple, x86_64) in unix {
        let opts = forge::CompileOptions { triple: triple.to_owned(), opt_level: forge::OptLevel::O2, verify: true, ..Default::default() };
        let mut check = |optimized: &forge::ir::Module| {
            assert_eq!(optimized.decls.x86_64, x86_64, "{triple}");
<<<<<<< HEAD
||||||| 81cc71ec
            assert_eq!(optimized.decls.msvc_eh, triple.ends_with("-windows-msvc"), "{triple}");
=======
            assert_eq!(
                optimized.decls.aarch64,
                triple.starts_with("aarch64-") || triple.starts_with("arm64-"),
                "{triple}"
            );
            assert_eq!(optimized.decls.msvc_eh, triple.ends_with("-windows-msvc"), "{triple}");
>>>>>>> upstream/main
            let f = optimized.body(optimized.decls.func_by_name("f").unwrap()).unwrap();
            assert!(f.pre_opt, "{triple}");
        };
        forge::compile_module_deferred(module.clone(), &opts, &mut check, "__forge_deferred_test").unwrap();
    }
}

#[test]
fn linux_writes_elf() {
    for t in ["aarch64-unknown-linux-gnu", "aarch64-unknown-linux-musl"] {
        let obj = compile(t).unwrap();
        assert_eq!(&obj[..4], b"\x7fELF", "{t}");
        // ELFCLASS64, little endian, ET_REL, EM_AARCH64.
        assert_eq!((obj[4], obj[5], obj[16], obj[18]), (2, 1, 1, 183), "{t}");
    }
}

#[test]
fn x86_64_linux_writes_elf() {
    for t in ["x86_64-unknown-linux-gnu", "x86_64-unknown-linux-musl"] {
        let obj = compile(t).unwrap();
        assert_eq!(&obj[..4], b"\x7fELF", "{t}");
        // ELFCLASS64, little endian, ET_REL, EM_X86_64.
        assert_eq!((obj[4], obj[5], obj[16], obj[18]), (2, 1, 1, 62), "{t}");
        // The thread-local is reached through `__tls_get_addr` (general dynamic).
        let find = |n: &[u8]| obj.windows(n.len()).any(|w| w == n);
        assert!(find(b"__tls_get_addr\0") && find(b".eh_frame\0") && !find(b"_ext\0"), "{t}");
    }
}

#[test]
fn unsupported_targets_are_refused() {
    for t in ["aarch64-unknown-none", "aarch64-unknown-freebsd", "aarch64-unknown-uefi", "x86_64-apple-darwin", "aarch64-apple-ios", "riscv64gc-unknown-linux-gnu", "powerpc64-unknown-linux-gnu", "aarch64-pc-windows-msvc", "x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"] {
        let err = match forge::lookup_isa(t) {
            Ok(_) => panic!("{t} was accepted"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("unsupported") || err.contains("not supported"), "{t}: {err}");
        assert!(compile(t).is_err(), "{t}");
    }
}

#[test]
fn aarch64_relaxed_atomic_stores_keep_their_access_width() {
    use std::fmt::Write;
    let mut source = String::from("func @clear(i64) export {\nblock0(p: i64):\n  zero = iconst.i64 0\n");
    for i in 0..8 {
        writeln!(source, "  k{i} = iconst.i64 {}\n  p{i} = iadd p, k{i}\n  atomic_store relaxed zero, p{i}", i * 8).unwrap();
    }
    source.push_str("  return\n}\n");
    let m = forge::ir::parse::parse_module(&source).unwrap();
    for triple in ["aarch64-apple-darwin", "aarch64-unknown-linux-gnu"] {
        let isa = forge::lookup_isa(triple).unwrap();
        let (funcs, _) = forge::compile_functions(&*isa, &m, 1).unwrap();
        // Eight 64-bit STR XZR instructions. A vector store to two atomic
        // locations does not guarantee a single-copy update to each word.
        let stores = funcs[0].1.code.as_chunks::<4>().0.iter().filter(|w| {
            u32::from_le_bytes(**w) & 0xffc0_001f == 0xf900_001f
        }).count();
        assert_eq!(stores, 8, "{triple}");
    }
}

#[test]
fn machine_code_cache_respects_aarch64_lse() {
    use std::fmt::Write as _;
    use std::path::PathBuf;

    // Exercise two separate compiler processes sharing a store. A warm
    // build for the baseline CPU must not reuse Armv8.1 atomic instructions.
    let test = "machine_code_cache_respects_aarch64_lse";
    let Some(path) = std::env::var_os("TEST_LSE_BODY_CACHE") else {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lse-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for lse in ["1", "0"] {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test]).env("TEST_LSE_BODY_CACHE", dir.join("cache"))
                .env("FORGE_AARCH64_LSE", lse).status().unwrap();
            assert!(status.success(), "LSE={lse}");
        }
        std::fs::remove_dir_all(dir).unwrap();
        return;
    };
    let mut ir = String::from("func @add(i64, i64) -> i64 export {\nblock0(p: i64, x: i64):\n");
    for i in 0..32 {
        writeln!(ir, "  v{i} = atomic_rmw.i64 add relaxed p, x").unwrap();
    }
    ir.push_str("  return v31\n}\n");
    for i in 1..512 {
        writeln!(ir, "func @f{i}() export {{\nblock0:\n  return\n}}").unwrap();
    }
    let mut m = forge::ir::parse::parse_module(&ir).unwrap();
    m.decls.whole_program = true;
    let isa = forge::lookup_isa("aarch64-unknown-linux-gnu").unwrap();
    let build = || forge::compile_functions(&*isa, &m, 1).unwrap().0.remove(0).1.code;
    let cold = build();
    let warm = forge::ir::body_cache::with_body_cache(Some(path.into()), build);
    assert!(cold == warm, "cached atomic code differs from a clean build");
}

/// Whole-program rebuilds through `FunctionCache` (`.early`, `.bodies`,
/// `.codegen`) must match a cold build at every cache layer.
#[test]
fn whole_program_body_cache_rebuild_matches_cold_build() {
    use std::fmt::Write as _;
    use std::path::PathBuf;

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("body-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("wb_main.bodies");

    let build_module = |main_bias: i64| {
        let mut ir = String::new();
        for (name, pre_opt) in [("work_early", false), ("work_preopt", true)] {
            writeln!(ir, "func @{name}(i64, i32) -> i32 export {{").unwrap();
            if pre_opt {
                ir.push_str("  pre_opt 0\n");
            }
            ir.push_str("block0(p: i64, x: i32):\n");
            ir.push_str("  v0 = load.i32 p\n");
            ir.push_str("  a0 = iadd v0, x\n");
            // Keep >= 32 live instructions through early and late optimization.
            for i in 1..=20 {
                let off = i * 4;
                writeln!(ir, "  o{i} = iconst.i64 {off}").unwrap();
                writeln!(ir, "  q{i} = iadd p, o{i}").unwrap();
                writeln!(ir, "  l{i} = load.i32 q{i}").unwrap();
                writeln!(ir, "  a{i} = bxor a{}, l{i}", i - 1).unwrap();
                writeln!(ir, "  store a{i}, q{i}").unwrap();
            }
            ir.push_str("  return a20\n}\n");
        }
        writeln!(
            ir,
            "func @main(i64, i32) -> i32 export {{\n\
             block0(p: i64, x: i32):\n\
               k = iconst.i32 {main_bias}\n\
               y = iadd x, k\n\
               r1 = call @work_early(p, y)\n\
               r2 = call @work_preopt(p, r1)\n\
               return r2\n\
             }}"
        )
        .unwrap();
        for i in 0..509 {
            writeln!(ir, "func @f{i}() export {{\nblock0:\n  return\n}}").unwrap();
        }
        let mut m = forge::ir::parse::parse_module(&ir).unwrap();
        m.decls.whole_program = true;
        m
    };

    let opts = forge::CompileOptions {
        triple: "x86_64-unknown-linux-gnu".to_string(),
        opt_level: forge::OptLevel::O3,
        verify: true,
        threads: 1,
        ..Default::default()
    };

    // Cold build: populates `.early`, `.bodies`, and `.codegen`.
    let cold = forge::ir::body_cache::with_body_cache(Some(cache.clone()), || {
        forge::compile_module(build_module(1), &opts).unwrap()
    });
    assert!(cold.starts_with(b"\x7fELF"));
    assert!(cache.with_extension("early").is_file(), "expected .early snapshot");
    assert!(cache.with_extension("bodies").is_file(), "expected .bodies snapshot");
    assert!(cache.with_extension("codegen").is_file(), "expected .codegen snapshot");

    // Warm rebuild after editing `main`: hits `.early`, `.bodies`, and `.codegen`.
    let warm = forge::ir::body_cache::with_body_cache(Some(cache.clone()), || {
        forge::compile_module(build_module(2), &opts).unwrap()
    });
    assert!(warm.starts_with(b"\x7fELF"));

    // Drop `.codegen` so functions restored from `.bodies` are compiled again.
    std::fs::remove_file(cache.with_extension("codegen")).unwrap();
    let from_bodies = forge::ir::body_cache::with_body_cache(Some(cache.clone()), || {
        forge::compile_module(build_module(1), &opts).unwrap()
    });
    assert_eq!(from_bodies, cold, "object rebuilt from .bodies cache must match cold build");

    // Drop `.codegen` and `.bodies` so functions restored from `.early` run
    // the late pipeline and lowering.
    std::fs::remove_file(cache.with_extension("codegen")).unwrap();
    std::fs::remove_file(cache.with_extension("bodies")).unwrap();
    let from_early = forge::ir::body_cache::with_body_cache(Some(cache.clone()), || {
        forge::compile_module(build_module(1), &opts).unwrap()
    });
    assert_eq!(from_early, cold, "object rebuilt from .early cache must match cold build");

    std::fs::remove_dir_all(dir).unwrap();
}

<<<<<<< HEAD
#[test]
fn freestanding_x86_is_explicit_and_rejects_hosted_abi_inputs() {
    let compile = |triple: &str, ir: &str, static_reloc: bool| {
        let opts = forge::CompileOptions {
            triple: triple.into(),
            static_reloc,
            opt_level: forge::OptLevel::O2,
            verify: true,
            ..Default::default()
        };
        forge::compile_module(forge::ir::parse::parse_module(ir).unwrap(), &opts)
    };
    let scalar = r#"
func @keep(i64) -> i64 export {
block0(v0: i64):
  return v0
}
"#;
    for t in ["x86_64-unknown-none", "x86_64-unknown-none-elf"] {
        if std::env::var("FORGE_EXPERIMENTAL_X86_NONE").as_deref() != Ok("1") {
            assert!(compile(t, scalar, true).unwrap_err().to_string().contains("experimental"));
            continue;
        }
        let object = compile(t, scalar, true).unwrap();
        assert_eq!(&object[..4], b"\x7fELF");
        assert_eq!((object[16], object[18]), (1, 62));
        // The hosted selector fuses these adjacent integer loads/stores
        // into a vector register. Freestanding code must keep them scalar.
        let pair = r#"
func @copy(i64, i64) export {
block0(d: i64, s: i64):
  a = load.i64 s
  b = load.i64 s+8
  store a, d
  store b, d+8
  return
}
"#;
        assert!(compile(t, pair, true).is_ok());
        assert!(compile(t, scalar, false).unwrap_err().to_string().contains("static relocation"));
        assert!(compile(t, IR, true).unwrap_err().to_string().contains("no TLS"));
        for ty in ["f32", "f64"] {
            let sign_ops = format!("func @absolute({ty}) -> {ty} export {{\nblock0(a: {ty}):\n  r = fabs.{ty} a\n  return r\n}}\n");
            let abs_object = compile(t, &sign_ops, true).unwrap();
            assert_eq!(&abs_object[..4], b"\x7fELF");
        }
        let saturation = r#"
func @unsupported(f32) -> i128 export {
block0(v0: f32):
  r = ftos_sat.i128 v0
  return r
}
"#;
        assert!(compile(t, saturation, true).unwrap_err().to_string().contains("unsupported freestanding saturating soft-float cast"));
    }
    assert!(compile("x86_64-unknown-none-abi", scalar, true).is_err());
}

#[test]
fn freestanding_x86_soft_float_arithmetic_imports_only_expected_builtins() {
    use object::{Object, ObjectSymbol};
    if std::env::var("FORGE_EXPERIMENTAL_X86_NONE").as_deref() != Ok("1") {
        return;
    }
    for t in ["x86_64-unknown-none", "x86_64-unknown-none-elf"] {
        let mut opts = forge::CompileOptions {
            triple: t.into(), static_reloc: true, verify: true, ..Default::default()
        };
        let compile = |src: &str, opts: &forge::CompileOptions| {
            forge::compile_module(forge::ir::parse::parse_module(src).unwrap(), opts)
        };
        for (ty, suffix) in [("f32", "sf3"), ("f64", "df3")] {
            for (op, prefix) in [("fadd", "add"), ("fsub", "sub"), ("fmul", "mul"), ("fdiv", "div")] {
                let helper = format!("__{prefix}{suffix}");
                let source = format!("func @operation({ty}, {ty}) -> {ty} export {{\nblock0(a: {ty}, b: {ty}):\n  r = {op} a, b\n  return r\n}}\n");
                let bytes = compile(&source, &opts).unwrap();
                let elf = object::File::parse(bytes.as_slice()).unwrap();
                let unresolved: Vec<_> = elf.symbols().filter(|s| s.is_undefined())
                    .filter_map(|s| s.name().ok()).filter(|s| !s.is_empty()).collect();
                assert_eq!(unresolved, [helper.as_str()], "{t} {op} {ty}");
                opts.compiler_builtins = true;
                let err = compile(&source, &opts).unwrap_err().to_string();
                assert!(err.contains("recursive") && err.contains(&helper), "{err}");
                opts.compiler_builtins = false;
                let collision = source.replace("@operation", &format!("@{helper}"));
                assert!(compile(&collision, &opts).unwrap_err().to_string().contains("recursive"));
            }
        }
        let bad_decl = "decl @__addsf3(i64, i64) -> i64 import\nfunc @operation(f32, f32) -> f32 export {\nblock0(a: f32, b: f32):\n  r = fadd a, b\n  return r\n}\n";
        assert!(compile(bad_decl, &opts).unwrap_err().to_string().contains("incompatible declaration"));
    }
}

#[test]
fn freestanding_x86_soft_float_cast_imports_and_recursive_refusal() {
    use object::{Object, ObjectSymbol};
    if std::env::var("FORGE_EXPERIMENTAL_X86_NONE").as_deref() != Ok("1") {
        return;
    }
    for t in ["x86_64-unknown-none", "x86_64-unknown-none-elf"] {
        let opts = forge::CompileOptions {
            triple: t.into(), static_reloc: true, verify: true, ..Default::default()
        };
        let compile = |src: &str, opts: &forge::CompileOptions| {
            forge::compile_module(forge::ir::parse::parse_module(src).unwrap(), opts)
        };
        let guard = forge::CompileOptions { compiler_builtins: true, ..opts.clone() };
        let mut casts = Vec::new();
        for (int, width) in [("i8", "si"), ("i16", "si"), ("i32", "si"), ("i64", "di")] {
            for (float, precision) in [("f32", "sf"), ("f64", "df")] {
                for (op, sign) in [("stof", ""), ("utof", "un")] {
                    casts.push((int, float, op, format!("__float{sign}{width}{precision}")));
                }
            }
        }
        casts.push(("f32", "f64", "fpromote", "__extendsfdf2".into()));
        casts.push(("f64", "f32", "fdemote", "__truncdfsf2".into()));
        for (src, dst, op, helper) in casts {
            let text = format!("func @cast({src}) -> {dst} export {{\nblock0(a: {src}):\n  r = {op}.{dst} a\n  return r\n}}\n");
            let bytes = compile(&text, &opts).unwrap();
            let elf = object::File::parse(bytes.as_slice()).unwrap();
            let unresolved: Vec<_> = elf.symbols().filter(|s| s.is_undefined())
                .filter_map(|s| s.name().ok()).filter(|s| !s.is_empty()).collect();
            assert_eq!(unresolved, [helper.as_str()], "{t} {op} {src} to {dst}");
            let err = compile(&text, &guard).unwrap_err().to_string();
            assert!(err.contains("recursive") && err.contains(&helper), "{err}");
        }
        let valid_i128_call = "decl @__floatuntidf(i128) -> f64 import\nfunc @cast(i128) -> f64 export {\nblock0(a: i128):\n  r = call @__floatuntidf(a)\n  return r\n}\n";
        assert!(compile(valid_i128_call, &opts).is_ok());
    }
||||||| 81cc71ec
=======
/// A whole program of `n` functions (`@w0` .. `@w<n-1>`), each with a
/// table naming the next one and the next table, calling two others, after
/// `@added` and its table when `added`: then every function and data ID of
/// the rest is one higher.
fn shifted_ids_program(n: usize, added: bool, ptr32: bool) -> forge::ir::Module {
    use std::fmt::Write as _;
    let mut ir = String::from(if ptr32 { "ptr32\n" } else { "" });
    let body = |ir: &mut String, name: &str, table: &str, seed: usize, callees: &[String]| {
        writeln!(ir, "func @{name}(i64, i64) -> i64 export noinline {{\nblock0(x: i64, y: i64):").unwrap();
        writeln!(ir, "  t = symbol_addr @{table}\n  v = load.i64 t+16\n  a0 = iadd x, v").unwrap();
        for i in 1..=36 {
            let op = ["iadd", "imul", "bxor", "isub"][(i + seed) % 4];
            writeln!(ir, "  k{i} = iconst.i64 {}\n  a{i} = {op} a{}, k{i}", (seed * 31 + i * 7) % 1000 + 3, i - 1).unwrap();
        }
        writeln!(ir, "  c = icmp ult a36, y\n  brif c, block1, block2\nblock1:").unwrap();
        let mut last = "a36".to_string();
        for (j, g) in callees.iter().enumerate() {
            writeln!(ir, "  r{j} = call @{g}({last}, y)").unwrap();
            last = format!("r{j}");
        }
        writeln!(ir, "  return {last}\nblock2:\n  return a36\n}}").unwrap();
    };
    let table = |ir: &mut String, name: &str, func: &str, next: &str, seed: usize| {
        let value: String = (seed as u64 * 0x9e37_79b9).to_le_bytes().iter().map(|b| format!("\\{b:02x}")).collect();
        writeln!(ir, "data @{name} local rodata align 8 = \"{}{value}\" reloc 0 @{func} reloc 8 @{next}", "\\00".repeat(16)).unwrap();
    };
    if added {
        table(&mut ir, "added_tab", "w0", "tab0", 999);
        body(&mut ir, "added", "added_tab", 999, &["w0".into()]);
    }
    for k in 0..n {
        let next = (k + 1) % n;
        table(&mut ir, &format!("tab{k}"), &format!("w{next}"), &format!("tab{next}"), k);
        let callees: Vec<String> = [2 * k + 1, 2 * k + 2].into_iter().filter(|&g| g < n).map(|g| format!("w{g}")).collect();
        body(&mut ir, &format!("w{k}"), &format!("tab{k}"), k, &callees);
    }
    let mut m = forge::ir::parse::parse_module(&ir).unwrap();
    m.decls.whole_program = true;
    m
}

/// Adding a function ahead of a whole program's others moves every
/// function and data ID, which used to change the key of every cached
/// function. The keys name symbols by position now: the rebuild restores
/// all but the new function in each phase (`early`, `bodies`, `codegen`),
/// and its object is the one a build without the cache makes, on each
/// target.
#[test]
fn whole_program_body_cache_survives_an_added_function() {
    use forge::ir::body_cache::{BodyCacheOptions, with_body_cache_opts};
    use std::path::PathBuf;

    const N: usize = 600;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("shifted-ids-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for triple in ["aarch64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu", "x86_64-apple-darwin", "wasm32-unknown-unknown"] {
        let ptr32 = triple.starts_with("wasm32");
        let opts = forge::CompileOptions { triple: triple.to_string(), opt_level: forge::OptLevel::O3, verify: true, ..Default::default() };
        let cache = dir.join(format!("{triple}.bodies"));
        let build = |added: bool, cache: Option<PathBuf>| {
            with_body_cache_opts(cache, BodyCacheOptions::default(), || forge::compile_module(shifted_ids_program(N, added, ptr32), &opts).unwrap())
        };
        let (_, cold) = build(false, Some(cache.clone()));
        for phase in [cold.early, cold.bodies, cold.codegen] {
            assert_eq!(phase.hits, 0, "{triple}: {cold:?}");
            assert!(phase.misses >= N, "{triple}: {cold:?}");
        }
        let (warm, stats) = build(true, Some(cache.clone()));
        let (fresh, none) = build(true, None);
        assert!(!none.any_activity());
        assert!(warm == fresh, "{triple}: the cached rebuild differs from a clean build");
        for (phase, s) in [("early", stats.early), ("bodies", stats.bodies), ("codegen", stats.codegen)] {
            assert!(s.total() > N && s.hits * 100 >= s.total() * 99, "{triple} {phase}: {} hits of {}", s.hits, s.total());
        }
        println!("{triple}: early {}/{} bodies {}/{} codegen {}/{}", stats.early.hits, stats.early.total(), stats.bodies.hits, stats.bodies.total(), stats.codegen.hits, stats.codegen.total());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn opt_size_x86_64_objects_emit_align_1_and_aarch64_stays_4() {
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _};

    let test = "opt_size_x86_64_objects_emit_align_1_and_aarch64_stays_4";
    if std::env::var("FORGE_EXPERIMENTAL_WINDOWS").as_deref() != Ok("1") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env("FORGE_EXPERIMENTAL_WINDOWS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }

    let oz_only = r#"
func @f_a(i64) -> i64 export {
  opt_size z
block0(x: i64):
  v = iconst.i64 1
  r = iadd x, v
  return r
}
func @f_b(i64) -> i64 export {
  opt_size z
block0(x: i64):
  v = iconst.i64 2
  r = iadd x, v
  return r
}
"#;
    let oz_with_align16 = format!(
        "{oz_only}\nfunc @f_aligned(i64) -> i64 export align 16 {{\n  opt_size z\nblock0(x: i64):\n  return x\n}}\n"
    );

    let compile_ir = |triple: &str, ir: &str| {
        let m = forge::ir::parse::parse_module(ir).unwrap();
        let opts = forge::CompileOptions {
            triple: triple.to_string(),
            opt_level: forge::OptLevel::O2,
            verify: true,
            threads: 1,
            ..Default::default()
        };
        forge::compile_module(m, &opts).unwrap()
    };

    // x86-64 ELF: -Oz functions get sh_addralign = 1, explicit align 16 stays 16.
    let elf_bytes = compile_ir("x86_64-unknown-linux-gnu", &oz_with_align16);
    let elf_obj = object::File::parse(&*elf_bytes).unwrap();
    assert_eq!(elf_obj.section_by_name(".text.f_a").unwrap().align(), 1);
    assert_eq!(elf_obj.section_by_name(".text.f_b").unwrap().align(), 1);
    assert_eq!(elf_obj.section_by_name(".text.f_aligned").unwrap().align(), 16);

    // x86-64 Mach-O: -Oz-only __text has align = 1 and packs consecutive functions tightly.
    let macho_bytes = compile_ir("x86_64-apple-darwin", oz_only);
    let macho_obj = object::File::parse(&*macho_bytes).unwrap();
    assert_eq!(macho_obj.section_by_name("__text").unwrap().align(), 1);

    // x86-64 COFF: -Oz COMDAT .text gets IMAGE_SCN_ALIGN_1BYTES (align = 1), explicit align 16 stays 16.
    let coff_bytes = compile_ir("x86_64-pc-windows-msvc", &oz_with_align16);
    let coff_obj = object::File::parse(&*coff_bytes).unwrap();
    let coff_align = |name: &str| {
        let sym = coff_obj.symbol_by_name(name).unwrap();
        coff_obj.section_by_index(sym.section_index().unwrap()).unwrap().align()
    };
    assert_eq!(coff_align("f_a"), 1);
    assert_eq!(coff_align("f_b"), 1);
    assert_eq!(coff_align("f_aligned"), 16);

    // AArch64 ELF and Mach-O: -Oz functions remain 4-byte aligned.
    let arm_elf_bytes = compile_ir("aarch64-unknown-linux-gnu", oz_only);
    let arm_elf = object::File::parse(&*arm_elf_bytes).unwrap();
    assert_eq!(arm_elf.section_by_name(".text.f_a").unwrap().align(), 4);

    let arm_macho_bytes = compile_ir("aarch64-apple-darwin", oz_only);
    let arm_macho = object::File::parse(&*arm_macho_bytes).unwrap();
    assert_eq!(arm_macho.section_by_name("__text").unwrap().align(), 4);
>>>>>>> upstream/main
}
