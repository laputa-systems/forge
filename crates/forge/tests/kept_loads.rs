//! `FORGE_KEPT_LOADS`: the report is complete, the same in every run and on
//! any number of threads, and what is compiled does not depend on it. The
//! variable is read once per process, so this test runs itself again with
//! and without it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use forge::ir::body_cache::{BodyCacheOptions, with_body_cache_opts};

const CHILD: &str = "KEPT_LOADS_TEST_OBJECT";
const FUNCTIONS: usize = 700;

/// Functions with one load of each of three kinds.
fn program() -> forge::ir::Module {
    let mut src = String::from("decl @out(i64) import\n");
    for k in 0..FUNCTIONS {
        let at = 8 * (k % 9 + 1);
        write!(
            src,
            "func @f{k}(i64, i64, i64) -> i64 export {{\n\
             block0(p: i64, x: i64, c: i64):\n  brif c, block1, block2\n\
             block1:\n  store x, p+{at}\n  jump block2\n\
             block2:\n  a = load.i64 p+{at}\n  store a, p+200\n  call @out(p)\n  b = load.i64 p+200\n  d = load.i64 p+300\n\
             \x20 s = iadd a, b\n  t = iadd s, d\n  return t\n}}\n"
        )
        .unwrap();
    }
    forge::ir::parse::parse_module(&src).unwrap()
}

fn child(object: &Path) {
    let mut objects = Vec::new();
    for triple in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let opts = forge::CompileOptions { triple: triple.into(), opt_level: forge::OptLevel::O2, verify: true, threads: 4, ..Default::default() };
        let cache = Some(object.with_extension(triple));
        let every_body = BodyCacheOptions { allow_non_whole_program: true, min_funcs: 1, min_insts: 0, ..Default::default() };
        let build = |cache| with_body_cache_opts(cache, every_body, || forge::compile_module(program(), &opts).unwrap());
        let (first, _) = build(cache.clone());
        let (second, stats) = build(cache);
        assert!(first == second, "{triple}");
        // A restored body has nothing to report.
        let hits = stats.early.hits + stats.bodies.hits + stats.codegen.hits;
        assert_eq!(hits == 0, std::env::var_os("FORGE_KEPT_LOADS").is_some(), "{triple}: {stats:?}");
        objects.extend(first);
        let o0 = forge::CompileOptions { opt_level: forge::OptLevel::O0, ..opts.clone() };
        objects.extend(forge::compile_module(program(), &o0).unwrap());
    }
    std::fs::write(object, objects).unwrap();
}

fn run(dir: &Path, name: &str, report: Option<&Path>) -> Vec<u8> {
    let object = dir.join(name);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "the_report_is_complete_and_changes_nothing"]).env(CHILD, &object).env_remove("FORGE_KEPT_LOADS");
    if let Some(report) = report {
        cmd.env("FORGE_KEPT_LOADS", report);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    std::fs::read(object).unwrap()
}

fn lines(report: &Path) -> Vec<String> {
    let files: Vec<PathBuf> = std::fs::read_dir(report).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 1, "one file per process: {files:?}");
    let mut lines: Vec<String> = std::fs::read_to_string(&files[0]).unwrap().lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

#[test]
fn the_report_is_complete_and_changes_nothing() {
    if let Some(object) = std::env::var_os(CHILD) {
        return child(Path::new(&object));
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("kept-loads-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let off = run(&dir, "off", None);
    let (one, two) = (dir.join("one"), dir.join("two"));
    assert!(off == run(&dir, "on", Some(&one)), "the report changed the code");
    assert!(off == run(&dir, "again", Some(&two)));

    let report = lines(&one);
    assert_eq!(report, lines(&two), "two runs report the same");
    // Two builds each for two targets, and -O0, which forwards nothing.
    let count = |start: &str, has: &str| report.iter().filter(|l| l.starts_with(start) && l.contains(has) && l.ends_with('}')).count();
    for reason in ["one_path", "call", "first_access"] {
        assert_eq!(count("{\"load\":\"f", &format!("\"reason\":\"{reason}\"")), 4 * FUNCTIONS, "{reason}: {:?}", &report[report.len() - 4..]);
    }
    assert_eq!(count("{\"function\":\"f", "\"reloads\":"), 6 * FUNCTIONS);
    assert_eq!(report.len(), 18 * FUNCTIONS, "no other line, whole or torn");
    std::fs::remove_dir_all(dir).unwrap();
}
