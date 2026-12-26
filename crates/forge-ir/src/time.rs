//! `FORGE_TIME=1`: the backend's wall times, and what it reused, one
//! `[forge] ` line each.
//!
//! On their own (`FORGE_TIME=1 rustc ...`) the lines go to stderr. Under
//! `forge` they go to the file [`LOG_ENV`] names, and `forge` copies them to
//! its own stderr: rustc's stderr never holds them. What rustc prints there
//! belongs to the unit: cargo replays it for a unit that is fresh, and the
//! wrapper stores it with the unit, under a key that does not hold
//! `FORGE_TIME` (it changes nothing that is compiled). Timings printed there
//! would come back, stale, in builds that never asked for them (#1347).

use std::ffi::OsStr;
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The switch.
pub const ENV: &str = "FORGE_TIME";
/// The file the lines are appended to, which `forge` copies to its stderr.
pub const LOG_ENV: &str = "__FORGE_TIME_LOG";

/// Is `value`, the one of [`ENV`], on? Unset, empty and `0` are off, and
/// anything else is on, Unicode or not.
pub fn is_on(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Does this process print timings?
pub fn enabled() -> bool {
    is_on(std::env::var_os(ENV).as_deref())
}

/// The file the timings of this process go to, if not to stderr.
pub fn log_path() -> Option<PathBuf> {
    std::env::var_os(LOG_ENV).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Do the timings of this process go to stderr: on, and no file to take them?
pub fn on_stderr() -> bool {
    enabled() && log_path().is_none()
}

/// Prints `[forge] <args>` where the timings go. Callers check [`enabled`]
/// first, and do not measure anything without it.
pub fn print(args: fmt::Arguments<'_>) {
    write_line(log_path().as_deref(), args);
}

fn write_line(log: Option<&Path>, args: fmt::Arguments<'_>) {
    let line = format!("[forge] {args}\n");
    match log {
        // One write in append mode: the lines of rustcs that run at the same
        // time do not mix. A file that is gone (its `forge` stopped) takes
        // nothing, and stderr is never the fallback.
        Some(path) => {
            if let Ok(mut f) = File::options().append(true).open(path) {
                let _ = f.write_all(line.as_bytes());
            }
        }
        None => {
            let _ = std::io::stderr().lock().write_all(line.as_bytes());
        }
    }
}

/// `FORGE_KEPT_LOADS=<dir>`: the loads that store-to-load forwarding keeps
/// (`forge_opt::kept_loads`), and the spills and reloads of each function,
/// one JSON line each. Every process adds to a file of its own there.
///
/// The variable is in the key of every unit `forge` stores, and what would
/// restore a body or an object without compiling it is off with it, so that
/// a build into a new target directory reports all it compiles.
pub const KEPT_LOADS_ENV: &str = "FORGE_KEPT_LOADS";

/// The file this process reports to, if [`KEPT_LOADS_ENV`] is set.
pub fn kept_loads_file() -> Option<&'static Path> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    FILE.get_or_init(|| {
        let dir = std::env::var_os(KEPT_LOADS_ENV).filter(|v| !v.is_empty())?;
        Some(Path::new(&dir).join(format!("{}.jsonl", std::process::id())))
    })
    .as_deref()
}

/// Adds `lines` to `file`, whole: the threads of a process take turns. A
/// report that cannot be written stops the compiler, since one with lines
/// missing would be read as complete.
pub fn append_report(file: &Path, lines: &str) {
    static TURN: Mutex<()> = Mutex::new(());
    if lines.is_empty() {
        return;
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let write = || {
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
        File::options().append(true).create(true).open(file)?.write_all(lines.as_bytes())
    };
    write().unwrap_or_else(|e: std::io::Error| panic!("{KEPT_LOADS_ENV}: {}: {e}", file.display()));
}

/// `s` as a JSON string.
pub fn json_str(s: &str) -> impl fmt::Display {
    fmt::from_fn(move |out| {
        out.write_char('"')?;
        for c in s.chars() {
            match c {
                '"' | '\\' => write!(out, "\\{c}")?,
                c if c < ' ' => write!(out, "\\u{:04x}", c as u32)?,
                c => out.write_char(c)?,
            }
        }
        out.write_char('"')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_empty_and_zero_are_off() {
        assert!(!is_on(None));
        for off in ["", "0"] {
            assert!(!is_on(Some(OsStr::new(off))), "{off:?}");
        }
        for on in ["1", "yes", "00", " "] {
            assert!(is_on(Some(OsStr::new(on))), "{on:?}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            assert!(is_on(Some(OsStr::from_bytes(b"\xff"))));
        }
    }

    #[test]
    fn lines_are_appended_to_the_log_and_never_create_it() {
        let dir = std::env::temp_dir().join(format!("forge-time-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("time.log");
        std::fs::write(&log, "").unwrap();
        write_line(Some(&log), format_args!("cgu {}: {} fns", "a", 3));
        write_line(Some(&log), format_args!("pgo: loaded at `{}`", "x\ny".escape_debug()));
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "[forge] cgu a: 3 fns\n[forge] pgo: loaded at `x\\ny`\n");
        let gone = dir.join("gone.log");
        write_line(Some(&gone), format_args!("lost"));
        assert!(!gone.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
