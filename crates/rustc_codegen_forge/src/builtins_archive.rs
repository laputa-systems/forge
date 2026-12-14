//! Exact, scratch-only archive writer for admitted Nov 9 x86-none builtins.
//! Admission must come from the IR path, not archive names or environment.
use rustc_codegen_ssa::back::archive::{
    AddArchiveKind, ArArchiveBuilderBuilder, ArchiveBuilder, ArchiveBuilderBuilder, ArchiveEntryKind,
    ArchiveSymbols,
};
use rustc_session::Session;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) const ROOTS: [&str; 23] = [
    "__addsf3", "__adddf3", "__addhf3", "__subsf3", "__subdf3", "__subhf3", "__mulsf3", "__muldf3", "__mulhf3", "__divsf3",
    "__divdf3", "__floatsisf", "__floatsidf", "__floatdisf", "__floatdidf", "__floatunsisf",
    "__floatunsidf", "__floatundisf", "__floatundidf", "__extendsfdf2", "__truncdfsf2",
    "__extendhfsf2", "__truncsfhf2",
];

#[derive(Clone)]
pub(crate) struct BuiltinsArchive {
    pub(crate) root: PathBuf,
    pub(crate) checker: PathBuf,
    pub(crate) checker_hash: blake3::Hash,
    pub(crate) admitted_objects: BTreeSet<PathBuf>,
    pub(crate) verify_pinned_probestack: bool,
}

impl ArchiveBuilderBuilder for BuiltinsArchive {
    fn new_archive_builder<'a>(&self, sess: &'a Session) -> Box<dyn ArchiveBuilder + 'a> {
        Box::new(Writer {
            sess,
            writer: ArArchiveBuilderBuilder.new_archive_builder(sess),
            plan: self.clone(),
            wrappers: BTreeSet::new(),
        })
    }
}

struct Writer<'a> {
    sess: &'a Session,
    writer: Box<dyn ArchiveBuilder + 'a>,
    plan: BuiltinsArchive,
    wrappers: BTreeSet<&'static str>,
}

impl ArchiveBuilder for Writer<'_> {
    fn add_file(&mut self, path: &Path, kind: ArchiveEntryKind) {
        let allowed = match kind {
            ArchiveEntryKind::RustObj => self.plan.admitted_objects.remove(path),
            ArchiveEntryKind::Other => match path.file_name().and_then(|n| n.to_str()) {
                Some("lib.rmeta") => self.wrappers.insert("lib.rmeta"),
                Some("lib.rmeta-link") => self.wrappers.insert("lib.rmeta-link"),
                _ => false,
            },
        };
        if !allowed {
            self.sess.dcx().fatal(format!("unexpected Forge builtins archive member {}", path.display()));
        }
        self.writer.add_file(path, kind);
    }

    fn add_archive(&mut self, _archive: &Path, _kind: AddArchiveKind<'_>) -> io::Result<()> {
        Err(io::Error::other("nested Forge builtins archive input is not admitted"))
    }

    fn build(self: Box<Self>, output: &Path, symbols: Option<ArchiveSymbols>) -> bool {
        if symbols.is_some() || !self.plan.admitted_objects.is_empty() || self.wrappers.len() != 2 {
            self.sess.dcx().fatal("Forge builtins archive input set did not match the admitted CGUs and rustc metadata");
        }
        let Writer { sess, writer, plan, .. } = *self;
        let result = (|| {
            let parent = output.parent().ok_or_else(|| io::Error::other("missing archive parent"))?;
            let parent = parent.canonicalize()?;
            let name = output.file_name().and_then(|n| n.to_str()).ok_or_else(|| io::Error::other("invalid archive basename"))?;
            if parent == plan.root || !parent.starts_with(&plan.root)
                || !name.starts_with("libcompiler_builtins-") || !name.ends_with(".rlib") {
                return Err(io::Error::other("archive output outside admitted scratch target"));
            }
            let output = parent.join(name);
            crate::builtins_stage::stage_archive(
                &output,
                |staged| {
                    if writer.build(staged, None) { Ok(()) }
                    else { Err(io::Error::other("empty compiler-builtins archive")) }
                },
                |staged| verify(&plan.checker, plan.checker_hash, staged, plan.verify_pinned_probestack),
            )
        })();
        if let Err(err) = result {
            sess.dcx().fatal(format!("Forge builtins archive publication refused: {err}"));
        }
        true
    }
}

fn verify(checker: &Path, digest: blake3::Hash, archive: &Path, probe: bool) -> io::Result<()> {
    if !checker.is_absolute() || !std::fs::symlink_metadata(checker)?.is_file()
        || blake3::hash(&std::fs::read(checker)?) != digest {
        return Err(io::Error::other("wrong Forge native audit executable"));
    }
    let mut cmd = Command::new(checker);
    cmd.env_clear().arg(archive);
    if probe { cmd.arg("--pinned-nov9-probestack"); }
    let status = cmd.args(ROOTS).status()?;
    if !status.success() {
        return Err(io::Error::other(format!("Forge native audit exited with {status}")));
    }
    Ok(())
}
