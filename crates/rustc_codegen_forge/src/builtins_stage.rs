//! Scratch archive publication primitive. Not an admission decision.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

struct Stage(PathBuf);

impl Stage {
    fn new(parent: &Path) -> io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = parent.join(format!(".forge-builtins-{}-{id}", std::process::id()));
            match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::other("cannot allocate private archive stage"))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Supply the complete archive builder and an independent native validator.
/// No-clobber publication keeps previous output intact even if it appeared
/// after staging. The destination must be in an isolated workspace.
pub(crate) fn stage_archive(
    output: &Path,
    build: impl FnOnce(&Path) -> io::Result<()>,
    verify: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let parent = output.parent().ok_or_else(|| io::Error::other("archive output needs parent"))?;
    let name = output.file_name().ok_or_else(|| io::Error::other("archive output needs basename"))?;
    let stage = Stage::new(parent)?;
    let staged = stage.0.join(name);
    build(&staged)?;
    let before = full_archive(&staged)?;
    verify(&staged)?;
    if full_archive(&staged)? != before {
        return Err(io::Error::other("archive changed during audit"));
    }
    std::fs::hard_link(&staged, output)?;
    Ok(())
}

fn full_archive(path: &Path) -> io::Result<Vec<u8>> {
    let info = std::fs::symlink_metadata(path)?;
    if !info.is_file() {
        return Err(io::Error::other("staged archive must be a regular file"));
    }
    let bytes = std::fs::read(path)?;
    if !bytes.starts_with(b"!<arch>\n") || bytes.len() <= 8 {
        return Err(io::Error::other("staged output is not a full archive"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BYTES: &[u8] = b"!<arch>\nfixture";
    fn test_parent() -> Stage { Stage::new(&std::env::temp_dir()).unwrap() }

    #[test]
    fn accepted_archive_is_published_without_stage() {
        let dir = test_parent();
        let out = dir.0.join("lib.rlib");
        stage_archive(&out, |p| std::fs::write(p, BYTES), |p| {
            assert_eq!(std::fs::read(p)?, BYTES);
            assert!(!out.exists());
            Ok(())
        }).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), BYTES);
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn refusals_and_mutations_publish_nothing() {
        let dir = test_parent();
        let out = dir.0.join("lib.rlib");
        assert!(stage_archive(&out, |p| std::fs::write(p, BYTES), |_| Err(io::Error::other("audit refused"))).is_err());
        assert!(stage_archive(&out, |p| std::fs::write(p, BYTES), |p| std::fs::write(p, b"!<arch>\nmutated")).is_err());
        assert!(stage_archive(&out, |p| std::fs::write(p, b"!<thin>\nfixture"), |_| panic!("auditing thin archive")).is_err());
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    }

    #[test]
    fn existing_destination_is_not_clobbered() {
        let dir = test_parent();
        let out = dir.0.join("lib.rlib");
        std::fs::write(&out, b"sentinel").unwrap();
        assert_eq!(stage_archive(&out, |p| std::fs::write(p, BYTES), |_| Ok(())).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&out).unwrap(), b"sentinel");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    }
}
