//! Linux / Nov 9 scratch-only handoff from exact builtins IR to staged rlib.
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use rustc_codegen_ssa::{CompiledModules, CrateInfo, ModuleKind};
use rustc_hir::def_id::LOCAL_CRATE;
use rustc_middle::ty::TyCtxt;
use rustc_session::Session;
use rustc_session::config::{Input, LtoCli, OutFileName, OutputFilenames, OutputType};
use rustc_span::Symbol;
use rustc_target::spec::{RelocModel, TargetTuple};

use crate::{CrateType, InitSession, builtins_archive::BuiltinsArchive};

const TARGET: &str = "x86_64-unknown-none";
const CRATE: &str = "compiler_builtins";

pub(crate) struct Receipt {
    archive: BuiltinsArchive,
    output: PathBuf,
    objects: BTreeMap<String, PathBuf>,
    probe: Option<(String, PathBuf)>,
}

pub(crate) fn early(sess: &InitSession, llvm: bool) {
    let opts = &sess.opts;
    if std::env::var_os(crate::BUILTINS_SCRATCH).as_deref() != Some(std::ffi::OsStr::new("1"))
        || llvm
        || sess.opts.target_triple != TargetTuple::from_tuple(TARGET) || sess.target.llvm_target != "x86_64-unknown-none-elf"
        || opts.cg.lto != LtoCli::No
        || opts.cg.linker_plugin_lto.enabled()
        || opts.cg.embed_bitcode
        || opts.cg.save_temps
        || opts.cg.profile_generate.enabled()
        || opts.cg.profile_use.is_some()
        || opts.unstable_opts.dump_mono_stats.enabled()
        || opts.incremental.is_some()
        || opts.unstable_opts.no_link
        || opts.unstable_opts.link_only
        || opts.unstable_opts.no_codegen
        || opts.unstable_opts.no_analysis
        || opts.unstable_opts.parse_crate_root_only
        || opts.unstable_opts.split_dwarf_out_dir.is_some()
        || opts.unstable_opts.dump_mir.is_some()
        || opts.unstable_opts.dump_dep_graph
        || !opts.prints.is_empty()
        || !sole_link(&opts.output_types)
        || !matches!(crate::pgo_mode(), Ok(crate::backend::PgoMode::Off))
        || std::env::var_os("FORGE_NO_LLVM_FALLBACK").as_deref() != Some(std::ffi::OsStr::new("1"))
        || std::env::vars_os().any(|(name, _)| {
            name.as_encoded_bytes().starts_with(b"__FORGE_")
                || matches!(name.to_str(), Some("RUSTC_WRAPPER" | "RUSTC_WORKSPACE_WRAPPER"
                    | "FORGE_AUDIT_X86_NONE_BUILTINS" | "FORGE_LTO" | "FORGE_STORE" | "FORGE_DUMP_MODULE"
                    | "FORGE_AUDIT_PINNED_QUAD_ADD_INSTANCE" | "FORGE_AUDIT_PINNED_QUAD_ADD_CLOSURE"
                    | "FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT"
                    | "FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT"
                    | "FORGE_AUDIT_X86_NONE_QUAD_TRANSPORT"
                    | "FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT"))
        })
    {
        sess.dcx().fatal("Forge builtins scratch mode requires direct Nov 9 x86-none rustc with only --emit=link, -C lto=off, no LLVM fallback, cache, LTO, or diagnostic mode");
    }
}

fn sole_link(outputs: &rustc_session::config::OutputTypes) -> bool {
    outputs.len() == 1 && outputs.contains_key(&OutputType::Exe)
}

fn private_path(path: PathBuf, directory: bool) -> Result<PathBuf, String> {
    if !path.is_absolute() || path.canonicalize().map_err(|e| e.to_string())? != path {
        return Err(format!("expected canonical absolute scratch path: {}", path.display()));
    }
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if meta.permissions().mode() & 0o077 != 0
        || if directory { !meta.is_dir() || path.parent().is_none() } else { !meta.is_file() }
    {
        return Err(format!("expected a private scratch {}: {}", if directory { "directory" } else { "file" }, path.display()));
    }
    Ok(path)
}

fn env_path(key: &str, directory: bool) -> Result<PathBuf, String> {
    private_path(std::env::var_os(key).map(PathBuf::from).ok_or_else(|| format!("missing {key}"))?, directory)
}

fn check_parent(path: &Path, root: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("scratch output has no parent")?;
    if !path.is_absolute() || parent == root || !parent.starts_with(root)
        || parent.canonicalize().map_err(|e| e.to_string())? != parent
    {
        return Err(format!("output outside the canonical scratch child directory: {}", path.display()));
    }
    Ok(())
}

fn output_path(sess: &Session, outputs: &OutputFilenames, name: Symbol, root: &Path) -> Result<PathBuf, String> {
    if !sole_link(&outputs.outputs) || outputs.single_output_file.is_some() {
        return Err("scratch rlib must be the sole link output; no -o".into());
    }
    let OutFileName::Real(path) = rustc_session::output::out_filename(sess, CrateType::Rlib, outputs, name) else {
        return Err("scratch rlib cannot go to stdout".into());
    };
    check_parent(&path, root)?;
    if !path.file_name().and_then(|p| p.to_str()).is_some_and(|p| {
        p.starts_with("libcompiler_builtins-") && p.ends_with(".rlib")
    }) {
        return Err("expected a named libcompiler_builtins-*.rlib scratch output".into());
    }
    Ok(path)
}

pub(crate) fn admit(tcx: TyCtxt<'_>) -> Result<Receipt, String> {
    let sess = tcx.sess;
    let name = tcx.crate_name(LOCAL_CRATE);
    if !tcx.is_compiler_builtins(LOCAL_CRATE)
        || name.as_str() != CRATE || tcx.crate_types() != [CrateType::Rlib]
        || sess.opts.target_triple != TargetTuple::from_tuple(TARGET) || sess.target.llvm_target != "x86_64-unknown-none-elf" || !matches!(sess.relocation_model(), RelocModel::Static)
        || tcx.dep_graph.is_fully_enabled()
        || !tcx.native_libraries(LOCAL_CRATE).is_empty()
        || rustc_codegen_ssa::base::allocator_kind_for_codegen(tcx).is_some()
        || !matches!(crate::driver::lto_role(tcx), crate::lto::Role::None)
        || sess.io.temps_dir.is_some()
    {
        return Err("expected local freestanding compiler_builtins Rlib with no incremental, allocator, native inputs or LTO".into());
    }
    let Input::File(source) = &sess.io.input else { return Err("expected pinned sysroot rust-src".into()); };
    let expected = sess.opts.sysroot.path().join("lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/lib.rs");
    if source.canonicalize().map_err(|e| e.to_string())? != expected.canonicalize().map_err(|e| e.to_string())? {
        return Err("compiler_builtins source not from this rustc sysroot".into());
    }
    let root = env_path("FORGE_BUILTINS_SCRATCH_ROOT", true)?;
    let checker = env_path("FORGE_BUILTINS_CHECKER", false)?;
    if !checker.starts_with(&root) {
        return Err("trusted checker must be inside the private scratch root".into());
    }
    // Build-time pin, never a runtime digest chosen alongside a replacement tool.
    let checker_hash = blake3::Hash::from_hex(option_env!("FORGE_TRUSTED_BUILTINS_CHECKER_BLAKE3")
        .ok_or("this backend was not built with a trusted scratch checker fingerprint")?)
        .map_err(|e| e.to_string())?;
    if blake3::hash(&std::fs::read(&checker).map_err(|e| e.to_string())?) != checker_hash {
        return Err("wrong trusted scratch checker fingerprint".into());
    }
    let outputs = tcx.output_filenames(());
    let output = output_path(sess, outputs, name, &root)?;
    if output.symlink_metadata().is_ok() {
        return Err("scratch archive output must not exist".into());
    }
    let allow_probe = match std::env::var("FORGE_ALLOW_PINNED_NOV09_PROBESTACK") {
        Ok(value) if value == "1" => true,
        Err(std::env::VarError::NotPresent) => false,
        _ => return Err("expected FORGE_ALLOW_PINNED_NOV09_PROBESTACK=1 or unset".into()),
    };
    match std::env::var("FORGE_TRY_PINNED_QUAD_ADD_BUILTINS") {
        Ok(value) if value == "1" => crate::base::pinned_quad_add_closure(tcx, true),
        Err(std::env::VarError::NotPresent) => {}
        _ => return Err("expected FORGE_TRY_PINNED_QUAD_ADD_BUILTINS=1 or unset".into()),
    }
    let (audit, names, probe_name) = crate::driver::prepare_builtin_cgus(tcx, allow_probe).map_err(|e| e.to_string())?;
    let probe = probe_name.map(|name| (name.to_string(), outputs.temp_path_ext_for_cgu("asm.o", name.as_str())));
    if let Some((_, path)) = &probe {
        check_parent(path, &root)?;
        if path.symlink_metadata().is_ok() {
            return Err("scratch stack-probe obj already exists".into());
        }
    }
    let mut objects = BTreeMap::new();
    for name in names {
        let path = outputs.temp_path_for_cgu(OutputType::Object, name.as_str());
        check_parent(&path, &root)?;
        if path.symlink_metadata().is_ok() || objects.insert(name.to_string(), path).is_some() {
            return Err("scratch CGU output already exists or was admitted twice".into());
        }
    }
    if objects.is_empty() {
        return Err("no audited CGUs".into());
    }
    audit.install(tcx);
    Ok(Receipt {
        archive: BuiltinsArchive {
            root, checker, checker_hash,
            admitted_objects: objects.values().cloned().chain(probe.iter().map(|(_, path)| path.clone())).collect(),
            verify_pinned_probestack: probe.is_some(),
        },
        output, objects, probe,
    })
}

impl Receipt {
    pub(crate) fn validate_modules(&self, modules: &CompiledModules) -> Result<(), String> {
        let mut expected = self.objects.clone();
        if modules.allocator_module.is_some() {
            return Err("unexpected builtins allocator object".into());
        }
        for m in &modules.modules {
            let path = expected.remove(&m.name).ok_or("unexpected or duplicate compiled builtins CGU")?;
            let probe = self.probe.as_ref().and_then(|(name, path)| (name == &m.name).then_some(path));
            if m.kind != ModuleKind::Regular || m.object.as_ref() != Some(&path)
                || m.global_asm_object.as_ref() != probe
                || probe.is_some_and(|p| !p.symlink_metadata().is_ok_and(|m| m.is_file()))
                || m.dwarf_object.is_some() || m.bytecode.is_some()
                || m.assembly.is_some() || m.llvm_ir.is_some()
                || !path.symlink_metadata().is_ok_and(|m| m.is_file())
            {
                return Err(format!("wrong native output for audited CGU {}", m.name));
            }
        }
        if !expected.is_empty() {
            return Err("missing compiled builtins CGUs".into());
        }
        Ok(())
    }

    pub(crate) fn archive(self, sess: &Session, outputs: &OutputFilenames, info: &CrateInfo,
        modules: &CompiledModules) -> Result<BuiltinsArchive, String>
    {
        if info.local_crate_name.as_str() != CRATE || info.crate_types != [CrateType::Rlib]
            || !info.used_libraries.is_empty()
            || output_path(sess, outputs, info.local_crate_name, &self.archive.root)? != self.output
        {
            return Err("builtins link differs from exact scratch admission".into());
        }
        self.validate_modules(modules)?;
        Ok(self.archive)
    }
}
