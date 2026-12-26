//! The whole-program modules of a target directory's libraries, checked
//! before cargo runs.
//!
//! A library Forge compiled leaves its module (`lib<name>.forge-lto`) next
//! to its rlib, and records it in the rlib (`forge::ir::module_record`).
//! Cargo does not know the file: it holds the library fresh when the module
//! is missing, cut short or changed, and the program that links it would
//! fail. So the rlib of such a library is removed here, the output cargo
//! does look for, and cargo compiles that library again, with what depends
//! on it, as it would after `cargo clean -p`. The plugin checks the modules
//! again when it links: that is what stops a build whose module was damaged
//! since, or could not be checked here.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use forge::ir::module_record::ModuleDamage;

use crate::front::{par_ranges, FP_SCAN_CACHE_FILE};
use crate::noop_seal::{cargo_lock_paths, try_lock_cargo_locks};
use crate::store::FileIdentity;

/// In a profile directory: a line for each library whose module was found
/// whole, with the identities of the module (`-` for a library that has and
/// records none) and of the rlib, and the rlib's path. Nothing is read again
/// for a library that still has its line. When these are all the libraries
/// there are, the first line is the identity of the fingerprint scan of that
/// moment: while it stands there is no other library, and the directories are
/// not listed again either.
const CHECKED_FILE: &str = ".forge-lto-checked";

/// A library cargo will compile again.
pub(crate) struct Rebuild {
    pub(crate) krate: String,
    pub(crate) module: PathBuf,
    pub(crate) damage: ModuleDamage,
}

/// Has cargo compile again the libraries in `profile_dirs` whose
/// whole-program module is not the one their rlib records.
pub(crate) fn rebuild_damaged(profile_dirs: &[PathBuf], build_dir: &Path) -> Vec<Rebuild> {
    let damaged: Vec<PathBuf> = profile_dirs.iter().flat_map(|dir| find_damaged(dir)).collect();
    if damaged.is_empty() {
        return Vec::new();
    }
    // A library another build is writing now can look damaged. Without the
    // lock nothing is touched: the plugin will say what is wrong, if it is.
    let Some(_lock) = try_lock_cargo_locks(&cargo_lock_paths(profile_dirs, build_dir)) else {
        return Vec::new();
    };
    let mut rebuilds = Vec::new();
    for rlib in damaged {
        let module = module_of(&rlib);
        let Err(damage) = forge::check_library_module(&rlib, &module) else { continue };
        if fs::remove_file(&rlib).is_ok() {
            let _ = fs::remove_file(&module);
            rebuilds.push(Rebuild { krate: crate_name(&rlib), module, damage });
        }
    }
    rebuilds
}

/// Has the next build read every module again: this one failed, and a file
/// can go bad under an unchanged identity.
pub(crate) fn forget_checked(profile_dirs: &[PathBuf]) {
    for dir in profile_dirs {
        let _ = fs::remove_file(dir.join(CHECKED_FILE));
    }
}

fn module_of(rlib: &Path) -> PathBuf {
    rlib.with_extension("forge-lto")
}

fn crate_name(rlib: &Path) -> String {
    let stem = rlib.file_stem().unwrap_or_default().to_string_lossy();
    let name = stem.strip_prefix("lib").unwrap_or(&stem);
    name.rsplit_once('-').map_or(name, |(name, _)| name).to_owned()
}

/// The rlibs of `profile_dir` whose module is not the recorded one.
fn find_damaged(profile_dir: &Path) -> Vec<PathBuf> {
    let started = SystemTime::now();
    let cache = profile_dir.join(CHECKED_FILE);
    let text = fs::read_to_string(&cache).unwrap_or_default();
    let (scan, lines) = text.split_once('\n').unwrap_or_default();
    let known: Vec<&str> = lines.lines().collect();
    let scanned = FileIdentity::from_path(&profile_dir.join(FP_SCAN_CACHE_FILE)).filter(|id| id.settled(started)).map(|id| id.stamp_string());
    if !scan.is_empty() && scanned.as_deref() == Some(scan) {
        // The module's identity will do: what writes the rlib again replaces
        // its module too. (One `stat` each: threads cost more to start.)
        let whole = known.iter().all(|line| {
            let mut fields = line.split('\t');
            let (Some(module), Some(_), Some(rlib)) = (fields.next(), fields.next(), fields.next()) else { return false };
            identity(&module_of(&profile_dir.join(rlib)), started).as_deref() == Some(module)
        });
        if whole {
            return Vec::new();
        }
    }

    let known: HashSet<&str> = known.into_iter().collect();
    let check_all = |rlibs: &mut dyn Iterator<Item = PathBuf>| {
        let mut found = Found::default();
        for rlib in rlibs {
            check(profile_dir, rlib, &known, started, &mut found);
        }
        found
    };
    // Cargo 1.100+: `build/<package>/<hash>/out/`; before: `deps/`.
    let packages = subdirs(&profile_dir.join("build"));
    let deps = rlibs(&profile_dir.join("deps"));
    let mut parts = par_ranges(packages.len(), |range| {
        let units = packages[range].iter().flat_map(|package| subdirs(package));
        check_all(&mut units.flat_map(|unit| rlibs(&unit.join("out"))))
    });
    parts.extend(par_ranges(deps.len(), |range| check_all(&mut deps[range].iter().cloned())));

    let mut all = Found::default();
    for part in parts {
        all.whole.extend(part.whole);
        all.damaged.extend(part.damaged);
        all.unlisted |= part.unlisted;
    }
    let scan = scanned.filter(|_| !all.unlisted && all.damaged.is_empty()).unwrap_or_default();
    all.whole.sort_unstable();
    let new = format!("{scan}\n{}\n", all.whole.join("\n"));
    if new != text && !(all.whole.is_empty() && text.is_empty()) {
        let _ = crate::front::write_cache_atomic(&cache, &new);
    }
    all.damaged
}

#[derive(Default)]
struct Found {
    /// The lines of [`CHECKED_FILE`].
    whole: Vec<String>,
    damaged: Vec<PathBuf>,
    /// Is there a library that is neither?
    unlisted: bool,
}

/// The identity of the file at `path`, `-` without one; `None` while it is too
/// new for that to tell the next change.
fn identity(path: &Path, started: SystemTime) -> Option<String> {
    match fs::metadata(path) {
        Ok(md) => FileIdentity::from_metadata(&md).filter(|id| id.settled(started)).map(|id| id.stamp_string()),
        Err(e) => (e.kind() == ErrorKind::NotFound).then(|| "-".to_owned()),
    }
}

/// The line of `rlib` in [`CHECKED_FILE`], when both identities can be told.
fn line(profile_dir: &Path, rlib: &Path, started: SystemTime) -> Option<String> {
    let path = rlib.strip_prefix(profile_dir).ok()?.to_str().filter(|path| !path.contains(['\t', '\n']))?;
    Some(format!("{}\t{}\t{path}", identity(&module_of(rlib), started)?, identity(rlib, started)?))
}

fn check(profile_dir: &Path, rlib: PathBuf, known: &HashSet<&str>, started: SystemTime, found: &mut Found) {
    let before = line(profile_dir, &rlib, started);
    if let Some(line) = before.as_ref().filter(|line| known.contains(line.as_str())) {
        found.whole.push(line.clone());
        return;
    }
    match forge::check_library_module(&rlib, &module_of(&rlib)) {
        // Only what was there before it was read, and still is.
        Ok(_) => match before.filter(|before| line(profile_dir, &rlib, started).as_ref() == Some(before)) {
            Some(line) => found.whole.push(line),
            None => found.unlisted = true,
        },
        // Another plugin's record: cargo compiles the library again for that.
        Err(ModuleDamage::Unrecognized) => found.unlisted = true,
        Err(_) => found.damaged.push(rlib),
    }
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    entries(dir).filter(|e| e.file_type().is_ok_and(|kind| !kind.is_file())).map(|e| e.path()).collect()
}

fn rlibs(dir: &Path) -> Vec<PathBuf> {
    entries(dir).map(|e| e.path()).filter(|path| path.extension() == Some(OsStr::new("rlib"))).collect()
}

fn entries(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge::ir::module_record::ModuleRecord;

    /// An archive whose index names `symbol`, as an rlib records its module.
    fn archive(symbol: Option<&str>) -> Vec<u8> {
        let member = |name: &str, data: &[u8]| {
            let mut out = format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, 0, 644, data.len()).into_bytes();
            out.extend_from_slice(data);
            if data.len() % 2 == 1 {
                out.push(b'\n');
            }
            out
        };
        let mut index = Vec::new();
        if let Some(symbol) = symbol {
            // One symbol, defined by the member after the index.
            let len = 8 + symbol.len() + 1;
            index.extend_from_slice(&1u32.to_be_bytes());
            index.extend_from_slice(&((8 + 60 + len.next_multiple_of(2)) as u32).to_be_bytes());
            index.extend_from_slice(symbol.as_bytes());
            index.push(0);
        } else {
            index.extend_from_slice(&0u32.to_be_bytes());
        }
        [b"!<arch>\n".to_vec(), member("/", &index), member("a.o/", b"object")].concat()
    }

    struct Target(PathBuf);

    impl Target {
        fn new(name: &str) -> Target {
            let dir = std::env::temp_dir().join(format!("forge-lto-modules-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("release")).unwrap();
            Target(dir)
        }

        fn profile(&self) -> PathBuf {
            self.0.join("release")
        }

        /// A library in `dir` of the profile directory, with its module.
        fn library(&self, dir: &str, name: &str) -> PathBuf {
            let dir = self.profile().join(dir);
            fs::create_dir_all(&dir).unwrap();
            let rlib = dir.join(format!("lib{name}-0123456789abcdef.rlib"));
            let module = format!("forge-lto 7 0 0 2\nthe module of {name}");
            fs::write(module_of(&rlib), &module).unwrap();
            fs::write(&rlib, archive(Some(&ModuleRecord::of(module.as_bytes()).symbol()))).unwrap();
            rlib
        }

        fn rebuild(&self) -> Vec<String> {
            let mut names: Vec<String> = rebuild_damaged(&[self.profile()], &self.0).into_iter().map(|r| format!("{} {:?}", r.krate, r.damage)).collect();
            names.sort();
            names
        }

        fn checked(&self) -> usize {
            // A file is trusted by its identity once that would tell a change.
            std::thread::sleep(std::time::Duration::from_millis(2100));
            assert_eq!(self.rebuild(), [""; 0]);
            fs::read_to_string(self.profile().join(CHECKED_FILE)).unwrap().lines().skip(1).count()
        }
    }

    impl Drop for Target {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_library_whose_module_is_damaged_is_cargos_to_compile_again_and_no_other_is() {
        let target = Target::new("damaged");
        assert_eq!(target.rebuild(), [""; 0]);
        let whole = [target.library("build/whole/1/out", "whole"), target.library("deps", "whole_classic")];
        let missing = target.library("build/missing/1/out", "missing");
        let cut = target.library("build/cut/2/out", "cut");
        let changed = target.library("deps", "changed");
        // An rlib with no record is not one that lost its module.
        let llvm = target.library("build/llvm/1/out", "llvm");
        fs::write(&llvm, archive(None)).unwrap();
        fs::remove_file(module_of(&llvm)).unwrap();
        assert_eq!(target.checked(), 6);

        fs::remove_file(module_of(&missing)).unwrap();
        fs::write(module_of(&cut), "forge-lto 7").unwrap();
        let module = fs::read_to_string(module_of(&changed)).unwrap();
        fs::write(module_of(&changed), module.replace("changed", "chanGed")).unwrap();
        assert_eq!(target.rebuild(), ["changed Digest", "cut Length { found: 11 }", "missing Missing"]);
        for rlib in [&missing, &cut, &changed] {
            assert!(!rlib.exists() && !module_of(rlib).exists(), "{}", rlib.display());
        }
        for rlib in &whole {
            assert!(rlib.is_file() && module_of(rlib).is_file(), "{}", rlib.display());
        }
        assert!(llvm.is_file());
        // Said once: what is gone is not found again.
        assert_eq!(target.rebuild(), [""; 0]);
    }

    #[test]
    fn a_checked_library_is_not_read_again_until_a_build_fails() {
        let target = Target::new("checked");
        let rlib = target.library("build/a/1/out", "a");
        fs::write(module_of(&rlib), "went bad on the disk").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2100));
        let line = line(&target.profile(), &rlib, SystemTime::now()).unwrap();
        fs::write(target.profile().join(CHECKED_FILE), format!("\n{line}\n")).unwrap();
        assert_eq!(target.rebuild(), [""; 0]);
        forget_checked(&[target.profile()]);
        assert_eq!(target.rebuild(), ["a Length { found: 20 }"]);
    }

    #[test]
    fn libraries_are_listed_again_when_the_fingerprints_were_scanned_again() {
        let target = Target::new("listed");
        let scan = target.profile().join(FP_SCAN_CACHE_FILE);
        let a = target.library("build/a/1/out", "a");
        fs::write(&scan, "scan").unwrap();
        assert_eq!(target.checked(), 1);
        // One that came with no unit, and so with no scan.
        let b = target.library("build/b/1/out", "b");
        fs::remove_file(module_of(&b)).unwrap();
        assert_eq!(target.rebuild(), [""; 0]);
        // A listed library that changed is found without one.
        let module = fs::read(module_of(&a)).unwrap();
        fs::write(module_of(&a), &module[1..]).unwrap();
        assert_eq!(target.rebuild(), [format!("a Length {{ found: {} }}", module.len() - 1), "b Missing".to_owned()]);

        let a = target.library("build/a/1/out", "a");
        assert_eq!(target.checked(), 1);
        fs::remove_file(module_of(&target.library("build/c/1/out", "c"))).unwrap();
        fs::write(&scan, "scanned again").unwrap();
        assert_eq!(target.rebuild(), ["c Missing"]);
        assert!(a.is_file());
    }

    #[test]
    fn nothing_is_touched_while_another_cargo_builds() {
        let target = Target::new("locked");
        let rlib = target.library("build/a/1/out", "a");
        fs::remove_file(module_of(&rlib)).unwrap();
        let lock = fs::File::create(target.profile().join(".cargo-lock")).unwrap();
        lock.lock().unwrap();
        assert_eq!(target.rebuild(), [""; 0]);
        assert!(rlib.is_file());
        drop(lock);
        assert_eq!(target.rebuild(), ["a Missing"]);
        assert!(!rlib.exists());
    }
}
