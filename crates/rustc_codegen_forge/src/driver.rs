//! Glue between `rustc_codegen_ssa`'s CGU scheduler and Forge.
//!
//! `compile_codegen_unit` runs on rustc's main thread: it lowers every mono
//! item of the CGU from MIR to Forge IR (needs `TyCtxt`). `codegen` then runs
//! on a worker thread: Forge optimizes and compiles the IR module to an object
//! file. CGUs are pipelined, so lowering of CGU N+1 overlaps with machine code
//! generation of CGU N.
//!
//! Optimized builds with several CGUs go through rustc's "local ThinLTO"
//! hooks instead (see `crate_wide_opt`): each lowered CGU is handed back
//! unoptimized, `run_thin_lto` links them into one Forge module, and that
//! module is optimized and compiled with Forge's own per-function
//! parallelism. Inlining then crosses CGU boundaries like LLVM's ThinLTO.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use rustc_ast::expand::allocator::AllocatorMethod;
use rustc_attr_ir::Linkage as RLinkage;
use rustc_codegen_ssa::back::lto::{SerializedModule, ThinModule, ThinShared};
use rustc_codegen_ssa::back::write::{
    CodegenContext, FatLtoInput, ModuleConfig, SharedEmitter, TargetMachineFactoryFn, ThinLtoInput,
};
use rustc_codegen_ssa::traits::{ExtraBackendMethods, WriteBackendMethods};
use rustc_codegen_ssa::{CompiledModule, ModuleCodegen, ModuleKind};
use rustc_data_structures::profiling::SelfProfilerRef;
use rustc_errors::DiagCtxt;
use rustc_hash::{FxHashMap, FxHashSet};
use rustc_middle::dep_graph::WorkProduct;
use rustc_middle::middle::codegen_fn_attrs::CodegenFnAttrFlags;
use rustc_middle::mono::{MonoItem, Visibility};
use rustc_middle::ty::TyCtxt;
use rustc_session::config::{OptLevel, OutputType};
#[cfg(forge_rustc_1_102)]
use rustc_session::BorrowedIncrCompSession;
use rustc_session::Session;
use rustc_span::Symbol;

use crate::base::ModuleCx;

/// Whether optimized multi-CGU builds link their CGUs into one module before
/// optimizing (`FORGE_NO_CRATE_OPT=1` keeps CGUs separate). Incremental
/// builds keep CGUs separate: rustc would need serialized modules.
pub(crate) fn crate_wide_opt(incremental: bool) -> bool {
    !incremental && !crate::env_flag("FORGE_NO_CRATE_OPT")
}

/// A lowered CGU handed to `run_thin_lto` (never serialized: rustc only
/// writes these buffers to disk for incremental builds, where the crate-wide
/// mode is off).
pub(crate) struct ForgeBuffer(std::sync::Mutex<Option<ForgeModule>>);

impl rustc_codegen_ssa::traits::ModuleBufferMethods for ForgeBuffer {
    fn data(&self) -> &[u8] {
        &[]
    }
}

/// A lowered CGU waiting for machine code generation.
pub(crate) struct ForgeModule {
    module: crate::backend::ir::Module,
    opts: crate::backend::CompileOptions,
    dump_ir: bool,
    /// Functions defined here that only this crate's CGUs can reference
    /// (see [`crate_private`]): once the CGUs are linked into one module
    /// they are local to it.
    crate_private: Vec<String>,
    /// Assembly text (`ModuleCx::asm`).
    asm: Vec<(String, String)>,
    /// Partial linker when assembly must accompany the regular CGU object.
    assembly_linker: Option<PathBuf>,
    /// Pinned host assembler for the one separately checked scratch stack probe.
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pinned_probe_assembler: Option<PathBuf>,
    /// Symbols the assembly names (`ModuleCx::asm_syms`).
    asm_syms: Vec<String>,
    /// The whole-program mode's role (see `crate::lto`).
    lto: &'static crate::lto::Role,
    /// Functions defined here that only Rust code can reference (a
    /// superset of `crate_private`): local once every crate is linked.
    lto_private: Vec<String>,
    /// The module holds the whole crate (its CGUs are linked, or it has
    /// only one).
    whole_crate: bool,
    /// Canonical names of symbols from merged crates that whole-program dylib
    /// LTO internalized or pruned, to drop from `CrateInfo::linked_symbols`.
    dropped_linked_symbols: Vec<String>,
}

impl ForgeModule {
    fn new(module: crate::backend::ir::Module, opts: crate::backend::CompileOptions) -> ForgeModule {
        ForgeModule {
            module,
            opts,
            dump_ir: crate::env_flag("FORGE_DUMP_MODULE"),
            crate_private: Vec::new(),
            asm: Vec::new(),
            asm_syms: Vec::new(),
            assembly_linker: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            pinned_probe_assembler: None,
            lto: &crate::lto::Role::None,
            lto_private: Vec::new(),
            whole_crate: false,
            dropped_linked_symbols: Vec::new(),
        }
    }
}

/// The CGUs lowered by [`lower_ahead`], until rustc asks for them.
static LOWERED: std::sync::Mutex<Option<LoweredCgus>> = std::sync::Mutex::new(None);

enum LoweredCgus {
    Ahead(FxHashMap<Symbol, ForgeModule>),
    #[cfg(feature = "backend")]
    Audited(AuditedBuiltinCgus),
}

#[cfg(feature = "backend")]
pub(crate) struct AuditedBuiltinCgus {
    modules: FxHashMap<Symbol, ForgeModule>,
    counts: (usize, usize),
}

/// Lowers every CGU of an optimized crate on rustc's thread pool, before
/// rustc's own scheduler starts.
///
/// That scheduler lowers one CGU per thread of the parallel front-end at
/// once (4 under `forge`) and the others one after the other on the main
/// thread, to feed LLVM's workers as they become free. Forge's workers
/// have nothing to do until the last CGU is lowered: the CGUs of an
/// optimized crate are linked into one module first (`crate_wide_opt`).
/// So the 12 CGUs lowered one by one, of 16, were only waited for. The
/// modules do not depend on the order they are lowered in (the first
/// ones were lowered in parallel already), and they are linked in name
/// order.
///
/// Not for incremental builds (a CGU is a task of the dependency graph
/// there), nor unoptimized ones (each CGU is compiled as soon as it is
/// lowered); `FORGE_NO_LOWER_AHEAD=1` turns it off.
pub(crate) fn lower_ahead(tcx: TyCtxt<'_>) {
    use rustc_data_structures::sync::{IntoDynSyncSend, par_map};
    #[cfg(forge_rustc_1_102)]
    let threads = {
        use rustc_session::config::JobsMode;
        let JobsMode::Parallel(threads) = tcx.sess.opts.jobs.frontend else { return };
        threads.get()
    };
    #[cfg(not(forge_rustc_1_102))]
    let threads = {
        if !rustc_data_structures::sync::is_dyn_thread_safe() {
            return;
        }
        let parsed = tcx.sess.opts.unstable_opts.threads.as_deref().and_then(|s| s.parse::<usize>().ok());
        let threads = match parsed {
            Some(0) => std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
            Some(n) => n,
            None => 1,
        };
        if threads <= 1 {
            return;
        }
        threads
    };
    if crate::env_flag("FORGE_NO_LOWER_AHEAD")
        || tcx.sess.opts.optimize == OptLevel::No
        || !crate_wide_opt(tcx.sess.opts.incremental.is_some())
        || tcx.dep_graph.is_fully_enabled()
        || tcx.sess.opts.unstable_opts.no_codegen
        || !tcx.sess.opts.output_types.should_codegen()
    {
        return;
    }
    let cgus = tcx.collect_and_partition_mono_items(()).codegen_units;
    // rustc lowers that many in parallel itself.
    if cgus.len() <= threads {
        return;
    }
    let t0 = Instant::now();
    // Largest first: the pool's threads take them in this order.
    let mut order: Vec<_> = cgus.iter().collect();
    order.sort_by_key(|cgu| std::cmp::Reverse(cgu.size_estimate()));
    let names: Vec<Symbol> = order.iter().map(|cgu| cgu.name()).collect();
    let lowered: Vec<(Symbol, IntoDynSyncSend<ForgeModule>)> = par_map(names, |name| (name, IntoDynSyncSend(codegen_cgu(tcx, name))));
    if crate::env_flag("FORGE_TIME") {
        eprintln!("[forge] lowered {} CGUs ahead in {:?}", lowered.len(), t0.elapsed());
    }
    let mut parked = LOWERED.lock().unwrap();
    #[cfg(feature = "backend")]
    if matches!(*parked, Some(LoweredCgus::Audited(_))) {
        drop(parked);
        tcx.dcx().fatal("Forge ahead lowering cannot replace audited CGUs");
    }
    *parked = Some(LoweredCgus::Ahead(
        lowered.into_iter().map(|(name, m)| (name, m.0)).collect(),
    ));
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn prepare_builtin_cgus(tcx: TyCtxt<'_>, allow_probestack: bool)
    -> Result<(AuditedBuiltinCgus, Vec<Symbol>, Option<Symbol>), forge::Error>
{
    let mut names: Vec<_> = tcx.collect_and_partition_mono_items(()).codegen_units
        .iter().map(|cgu| cgu.name()).collect();
    names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let cmp = if crate::env_flag("FORGE_STAGE_PINNED_QUAD_CMP") {
        Some(QuadCmpStage::prepare(tcx)?)
    } else { None };
    let div = crate::env_flag("FORGE_STAGE_PINNED_QUAD_DIV_FRONTIER")
        .then(|| crate::base::original_div_routes(tcx, true));
    let mut lowered: Vec<_> = names.iter().map(|&name|
        codegen_cgu_with_cmp(tcx, name, cmp.as_ref().map(|p| &p.instances),
            cmp.as_ref().is_some_and(|p| p.projection), div.as_ref())).collect();
    if let Some(div) = div {
        verify_div_frontier_ir(tcx, div, &names, lowered.iter().map(|unit| &unit.module))?;
    }
    if let Some(plan) = &cmp {
        plan.verify_ir(&names, lowered.iter().map(|it| &it.module))?;
    }

    if lowered.is_empty() || lowered.iter().any(|unit| {
        unit.dump_ir || !matches!(unit.lto, crate::lto::Role::None) || !unit.opts.compiler_builtins
    }) {
        return Err(forge::Error("compiler-builtins CGUs must be native audited units without IR dumps or LTO".into()));
    }
    let probe_cgu = admit_pinned_probestack(tcx, &names, &mut lowered, allow_probestack)?;
    let modules = lowered.iter_mut().map(|unit|
        std::mem::replace(&mut unit.module, forge::ir::Module::new())).collect();
    let (legalized, counts) = forge::audit_then_prelegalize_freestanding_builtin_cgus(modules)?;
    if legalized.len() != lowered.len() || !(1..=crate::builtins_archive::ROOTS.len()).contains(&counts.0) || counts.1 == 0 {
        return Err(forge::Error("invalid compiler-builtins IR audit receipt".into()));
    }
    if let Some(plan) = &cmp {
        plan.verify_ir(&names, legalized.iter())?;
        eprintln!("Forge staged comparator: 32 typed nodes, 47 calls, 16 original owners and exact routed edges verified before/after prelegalization");
    }
    if let Some(div) = div {
        verify_div_frontier_ir(tcx, div, &names, legalized.iter())?;
        eprintln!("CB_DIV_FRONTIER: three original owners, two exact calls, and 13 .14 projections verified");
    }
    for (unit, module) in lowered.iter_mut().zip(legalized) {
        unit.module = module;
    }

    if crate::env_flag("FORGE_AUDIT_PINNED_BUILTINS_NATIVE_FRONTIER") {
        const STEM: &str = "compiler_builtins.194c668b7234616b-cgu.";
        if !names.iter().enumerate().all(|(i, name)| name.as_str() == format!("{STEM}{i:02}"))
            || names.len() != 16 || cmp.is_none() || probe_cgu.is_none()
        {
            return Err(forge::Error("native builtins frontier requires the exact 16 original CGUs".into()));
        }
        let mut blocked = 0;
        for (name, mut unit) in names.iter().zip(lowered) {
            if div.is_some() && name.as_str() == "compiler_builtins.194c668b7234616b-cgu.12" {
                // Do not even try native codegen for the known stock-to-staged
                // mismatch. The standalone primitive is proven, but installing
                // it here also requires migrating all five inbound call sites.
                blocked += 1;
                eprintln!("CB_FRONTIER\t{name}\tblocked\tdeferred original core Div primitive and five callers");
                continue;
            }
            unit.opts.inline_policy = inline_policy(&unit);
            match crate::backend::compile_module_hooked(unit.module, &unit.opts, None) {
                Ok((bytes, _)) => eprintln!("CB_FRONTIER\t{name}\tok\t{}", bytes.len()),
                Err(err) => {
                    blocked += 1;
                    eprintln!("CB_FRONTIER\t{name}\tblocked\t{:?}", err.to_string());
                }
            }
        }
        return Err(forge::Error(format!(
            "CB_FRONTIER_END: 16 original CGUs; {blocked} blocked; native Rust diagnostics only, no archive"
        )));
    }
    Ok((AuditedBuiltinCgus { modules: names.iter().copied().zip(lowered).collect(), counts }, names, probe_cgu))
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn verify_div_frontier_ir<'m, 'tcx>(
    tcx: TyCtxt<'tcx>, div: [rustc_middle::ty::Instance<'tcx>; 3], cgus: &[Symbol],
    modules: impl Iterator<Item = &'m forge_ir::Module>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    let names = div.map(|i| crate::instance_symbol_name(tcx, i).to_string());
    let error = |message: &str| forge::Error(format!("whole-archive Div frontier: {message}"));
    let valid_wire = |decl: &forge_ir::FuncDecl| {
        decl.nounwind && decl.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
            && decl.sig.returns.iter().map(|a| a.ty).eq([Type::I64; 2])
    };
    let mut seen = [false; 3];
    let mut edges = [false; 2];
    let mut deferred = false;
    for (cgu, module) in cgus.iter().zip(modules) {
        for (id, body) in module.defined_funcs() {
            let source = &module.decls.func(id);
            let route = names.iter().position(|n| n == &source.name);
            if let Some(i) = route {
                let group = [6, 14, 14][i];
                if seen[i] || cgu.as_str() != format!("compiler_builtins.194c668b7234616b-cgu.{group:02}")
                    || source.linkage != [Linkage::Weak, Linkage::Hidden, Linkage::Local][i]
                    || !valid_wire(source)
                {
                    return Err(error("changed original Div definition or wire"));
                }
                seen[i] = true;
            }
            for (_, inst) in body.layout_insts() {
                let InstData::Call { callee, .. } = *body.inst(inst) else { continue };
                let dest = module.decls.func(callee);
                let Some(i) = names.iter().position(|n| n == &dest.name) else { continue };
                if i == 0 && !deferred
                    && cgu.as_str() == "compiler_builtins.194c668b7234616b-cgu.12"
                    && source.name == "_RNvXs3T_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_3Div3divCs2aF6zGDbjex_17compiler_builtins"
                    && dest.linkage == Linkage::Import && dest.nounwind
                    && dest.sig.params.iter().map(|a| a.ty).eq([Type::V128; 2])
                    && dest.sig.returns.iter().map(|a| a.ty).eq([Type::V128])
                {
                    deferred = true;
                    continue;
                }
                if i == 0 || route != Some(i - 1) || edges[i - 1] || !valid_wire(dest)
                    || dest.linkage != if i == 1 { Linkage::Import } else { Linkage::Local }
                {
                    return Err(error(&format!("unreviewed Div call edge or target wire: {cgu} {} ({route:?}) -> {} ({i}) {:?} {:?}; edges {edges:?}",
                        source.name, dest.name, dest.linkage, dest.sig)));
                }
                edges[i - 1] = true;
            }
        }
    }
    if seen != [true; 3] || edges != [true; 2] || !deferred {
        return Err(error("incomplete original Div owner or call set"));
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
struct QuadCmpStage<'tcx> {
    instances: FxHashSet<rustc_middle::ty::Instance<'tcx>>,
    projection: bool,
    owners: Vec<(String, Symbol, forge_ir::Linkage, forge_ir::Type)>,
    edges: Vec<(String, String)>,
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
impl<'tcx> QuadCmpStage<'tcx> {
    fn prepare(tcx: TyCtxt<'tcx>) -> Result<Self, forge::Error> {
        use forge_ir::{Linkage, Type};
        const SOURCE: &str = "8cd4762a755e6c9253beeb31d996a7d92084b5278d3f31b59d461d4dd51b7a95";
        const CMP: (u64, u64) = (1822944698280730987, 2579177281031528484);
        const UNORD: (u64, u64) = (1822944698280730987, 6742840487164504394);
        const CGU: &str = "compiler_builtins.194c668b7234616b-cgu.";
        let error = |reason: &str| forge::Error(format!("staged comparator: {reason}"));
        let path = tcx.sess.opts.sysroot.path().join(
            "lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/cmp.rs");
        let source = std::fs::read(path).map_err(|_| error("missing pinned comparator source"))?;
        if blake3::hash(&source).to_hex().as_str() != SOURCE {
            return Err(error("wrong comparator source"));
        }
        let instances: FxHashSet<_> = crate::base::stage_quad_cmp_instances(tcx).into_iter().collect();
        let mut owner_instances = FxHashSet::default();
        let mut owners = Vec::new();
        let mut unique = FxHashSet::default();
        let mut roots = FxHashMap::default();
        let mut wrappers = FxHashMap::default();
        let mut workers = FxHashMap::default();
        for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
            for (item, data) in cgu.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(instance) = item else { continue };
                if !instances.contains(&instance) { continue; }
                let name = crate::instance_symbol_name(tcx, instance);
                let path = tcx.def_path_str(instance.def_id());
                let hash = crate::base::quad_instance_hash(tcx, instance);
                let expect = match hash {
                    CMP | UNORD => {
                        workers.insert(hash, name.to_owned());
                        Some((13, RLinkage::Internal, Linkage::Local, Type::I8))
                    }
                    _ => crate::PINNED_QUAD_CMP_ROOTS.iter().zip([4, 8, 12, 7, 12, 15, 4])
                        .find_map(|(&root, owner)| {
                            if name == root {
                                roots.insert(root, name.to_owned());
                                Some((owner, RLinkage::WeakAny, Linkage::Weak, Type::I64))
                            } else if path == format!("float::cmp::{root}") {
                                wrappers.insert(root, name.to_owned());
                                Some((13, RLinkage::External, Linkage::Hidden, Type::I64))
                            } else {
                                None
                            }
                        }),
                };
                if let Some((owner, rust_link, ir_link, ret)) = expect {
                    if cgu.name().as_str() != format!("{CGU}{owner:02}")
                        || data.linkage != rust_link || !unique.insert(name.to_owned())
                        || linkage_for(data.linkage, data.visibility, true) != ir_link
                        || !tcx.codegen_instance_attrs(instance.def).foreign_item_symbol_aliases.is_empty()
                    {
                        return Err(error(&format!("wrong or duplicate original owner for {name} in {}", cgu.name())));
                    }
                    owner_instances.insert(instance);
                    owners.push((name.to_owned(), cgu.name(), ir_link, ret));
                }
            }
        }
        if instances.len() != 32 || owners.len() != 16 || roots.len() != 7 || wrappers.len() != 7 || workers.len() != 2 {
            return Err(error(&format!("incomplete original owners ({}, {}, {}, {})", owners.len(), roots.len(), wrappers.len(), workers.len())));
        }
        if crate::env_flag("FORGE_STAGE_PINNED_QUAD_CMP_TRANSPORT_AUDIT") {
            for instance in instances.iter().copied() {
                let (_, id) = crate::base::quad_instance_hash(tcx, instance);
                if ![18445420168947002041, 16999325499369699601, 11810020380763447431,
                     7046637166595517089].contains(&id) { continue; }
                let body = tcx.instance_mir(instance.def);
                eprintln!("QCT_ITEM\t{}\t{}\t{:?}", tcx.def_path_str(instance.def_id()), id, instance.args);
                for (bb, data) in body.basic_blocks.iter_enumerated() {
                    eprintln!("QCT_BODY\t{bb:?}\t{:?}\t{:?}", data.statements, data.terminator().kind);
                }
                eprintln!("QCT_LOCALS\t{:?}", body.local_decls.iter().map(|local| local.ty).collect::<Vec<_>>());
            }
            tcx.dcx().fatal("staged comparator transport inventory; diagnostic only");
        }
        if crate::env_flag("FORGE_STAGE_PINNED_QUAD_CMP_INBOUND_AUDIT") {
            use rustc_middle::{mir::TerminatorKind, ty::{self, Instance, InstanceKind}};
            use std::collections::BTreeSet;
            const TO_BITS: (u64, u64) = (487512371845802820, 18445420168947002041);
            let target = instances.iter().copied().find(|&i| crate::base::quad_instance_hash(tcx, i) == TO_BITS)
                .ok_or_else(|| error("missing exact to_bits instance"))?;
            let env = ty::TypingEnv::fully_monomorphized();
            let mut inbound = BTreeSet::new();
            let mut owners = BTreeSet::new();
            let mut unresolved = 0;
            for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
                for (item, data) in cgu.items_in_deterministic_order(tcx) {
                    let MonoItem::Fn(caller) = item else { continue };
                    if caller == target {
                        owners.insert(format!("{}:{:?}", cgu.name(), data.linkage));
                    }
                    if !matches!(caller.def, InstanceKind::Item(_)) || !tcx.is_mir_available(caller.def_id()) { continue; }
                    let body = tcx.instance_mir(caller.def);
                    for (idx, bb) in body.basic_blocks.iter_enumerated() {
                        let term = bb.terminator();
                        let func = match &term.kind {
                            TerminatorKind::Call { func, .. } | TerminatorKind::TailCall { func, .. } => func,
                            _ => continue,
                        };
                        let sig = caller.instantiate_mir_and_normalize_erasing_regions(tcx, env,
                            ty::EarlyBinder::bind(tcx, func.ty(body, tcx)));
                        let ty::FnDef(def, args) = *sig.kind() else { unresolved += 1; continue };
                        let Some(args) = args.no_bound_vars() else { unresolved += 1; continue };
                        let Ok(Some(callee)) = Instance::try_resolve(tcx, env, def, args) else { unresolved += 1; continue };
                        if callee == target {
                            inbound.insert(format!("{}\t{:?}\t{}\t{:?}\t{}",
                                cgu.name(), data.linkage, tcx.def_path_str(caller.def_id()), idx,
                                instances.contains(&caller)));
                        }
                    }
                }
            }
            for owner in owners { eprintln!("QCI_OWNER\t{owner}"); }
            for row in &inbound { eprintln!("QCI_INBOUND\t{row}"); }
            tcx.dcx().fatal(format!("staged comparator inbound inventory: {} resolved exact to_bits sites; {unresolved} unclassified call sites across eligible MIR bodies; diagnostic only", inbound.len()));
        }
        let mut edges = Vec::new();
        for root in crate::PINNED_QUAD_CMP_ROOTS {
            edges.push((roots[root].clone(), wrappers[root].clone()));
            edges.push((wrappers[root].clone(), workers[&if root == "__unordtf2" { UNORD } else { CMP }].clone()));
        }
        let projection = crate::env_flag("FORGE_STAGE_PINNED_QUAD_CMP_BIT_TRANSPORT");
        if !projection {
            return Err(error("widening the traced closure would change shared .00 to_bits ABI; require proven comparison-only bit transport"));
        }
        Self::verify_projection(tcx, &instances)?;
        Ok(Self { instances: owner_instances, projection, owners, edges })
    }

    fn verify_projection(
        tcx: TyCtxt<'tcx>, instances: &FxHashSet<rustc_middle::ty::Instance<'tcx>>,
    ) -> Result<(), forge::Error> {
        use rustc_middle::{mir::{CastKind, Operand, Place, Rvalue, StatementKind, TerminatorKind, UnwindAction},
                           ty::{self, Instance}};
        let error = |reason| forge::Error(format!("staged comparator projection proof: {reason}"));
        let tree = tcx.sess.opts.sysroot.path().join("lib/rustlib/src/rust/library");
        for (file, digest) in [
            ("core/src/num/f128.rs", "85cd3581b266021b8d497aa9681707c74144af4b4b8b4e06446996ef12adfdb5"),
            ("compiler-builtins/libm/src/math/support/float_traits.rs", "c0b39d9ebeb2fbe65b211eb3f344cf63fd36b57649e40eae57ec9e43a293378e"),
            ("compiler-builtins/libm/src/math/support/int_traits.rs", "b412868d39371533574976a89c44627c12867342f175a19fb5d4a82871e8e8e5"),
        ] {
            let bytes = std::fs::read(tree.join(file)).map_err(|_| error("missing pinned projection source"))?;
            if blake3::hash(&bytes).to_hex().as_str() != digest {
                return Err(error("changed pinned projection source"));
            }
        }
        let find = |hash| instances.iter().copied().find(|&i| crate::base::quad_instance_hash(tcx, i) == hash)
            .ok_or_else(|| error("missing typed projection identity"));
        let core = find((487512371845802820, 18445420168947002041))?;
        let unsigned = find((1822944698280730987, 16999325499369699601))?;
        let signed = find((1822944698280730987, 11810020380763447431))?;
        let int_signed = find((1822944698280730987, 7046637166595517089))?;
        let env = ty::TypingEnv::fully_monomorphized();
        let place = |p: Place<'tcx>, index: usize| p.local.index() == index && p.projection.is_empty();
        let operand = |o: &Operand<'tcx>, index| match o {
            Operand::Copy(p) | Operand::Move(p) => place(*p, index),
            _ => false,
        };
        for (instance, types, blocks) in [
            (core, vec![tcx.types.u128, tcx.types.f128], 1),
            (int_signed, vec![tcx.types.i128, tcx.types.u128], 1),
            (unsigned, vec![tcx.types.u128, tcx.types.f128], 2),
            (signed, vec![tcx.types.i128, tcx.types.f128, tcx.types.u128], 3),
        ] {
            let body = tcx.instance_mir(instance.def);
            let tys = body.local_decls.iter().map(|local| instance.instantiate_mir_and_normalize_erasing_regions(
                tcx, env, ty::EarlyBinder::bind(tcx, local.ty)));
            if body.arg_count != 1 || body.basic_blocks.len() != blocks || !tys.eq(types.iter().copied()) {
                return Err(error("wrong normalized projection local types or block count"));
            }
            for (bb, data) in body.basic_blocks.iter_enumerated() {
                let i = bb.index();
                if i + 1 == blocks {
                    if !matches!(data.terminator().kind, TerminatorKind::Return) {
                        return Err(error("projection final block does not return"));
                    }
                    if blocks == 1 {
                        let [stmt] = data.statements.as_slice() else { return Err(error("projection leaf is not a single cast")); };
                        let StatementKind::Assign(pair) = &stmt.kind else { return Err(error("projection leaf is not an assignment")); };
                        let Rvalue::Cast(kind, o, dst) = &pair.1 else { return Err(error("projection leaf is not a cast")); };
                        if !matches!((instance == core, kind), (true, CastKind::Transmute) | (false, CastKind::IntToInt))
                            || *dst != types[0] || !operand(o, 1) || !place(pair.0, 0)
                        {
                            return Err(error("projection leaf changes the intended bit interpretation"));
                        }
                    } else if !data.statements.is_empty() { return Err(error("unexpected effect in projection return")); }
                    continue;
                }
                let TerminatorKind::Call { func, args, destination, target: Some(next), unwind: UnwindAction::Unreachable, .. }
                    = &data.terminator().kind else { return Err(error("projection delegation is not a direct non-unwinding call")); };
                let (callee, source, dest) = if instance == unsigned { (core, 1, 0) }
                    else if i == 0 { (unsigned, 1, 2) } else { (int_signed, 2, 0) };
                let sig = instance.instantiate_mir_and_normalize_erasing_regions(
                    tcx, env, ty::EarlyBinder::bind(tcx, func.ty(body, tcx)));
                let ty::FnDef(def, substs) = *sig.kind() else { return Err(error("projection delegate is not a function item")); };
                let Some(substs) = substs.no_bound_vars() else { return Err(error("projection delegate has bound substitutions")); };
                let called = Instance::try_resolve(tcx, env, def, substs).ok().flatten();
                if !data.statements.is_empty() || called != Some(callee) || next.index() != i + 1
                    || !place(*destination, dest) || !matches!(&**args, [a] if operand(&a.node, source))
                {
                    return Err(error("wrong projection call target, local wiring or extra effects"));
                }
            }
        }
        Ok(())
    }

    fn verify_ir<'a>(
        &self, names: &[Symbol], modules: impl Iterator<Item = &'a forge_ir::Module>,
    ) -> Result<(), forge::Error> {
        use forge_ir::{InstData, Linkage, Type};
        let error = |reason: &str| forge::Error(format!("staged comparator IR: {reason}"));
        let mut actual = FxHashSet::default();
        let mut edges = Vec::new();
        for (&cgu, module) in names.iter().zip(modules) {
            for (id, body) in module.defined_funcs() {
                let decl = module.decls.func(id);
                if let Some((_, owner, linkage, ret)) = self.owners.iter().find(|x| x.0 == decl.name) {
                    if cgu != *owner || decl.linkage != *linkage || !decl.nounwind
                        || !decl.sig.params.iter().map(|arg| arg.ty).eq([Type::I64; 4])
                        || !decl.sig.returns.iter().map(|arg| arg.ty).eq([*ret])
                        || !actual.insert(decl.name.clone())
                    {
                        return Err(error(&format!("wrong provider or wire FnAbi for {}: {:?}", decl.name, decl.sig)));
                    }
                }
                for (_, inst) in body.layout_insts() {
                    if let InstData::Call { callee, .. } = *body.inst(inst) {
                        let target = module.decls.func(callee);
                        if let Some((_, owner, _, ret)) = self.owners.iter().find(|x| x.0 == target.name)
                            && self.owners.iter().any(|x| x.0 == decl.name)
                        {
                            if target.linkage.is_definition() != (*owner == cgu)
                                || (!target.linkage.is_definition() && target.linkage != Linkage::Import)
                                || !target.nounwind
                                || !target.sig.params.iter().map(|arg| arg.ty).eq([Type::I64; 4])
                                || !target.sig.returns.iter().map(|arg| arg.ty).eq([*ret])
                            {
                                return Err(error(&format!("wrong call ABI or linkage {} in {cgu} -> {} in {owner}: {:?} nounwind={} {:?}",
                                    decl.name, target.name, target.linkage, target.nounwind, target.sig)));
                            }
                            edges.push((decl.name.clone(), target.name.clone()));
                        }
                    }
                }
            }
        }
        edges.sort_unstable();
        let mut expected = self.edges.clone();
        expected.sort_unstable();
        if actual.len() != self.owners.len() || edges != expected {
            return Err(error(&format!("unexpected original owner/call-edge set ({} owners, {} edges)", actual.len(), edges.len())));
        }
        Ok(())
    }
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn admit_pinned_probestack(tcx: TyCtxt<'_>, names: &[Symbol], lowered: &mut [ForgeModule], allow: bool)
    -> Result<Option<Symbol>, forge::Error>
{
    use rustc_hir::def_id::LOCAL_CRATE;
    use rustc_middle::mir::{START_BLOCK, TerminatorKind};
    const PROBE: &str = "_RNvCs6aSJSQt6MQz_7___rustc17___rust_probestack";
    const SOURCE: &str = "d5016c10fb04bd6b231fbc06a7a33de3c3a5f04d815b33d891a145b91b9190d3";
    const RUSTC: &str = "a322a2f1367abbe68b13aa67b1db1f7f1925076e9defd09ae510921dccf1e43c";

    let mut candidate = None;
    let mut inventory = Vec::new();
    for (index, (name, unit)) in names.iter().zip(lowered.iter()).enumerate() {
        let cgu = tcx.codegen_unit(*name);
        let mut labels = Vec::new();
        let mut exact = 0;
        for (item, _) in cgu.items_in_deterministic_order(tcx) {
            match item {
                MonoItem::GlobalAsm(_) => labels.push("global_asm".to_owned()),
                MonoItem::Fn(instance) if tcx.codegen_instance_attrs(instance.def).flags.contains(CodegenFnAttrFlags::NAKED) => {
                    let did = instance.def_id();
                    let name = crate::instance_symbol_name(tcx, instance);
                    labels.push(format!("naked:{name}"));
                    if did.is_local() && name == PROBE && tcx.item_name(did).as_str() == "__rust_probestack" {
                        let parent = tcx.parent(did);
                        let expected = tcx.sess.opts.sysroot.path().join(
                            "lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/probestack.rs");
                        let file = tcx.sess.source_map().lookup_source_file(tcx.def_span(did).lo());
                        let actual = file.name.clone().into_local_path().and_then(|p| p.canonicalize().ok());
                        let same_path = expected.canonicalize().ok().is_some_and(|p| actual.as_ref() == Some(&p));
                        let same_source = file.src.as_ref().is_some_and(|src|
                            blake3::hash(src.as_bytes()).to_hex().as_str() == SOURCE);
                        let mir = tcx.instance_mir(instance.def);
                        let literal = matches!(&mir.basic_blocks[START_BLOCK].terminator().kind,
                            TerminatorKind::InlineAsm { template, operands, .. }
                                if operands.is_empty() && !template.is_empty()
                                    && template.iter().all(|piece| matches!(piece, rustc_ast::InlineAsmTemplatePiece::String(_))));
                        if tcx.item_name(parent).as_str() == "probestack"
                            && tcx.parent(parent) == LOCAL_CRATE.as_def_id()
                            && same_path && same_source && literal
                        {
                            exact += 1;
                        }
                    }
                }
                _ => (),
            }
        }
        if labels.is_empty() && unit.asm.is_empty() && unit.asm_syms.is_empty() && unit.assembly_linker.is_none() {
            continue;
        }
        labels.sort();
        for (sym, _) in &unit.asm {
            if !sym.is_empty() { labels.push(format!("asm-wrapper:{sym}")); }
        }
        inventory.push(format!("{name} [{}; asm={} symrefs={}]", labels.join(","),
            unit.asm.len(), unit.asm_syms.len()));
        if exact == 1 && labels.len() == 1 && unit.asm.len() == 1
            && unit.asm[0].0.is_empty() && unit.asm_syms.is_empty() && unit.assembly_linker.is_none()
        {
            candidate = Some((index, *name));
        }
    }
    if inventory.is_empty() && !allow {
        return Ok(None);
    }
    let Some((index, name)) = candidate.filter(|_| allow && inventory.len() == 1) else {
        return Err(forge::Error(format!("compiler-builtins assembly admission refused: expected exactly one opted-in pinned stack probe; found {}", inventory.join("; "))));
    };
    let rustc = std::env::current_exe().map_err(|e| forge::Error(e.to_string()))?;
    let bytes = std::fs::read(&rustc).map_err(|e| forge::Error(e.to_string()))?;
    if blake3::hash(&bytes).to_hex().as_str() != RUSTC {
        return Err(forge::Error("pinned stack probe requires the reviewed Nov 9 musl rustc assembler".into()));
    }
    lowered[index].pinned_probe_assembler = Some(rustc);
    Ok(Some(name))
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audited_builtin_cgus_drained() -> bool {
    matches!(LOWERED.lock().unwrap().as_ref(), Some(LoweredCgus::Audited(cgus)) if cgus.modules.is_empty())
}

/// Audit the exact in-memory modules available for handoff, without regenerating
/// them or mutating the legalizer's compiler-builtins guard.
#[cfg(feature = "backend")]
pub(crate) fn collect_audited_builtin_cgus(tcx: TyCtxt<'_>) -> Result<AuditedBuiltinCgus, forge::Error> {
    let cgus = tcx.collect_and_partition_mono_items(()).codegen_units;
    let mut names: Vec<_> = cgus.iter().map(|cgu| cgu.name()).collect();
    names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let lowered: Vec<_> = names.into_iter().map(|name| (name, codegen_cgu(tcx, name))).collect();
    let modules: Vec<_> = lowered.iter().map(|(_, cgu)| &cgu.module).collect();
    let counts = forge::audit_freestanding_builtin_cgus(&modules)?;
    Ok(AuditedBuiltinCgus { modules: lowered.into_iter().collect(), counts })
}

#[cfg(feature = "backend")]
impl AuditedBuiltinCgus {
    /// An explicit scratch caller may hand off only the successful audit's
    /// owned modules. Not wired here: diagnostic mode must not emit.
    #[allow(dead_code)]
    pub(crate) fn install(self, tcx: TyCtxt<'_>) {
        let mut lowered = LOWERED.lock().unwrap();
        if lowered.is_some() {
            drop(lowered);
            tcx.dcx().fatal("Forge audited CGUs cannot replace previously lowered CGUs");
        }
        *lowered = Some(LoweredCgus::Audited(self));
    }
}

fn take_lowered_cgu(cgu_name: Symbol) -> Result<Option<ForgeModule>, ()> {
    let mut lowered = LOWERED.lock().unwrap();
    match lowered.as_mut() {
        None => Ok(None),
        Some(LoweredCgus::Ahead(modules)) => Ok(modules.remove(&cgu_name)),
        #[cfg(feature = "backend")]
        Some(LoweredCgus::Audited(audit)) => {
            // An unknown or already consumed CGU must never be lowered anew.
            audit.modules.remove(&cgu_name).map(Some).ok_or(())
        }
    }
}

/// Collect every CGU while the TyCtxt is available; exit before native emission
/// whether the graph is auditable or not. The normal compile guard is unchanged.
pub(crate) fn audit_freestanding_builtin_cgus(tcx: TyCtxt<'_>) {
    if !tcx.is_compiler_builtins(rustc_hir::def_id::LOCAL_CRATE) {
        return;
    }
    if !matches!(tcx.sess.target.llvm_target.as_ref(), "x86_64-unknown-none" | "x86_64-unknown-none-elf")
        || tcx.sess.opts.incremental.is_some()
        || tcx.dep_graph.is_fully_enabled()
    {
        tcx.dcx().fatal("Forge builtins graph audit requires non-incremental freestanding x86-64 compiler-builtins");
    }
    #[cfg(feature = "backend")]
    {
        match collect_audited_builtin_cgus(tcx) {
            Ok(AuditedBuiltinCgus { counts: (roots, reachable), .. }) => tcx.dcx().fatal(format!(
                "Forge builtins graph audit: {roots} helper roots and {reachable} reachable IR functions are acyclic; diagnostic only, no artifact emitted"
            )),
            Err(error) => tcx.dcx().fatal(format!("Forge builtins graph audit: {error}; no artifact emitted")),
        }
    }
    #[cfg(not(feature = "backend"))]
    tcx.dcx().fatal("Forge builtins graph audit requires the native backend");
}

/// The crate's whole-program role, computed once.
pub(crate) fn lto_role(tcx: TyCtxt<'_>) -> &'static crate::lto::Role {
    static ROLE: std::sync::OnceLock<crate::lto::Role> = std::sync::OnceLock::new();
    ROLE.get_or_init(|| crate::lto::role(tcx))
}

/// Whether an item rustc gave `Hidden` visibility can only be referenced
/// from this crate: rustc's own `can_be_internalized` (it makes such a
/// function internal itself when one CGU holds all its users). Not the
/// symbols the linker resolves across crates: `#[no_mangle]` and
/// `#[export_name]` items, std-internal symbols (allocator, panic handler),
/// externally implementable items, the entry point (called by the `main`
/// wrapper).
fn crate_private<'tcx>(tcx: TyCtxt<'tcx>, instance: rustc_middle::ty::Instance<'tcx>) -> bool {
    use rustc_middle::ty::{InstanceKind, ShimKind};
    let def_id = match instance.def {
        InstanceKind::Item(def_id) | InstanceKind::Shim(ShimKind::DropGlue(def_id, Some(_))) => def_id,
        // Compiler glue, never exported.
        InstanceKind::Shim(
            ShimKind::VTable(..)
            | ShimKind::Reify(..)
            | ShimKind::FnPtr(..)
            | ShimKind::ClosureOnce { .. }
            | ShimKind::DropGlue(..)
            | ShimKind::Clone(..),
        ) => return true,
        _ => return false,
    };
    let attrs = tcx.codegen_fn_attrs(def_id);
    // `#[no_mangle]` is a flag in rustc 1.100 and a symbol name in newer
    // ones: `contains_extern_indicator` sees it, and `#[export_name]`, in both.
    !(attrs.contains_extern_indicator()
        || attrs.flags.intersects(CodegenFnAttrFlags::USED_COMPILER | CodegenFnAttrFlags::USED_LINKER)
        || !attrs.foreign_item_symbol_aliases.is_empty()
        || attrs.linkage.is_some()
        || tcx.is_entrypoint(def_id))
}

fn opt_level(tcx: TyCtxt<'_>) -> crate::backend::OptLevel {
    if let Ok(v) = std::env::var("FORGE_OPT") {
        return match v.as_str() {
            "0" => crate::backend::OptLevel::O0,
            "1" => crate::backend::OptLevel::O1,
            "2" => crate::backend::OptLevel::O2,
            _ => crate::backend::OptLevel::O3,
        };
    }
    match tcx.sess.opts.optimize {
        OptLevel::No => crate::backend::OptLevel::O0,
        OptLevel::Less => crate::backend::OptLevel::O1,
        OptLevel::More | OptLevel::Size | OptLevel::SizeMin => crate::backend::OptLevel::O2,
        OptLevel::Aggressive => crate::backend::OptLevel::O3,
    }
}

/// `-Copt-level=s` and `z` run the O2 pipeline with the inlining limits
/// of [`crate::backend::InlinePolicy::Size`] and `MinSize`
/// (`FORGE_OPT` set: the level it names, for speed).
fn size_policy(tcx: TyCtxt<'_>) -> crate::backend::InlinePolicy {
    match tcx.sess.opts.optimize {
        _ if std::env::var_os("FORGE_OPT").is_some() => crate::backend::InlinePolicy::Default,
        OptLevel::Size => crate::backend::InlinePolicy::Size,
        OptLevel::SizeMin => crate::backend::InlinePolicy::MinSize,
        _ => crate::backend::InlinePolicy::Default,
    }
}

fn opt_size_of(policy: crate::backend::InlinePolicy) -> crate::backend::ir::OptSize {
    match policy {
        crate::backend::InlinePolicy::Size => crate::backend::ir::OptSize::Size,
        crate::backend::InlinePolicy::MinSize => crate::backend::ir::OptSize::MinSize,
        crate::backend::InlinePolicy::Default | crate::backend::InlinePolicy::ShareCallees => {
            crate::backend::ir::OptSize::None
        }
    }
}

/// Whether identical function bodies may share code: `-Z merge-functions`
/// (the target's setting when not given), off only when it is `disabled`.
fn merge_functions_enabled(tcx: TyCtxt<'_>) -> bool {
    #[cfg(forge_rustc_1_100)]
    let merge = tcx.sess.merge_functions();
    #[cfg(not(forge_rustc_1_100))]
    let merge = tcx.sess.opts.unstable_opts.merge_functions.unwrap_or(tcx.sess.target.merge_functions);
    merge != rustc_target::spec::MergeFunctions::Disabled
}

fn compile_options(tcx: TyCtxt<'_>) -> crate::backend::CompileOptions {
    crate::backend::CompileOptions {
        triple: rustc_codegen_ssa::back::versioned_llvm_target(tcx.sess).into_owned(),
        opt_level: opt_level(tcx),
        verify: cfg!(debug_assertions) || crate::env_flag("FORGE_VERIFY"),
        // rustc already runs one worker per CGU; keep per-module work on this thread.
        threads: 1,
        function_sections: tcx.sess.opts.unstable_opts.function_sections.unwrap_or(tcx.sess.target.function_sections),
        import_redirects: allocator_redirects(tcx),
        private_statics: Vec::new(),
        inline_policy: size_policy(tcx),
        system_alloc: system_alloc(tcx),
        tls: tls_options(tcx),
        static_reloc: tcx.sess.relocation_model() == rustc_target::spec::RelocModel::Static,
        no_unique_section_names: tcx.sess.opts.unstable_opts.no_unique_section_names,
        fold_identical: merge_functions_enabled(tcx),
        pgo: crate::pgo_mode().unwrap_or_default(),
        compiler_builtins: tcx.is_compiler_builtins(rustc_hir::def_id::LOCAL_CRATE),
    }
}

// Isolated experiment: pass a verified typed subset through the actual Forge
// backend without involving rustc's all-CGU publication or archive machinery.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn emit_pinned_quad_probe<'tcx>(
    tcx: TyCtxt<'tcx>, instances: &[rustc_middle::ty::Instance<'tcx>], roots: usize,
) -> Result<Vec<u8>, forge::Error> {
    use crate::backend::ir::Linkage;
    let mut mcx = ModuleCx::new(tcx);
    mcx.reserve_mono_items(instances.len());
    for (&instance, index) in instances.iter().zip(0..) {
        let attrs = tcx.codegen_instance_attrs(instance.def);
        if attrs.flags.contains(CodegenFnAttrFlags::NAKED) || !attrs.foreign_item_symbol_aliases.is_empty() {
            return Err(forge::Error("quad normalize requires ordinary Rust functions".into()));
        }
        let linkage = if index < roots { Linkage::Hidden } else { Linkage::Local };
        mcx.declare_instance_with_attrs(instance, linkage, &attrs);
    }
    for &instance in instances {
        crate::base::codegen_fn(&mut mcx, instance);
    }
    mcx.finalize_constants();
    let imports: Vec<_> = mcx.module.decls.funcs.iter().filter(|f| !f.linkage.is_definition()).collect();
    if !mcx.asm.is_empty() || !mcx.asm_syms.is_empty() {
        return Err(forge::Error("quad scratch emission refuses assembly".into()));
    }
    if crate::pinned_quad_powi_object() {
        use crate::backend::ir::{Signature, Type};
        let sig = Signature::new(&[Type::I128; 2], &[Type::I128]);
        if imports.len() != 2 || imports.iter().any(|f| !matches!(f.name.as_str(), "__multf3" | "__divtf3")
            || f.linkage != Linkage::Import || f.sig != sig || !f.nounwind)
        {
            return Err(forge::Error("quad powi requires only its reviewed native C helper imports".into()));
        }
        verify_pinned_quad_static_data(&mcx.module, "powi", include_str!("quad_powi_data.txt"))?;
    } else if crate::pinned_quad_minmax_object() {
        use crate::backend::ir::{Signature, Type};
        let cmp = Signature::new(&[Type::I128; 2], &[Type::I64]);
        let mul = Signature::new(&[Type::I128; 2], &[Type::I128]);
        if imports.len() != 3 || imports.iter().any(|f| f.linkage != Linkage::Import || !f.nounwind
            || match f.name.as_str() {
                "__lttf2" | "__netf2" => f.sig != cmp,
                "__multf3" => f.sig != mul,
                _ => true,
            })
        {
            return Err(forge::Error("quad min/max requires only its three reviewed native C helper imports".into()));
        }
        verify_pinned_quad_static_data(&mcx.module, "min/max", include_str!("quad_minmax_local_data.txt"))?;
    } else if !imports.is_empty() {
        return Err(forge::Error("quad scratch emission requires local function definitions".into()));
    }
    if crate::pinned_wide_shift_object() {
        verify_pinned_wide_shift_data(&mcx.module)?;
    } else if crate::pinned_quad_div_object() {
        verify_pinned_quad_static_data(&mcx.module, "division", include_str!("quad_div_data.txt"))?;
    } else if let Some(root) = crate::pinned_quad_ceil_floor_object() {
        let data = match root {
            "ceilf128" => include_str!("quad_ceil_status_local_data.txt"),
            "floorf128" => include_str!("quad_floor_status_local_data.txt"),
            _ => unreachable!(),
        };
        verify_pinned_quad_static_data(&mcx.module, "ceil/floor status", data)?;
    } else if crate::pinned_quad_trunc_status_object() {
        verify_pinned_quad_static_data(&mcx.module, "trunc status", include_str!("quad_trunc_status_local_data.txt"))?;
    } else if crate::pinned_quad_add_object() || crate::pinned_quad_mul_object() || crate::pinned_quad_cmp_object() || crate::pinned_quad_fix_object() || crate::pinned_quad_fixti_object() || crate::pinned_quad_floatti_object() || crate::pinned_quad_si_object() {
        verify_pinned_quad_location_data(&mcx.module)?;
    } else if crate::pinned_quad_narrow_object() {
        verify_pinned_quad_narrow_data(&mcx.module, false)?;
    } else if crate::pinned_quad_width_object() {
        // Resolve only a name admitted by the caller's sealed typed manifest.
        let root = std::env::var("FORGE_AUDIT_PINNED_QUAD_WIDTH_INSTANCE")
            .map_err(|_| forge::Error("missing selected width root".into()))?;
        match root.as_str() {
            "__extenddftf2" | "__extendsftf2" | "__extendhftf2" => verify_pinned_quad_narrow_data(&mcx.module, true)?,
            "__trunctfsf2" | "__trunctfhf2" => verify_pinned_quad_narrow_data(&mcx.module, false)?,
            "__floatditf" => verify_pinned_quad_int_to_float_data(&mcx.module, &[(33, 9), (55, 9), (55, 9), (76, 24), (76, 48)])?,
            "__floatunditf" => verify_pinned_quad_int_to_float_data(&mcx.module, &[(33, 9), (55, 9), (55, 9)])?,
            _ => return Err(forge::Error("unknown selected width root".into())),
        }
    } else if !crate::pinned_quad_powi_object() && !crate::pinned_quad_minmax_object() && !mcx.module.decls.datas.is_empty() {
        return Err(forge::Error("quad normalize imported unapproved data".into()));
    }
    let mut opts = compile_options(tcx);
    opts.verify = true;
    let bytes = crate::backend::compile_module(mcx.module, &opts)?;
    if crate::pinned_quad_minmax_object() {
        use object::{Object, ObjectSymbol};
        let file = object::File::parse(&*bytes).map_err(|e| forge::Error(e.to_string()))?;
        let mut roots = Vec::new();
        let mut missing = Vec::new();
        for sym in file.symbols() {
            let name = sym.name().map_err(|e| forge::Error(e.to_string()))?;
            if name.is_empty() { continue; }
            if sym.is_undefined() { missing.push(name); }
            if sym.is_global() && sym.is_definition() { roots.push(name); }
        }
        roots.sort_unstable();
        missing.sort_unstable();
        if roots != ["fmaxf128", "fminf128"] || missing != ["__lttf2", "__multf3", "__netf2"] {
            return Err(forge::Error(format!("quad min/max unexpected roots {roots:?} or imports {missing:?}")));
        }
    }
    if crate::pinned_quad_width_object()
        && let Ok(root) = std::env::var("FORGE_AUDIT_PINNED_QUAD_WIDTH_INSTANCE")
        && matches!(root.as_str(), "__extendhftf2" | "__trunctfhf2")
    {
        use object::{Object, ObjectSymbol};
        let file = object::File::parse(&*bytes).map_err(|e| forge::Error(e.to_string()))?;
        let mut defs = Vec::new();
        for sym in file.symbols() {
            let name = sym.name().map_err(|e| forge::Error(e.to_string()))?;
            if name.is_empty() { continue; }
            if sym.is_undefined() {
                return Err(forge::Error(format!("half/quad object has unresolved symbol {name}")));
            }
            if sym.is_definition() && sym.is_global() { defs.push(name); }
        }
        if defs != [root.as_str()] {
            return Err(forge::Error(format!("half/quad object must define exactly {root}; got {defs:?}")));
        }
    }
    if crate::pinned_quad_sign_object() || crate::pinned_quad_mul_object() || crate::pinned_quad_cmp_object() || crate::pinned_quad_fix_object() || crate::pinned_quad_fixti_object() || crate::pinned_quad_floatti_object() || crate::pinned_quad_si_object() || crate::pinned_quad_trunc_status_object() || crate::pinned_quad_ceil_floor_object().is_some() {
        use object::{Object, ObjectSymbol};
        let file = object::File::parse(&*bytes).map_err(|e| forge::Error(e.to_string()))?;
        let mut roots = Vec::new();
        let mut missing = Vec::new();
        for sym in file.symbols() {
            let name = sym.name().map_err(|e| forge::Error(e.to_string()))?;
            if name.is_empty() { continue; }
            if sym.is_undefined() { missing.push(name); }
            if sym.is_global() && sym.is_definition() { roots.push(name); }
        }
        roots.sort_unstable();
        let mut trunc_roots = Vec::new();
        if crate::pinned_quad_trunc_status_object() || crate::pinned_quad_ceil_floor_object().is_some() {
            trunc_roots.extend(instances[..2].iter().map(|&instance| crate::instance_symbol_name(tcx, instance)));
            trunc_roots.sort_unstable();
        }
        let expected: &[&str] = if crate::pinned_quad_sign_object() { &["copysignf128", "fabsf128"] }
            else if crate::pinned_quad_trunc_status_object() || crate::pinned_quad_ceil_floor_object().is_some() { &trunc_roots }
            else if crate::pinned_quad_si_object() { &crate::PINNED_QUAD_SI_ROOTS }
            else if crate::pinned_quad_floatti_object() { &crate::PINNED_QUAD_FLOATTI_ROOTS }
            else if crate::pinned_quad_fixti_object() { &crate::PINNED_QUAD_FIXTI_ROOTS }
            else if crate::pinned_quad_fix_object() { &crate::PINNED_QUAD_FIX_ROOTS }
            else if crate::pinned_quad_cmp_object() { &crate::PINNED_QUAD_CMP_ROOTS }
            else { &["__multf3"] };
        if roots != expected || !missing.is_empty() {
            return Err(forge::Error(format!("quad scalar native object has roots {roots:?} and unresolved symbols {missing:?}")));
        }
    }
    Ok(bytes)
}

/// Exact integer widening roots have only const caller locations into conv.rs.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn verify_pinned_quad_int_to_float_data(
    module: &crate::backend::ir::Module, expected: &[(u32, u32)],
) -> Result<(), forge::Error> {
    use crate::backend::ir::{DataKind, Linkage, Symbol};
    const PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/conv.rs\0";
    let refuse = || forge::Error("quad integer widening: unexpected caller location payload or relocation".into());
    let datas = &module.decls.datas;
    if datas.len() != expected.len() + 1 || !module.decls.data_aliases.is_empty() {
        return Err(refuse());
    }
    let path = datas.iter().position(|d| d.bytes == PATH).ok_or_else(refuse)?;
    let mut locations = Vec::new();
    for (index, data) in datas.iter().enumerate() {
        if data.linkage != Linkage::Local || data.kind != DataKind::ReadOnly
            || data.used || data.compiler_used || data.section.is_some()
        {
            return Err(refuse());
        }
        if index == path {
            if data.align != 1 || !data.relocs.is_empty() {
                return Err(refuse());
            }
            continue;
        }
        let [reloc] = data.relocs.as_slice() else { return Err(refuse()); };
        if data.align != 8 || data.bytes.len() != 24 || reloc.offset != 0 || reloc.addend != 0
            || !matches!(reloc.target, Symbol::Data(id) if id.index() == path)
            || data.bytes[..8] != [0; 8]
            || u64::from_le_bytes(data.bytes[8..16].try_into().unwrap()) != (PATH.len() - 1) as u64
        {
            return Err(refuse());
        }
        locations.push((u32::from_le_bytes(data.bytes[16..20].try_into().unwrap()),
            u32::from_le_bytes(data.bytes[20..24].try_into().unwrap())));
    }
    locations.sort_unstable();
    if locations != expected { return Err(refuse()); }
    Ok(())
}

/// Narrowing-only relocatable payload, cross-checked against data reached
/// from the exact LLVM root. Rust CTFE preserves one duplicate source span
/// at 23:22 that the LLVM object merges; require that bounded multiplicity.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn verify_pinned_quad_narrow_data(module: &crate::backend::ir::Module, widen: bool) -> Result<(), forge::Error> {
    use crate::backend::ir::{DataKind, Linkage, Symbol};

    const PATHS: [&[u8]; 2] = [
        b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/trunc.rs\0",
        b"/work/tc09/lib/rustlib/src/rust/library/core/src/num/mod.rs\0",
    ];
    const MESSAGE: &[u8] = b"unsafe precondition(s) violated: u128::unchecked_shr cannot overflow\n\nThis indicates a bug in the program. This Undefined Behavior check is optional, and cannot be relied on for safety.";
    const LOCATIONS: [(u32, u32); 32] = [
        (22,24),(23,22),(23,22),(24,19),(25,20),(26,24),(34,72),(35,81),(36,29),(37,28),
        (39,20),(40,24),(52,22),(54,73),(55,19),(61,13),(64,13),(71,47),(72,22),(74,38),
        (74,94),(78,47),(79,22),(84,26),(84,49),(93,29),(98,52),(99,26),(99,84),(103,17),
        (107,17),(113,70),
    ];
    const EXTEND_PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/extend.rs\0";
    const EXTEND_MESSAGE: &[u8] = b"unsafe precondition(s) violated: u128::unchecked_shl cannot overflow\n\nThis indicates a bug in the program. This Undefined Behavior check is optional, and cannot be relied on for safety.";
    const EXTEND_LOCATIONS: [(u32, u32); 11] = [
        (22,24),(24,24),(41,37),(42,47),(44,9),(50,51),(51,59),(52,47),(61,37),(62,61),(67,61),
    ];
    let expected_paths = if widen { [EXTEND_PATH, PATHS[1]] } else { PATHS };
    let expected_locs: &[(u32, u32)] = if widen { &EXTEND_LOCATIONS } else { &LOCATIONS };
    let expected_literal = if widen { EXTEND_MESSAGE } else { MESSAGE };
    let refuse = |s: &str| forge::Error(format!("quad narrow caller/diagnostic data: {s}"));
    let datas = &module.decls.datas;
    if datas.len() != expected_locs.len() + 4 || !module.decls.data_aliases.is_empty() {
        return Err(refuse("expected exactly two paths, the precondition literal and all location records"));
    }
    let mut kinds = std::collections::BTreeSet::new();
    let mut locations = [Vec::new(), Vec::new()];
    for data in datas {
        if data.linkage != Linkage::Local || data.kind != DataKind::ReadOnly
            || data.used || data.compiler_used || data.section.is_some()
        {
            return Err(refuse("non-local, retained or writable data"));
        }
        if data.relocs.is_empty() {
            let classes = [expected_paths[0], expected_paths[1], expected_literal];
            let class = classes.iter().position(|&expected| data.bytes == expected)
                .ok_or_else(|| refuse("unreviewed flat literal"))?;
            if data.align != 1 || !kinds.insert(class) {
                return Err(refuse("flat literal has changed alignment or multiplicity"));
            }
            continue;
        }
        let [r] = data.relocs.as_slice() else { return Err(refuse("location needs one relocation")); };
        let Symbol::Data(target) = r.target else { return Err(refuse("location needs a path target")); };
        let target = datas.get(target.index()).ok_or_else(|| refuse("missing path target"))?;
        let path = expected_paths.iter().position(|&expected| target.bytes == expected)
            .ok_or_else(|| refuse("unreviewed path"))?;
        if data.align != 8 || data.bytes.len() != 24 || r.offset != 0 || r.addend != 0
            || data.bytes[..8] != [0; 8]
            || u64::from_le_bytes(data.bytes[8..16].try_into().unwrap()) != (expected_paths[path].len() - 1) as u64
        {
            return Err(refuse("location layout, path length or relocation changed"));
        }
        locations[path].push((u32::from_le_bytes(data.bytes[16..20].try_into().unwrap()),
            u32::from_le_bytes(data.bytes[20..24].try_into().unwrap())));
    }
    locations[0].sort_unstable();
    if kinds.len() != 3 || locations[0] != expected_locs || locations[1] != [(1363, 5)] {
        return Err(refuse("source location identity differs from pinned reference"));
    }
    Ok(())
}

// Each vertex is hashed by contents, alignment and its pointer topology,
// not by allocation IDs. Keep duplicates: locally owning the same path at
// distinct sites is relevant to the exact scratch emission.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn verify_pinned_quad_static_data(module: &crate::backend::ir::Module, role: &str, expected: &str) -> Result<(), forge::Error> {
    use crate::backend::ir::{DataKind, Linkage, Symbol};
    let error = |s: &str| forge::Error(format!("quad {role} data: {s}"));
    let decls = &module.decls;
    let datas = &decls.datas;
    if datas.len() > 256 || !decls.data_aliases.is_empty() {
        return Err(error("unreviewed aliases or data count"));
    }
    let mut rows = Vec::new();
    for data in datas {
        if data.linkage != Linkage::Local || data.kind != DataKind::ReadOnly
            || data.used || data.compiler_used || data.section.is_some()
            || data.bytes.len() > 4096 || data.relocs.len() > 8
        {
            return Err(error("non-local, retained, mutable or unexpectedly large data"));
        }
        let mut fields = Vec::new();
        for r in &data.relocs {
            let Symbol::Data(target) = r.target else { return Err(error("non-data pointer")); };
            let dest = datas.get(target.index()).ok_or_else(|| error("invalid pointer owner"))?;
            if !dest.relocs.is_empty() || r.addend != 0 || data.align != 8 || r.offset != 0
                || data.bytes.get(r.offset as usize..r.offset as usize+8) != Some(&[0; 8])
            {
                return Err(error("pointer target must be flat, aligned at a zeroed slot, and have no addend"));
            }
            fields.push(format!("{}:{}:{}:{}", r.offset, dest.align, dest.bytes.len(), blake3::hash(&dest.bytes)));
        }
        fields.sort();
        let pointers = if fields.is_empty() { "-".to_owned() } else { fields.join(";") };
        rows.push(format!("{}\t{}\t{}\t{pointers}", data.align, data.bytes.len(), blake3::hash(&data.bytes)));
    }
    rows.sort();
    let expected = expected.lines().collect::<Vec<_>>();
    if !rows.iter().map(String::as_str).eq(expected) {
        for row in rows { eprintln!("QDD_ROW\t{row}"); }
        return Err(error("data differs from exact reviewed ownership manifest"));
    }
    Ok(())
}

// Match source-owned native data by contents and relocations, never allocation IDs.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn verify_pinned_wide_shift_data(module: &crate::backend::ir::Module) -> Result<(), forge::Error> {
    use crate::backend::ir::{DataKind, Linkage, Symbol};
    const MESSAGE: &[u8] = b"attempt to shift right with overflow";
    const FMT: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/core/src/fmt/mod.rs\0";
    const BIG: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/math/../../../libm/src/math/support/big.rs\0";
    let error = |msg: &str| forge::Error(format!("wide shift caller data: {msg}"));
    let decls = &module.decls;
    let datas = &decls.datas;
    if datas.len() != 10 || !decls.data_aliases.is_empty() {
        return Err(error("expected only the message, two source paths, and seven locations"));
    }
    let flat = |bytes: &[u8]| datas.iter().position(|d| d.bytes == bytes)
        .ok_or_else(|| error("missing exact message or source path"));
    let message = flat(MESSAGE)?;
    let fmt = flat(FMT)?;
    let big = flat(BIG)?;
    let mut locations = [0_u8; 2];
    for (i, data) in datas.iter().enumerate() {
        if data.linkage != Linkage::Local || data.kind != DataKind::ReadOnly
            || data.used || data.compiler_used || data.section.is_some()
        {
            return Err(error("non-local, retained, or mutable data"));
        }
        if [message, fmt, big].contains(&i) {
            if data.align != 1 || !data.relocs.is_empty() {
                return Err(error("message and paths must be flat align-1 strings"));
            }
            continue;
        }
        let [r] = data.relocs.as_slice() else { return Err(error("location must have exactly one pointer")); };
        let (n, len, line, col) = match r.target {
            Symbol::Data(d) if d.index() == big => (0, BIG.len() - 1, 189_u32, 1_u32),
            Symbol::Data(d) if d.index() == fmt => (1, FMT.len() - 1, 820_u32, 38_u32),
            _ => return Err(error("unreviewed source path or pointer owner")),
        };
        if data.align != 8 || r.offset != 0 || r.addend != 0 || data.bytes.len() != 24
            || data.bytes[..8] != [0; 8] || data.bytes[8..16] != (len as u64).to_le_bytes()
            || data.bytes[16..20] != line.to_le_bytes() || data.bytes[20..24] != col.to_le_bytes()
        {
            return Err(error("unreviewed source location bytes or relocation"));
        }
        locations[n] += 1;
    }
    if locations != [6, 1] { return Err(error("changed exact source-location multiplicity")); }
    Ok(())
}

/// Cross-check typed caller-location data against the exact LLVM source-path,
/// location payload and in-object relocation topology. Do not trust allocation
/// IDs or allow arbitrary readonly data when enabling the whole quad fixture.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn verify_pinned_quad_location_data(module: &crate::backend::ir::Module) -> Result<(), forge::Error> {
    use crate::backend::ir::{DataKind, Linkage, Symbol};
    const ADD_PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/add.rs\0";
    const ADD_LOCATIONS: [(u32, u32); 32] = [
        (14,32),(21,20),(24,21),(33,35),(33,79),(83,31),(83,77),(84,31),(84,77),(109,21),
        (110,21),(114,53),(118,17),(118,34),(120,29),(120,47),(134,28),(136,19),(137,13),
        (142,9),(146,28),(148,29),(161,38),(163,13),(163,31),(165,25),(165,43),(174,22),
        (177,15),(177,26),(183,9),(186,9),
    ];
    // Independently read back from the reference archive's .05 data
    // contributions retained by the exact LLVM-only Mul reference link.
    const MUL_PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/mul.rs\0";
    const MUL_LOCATIONS: [(u32, u32); 24] = [
        (23,20),(26,21),(33,22),(33,65),(34,22),(34,65),(42,59),(43,63),
        (115,20),(118,42),(119,42),(129,24),(129,46),(130,9),(145,74),(154,22),
        (156,13),(156,48),(156,89),(157,9),(161,25),(161,42),(171,9),(175,9),
    ];
    // Exact records retained by the separate LLVM comparison-cohort link.
    const CMP_PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/cmp.rs\0";
    const CMP_LOCATIONS: [(u32, u32); 2] = [(76,20),(125,20)];
    // Two paths retained by the pinned reference link, not discovered from Forge output.
    const CONV_PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/conv.rs\0";
    const INT_PATH: &[u8] = b"/work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/math/../../../libm/src/math/support/int_traits.rs\0";
    type Locations = &'static [(u32, u32)];
    let groups: &[(&[u8], Locations)] = if crate::pinned_quad_si_object() {
        // The 32-bit probe retains the 403:13 dead wider-destination
        // narrowing arm in addition to the pinned LLVM location union.
        &[(CONV_PATH, &[(33,9),(76,24),(76,48),(368,42),(400,23),(403,13),
                        (405,42),(409,30),(412,33),(412,48),(414,24)]),
          (INT_PATH, &[(301,1)])]
    } else if crate::pinned_quad_floatti_object() {
        // Seven exact locations from the separately linked pinned LLVM map.
        &[(CONV_PATH, &[(33,9),(43,19),(43,36),(46,9),(55,9),(76,24),(76,48)])]
    } else if crate::pinned_quad_fixti_object() {
        // Here 128 >= 128 and the wider-destination arm is the live path.
        // The retained 405:42 location belongs to the other generic arm.
        &[(CONV_PATH, &[(368,42),(400,23),(403,13),(405,42),(409,30),(412,33),(412,48),(414,24)]),
          (INT_PATH, &[(303,1)])]
    } else if crate::pinned_quad_fix_object() {
        // The exact instantiated MIR also retains caller locations from the
        // dead wider-destination arm at 403:13 (64 < 128). LLVM drops them.
        &[(CONV_PATH, &[(368,42),(400,23),(403,13),(405,42),(409,30),(412,33),(412,48),(414,24)]),
          (INT_PATH, &[(302,1)])]
    } else if crate::pinned_quad_cmp_object() {
        &[(CMP_PATH, &CMP_LOCATIONS)]
    } else if crate::pinned_quad_mul_object() {
        &[(MUL_PATH, &MUL_LOCATIONS)]
    } else {
        &[(ADD_PATH, &ADD_LOCATIONS)]
    };
    let error = |s: &str| forge::Error(format!("quad scratch caller locations: {s}"));
    let datas = &module.decls.datas;
    let expected: std::collections::BTreeMap<_, _> = groups.iter().enumerate().flat_map(|(i, (_, loc))|
        loc.iter().map(move |&(line,col)| {
            let count = if crate::pinned_quad_floatti_object() {
                match (line, col) {
                    (43,19) | (55,9) => 2,
                    _ => 1,
                }
            } else if crate::pinned_quad_fix_object() || crate::pinned_quad_fixti_object() || crate::pinned_quad_si_object() {
                let short_widening = crate::pinned_quad_si_object()
                    && matches!((i, line, col), (0,33,9) | (0,76,24) | (0,76,48));
                if short_widening { return ((i, line, col), 1); }
                match (i, line, col) {
                    (0, 368, 42) => 1,
                    (0, 400, 23) | (0, 403, 13) => 4,
                    _ => 2,
                }
            } else { 1 };
            ((i, line, col), count)
        })).collect();
    if datas.len() != expected.values().sum::<usize>() + groups.len() || !module.decls.data_aliases.is_empty() {
        return Err(error(&format!("expected exactly the pinned paths and caller-location multiplicities (got {} allocations, expected {})",
            datas.len(), expected.values().sum::<usize>() + groups.len())));
    }
    let paths = groups.iter().map(|(bytes, _)| datas.iter().position(|d| d.bytes == *bytes)
        .ok_or_else(|| error("missing exact path"))).collect::<Result<Vec<_>, _>>()?;
    let mut locations = std::collections::BTreeMap::new();
    for (i, data) in datas.iter().enumerate() {
        if data.linkage != Linkage::Local || data.kind != DataKind::ReadOnly
            || data.used || data.compiler_used || data.section.is_some()
        {
            return Err(error("non-local, retained, or writable data"));
        }
        if paths.contains(&i) {
            if data.align != 1 || !data.relocs.is_empty() {
                return Err(error("path no longer a flat align-1 byte string"));
            }
            continue;
        }
        let [r] = data.relocs.as_slice() else { return Err(error("location must have exactly one pointer")); };
        let path = match r.target {
            Symbol::Data(d) => paths.iter().position(|&path| path == d.index()),
            _ => None,
        }.ok_or_else(|| error("location does not point to a pinned path"))?;
        if data.align != 8 || data.bytes.len() != 24 || r.offset != 0 || r.addend != 0
            || data.bytes[..8] != [0; 8]
            || u64::from_le_bytes(data.bytes[8..16].try_into().unwrap()) != (groups[path].0.len() - 1) as u64
        {
            return Err(error("location layout, path length or relocation changed"));
        }
        let line = u32::from_le_bytes(data.bytes[16..20].try_into().unwrap());
        let col = u32::from_le_bytes(data.bytes[20..24].try_into().unwrap());
        *locations.entry((path, line, col)).or_insert(0) += 1;
    }
    if locations != expected {
        return Err(error(&format!("caller-location inventory differs from pinned source and reference: {locations:?}")));
    }
    Ok(())
}

/// Thread-local models of this output, from rustc's PIE level and `dso_local` rules (`codegen_llvm` context.rs, mono_item.rs).
fn tls_options(tcx: TyCtxt<'_>) -> crate::backend::TlsOptions {
    use rustc_target::spec::{RelocModel, TlsModel as R};
    use crate::backend::TlsModel;
    let all_exe = tcx.crate_types().iter().all(|&t| t == crate::CrateType::Executable);
    let reloc = tcx.sess.relocation_model();
    let model = match tcx.sess.tls_model() {
        R::GeneralDynamic | R::Emulated => TlsModel::GeneralDynamic,
        R::LocalDynamic => TlsModel::LocalDynamic,
        R::InitialExec => TlsModel::InitialExec,
        R::LocalExec => TlsModel::LocalExec,
    };
    crate::backend::TlsOptions { shared: reloc == RelocModel::Pic && !all_exe, local_definitions: all_exe || reloc == RelocModel::Pie, model }
}

/// Does std's `System` allocator end in `malloc`/`free`/`realloc` for
/// alignments up to 16 on this target (`library/std/src/sys/alloc/unix.rs`)?
/// Only enabled where it is tested: 64-bit Apple targets, whose `malloc`
/// aligns every block to 16 bytes (`malloc(3)`), whatever its size.
pub(crate) fn system_malloc_fast_path(tcx: TyCtxt<'_>) -> bool {
    let t = &tcx.sess.target;
    t.is_like_darwin && t.pointer_width == 64 && !crate::env_flag("FORGE_NO_ALLOC_FAST_PATH")
}

/// Use the process heap only for the ordinary allocator supplied by std
/// when this crate generates the allocator shim itself.
pub(crate) fn windows_heap_shim(tcx: TyCtxt<'_>) -> bool {
    crate::is_win64(&tcx.sess.target)
        && tcx.crate_types() == [crate::CrateType::Executable]
        && rustc_codegen_ssa::base::allocator_kind_for_codegen(tcx)
            == Some(rustc_ast::expand::allocator::AllocatorKind::Default)
        && tcx.crates(()).iter().any(|&c| tcx.crate_name(c) == rustc_span::sym::std)
        && !crate::env_flag("FORGE_NO_ALLOC_FAST_PATH")
}

/// The names of `__rust_alloc`, `__rust_dealloc` and `__rust_realloc` when
/// they end in std's `System` allocator (see `allocator_redirects`) and
/// that has a `malloc` fast path: it is then called directly, as LTO
/// inlines `__rdl_alloc` into its callers.
fn system_alloc(tcx: TyCtxt<'_>) -> Option<crate::backend::SystemAlloc> {
    use rustc_ast::expand::allocator::global_fn_name;
    use rustc_span::sym;
    use rustc_symbol_mangling::mangle_internal_symbol;
    // On glibc/musl targets preserve std's size >= alignment test, including
    // when a different malloc is interposed. An alignment of one always
    // passes because the allocation contract requires nonzero size.
    let malloc_align = if system_malloc_fast_path(tcx) {
        16
    } else if matches!(
        tcx.sess.target.llvm_target.as_ref(),
        "aarch64-unknown-linux-gnu"
            | "x86_64-unknown-linux-gnu"
            | "aarch64-unknown-linux-musl"
            | "x86_64-unknown-linux-musl"
    )
        && !crate::env_flag("FORGE_NO_ALLOC_FAST_PATH")
        && tcx.crates(()).iter().any(|&c| tcx.crate_name(c) == sym::std)
    {
        1
    } else {
        return None;
    };
    if allocator_redirects(tcx).is_empty() {
        return None;
    }
    Some(crate::backend::SystemAlloc {
        names: [sym::alloc, sym::dealloc, sym::realloc].map(|m| mangle_internal_symbol(tcx, &global_fn_name(m))),
        malloc_align,
    })
}

/// With the default allocator, the shim this crate is linked with defines
/// `__rust_alloc` and friends as jumps to std's `__rdl_alloc`...: the
/// crate's own calls go there directly (what LTO makes of the shim), one
/// taken branch less per allocation and per free. Only known where this
/// crate actually generates the shim (a statically linked executable);
/// libraries and executables linking a dynamic crate such as `libstd.so`
/// keep calling `__rust_alloc` and friends exported by the dylib.
fn allocator_redirects(tcx: TyCtxt<'_>) -> Vec<(String, String)> {
    use rustc_ast::expand::allocator::{ALLOCATOR_METHODS, AllocatorKind, default_fn_name, global_fn_name};
    use rustc_symbol_mangling::mangle_internal_symbol;
    if crate::env_flag("FORGE_NO_ALLOC_REDIRECT") || windows_heap_shim(tcx)
        || rustc_codegen_ssa::base::allocator_kind_for_codegen(tcx) != Some(AllocatorKind::Default)
        || tcx.crate_types().iter().any(|t| *t != crate::CrateType::Executable)
    {
        return Vec::new();
    }
    ALLOCATOR_METHODS
        .iter()
        .map(|m| (mangle_internal_symbol(tcx, &global_fn_name(m.name)), mangle_internal_symbol(tcx, &default_fn_name(m.name))))
        .collect()
}

pub(crate) fn linkage_for(linkage: RLinkage, visibility: Visibility, is_compiler_builtins: bool) -> crate::backend::ir::Linkage {
    use crate::backend::ir::Linkage;
    match (linkage, visibility) {
        (RLinkage::External, Visibility::Default) if is_compiler_builtins => Linkage::Hidden,
        (RLinkage::External, Visibility::Default | Visibility::Protected) => Linkage::Export,
        (RLinkage::External, Visibility::Hidden) => Linkage::Hidden,
        (RLinkage::Internal, _) => Linkage::Local,
        (RLinkage::WeakAny | RLinkage::WeakODR | RLinkage::LinkOnceAny | RLinkage::LinkOnceODR, Visibility::Hidden) => {
            Linkage::Hidden
        }
        (RLinkage::WeakAny | RLinkage::WeakODR | RLinkage::LinkOnceAny | RLinkage::LinkOnceODR, _) => Linkage::Weak,
        (l, v) => panic!("unsupported linkage {l:?} / visibility {v:?}"),
    }
}

/// Keep each ordinary assembly-bearing CGU a single native selection unit on
/// the experimental freestanding x86-64 ELF target, as in rustc/LLVM.
fn colocate_freestanding_x86_asm(triple: &str) -> bool {
    matches!(triple, "x86_64-unknown-none" | "x86_64-unknown-none-elf")
}

// Diagnostic only: retain the original owners/linkage of the selected
// definitions, but do not lower unrelated items or hand anything to rustc's
// archive pipeline. In particular the .00 shared helpers remain imports.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_div_ir<'tcx>(
    tcx: TyCtxt<'tcx>,
    div: [rustc_middle::ty::Instance<'tcx>; 3],
    helpers: [rustc_middle::ty::Instance<'tcx>; 4],
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    let err = |reason: &str| forge::Error(format!("Div original IR: {reason}"));
    let names = div.map(|i| crate::instance_symbol_name(tcx, i).to_string());
    let helper_names = helpers.map(|i| crate::instance_symbol_name(tcx, i).to_string());
    let baseline = ModuleCx::new(tcx);
    let helper_sigs = helpers.map(|i| crate::abi::sig_from_fn_abi(tcx, baseline.fn_abi(i)));
    let cgus = tcx.collect_and_partition_mono_items(()).codegen_units;
    let stem = "compiler_builtins.194c668b7234616b-cgu.";
    let specs = [
        (div[0], 6, RLinkage::WeakAny, Visibility::Default),
        (div[1], 14, RLinkage::External, Visibility::Hidden),
        (div[2], 14, RLinkage::Internal, Visibility::Default),
        (helpers[0], 0, RLinkage::External, Visibility::Default),
        (helpers[1], 0, RLinkage::External, Visibility::Default),
        (helpers[2], 14, RLinkage::Internal, Visibility::Default),
        (helpers[3], 0, RLinkage::External, Visibility::Default),
    ];
    for (instance, group, linkage, visibility) in specs {
        let mut n = 0;
        for cgu in cgus {
            if let Some(data) = cgu.items().get(&MonoItem::Fn(instance)) {
                n += 1;
                let attrs = tcx.codegen_instance_attrs(instance.def);
                if cgu.name().as_str() != format!("{stem}{group:02}") || data.linkage != linkage
                    || data.visibility != visibility || attrs.flags.contains(CodegenFnAttrFlags::NAKED)
                    || !attrs.foreign_item_symbol_aliases.is_empty()
                { return Err(err("invalid original ownership attributes")); }
            }
        }
        if n != 1 { return Err(err("missing or duplicate original item")); }
    }
    let mut staged = Vec::new();
    let mut wire = [[0u8; 3]; 3];
    let mut calls = [[0u8; 4]; 4];
    for (group, items, projection) in [
        (6, &[(div[0], Linkage::Weak)][..], 0),
        (14, &[(div[1], Linkage::Hidden), (div[2], Linkage::Local), (helpers[2], Linkage::Local)][..], 0x1fff),
    ] {
        let mut cx = ModuleCx::new(tcx);
        cx.quad_div_stage.extend(div);
        for &(item, linkage) in items {
            cx.declare_instance(item, linkage);
        }
        for &(item, _) in items {
            crate::base::codegen_fn(&mut cx, item);
        }
        cx.finalize_constants();
        if cx.quad_div_projected_sites != projection || !cx.asm.is_empty() || !cx.asm_syms.is_empty() {
            return Err(err("wrong bit projection count or unexpected assembly"));
        }
        forge_ir::verify::verify_module(&cx.module).map_err(|e| err(&format!("{e}")))?;
        let valid_wire = |decl: &forge_ir::FuncDecl| {
            decl.nounwind && decl.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
                && decl.sig.returns.iter().map(|a| a.ty).eq([Type::I64; 2])
        };
        for (id, body) in cx.module.defined_funcs() {
            let def = cx.module.decls.func(id);
            let source = if let Some(i) = names.iter().position(|x| x == &def.name) {
                if def.linkage != [Linkage::Weak, Linkage::Hidden, Linkage::Local][i] || !valid_wire(def) {
                    return Err(err(&format!("wrong selected Div definition: {:?}", def.sig)));
                }
                i
            } else if def.name == helper_names[2] && def.sig == helper_sigs[2] && def.linkage == Linkage::Local {
                3
            } else { return Err(err("unreviewed diagnostic definition")); };
            for (_, inst) in body.layout_insts() {
                let InstData::Call { callee, .. } = *body.inst(inst) else { continue };
                let dest = cx.module.decls.func(callee);
                if let Some(i) = names.iter().position(|x| x == &dest.name) {
                    let linkage = if group == 6 { Linkage::Import } else { Linkage::Local };
                    if source >= 3 || dest.linkage != linkage || !valid_wire(dest) {
                        return Err(err("wrong selected Div call ABI or linkage"));
                    }
                    wire[source][i] += 1;
                }
                if let Some(i) = helper_names.iter().position(|x| x == &dest.name) {
                    let linkage = if i == 2 { Linkage::Local } else { Linkage::Import };
                    if dest.linkage != linkage || dest.sig != helper_sigs[i] {
                        return Err(err(&format!("integer helper ABI changed: {}", dest.name)));
                    }
                    calls[source][i] += 1;
                }
            }
        }
        eprintln!("QDI_IR_CGU	{group}	{}	{projection:#06x}", cx.module.defined_funcs().count());
        if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE") {
            staged.push((group, cx.module));
        }
    }
    if wire != [[0, 1, 0], [0, 0, 1], [0, 0, 0]] {
        return Err(err(&format!("wrong wire edges: {wire:?}")));
    }
    if calls != [[0, 0, 0, 0], [0, 0, 0, 0], [2, 1, 1, 0], [0, 2, 0, 1]] {
        return Err(err(&format!("wrong integer helper edges: {calls:?}")));
    }
    let census = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS");
    let mut owners = std::collections::BTreeMap::new();
    if census {
        for unit in cgus {
            for (item, attrs) in unit.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(instance) = item else { continue };
                let symbol = crate::instance_symbol_name(tcx, instance).to_string();
                owners.entry(symbol).or_insert_with(Vec::new).push((
                    unit.name(), attrs.linkage, attrs.visibility, crate::base::quad_instance_hash(tcx, instance),
                ));
            }
        }
    }
    for (group, module) in staged {
        use object::{Object, ObjectKind, ObjectSection, ObjectSymbol, RelocationTarget};
        let mut options = compile_options(tcx);
        options.verify = true;
        let bytes = crate::backend::compile_module(module, &options)
            .map_err(|e| err(&format!("native .{group:02}: {e}")))?;
        let obj = object::File::parse(&*bytes).map_err(|e| err(&format!("{e}")))?;
        if obj.kind() != ObjectKind::Relocatable || obj.architecture() != object::Architecture::X86_64
            || obj.format() != object::BinaryFormat::Elf
        { return Err(err("wrong native object format")); }
        for sym in obj.symbols() {
            let name = sym.name().map_err(|e| err(&format!("{e}")))?;
            if name.is_empty() { continue; }
            if census && sym.is_undefined() {
                let found = owners.get(name).map(Vec::as_slice).unwrap_or(&[]);
                eprintln!("QDI_PROVIDER_COUNT\t{group}\t{name}\t{}", found.len());
                for (owner, linkage, visibility, hash) in found {
                    eprintln!("QDI_PROVIDER\t{group}\t{name}\t{owner}\t{linkage:?}\t{visibility:?}\t{hash:?}");
                }
            }
            if sym.is_undefined() || ((names.iter().any(|n| n == name) || helper_names.iter().any(|n| n == name)) && sym.is_definition())
            {
                eprintln!("QDI_NATIVE_SYMBOL\t{group}\t{name}\t{:?}\t{}\t{}",
                    sym.scope(), sym.is_weak(), sym.is_undefined());
            }
        }
        for section in obj.sections().filter(|s| s.kind() == object::SectionKind::Text) {
            for (_, rel) in section.relocations() {
                let RelocationTarget::Symbol(id) = rel.target() else { continue; };
                let target = obj.symbol_by_index(id).map_err(|e| err(&format!("{e}")))?;
                let name = target.name().map_err(|e| err(&format!("{e}")))?;
                if names.iter().any(|n| n == name) || helper_names.iter().any(|n| n == name) {
                    eprintln!("QDI_NATIVE_RELOC\t{group}\t{name}\t{:?}", rel.kind());
                }
            }
        }
        eprintln!("QDI_NATIVE_OBJ\t{group}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    }
    Ok(())
}


// Compile only actual ELF import providers already present in the sealed Div
// manifest. Keep identical local symbols in their original units. This is a
// bounded diagnostic, not rustc's object or archive publication path.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_div_closure<'tcx>(
    tcx: TyCtxt<'tcx>,
    div: [rustc_middle::ty::Instance<'tcx>; 3],
    next: rustc_middle::ty::Instance<'tcx>,
) -> Result<(), forge::Error> {
    use object::{Object, ObjectSymbol};
    use rustc_middle::ty::{self, Instance};
    use std::collections::{BTreeMap, BTreeSet};
    type Item<'a> = (Instance<'a>, RLinkage, Visibility);
    let error = |message: &str| forge::Error(format!("Div native closure: {message}"));
    let cgus = tcx.collect_and_partition_mono_items(()).codegen_units;
    let mut original: BTreeMap<String, Vec<(String, Item<'tcx>)>> = BTreeMap::new();
    for unit in cgus {
        for (item, attrs) in unit.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(instance) = item else { continue };
            let symbol = crate::instance_symbol_name(tcx, instance).to_string();
            original.entry(symbol).or_default().push((
                unit.name().as_str().to_owned(), (instance, attrs.linkage, attrs.visibility),
            ));
        }
    }
    let pinned = include_str!("quad_div_typed_closure.txt");
    let baseline = ModuleCx::new(tcx);
    let env = ty::TypingEnv::fully_monomorphized();
    let authorize = |instance: Instance<'tcx>| {
        let (krate, item) = crate::base::quad_instance_hash(tcx, instance);
        let args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(instance.args));
        let abi = baseline.fn_abi(instance);
        let shape = |a: &rustc_target::callconv::ArgAbi<'tcx, ty::Ty<'tcx>>| {
            format!("{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes())
        };
        let row = format!("N\t{krate}:{item}:{:?}:{args:?}\t{:?}/{}/{}\t{}\t{}",
            std::mem::discriminant(&instance.def), abi.conv, abi.c_variadic, abi.can_unwind,
            abi.args.iter().map(shape).collect::<Vec<_>>().join(";"), shape(&abi.ret));
        let is_unadmitted_quad = !div.contains(&instance)
            && std::iter::once(&abi.ret).chain(abi.args.iter()).any(|a| a.layout.ty == tcx.types.f128);
        let attrs = tcx.codegen_instance_attrs(instance.def);
        !is_unadmitted_quad && !abi.c_variadic && !abi.can_unwind
            && pinned.lines().any(|s| s == row)
            && !attrs.flags.contains(CodegenFnAttrFlags::NAKED)
            && attrs.foreign_item_symbol_aliases.is_empty()
    };

    let mut selected: BTreeMap<String, BTreeMap<String, Item<'tcx>>> = BTreeMap::new();
    for instance in div.into_iter().chain([next]) {
        let name = crate::instance_symbol_name(tcx, instance).to_string();
        let Some([(group, item)]) = original.get(&name).map(Vec::as_slice) else {
            return Err(error("ambiguous selected seed"));
        };
        if item.0 != instance || !authorize(instance) {
            return Err(error("seed differs from the original typed manifest"));
        }
        selected.entry(group.clone()).or_default().insert(name, *item);
    }
    let mut opts = compile_options(tcx);
    opts.verify = true;
    let export_test = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_TEST_OBJECTS");
    for round in 0..8 {
        let mut test_objects = Vec::new();
        let mut additions = BTreeMap::new();
        let mut native_defs = BTreeSet::new();
        let mut needs = BTreeSet::new();

        for (group, items) in &selected {
            let mut cx = ModuleCx::new(tcx);
            cx.quad_div_stage.extend(div);
            for &(instance, link, vis) in items.values() {
                cx.declare_instance(instance, linkage_for(link, vis, true));
            }
            for &(instance, _, _) in items.values() {
                crate::base::codegen_fn(&mut cx, instance);
            }
            cx.finalize_constants();
            let bits = if group.ends_with(".14") { 0x1fff } else { 0 };
            if cx.quad_div_projected_sites != bits || !cx.asm.is_empty() || !cx.asm_syms.is_empty() {
                return Err(error("unexpected projection coverage or assembly"));
            }
            let bytes = crate::backend::compile_module(cx.module, &opts)
                .map_err(|e| error(&format!("{group}: {e}")))?;
            let obj = object::File::parse(&*bytes).map_err(|e| error(&format!("{e}")))?;
            if obj.format() != object::BinaryFormat::Elf || obj.architecture() != object::Architecture::X86_64
                || obj.kind() != object::ObjectKind::Relocatable
            { return Err(error("unexpected native object format")); }
            for symbol in obj.symbols() {
                let name = symbol.name().map_err(|e| error(&format!("{e}")))?;
                if name.is_empty() { continue; }
                if symbol.is_definition() && items.contains_key(name) {
                    native_defs.insert((group.clone(), name.to_owned(), symbol.is_global()));
                }
                if !symbol.is_undefined() { continue; }
                let Some(owners) = original.get(name) else {
                    return Err(error(&format!("{group}: no original provider for {name}")));
                };
                let mut eligible = owners.iter().filter(|(target, (_, link, _))|
                    *link == RLinkage::External || (target == group && *link == RLinkage::Internal));
                let Some((target, item)) = eligible.next() else {
                    return Err(error(&format!("{group}: no eligible provider for {name}")));
                };
                if eligible.next().is_some() || !authorize(item.0) {
                    return Err(error(&format!("{group}: ambiguous or unreviewed typed provider {name}")));
                }
                needs.insert((group.clone(), target.clone(), name.to_owned()));
                if !selected.get(target).is_some_and(|items| items.contains_key(name)) {
                    additions.insert((target.clone(), name.to_owned()), *item);
                }
            }
            eprintln!("QDI_CLOSURE_UNIT\t{round}\t{group}\t{}\t{}\t{}", items.len(), bytes.len(), blake3::hash(&bytes).to_hex());
            if export_test {
                test_objects.push((group.clone(), bytes));
            }
        }

        if additions.is_empty() {
            for (source, target, symbol) in &needs {
                if source == target || !native_defs.contains(&(target.clone(), symbol.clone(), true)) {
                    return Err(error(&format!("native definition missing or not eligible: {source} -> {target}: {symbol}")));
                }
            }
            eprintln!("QDI_CLOSURE_SUMMARY\t{round}\t{}\t{}\t{}", selected.len(), native_defs.len(), needs.len());
            if export_test {
                use std::io::Write;
                let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| error("missing admitted test directory"))?;
                let out = out.join("div-numeric-witness");
                std::fs::create_dir(&out).map_err(|e| error(&format!("new numeric witness directory: {e}")))?;
                for (group, bytes) in test_objects {
                    let id = group.rsplit_once('.').and_then(|(_, s)| s.parse::<u8>().ok())
                        .filter(|&n| n < 16).ok_or_else(|| error("invalid original CGU suffix"))?;
                    let file = out.join(format!("div-{id:02}.o"));
                    std::fs::OpenOptions::new().write(true).create_new(true).open(file)
                        .and_then(|mut dest| dest.write_all(&bytes))
                        .map_err(|e| error(&format!("private Div test object: {e}")))?;
                }
            }
            return Ok(());
        }
        if selected.values().map(BTreeMap::len).sum::<usize>() + additions.len() > 104 {
            return Err(error("pinned 104-node selection bound exceeded"));
        }
        for ((group, name), instance) in additions {
            selected.entry(group).or_default().insert(name, instance);
        }
    }
    Err(error("native imports did not converge in eight bounded passes"))
}

// This selected original .12 function is not installed in the archive.
// Its call and native relocation must agree with the audited Div root.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_div_primitive<'tcx>(
    tcx: TyCtxt<'tcx>,
    primitive: rustc_middle::ty::Instance<'tcx>,
    root: rustc_middle::ty::Instance<'tcx>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
    let fail = |why: &str| forge::Error(format!("original Div primitive: {why}"));
    let mut owner_count = 0;
    for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
        if let Some(data) = unit.items().get(&MonoItem::Fn(primitive)) {
            owner_count += 1;
            if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.12"
                || data.linkage != RLinkage::External || data.visibility != Visibility::Hidden
            { return Err(fail(&format!("changed primitive owner: {} {:?} {:?}", unit.name(), data.linkage, data.visibility))); }
        }
    }
    if owner_count != 1 { return Err(fail("expected exactly one primitive owner")); }
    let mut cx = ModuleCx::new(tcx);
    cx.quad_div_stage.extend([primitive, root]);
    cx.quad_div_primitive = Some((primitive, root));
    let root_id = cx.declare_instance(root, Linkage::Import);
    let caller_id = cx.declare_instance(primitive, Linkage::Hidden);
    crate::base::codegen_fn(&mut cx, primitive);
    cx.finalize_constants();
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let root_sig = &cx.module.decls.func(root_id).sig;
    let primitive_sig = &cx.module.decls.func(caller_id).sig;
    if root_sig != primitive_sig || !root_sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
        || !root_sig.returns.iter().map(|a| a.ty).eq([Type::I64; 2])
    { return Err(fail("provider and primitive integer lane signatures differ")); }
    let funcs: Vec<_> = cx.module.defined_funcs().collect();
    let [(id, body)] = funcs.as_slice() else { return Err(fail("expected the one original body")); };
    if *id != caller_id
        || body.layout_insts().filter(|&(_, inst)| {
            matches!(*body.inst(inst), InstData::Call { callee, .. } if callee == root_id)
        }).count() != 1
    { return Err(fail("expected exactly one direct primitive call to Div root")); }
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
        || obj.architecture() != object::Architecture::X86_64
    { return Err(fail("wrong primitive object format")); }
    let actual = crate::instance_symbol_name(tcx, primitive);
    let defined: Vec<_> = obj.symbols().filter(|sym| sym.is_definition() && sym.is_global())
        .filter_map(|sym| sym.name().ok()).collect();
    let missing: Vec<_> = obj.symbols().filter(|sym| sym.is_undefined())
        .filter_map(|sym| sym.name().ok()).filter(|n| !n.is_empty()).collect();
    let relocs = obj.sections().filter(|s| s.kind() == object::SectionKind::Text)
        .flat_map(|s| s.relocations()).filter(|(_, r)| {
            matches!(r.target(), RelocationTarget::Symbol(id)
                if obj.symbol_by_index(id).ok().and_then(|s| s.name().ok()) == Some("__divtf3"))
        }).count();
    if defined != [actual] || missing != ["__divtf3"] || relocs != 1 {
        return Err(fail(&format!("unexpected primitive symbols or relocations: {defined:?}, {missing:?}, {relocs}")));
    }
    eprintln!("QDI_PRIMITIVE_NATIVE\t{actual}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_TEST_OBJECTS") {
        use std::io::Write;
        let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing approved scratch output"))?;
        let private = out.join("div-numeric-witness").join("primitive-12.o");
        std::fs::OpenOptions::new().write(true).create_new(true).open(private)
            .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    }
    Ok(())
}


#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_mul_assign<'tcx>(
    tcx: TyCtxt<'tcx>,
    primitive: rustc_middle::ty::Instance<'tcx>,
    root: rustc_middle::ty::Instance<'tcx>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
    let fail = |why: &str| forge::Error(format!("original MulAssign: {why}"));
    let baseline = ModuleCx::new(tcx);
    let stock = crate::abi::sig_from_fn_abi(tcx, baseline.fn_abi(primitive));
    let mut cx = ModuleCx::new(tcx);
    // Exact weak scalar Mul gets the same integer wire as Div; the caller
    // retains a mutable place pointer, tracked location and unit return.
    cx.quad_div_stage.insert(root);
    cx.quad_mul_assign_primitive = Some((primitive, root));
    let root_id = cx.declare_instance(root, Linkage::Import);
    let caller_id = cx.declare_instance(primitive, Linkage::Hidden);
    crate::base::codegen_fn(&mut cx, primitive);
    cx.finalize_constants();
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let provider = cx.module.decls.func(root_id);
    let caller = cx.module.decls.func(caller_id);
    if !provider.nounwind || !caller.nounwind
        || !provider.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
        || !provider.sig.returns.iter().map(|a| a.ty).eq([Type::I64; 2])
        || !stock.params.iter().map(|a| a.ty).eq([Type::I64, Type::V128, Type::I64])
        || !caller.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
        || caller.sig.params[0] != stock.params[0] || caller.sig.params[3] != stock.params[2]
        || !caller.sig.returns.is_empty()
    { return Err(fail(&format!("MulAssign wire ABI mismatch: {:?}, {:?}", caller.sig, provider.sig))); }
    let funcs: Vec<_> = cx.module.defined_funcs().collect();
    let [(id, body)] = funcs.as_slice() else { return Err(fail("expected one original body")); };
    if *id != caller_id
        || body.layout_insts().filter(|&(_, inst)| matches!(*body.inst(inst), InstData::Call { callee, .. } if callee == root_id)).count() != 1
    { return Err(fail("expected one direct call to the selected Mul root")); }
    let mut opts = compile_options(tcx);
    opts.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &opts).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
        || obj.architecture() != object::Architecture::X86_64
    { return Err(fail("wrong MulAssign native object format")); }
    let actual = crate::instance_symbol_name(tcx, primitive);
    let defs: Vec<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global()).filter_map(|s| s.name().ok()).collect();
    let refs: Vec<_> = obj.symbols().filter(|s| s.is_undefined()).filter_map(|s| s.name().ok())
        .filter(|s| !s.is_empty()).collect();
    let relocs = obj.sections().filter(|s| s.kind() == object::SectionKind::Text)
        .flat_map(|s| s.relocations()).filter(|(_, r)| matches!(r.target(), RelocationTarget::Symbol(id)
            if obj.symbol_by_index(id).ok().and_then(|s| s.name().ok()) == Some("__multf3"))).count();
    if defs != [actual] || refs != ["__multf3"] || relocs != 1 {
        return Err(fail(&format!("unexpected MulAssign native symbols or relocations: {defs:?}, {refs:?}, {relocs}")));
    }
    eprintln!("QPI_MULASSIGN_NATIVE\t{actual}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_MULASSIGN_TEST_OBJECT") {
        use std::io::Write;
        let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing admitted output"))?;
        std::fs::OpenOptions::new().write(true).create_new(true).open(out.join("mulassign-12.o"))
            .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    }
    Ok(())
}


// The original Rust PartialEq keeps its two reference arguments. Only the
// direct call to the exact C comparison root transports four integer limbs.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_rint_eq<'tcx>(
    tcx: TyCtxt<'tcx>, caller: rustc_middle::ty::Instance<'tcx>, root: rustc_middle::ty::Instance<'tcx>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
    use rustc_target::callconv::PassMode;
    let fail = |why: &str| forge::Error(format!("original rint equality: {why}"));
    let mut cx = ModuleCx::new(tcx);
    let stock = cx.fn_abi(caller);
    if stock.c_variadic || stock.can_unwind || stock.args.len() != 2
        || stock.ret.layout.ty != tcx.types.bool || !matches!(stock.ret.mode, PassMode::Direct(_))
        || stock.args.iter().any(|a| a.layout.size.bytes() != 8
            || !matches!(a.layout.ty.kind(), rustc_middle::ty::Ref(_, t, rustc_hir::Mutability::Not) if *t == tcx.types.f128)
            || !matches!(&a.mode, PassMode::Direct(attrs) if attrs.pointee_align.is_some_and(|align| align.bytes() == 16)))
    { return Err(fail("changed two aligned shared references or bool return")); }
    cx.quad_cmp_stage.insert(root);
    cx.quad_rint_eq = Some((caller, root));
    let callee = cx.declare_instance(root, Linkage::Import);
    let entry = cx.declare_instance(caller, Linkage::Hidden);
    crate::base::codegen_fn(&mut cx, caller);
    cx.finalize_constants();
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let provider = cx.module.decls.func(callee);
    let decl = cx.module.decls.func(entry);
    if !decl.nounwind || !provider.nounwind
        || decl.sig != crate::abi::sig_from_fn_abi(tcx, stock)
        || !decl.sig.params.iter().map(|a| a.ty).eq([Type::I64; 2])
        || !decl.sig.returns.iter().map(|a| a.ty).eq([Type::I8])
        || !provider.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
        || !provider.sig.returns.iter().map(|a| a.ty).eq([Type::I64])
        || !cx.asm.is_empty() || !cx.module.decls.datas.is_empty()
    { return Err(fail(&format!("wrong comparison wire: {:?}, {:?}", decl.sig, provider.sig))); }
    let funcs: Vec<_> = cx.module.defined_funcs().collect();
    let [(id, body)] = funcs.as_slice() else { return Err(fail("expected one original Rust definition")); };
    let edges: Vec<_> = body.layout_insts().filter_map(|(_, site)| match *body.inst(site) {
        InstData::Call { callee, .. } => Some(callee), _ => None,
    }).collect();
    if *id != entry || edges != [callee] { return Err(fail("unexpected native call graph")); }
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
        || obj.architecture() != object::Architecture::X86_64
    { return Err(fail("unexpected object format")); }
    let actual = crate::instance_symbol_name(tcx, caller);
    let defs: Vec<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global()).filter_map(|s| s.name().ok()).collect();
    let imports: Vec<_> = obj.symbols().filter(|s| s.is_undefined()).filter_map(|s| s.name().ok()).filter(|n| !n.is_empty()).collect();
    let edges = obj.sections().filter(|s| s.kind() == object::SectionKind::Text)
        .flat_map(|s| s.relocations()).filter(|(_, r)| matches!(r.target(), RelocationTarget::Symbol(i)
            if obj.symbol_by_index(i).ok().and_then(|s| s.name().ok()) == Some("__eqtf2"))).count();
    if defs != [actual] || imports != ["__eqtf2"] || edges != 1 { return Err(fail("changed ELF owner or edge")); }
    eprintln!("QRI_EQ_NATIVE\t{actual}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_EQ_OBJECT") {
        use std::io::Write;
        let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing admitted output directory"))?;
        std::fs::OpenOptions::new().write(true).create_new(true).open(out.join("eq-03.o"))
            .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    }
    Ok(())
}

// Keep Rust's real tracked scalar operations distinct from the C providers.
// These objects are only written by the explicitly selected scratch witness.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_rint_arithmetic<'tcx>(
    tcx: TyCtxt<'tcx>, pairs: [(rustc_middle::ty::Instance<'tcx>, rustc_middle::ty::Instance<'tcx>); 2],
) -> Result<(), forge::Error> {
    use rustc_middle::mir::BinOp;
    audit_original_tracked_quad(tcx, &[
        (pairs[0].0, pairs[0].1, BinOp::Add, "__addtf3", "add-12.o"),
        (pairs[1].0, pairs[1].1, BinOp::Sub, "__subtf3", "sub-12.o"),
    ], "QRI_ARITH_NATIVE", crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_ARITH_OBJECTS").then_some("rint-arithmetic-witness"))
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_tracked_quad<'tcx>(
    tcx: TyCtxt<'tcx>,
    routes: &[(rustc_middle::ty::Instance<'tcx>, rustc_middle::ty::Instance<'tcx>, rustc_middle::mir::BinOp, &str, &str)],
    receipt: &str,
    output: Option<&str>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
    let fail = |why: &str| forge::Error(format!("original tracked quad arithmetic: {why}"));
    let mut objects = Vec::new();
    let mut opts = compile_options(tcx);
    opts.verify = true;
    for &(caller, root, op, symbol, filename) in routes {
        let stock = ModuleCx::new(tcx);
        let abi = stock.fn_abi(caller);
        let old = crate::abi::sig_from_fn_abi(tcx, abi);
        // fn_abi is cached by instance, so the selected module is distinct.
        let mut cx = ModuleCx::new(tcx);
        cx.quad_div_stage.insert(root);
        cx.quad_rint_arithmetic = Some((caller, root, op));
        let root_id = cx.declare_instance(root, Linkage::Import);
        let caller_id = cx.declare_instance(caller, Linkage::Hidden);
        crate::base::codegen_fn(&mut cx, caller);
        cx.finalize_constants();
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        let provider = cx.module.decls.func(root_id);
        let entry = cx.module.decls.func(caller_id);
        if !provider.nounwind || !entry.nounwind
            || !old.params.iter().map(|p| p.ty).eq([Type::V128, Type::V128, Type::I64])
            || !entry.sig.params.iter().map(|p| p.ty).eq([Type::I64; 5])
            || entry.sig.params[4] != old.params[2]
            || !entry.sig.returns.iter().map(|r| r.ty).eq([Type::I64; 2])
            || !provider.sig.params.iter().map(|p| p.ty).eq([Type::I64; 4])
            || provider.sig.returns != entry.sig.returns
            || !cx.module.decls.datas.is_empty() || !cx.asm.is_empty()
        { return Err(fail(&format!("changed tracked ABI or unexpected data: {:?}, {:?}", entry.sig, provider.sig))); }
        let funcs: Vec<_> = cx.module.defined_funcs().collect();
        let [(id, body)] = funcs.as_slice() else { return Err(fail("expected only the selected original body")); };
        let edges: Vec<_> = body.layout_insts().filter_map(|(_, at)| match *body.inst(at) {
            InstData::Call { callee, .. } => Some(callee), _ => None,
        }).collect();
        if *id != caller_id || edges != [root_id] { return Err(fail("changed native call edge")); }
        let bytes = crate::backend::compile_module(cx.module, &opts).map_err(|e| fail(&e.to_string()))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
            || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected object format")); }
        let actual = crate::instance_symbol_name(tcx, caller);
        let defs: Vec<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global()).filter_map(|s| s.name().ok()).collect();
        let imports: Vec<_> = obj.symbols().filter(|s| s.is_undefined()).filter_map(|s| s.name().ok())
            .filter(|n| !n.is_empty()).collect();
        let relocs = obj.sections().filter(|s| s.kind() == object::SectionKind::Text)
            .flat_map(|s| s.relocations()).filter(|(_, r)| matches!(r.target(), RelocationTarget::Symbol(idx)
                if obj.symbol_by_index(idx).ok().and_then(|s| s.name().ok()) == Some(symbol))).count();
        if defs != [actual] || imports != [symbol] || relocs != 1 {
            return Err(fail(&format!("changed ELF owner or edge: {defs:?}, {imports:?}, {relocs}")));
        }
        eprintln!("{receipt}\t{op:?}\t{actual}\t{symbol}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
        objects.push((filename, bytes));
    }
    if let Some(output) = output {
        use std::io::Write;
        let dir = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("no admitted output directory"))?
            .join(output);
        std::fs::create_dir(&dir).map_err(|e| fail(&e.to_string()))?;
        for (file, bytes) in objects {
            std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(file))
                .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
        }
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_pow_stage<'tcx>(
    tcx: TyCtxt<'tcx>,
    pow: [rustc_middle::ty::Instance<'tcx>; 3],
    div: rustc_middle::ty::Instance<'tcx>,
    mul_assign: rustc_middle::ty::Instance<'tcx>,
    mul: rustc_middle::ty::Instance<'tcx>,
    integer: [rustc_middle::ty::Instance<'tcx>; 3],
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSymbol};
    let fail = |s: &str| forge::Error(format!("original Pow stage: {s}"));
    let names = pow.map(|i| crate::instance_symbol_name(tcx, i));
    let div_name = crate::instance_symbol_name(tcx, div);
    let assign_name = crate::instance_symbol_name(tcx, mul_assign);
    for (i, group, link, visibility) in [
        (pow[0], 13, RLinkage::WeakAny, Visibility::Default),
        (pow[1], 15, RLinkage::External, Visibility::Hidden),
        (pow[2], 15, RLinkage::Internal, Visibility::Default),
    ] {
        let mut count = 0;
        for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
            if let Some(data) = unit.items().get(&MonoItem::Fn(i)) {
                count += 1;
                if unit.name().as_str() != format!("compiler_builtins.194c668b7234616b-cgu.{group:02}")
                    || data.linkage != link || data.visibility != visibility
                { return Err(fail("changed original Pow owner")); }
            }
        }
        if count != 1 { return Err(fail("missing or duplicate Pow owner")); }
    }
    let export = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POW_TEST_OBJECTS");
    let mut groups = vec![(13, vec![(pow[0], Linkage::Weak)]),
        (15, vec![(pow[1], Linkage::Hidden), (pow[2], Linkage::Local)])];
    if export {
        for (id, unit, link, visibility) in [
            (integer[0], 1, RLinkage::External, Visibility::Default),
            (integer[1], 2, RLinkage::External, Visibility::Hidden),
            (integer[2], 2, RLinkage::Internal, Visibility::Default),
        ] {
            let cgus = tcx.collect_and_partition_mono_items(()).codegen_units;
            let owner = format!("compiler_builtins.194c668b7234616b-cgu.{unit:02}");
            let count = cgus.iter().filter(|cgu| cgu.name().as_str() == owner
                && cgu.items().get(&MonoItem::Fn(id)).is_some_and(|d| d.linkage == link && d.visibility == visibility)).count();
            if count != 1 { return Err(fail("missing original Pow integer helper owner")); }
        }
        groups.extend([(1, vec![(integer[0], Linkage::Hidden)]),
            (2, vec![(integer[1], Linkage::Hidden), (integer[2], Linkage::Local)])]);
    }
    let mut objects = Vec::new();
    let mut observed = [0; 4];
    let mut opts = compile_options(tcx);
    opts.verify = true;
    for (group, items) in &groups {
        let mut cx = ModuleCx::new(tcx);
        cx.quad_pow_stage.extend(pow);
        cx.quad_div_stage.insert(div);
        cx.quad_mul_assign_primitive = Some((mul_assign, mul));
        for &(item, linkage) in items { cx.declare_instance(item, linkage); }
        for &(item, _) in items { crate::base::codegen_fn(&mut cx, item); }
        cx.finalize_constants();
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        for (id, body) in cx.module.defined_funcs() {
            let decl = cx.module.decls.func(id);
            let Some(source) = names.iter().position(|&name| name == decl.name) else {
                if *group <= 2 && items.iter().any(|&(i, _)| crate::instance_symbol_name(tcx, i) == decl.name)
                    && decl.sig.params.iter().map(|a| a.ty).eq([Type::I32; 2])
                    && decl.sig.returns.iter().map(|a| a.ty).eq([Type::I32])
                { continue; }
                return Err(fail("unexpected definition"));
            };
            if !decl.nounwind || !decl.sig.params.iter().map(|a| a.ty).eq([Type::I64, Type::I64, Type::I32])
                || !decl.sig.returns.iter().map(|a| a.ty).eq([Type::I64; 2])
            { return Err(fail(&format!("wrong Pow wire or exponent ABI {:?}", decl.sig))); }
            for (_, inst) in body.layout_insts() {
                let InstData::Call { callee, .. } = *body.inst(inst) else { continue };
                let target = cx.module.decls.func(callee);
                let slot = match (source, target.name.as_str()) {
                    (0, n) if n == names[1] && target.linkage == Linkage::Import && target.sig == decl.sig => Some(0),
                    (1, n) if n == names[2] && target.linkage == Linkage::Local && target.sig == decl.sig => Some(1),
                    (2, n) if n == div_name && target.linkage == Linkage::Import
                        && target.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
                        && target.sig.returns.iter().map(|a| a.ty).eq([Type::I64; 2]) => Some(2),
                    (2, n) if n == assign_name && target.linkage == Linkage::Import
                        && target.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
                        && target.sig.returns.is_empty() => Some(3),
                    _ => None,
                };
                if let Some(i) = slot { observed[i] += 1; }
            }
        }
        let bytes = crate::backend::compile_module(cx.module, &opts)
            .map_err(|e| fail(&format!("native .{group:02}: {e}")))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
            || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected native object format")); }
        for symbol in obj.symbols().filter(|s| s.is_undefined()) {
            if let Ok(name) = symbol.name() && !name.is_empty() {
                eprintln!("QPI_STAGE_NATIVE_IMPORT\t{group}\t{name}");
            }
        }
        eprintln!("QPI_STAGE_NATIVE\t{group}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
        if export { objects.push((*group, bytes)); }
    }
    if observed != [1, 1, 1, 2] { return Err(fail(&format!("unexpected routed direct edges: {observed:?}"))); }
    eprintln!("QPI_STAGE_WIRES\t1\t1\t1\t2");
    if export {
        use std::io::Write;
        let dir = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing admitted output dir"))?.join("pow-numeric-witness");
        std::fs::create_dir(&dir).map_err(|e| fail(&e.to_string()))?;
        for (group, bytes) in objects {
            std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("pow-{group:02}.o")))
                .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
        }
    }
    Ok(())
}

fn codegen_cgu(tcx: TyCtxt<'_>, cgu_name: Symbol) -> ForgeModule {
    codegen_cgu_with_cmp(tcx, cgu_name, None, false, None)
}

fn codegen_cgu_with_cmp<'tcx>(
    tcx: TyCtxt<'tcx>, cgu_name: Symbol,
    cmp: Option<&FxHashSet<rustc_middle::ty::Instance<'tcx>>>, projection: bool,
    div: Option<&[rustc_middle::ty::Instance<'tcx>; 3]>,
) -> ForgeModule {

    let cgu = tcx.codegen_unit(cgu_name);
    let mono_items = cgu.items_in_deterministic_order(tcx);
    let mut mcx = ModuleCx::new(tcx);
    if let Some(cmp) = cmp { mcx.quad_cmp_stage = cmp.iter().copied().collect(); }
    mcx.quad_cmp_projection = projection;
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    if let Some(div) = div { mcx.quad_div_stage.extend(*div); }
    #[cfg(not(all(target_os = "linux", forge_pinned_nov09, feature = "backend")))]
    let _ = div;
    mcx.reserve_mono_items(mono_items.len());
    if let Some(dbg) = mcx.module.decls.debug.as_mut() {
        dbg.name = format!("{}.{}", dbg.name, cgu_name);
    }
    let is_compiler_builtins = tcx.is_compiler_builtins(rustc_hir::def_id::LOCAL_CRATE);
    let mut private: Vec<String> = Vec::new();
    let mut lto_private: Vec<String> = Vec::new();
    let lto = lto_role(tcx);
    let mut is_naked: Vec<bool> = vec![false; mono_items.len()];
    let mut fn_aliases: Vec<(forge_ir::FuncId, forge_ir::FuncId)> = Vec::new();

    // Declare all functions of this CGU with their final linkage first so
    // calls between them are direct and local.
    for (idx, &(item, data)) in mono_items.iter().enumerate() {
        if let MonoItem::Fn(instance) = item {
            let attrs = tcx.codegen_instance_attrs(instance.def);
            // A naked function is defined by the module's assembly.
            let id = if attrs.flags.contains(CodegenFnAttrFlags::NAKED) {
                is_naked[idx] = true;
                mcx.declare_instance_with_attrs(instance, crate::backend::ir::Linkage::Import, &attrs)
            } else {
                let linkage = linkage_for(data.linkage, data.visibility, is_compiler_builtins);
                let id = mcx.declare_instance_with_attrs(instance, linkage, &attrs);
                if data.linkage == RLinkage::External && !is_compiler_builtins
                    && (data.visibility == Visibility::Hidden || !matches!(lto, crate::lto::Role::None))
                    && crate_private(tcx, instance)
                {
                    let name = &mcx.module.decls.func(id).name;
                    if data.visibility == Visibility::Hidden {
                        private.push(name.clone());
                    }
                    if !matches!(lto, crate::lto::Role::None) {
                        lto_private.push(name.clone());
                    }
                }
                id
            };
            // Declare externally implementable item (EII) function aliases.
            for &(alias_def_id, alias_linkage, alias_vis) in &attrs.foreign_item_symbol_aliases {
                let alias_instance = rustc_middle::ty::Instance::mono(tcx, alias_def_id);
                let alias_name = crate::instance_symbol_name(tcx, alias_instance);
                if alias_name == mcx.module.decls.func(id).name {
                    continue;
                }
                let alias_ir_linkage = linkage_for(alias_linkage, alias_vis, is_compiler_builtins);
                let aliasee = mcx.module.decls.func(id).clone();
                let alias_id = mcx.module.declare_func(alias_name, aliasee.sig, alias_ir_linkage);
                let alias_decl = &mut mcx.module.decls.funcs[alias_id.index()];
                alias_decl.cold = aliasee.cold;
                alias_decl.noreturn = aliasee.noreturn;
                alias_decl.nounwind = aliasee.nounwind;
                alias_decl.target_features = aliasee.target_features;
                alias_decl.align = aliasee.align;
                mcx.instances.insert(alias_instance, alias_id);
                fn_aliases.push((alias_id, id));
            }
        }
    }

    for (idx, (item, data)) in mono_items.into_iter().enumerate() {
        match item {
            MonoItem::Fn(instance) if is_naked[idx] => {
                crate::asm::codegen_naked_fn(&mut mcx, instance, data.linkage, data.visibility)
            }
            MonoItem::Fn(instance) => crate::base::codegen_fn(&mut mcx, instance),
            MonoItem::Static(def_id) => {
                crate::constant::codegen_static(&mut mcx, def_id);
                // Statics only this crate names: the whole-program step
                // makes read-only those nothing writes, and on Win64 local.
                if !matches!(lto, crate::lto::Role::None) && !is_compiler_builtins
                    && tcx.sess.opts.cg.link_dead_code != Some(true)
                    && def_id.as_local().is_some_and(|id| !tcx.effective_visibilities(()).is_exported(id))
                    && matches!(data.linkage, RLinkage::Internal | RLinkage::External)
                {
                    let instance = rustc_middle::ty::Instance::mono(tcx, def_id);
                    let attrs = tcx.codegen_fn_attrs(def_id);
                    if attrs.link_section.is_none() && !attrs.flags.contains(CodegenFnAttrFlags::THREAD_LOCAL)
                        && crate_private(tcx, instance)
                    {
                        let name = crate::instance_symbol_name(tcx, instance);
                        lto_private.push(name.to_owned());
                        let cell = format!("__imp_{name}");
                        if mcx.module.decls.data_by_name(&cell).is_some_and(|id| mcx.module.decls.data(id).linkage != crate::backend::ir::Linkage::Import) {
                            lto_private.push(cell);
                        }
                    }
                }
            }
            MonoItem::GlobalAsm(item_id) => crate::asm::codegen_global_asm(&mut mcx, item_id),
        }
    }
    if projection {
        let expect = if cgu_name.as_str() == "compiler_builtins.194c668b7234616b-cgu.13" { 0x3f } else { 0 };
        if mcx.quad_cmp_projected_sites != expect {
            tcx.dcx().fatal("staged comparator projection did not consume exactly its six original .13 call sites");
        }
    }
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    if div.is_some() {
        let expect = if cgu_name.as_str() == "compiler_builtins.194c668b7234616b-cgu.14" { 0x1fff } else { 0 };
        if mcx.quad_div_projected_sites != expect {
            tcx.dcx().fatal("staged Div projection did not consume exactly its 13 original .14 call sites");
        }
    }
    for (alias_id, aliasee_id) in fn_aliases {
        crate::shims::codegen_fn_alias(&mut mcx, alias_id, aliasee_id);
    }
    crate::shims::maybe_create_entry_wrapper(&mut mcx, cgu.is_primary());
    mcx.finalize_constants();
    // What the assembly names is referenced from another object.
    for name in &mcx.asm_syms {
        use crate::backend::ir::Linkage;
        let decls = &mut mcx.module.decls;
        if let Some(f) = decls.func_by_name(name) && decls.func(f).linkage == Linkage::Local {
            decls.funcs[f.index()].linkage = Linkage::Hidden;
        }
        if let Some(d) = decls.data_by_name(name) && decls.data(d).linkage == Linkage::Local {
            decls.datas[d.index()].linkage = Linkage::Hidden;
        }
    }
    if !crate::env_flag("FORGE_NO_CONST_MERGE") {
        if tcx.sess.opts.optimize != rustc_session::config::OptLevel::No {
            crate::backend::ir::merge_identical_consts_with_statics(&mut mcx.module);
        } else {
            crate::backend::ir::merge_identical_consts(&mut mcx.module);
        }
    }

    let whole_crate = tcx.collect_and_partition_mono_items(()).codegen_units.len() == 1;
    let mut m = ForgeModule::new(mcx.module, compile_options(tcx));
    m.asm = std::mem::take(&mut mcx.asm);
    m.asm_syms = std::mem::take(&mut mcx.asm_syms);
    use rustc_target::spec::BinaryFormat;
    let outputs = &tcx.sess.opts.output_types;
    let linked_elf_cgu = outputs.should_link()
        && tcx.sess.target.binary_format == BinaryFormat::Elf
        && colocate_freestanding_x86_asm(tcx.sess.target.llvm_target.as_ref())
        && !is_compiler_builtins; // the gated scratch archive audits its pinned asm sidecar separately
    if !m.asm.is_empty() && (outputs.contains_key(&OutputType::Object) || linked_elf_cgu) {
        m.assembly_linker = match tcx.sess.target.binary_format {
            BinaryFormat::Elf => {
                let name = format!("rust-lld{}", std::env::consts::EXE_SUFFIX);
                Some(tcx.sess.get_tools_search_paths(false).iter().map(|p| p.join(&name))
                    .find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(name)))
            }
            BinaryFormat::Coff if tcx.sess.target.llvm_target == "x86_64-pc-windows-gnu" => {
                Some(std::env::var_os("CC").unwrap_or_else(|| "gcc".into()).into())
            }
            BinaryFormat::Coff if tcx.sess.target.llvm_target == "x86_64-pc-windows-msvc" => {
                tcx.dcx().fatal("Forge cannot combine the separate assembly object for x86_64-pc-windows-msvc with --emit=obj");
            }
            BinaryFormat::MachO => Some(std::env::var_os("CC").unwrap_or_else(|| "cc".into()).into()),
            _ => None,
        };
    }
    m.crate_private = private;
    m.lto = lto;
    m.lto_private = lto_private;
    m.whole_crate = whole_crate;
    m
}

fn level_number(l: crate::backend::OptLevel) -> u8 {
    match l {
        crate::backend::OptLevel::O0 => 0,
        crate::backend::OptLevel::O1 => 1,
        crate::backend::OptLevel::O2 => 2,
        crate::backend::OptLevel::O3 => 3,
    }
}

/// Whether a library's module is written for the whole-program mode before
/// the optimizer runs (see `whole_program`).
fn lto_raw(module: &ForgeModule) -> bool {
    matches!(module.opts.opt_level, crate::backend::OptLevel::O0) || crate::env_flag("FORGE_LTO_RAW")
}

/// Where the store keeps the object of this module's whole-program step
/// (see `crate::lto`), and the hint to leave with it: for an executable
/// about to link its dependencies' modules, in a build that has a cache.
/// The key is everything the step reads: the dependencies' modules (their
/// bytes), this module as the sidecars print one, the names the step makes
/// local or keeps, the assembly, the options, and the identity of rustc
/// and of the plugin (`__FORGE_LTO_CACHE_ID`).
fn whole_program_cache(module: &ForgeModule, name: &str) -> Option<(PathBuf, PathBuf)> {
    let crate::lto::Role::Link { paths, .. } = module.lto else { return None };
    if !module.whole_crate || module.dump_ir {
        return None;
    }
    crate::lto::cache_root()?;
    let t = Instant::now();
    let deps = crate::lto::deps_key(paths)?;
    let id = std::env::var_os("__FORGE_LTO_CACHE_ID")?;
    let lto = std::env::var_os("FORGE_LTO").unwrap_or_default();
    let key = whole_program_key(module, name, id.as_encoded_bytes(), lto.as_encoded_bytes())?;
    let found = crate::lto::cache_paths(&deps, &key, crate::lto::hint());
    if crate::env_flag("FORGE_TIME") {
        eprintln!("[forge] {name}: whole-program key in {:?}", t.elapsed());
    }
    found
}

/// The part of [`whole_program_cache`]'s key that is not the dependencies'
/// modules: `cache_id` is the compiler's identity, `lto` the mode's
/// setting. A dylib's export contract is in it: the same module internalizes
/// differently under another contract, and an executable not at all alike.
fn whole_program_key(module: &ForgeModule, name: &str, cache_id: &[u8], lto: &[u8]) -> Option<String> {
    let crate::lto::Role::Link { localize_statics, exports, .. } = module.lto else { return None };
    let mut k = crate::lto::Key::new();
    k.field(b"forge-whole-program 1");
    k.field(cache_id);
    k.field(lto);
    k.field(name.as_bytes());
    k.field(&[u8::from(*localize_statics)]);
    // (Nothing for an executable: its keys stay what they were.)
    if let Some(exports) = exports {
        exports.key_into(&mut k);
    }
    let o = &module.opts;
    k.field(format!("{:?}", (&o.triple, level_number(o.opt_level), o.verify, o.function_sections, &o.import_redirects, &o.system_alloc, o.inline_policy, o.tls, o.static_reloc, o.no_unique_section_names, o.fold_identical)).as_bytes());
    crate::lto::key_pgo_into(&o.pgo, &mut k);
    for list in [&module.crate_private, &module.lto_private, &module.asm_syms] {
        k.field(&(list.len() as u64).to_le_bytes());
        for n in list {
            k.field(n.as_bytes());
        }
    }
    k.field(&(module.asm.len() as u64).to_le_bytes());
    for (sym, text) in &module.asm {
        k.field(sym.as_bytes());
        k.field(text.as_bytes());
    }
    let own_digest = forge_ir::body_cache::module_digest(&module.module, "forge-whole-program-own 1")?;
    k.field(&own_digest);
    Some(k.hex())
}

struct MergedModules {
    paths: Vec<PathBuf>,
    helpers: Vec<&'static crate::lto::AssemblyHelper>,
}

static MERGED: std::sync::Mutex<MergedModules> = std::sync::Mutex::new(MergedModules { paths: Vec::new(), helpers: Vec::new() });

/// The modules (`.forge-lto` paths) of [`MERGED`].
pub(crate) fn merged() -> Vec<PathBuf> {
    MERGED.lock().unwrap().paths.clone()
}

fn remember_merged(paths: &[PathBuf], helpers: &'static [crate::lto::AssemblyHelper]) {
    let mut merged = MERGED.lock().unwrap();
    for helper in helpers {
        if paths.contains(&helper.module) && !merged.paths.contains(&helper.module) {
            merged.helpers.push(helper);
        }
    }
    merged.paths.extend_from_slice(paths);
}

pub(crate) fn lto_assembly_objects(outputs: &rustc_session::config::OutputFilenames) -> Result<Vec<CompiledModule>, String> {
    let helpers = std::mem::take(&mut MERGED.lock().unwrap().helpers);
    helpers.into_iter().enumerate().map(|(i, helper)| {
        let name = format!("forge-lto-asm.{i}");
        let object = outputs.temp_path_for_cgu(OutputType::Object, &name);
        std::fs::write(&object, &helper.bytes).map_err(|e| format!("cannot write {}: {e}", object.display()))?;
        Ok(CompiledModule {
            name,
            kind: ModuleKind::Regular,
            object: None,
            global_asm_object: Some(object),
            dwarf_object: None,
            bytecode: None,
            assembly: None,
            llvm_ir: None,
            #[cfg(not(forge_rustc_1_100))]
            links_from_incr_cache: Vec::new(),
        })
    }).collect()
}

type DeferredDeps = (Vec<(String, PathBuf)>, crate::backend::CompileOptions);

/// What [`deferred_objects`] needs, found while the `TyCtxt` is there.
static DEFERRED: std::sync::Mutex<Option<DeferredDeps>> = std::sync::Mutex::new(None);

/// Notes the dependencies whose rlibs carry no native code (see
/// `crate::lto`, "libraries without native code").
pub(crate) fn note_deferred_deps(tcx: TyCtxt<'_>) {
    let deps = crate::lto::deferred_deps(tcx);
    if !deps.is_empty() {
        *DEFERRED.lock().unwrap() = Some((deps, compile_options(tcx)));
    }
}

/// The objects of the dependencies whose rlibs carry no native code and
/// that the whole-program step did not link: compiled from their modules
/// (or taken from an earlier link's), to be linked as this crate's own.
pub(crate) fn deferred_objects(outputs: &rustc_session::config::OutputFilenames) -> Result<Vec<CompiledModule>, String> {
    let Some((deps, opts)) = DEFERRED.lock().unwrap().take() else { return Ok(Vec::new()) };
    let merged = MERGED.lock().unwrap().paths.clone();
    let todo: Vec<(String, PathBuf, PathBuf)> = deps
        .into_iter()
        .filter(|(_, module)| !merged.contains(module))
        .enumerate()
        .map(|(i, (krate, module))| {
            let object = outputs.temp_path_for_cgu(OutputType::Object, &format!("forge-deferred.{krate}.{i}"));
            (krate, module, object)
        })
        .collect();
    if todo.is_empty() {
        return Ok(Vec::new());
    }
    let t0 = Instant::now();
    // A few modules at once (most are small, and a large one fans out per
    // function by itself); the ones another process is compiling (see
    // `lto::native_object`) come last, when it has likely finished.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let later: std::sync::Mutex<Vec<usize>> = Default::default();
    let failed: std::sync::Mutex<Option<String>> = Default::default();
    let config = std::env::var_os("__FORGE_CONFIG_ID");
    let one = |i: usize, wait: bool| {
        let (krate, module, object) = &todo[i];
        let t = Instant::now();
        match crate::lto::native_object(module, &opts, object, wait, config.as_deref()) {
            Ok(true) => {
                if crate::env_flag("FORGE_TIME") {
                    eprintln!("[forge] native code of `{krate}` from {} in {:?}", module.display(), t.elapsed());
                }
            }
            Ok(false) => later.lock().unwrap().push(i),
            Err(e) => {
                failed.lock().unwrap().get_or_insert(e);
            }
        }
    };
    // All of them, and the threads of the modules they compile, are within
    // what this rustc was given.
    crate::backend::ir::threads::run(4.min(todo.len()), || {
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= todo.len() || failed.lock().unwrap().is_some() {
                break;
            }
            one(i, false);
        }
    });
    for i in std::mem::take(&mut *later.lock().unwrap()) {
        one(i, true);
    }
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    if crate::env_flag("FORGE_TIME") {
        eprintln!("[forge] native code of {} dependencies in {:?}", todo.len(), t0.elapsed());
    }
    Ok(todo
        .into_iter()
        .enumerate()
        .map(|(i, (krate, _, object))| CompiledModule {
            name: format!("forge-deferred.{krate}.{i}"),
            kind: ModuleKind::Regular,
            object: Some(object),
            global_asm_object: None,
            dwarf_object: None,
            bytecode: None,
            assembly: None,
            llvm_ir: None,
            #[cfg(not(forge_rustc_1_100))]
            links_from_incr_cache: Vec::new(),
        })
        .collect())
}

/// The whole-program step (see `crate::lto`) of a whole-crate module.
fn whole_program(module: &mut ForgeModule, name: &str, cache: &mut Option<(PathBuf, PathBuf)>) -> Result<(), String> {
    use crate::backend::ir::Linkage;
    // Debugging aid: compile every module from its printed IR.
    if crate::env_flag("FORGE_IR_ROUNDTRIP") {
        let text = crate::backend::ir::print::module_to_string(&module.module);
        module.module = crate::backend::ir::parse::parse_module(&text).map_err(|e| format!("{name}: IR round trip: {e}"))?;
    }
    if !module.whole_crate {
        return Ok(());
    }
    let t0 = Instant::now();
    match module.lto {
        crate::lto::Role::None => {}
        // Written by `emit_module`, once the module went through inlining
        // and the early pipeline; as it is here when the optimizer will not
        // run, or (`FORGE_LTO_RAW=1`) to compare with the executable doing
        // all of the work.
        crate::lto::Role::Write(path) => {
            if lto_raw(module) {
                crate::lto::write(
                    path,
                    &module.module,
                    &module.lto_private,
                    &module.asm_syms,
                    level_number(module.opts.opt_level),
                    opt_size_of(module.opts.inline_policy),
                )?;
                if crate::env_flag("FORGE_TIME") {
                    eprintln!("[forge] {name}: wrote LTO module {} in {:?}", path.display(), t0.elapsed());
                }
            }
        }
        crate::lto::Role::Link { paths, helpers, localize_statics, exports, opaque_crates, is_dylib } => {
            // Debugging aid (with FORGE_LTO_NO_INTERNALIZE=1): link only the
            // dependencies whose path contains one of these words.
            let only: Option<Vec<String>> = std::env::var("FORGE_LTO_ONLY").ok().map(|v| v.split(',').map(str::to_string).collect());
            let paths: Vec<_> = paths.iter().filter(|p| only.as_ref().is_none_or(|o| o.iter().any(|w| p.to_string_lossy().contains(w.as_str())))).cloned().collect();
            // A module this plugin cannot read (written by another version,
            // into a target directory cargo considers up to date): when the
            // mode was not asked for by name, the executable is linked the
            // usual way, from the objects the rlibs always carry.
            // What the executable's own code names is what it can reach
            // of the dependencies; a dylib's export contract, what other
            // images can (the walk's roots, and so in the key of the
            // pruned selection, see `lto::pruned::root_key`).
            let decls = &module.module.decls;
            let mut own = decls.funcs.iter().map(|d| d.name.as_str())
                .chain(decls.datas.iter().map(|d| d.name.as_str()))
                .chain(decls.data_aliases.iter().map(|a| a.name.as_str()))
                .chain(module.asm_syms.iter().map(String::as_str))
                .chain(exports.iter().flat_map(|e| e.names()).map(String::as_str));
            let (loaded, actual_key) = match crate::lto::take_or_read(&paths, &mut own) {
                Ok(loaded) => loaded,
                Err(e) if crate::lto::lenient() => {
                    if crate::env_flag("FORGE_TIME") {
                        eprintln!("[forge] {name}: no whole-program step: {e}");
                    }
                    return Ok(());
                }
                Err(e) => return Err(e),
            };
            // A hint may have predicted an object that disappeared or failed
            // validation. Only publish under the generation actually compiled.
            if let Some((object, _)) = cache
                && object.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) != actual_key.as_deref()
            {
                *cache = None;
            }
            let t1 = t0.elapsed();
            let private_cap = module.lto_private.len() + loaded.iter().map(|l| l.private.len()).sum::<usize>();
            let asm_cap = module.asm_syms.len() + loaded.iter().map(|l| l.asm_syms.len()).sum::<usize>();
            let mut private = FxHashSet::with_capacity_and_hasher(private_cap, Default::default());
            private.extend(module.lto_private.drain(..));
            let mut asm_syms = FxHashSet::with_capacity_and_hasher(asm_cap, Default::default());
            asm_syms.extend(module.asm_syms.iter().cloned());
            let own = std::mem::take(&mut module.module);
            let mut parts = Vec::with_capacity(1 + loaded.len());
            parts.push(own);
            let level = level_number(module.opts.opt_level);
            let root_size = opt_size_of(module.opts.inline_policy);
            for mut l in loaded {
                // Each crate keeps its own optimization level and size policy
                // (e.g. the Forge-built std at O2, or dependency crates built
                // with `opt-level = "s"` / `"z"`). Unoptimized bitcode rlibs
                // (`l.level == 0`) stay uncapped so the LTO link optimizes them
                // at the root crate's level.
                let cap_level = l.level > 0 && l.level < level;
                let set_size = l.opt_size > root_size;
                if cap_level || set_size {
                    for b in l.module.bodies.iter_mut().flatten() {
                        if cap_level {
                            b.opt_cap = if b.opt_cap == 0 { l.level } else { b.opt_cap.min(l.level) };
                        }
                        if set_size {
                            b.opt_size = b.opt_size.max(l.opt_size);
                        }
                    }
                }
                private.extend(l.private);
                asm_syms.extend(l.asm_syms);
                parts.push(l.module);
            }
            let n = parts.len();
            let mut m = crate::backend::ir::try_merge_modules(parts)?;
            if !crate::env_flag("FORGE_NO_CONST_MERGE") {
                if module.opts.opt_level != crate::backend::OptLevel::O0 {
                    crate::backend::ir::merge_identical_consts_with_statics(&mut m);
                } else {
                    crate::backend::ir::merge_identical_consts(&mut m);
                }
            }
            let mut internalized = 0;
            let mut dropped_linked = Vec::new();
            // (Read once: the lookup was 2% of this step for carnet's bench.)
            let internalize = !crate::env_flag("FORGE_LTO_NO_INTERNALIZE");
            let exports = exports.as_ref();
            for (i, d) in m.decls.funcs.iter_mut().enumerate() {
                if internalize && matches!(d.linkage, Linkage::Hidden | Linkage::Export)
                    && crate::lto::internalizable(&d.name, &private, &asm_syms, exports)
                {
                    if m.bodies.get(i).is_some_and(|b| b.is_some()) {
                        d.linkage = Linkage::Local;
                        internalized += 1;
                        if *is_dylib {
                            dropped_linked.push(d.name.clone());
                        }
                    } else if *is_dylib {
                        // Pruned before merge (`Scans::load` / `pruned::Snapshot`):
                        // the merged object will not define it globally either.
                        dropped_linked.push(d.name.clone());
                    }
                }
            }
            // Rust statics and MinGW's companion import cells have the
            // same closed set of users once the Rust modules are linked.
            if internalize && *localize_statics && only.is_none() {
                for d in &m.decls.datas {
                    if matches!(d.linkage, Linkage::Hidden | Linkage::Export)
                        && crate::lto::internalizable(&d.name, &private, &asm_syms, exports)
                    {
                        module.opts.private_statics.push(d.name.clone());
                        if *is_dylib {
                            dropped_linked.push(d.name.clone());
                        }
                    }
                }
            }
            if *is_dylib {
                dropped_linked.sort_unstable();
                dropped_linked.dedup();
                module.dropped_linked_symbols = dropped_linked;
            }
            // (Not with `FORGE_LTO_ONLY`: the dependencies left out may
            // write them.)
            let frozen = if internalize && only.is_none() {
                crate::lto::freeze_unwritten_statics(&mut m, &private, &asm_syms, exports)
            } else {
                0
            };
            m.decls.whole_program = true;
            remember_merged(&paths, helpers);
            module.module = m;
            module.opts.threads = 0;
            if crate::env_flag("FORGE_TIME") {
                use std::fmt::Write as _;
                let mut kind = String::new();
                if let Some(n) = exports.and_then(|e| e.dylib_export_count()) {
                    let _ = write!(kind, ", dylib exporting {n}");
                }
                if *opaque_crates > 0 {
                    let pins = exports.map_or(0, |e| e.opaque_pin_count());
                    let noun = if *opaque_crates == 1 { "crate" } else { "crates" };
                    let _ = write!(kind, ", {opaque_crates} opaque {noun} pinning {pins} boundary symbols");
                }
                eprintln!(
                    "[forge] {name}: whole program of {n} crates ({} fns, {internalized} made local, {frozen} statics read-only{kind}): read {t1:?}, linked {:?}",
                    module.module.defined_funcs().count(),
                    t0.elapsed()
                );
            }
        }
    }
    Ok(())
}

/// MinGW binutils cannot open paths beyond MAX_PATH, even when Rust can.
/// Keep Cargo's artifact names and working directory (used by .include), but
/// hand the tools short temporary filenames when a codegen unit needs them.
fn run_object_tool(
    cmd: &mut std::process::Command,
    inputs: &[&Path],
    output: &Path,
) -> std::io::Result<std::process::Output> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let long_path = |p: &Path| std::path::absolute(p).is_ok_and(|abs| abs.as_os_str().encode_wide().count() >= 260);
        if long_path(output) || inputs.iter().any(|p| long_path(p)) {
            let dir = rustc_fs_util::TempDirBuilder::new().prefix("forge-asm").tempdir_in(std::env::temp_dir())?;
            let staged = dir.path().join("out.o");
            cmd.arg("-o").arg(&staged);
            for (i, input) in inputs.iter().enumerate() {
                let mut file = dir.path().join(i.to_string());
                if let Some(ext) = input.extension() {
                    file.set_extension(ext);
                }
                std::fs::copy(input, &file)?;
                cmd.arg(file);
            }
            let result = cmd.output()?;
            if result.status.success() {
                std::fs::copy(staged, output)?;
            }
            return Ok(result);
        }
    }
    cmd.arg("-o").arg(output).args(inputs).output()
}

pub(crate) fn assembler_command(triple: &str, cc: Option<OsString>) -> Command {
    let msvc = triple == "x86_64-pc-windows-msvc";
    let target_apple = triple.contains("apple");
    // Clang must produce COFF for MSVC even when the host uses ELF.
    // Apple targets and macOS's default `cc` are also clang and take `-target`.
    let (program, target_flag) = match cc {
        Some(cc) => (cc, msvc || target_apple),
        None if msvc => ("clang".into(), true),
        None => match (!target_apple).then(|| cross_assembler(triple)).flatten() {
            Some(found) => found,
            None if cfg!(all(windows, target_env = "msvc")) => ("clang".into(), target_apple),
            None if cfg!(windows) => ("gcc".into(), target_apple),
            None => ("cc".into(), cfg!(target_vendor = "apple") || target_apple),
        },
    };
    let mut cmd = Command::new(program);
    if target_flag {
        cmd.arg("-target").arg(triple);
    }
    cmd
}

/// Assembles `source` (AT&T syntax at the start, like `as`) into `object` with
/// the assembler for `triple`.
pub(crate) fn run_assembler(triple: &str, source: &Path, object: &Path) -> std::io::Result<std::process::Output> {
    let cc = target_cc(triple, |v| std::env::var_os(v));
    if cc.is_none() && matches!(triple, "x86_64-unknown-none" | "x86_64-unknown-none-elf") {
        // Rust global assembly on the kernel target can use LLVM MC syntax
        // (including // comments in mixed-mode boot assembly). Use the
        // matching rustc as an assembler only: this stub contains no Rust
        // functions, and must not select the Forge codegen backend again.
        let rustc = std::env::current_exe()?;
        let mut cmd = rustc_global_assembler("x86_64-unknown-none", &rustc, source)?;
        let out = cmd.arg("-o").arg(object).output();
        let _ = std::fs::remove_file(source.with_extension("rs"));
        return out;
    }
    if triple == "x86_64-pc-windows-msvc"
        && cc.is_none()
        && let Some(mut cmd) = rustc_assembler(triple, false, on_path("clang"), source)?
    {
        let out = cmd.arg("-o").arg(object).output();
        let _ = std::fs::remove_file(source.with_extension("rs"));
        return out;
    }
    run_object_tool(assembler_command(triple, cc).arg("-c"), &[source], object)
}

/// rustup's MSVC toolchain needs no C compiler. Without one set or `clang` on
/// `PATH`, the rustc this backend runs in assembles the file: LLVM's
/// integrated assembler, behind a `global_asm!` that includes it.
fn rustc_assembler(triple: &str, cc_set: bool, clang: bool, source: &Path) -> std::io::Result<Option<Command>> {
    if triple != "x86_64-pc-windows-msvc" || cc_set || clang {
        return Ok(None);
    }
    let Ok(rustc) = std::env::current_exe() else { return Ok(None) };
    rustc_assembler_with(triple, cc_set, clang, &rustc, source)
}

fn rustc_assembler_with(
    triple: &str,
    cc_set: bool,
    clang: bool,
    rustc: &Path,
    source: &Path,
) -> std::io::Result<Option<Command>> {
    if triple != "x86_64-pc-windows-msvc" || cc_set || clang {
        return Ok(None);
    }
    if !rustc.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("rustc")) {
        return Ok(None);
    }
    rustc_global_assembler(triple, rustc, source).map(Some)
}

fn rustc_global_assembler(triple: &str, rustc: &Path, source: &Path) -> std::io::Result<Command> {
    let stub = source.with_extension("rs");
    std::fs::write(&stub, rustc_assembly_stub(source))?;
    let mut cmd = Command::new(rustc);
    cmd.args(["--crate-type=lib", "--emit=obj", "--crate-name=forge_asm", "-Cpanic=abort", "--cap-lints=allow"]);
    cmd.arg("--target").arg(triple).arg(&stub);
    Ok(cmd)
}

fn rustc_assembly_stub(source: &Path) -> String {
    // The stub sits next to `source`, and include_str! resolves from the stub's directory.
    let name = source.file_name().map_or_else(|| source.to_string_lossy(), |n| n.to_string_lossy());
    format!("#![no_std]\ncore::arch::global_asm!(include_str!({:?}), options(att_syntax, raw));\n", name)
}

/// Whether `triple` names another architecture or OS than the host's, so the
/// host's own C compiler would assemble for the wrong machine.
fn is_cross(triple: &str) -> bool {
    let arch = match triple.split('-').next().unwrap_or("") {
        "arm64" => "aarch64",
        a => a,
    };
    let os = ["windows", "linux", "macos", "freebsd", "netbsd", "openbsd", "android"]
        .into_iter()
        .find(|os| triple.contains(os))
        .or(triple.contains("darwin").then_some("macos"));
    arch != std::env::consts::ARCH || os.is_some_and(|os| os != std::env::consts::OS)
}

/// The C compiler configured for `triple`, in the order of the `cc` crate:
/// `CC_<triple>` (also with `_` for `-`), `TARGET_CC` when cross compiling,
/// then `CC`.
pub(crate) fn target_cc(triple: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    var(&format!("CC_{triple}"))
        .or_else(|| var(&format!("CC_{}", triple.replace('-', "_"))))
        .or_else(|| if is_cross(triple) { var("TARGET_CC") } else { None })
        .or_else(|| var("CC"))
}

fn on_path(program: &str) -> bool {
    let exe = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(&exe).is_file()))
}

/// When cross compiling: a GCC for the target on `PATH` (as distributions
/// name them), else clang, which needs `-target`.
fn cross_assembler(triple: &str) -> Option<(OsString, bool)> {
    if !is_cross(triple) {
        return None;
    }
    let arch = triple.split('-').next()?;
    let mut names = vec![format!("{triple}-gcc")];
    if triple.contains("windows") {
        names.push(format!("{arch}-w64-mingw32-gcc"));
    } else if triple.contains("linux") {
        names.extend([format!("{arch}-linux-gnu-gcc"), format!("{arch}-linux-musl-gcc")]);
    }
    if let Some(gcc) = names.into_iter().find(|name| on_path(name)) {
        return Some((gcc.into(), false));
    }
    on_path("clang").then(|| ("clang".into(), true))
}

/// The CGUs of the crate linked into one module (rustc's local ThinLTO,
/// `-C lto`), named after the first CGU in name order.
fn link_cgus(dcx: rustc_errors::DiagCtxtHandle<'_>, modules: Vec<(String, ForgeModule)>) -> (String, ForgeModule) {
    let t0 = Instant::now();
    let mut parts = Vec::new();
    let mut opts = None;
    let mut dump_ir = false;
    let mut private = FxHashSet::default();
    let mut asm_syms: Vec<String> = Vec::new();
    let mut lto = &crate::lto::Role::None;
    let mut lto_private: Vec<String> = Vec::new();
    let mut assembly_linker = None;
    for (name, m) in modules {
        opts.get_or_insert(m.opts);
        assembly_linker = assembly_linker.or(m.assembly_linker);
        dump_ir |= m.dump_ir;
        private.extend(m.crate_private);
        asm_syms.extend(m.asm_syms);
        if !matches!(m.lto, crate::lto::Role::None) {
            lto = m.lto;
        }
        lto_private.extend(m.lto_private);
        parts.push((name, m.module, m.asm));
    }
    // The CGUs arrive in the order their codegen finished: merge them
    // in name order, so that the module (function numbering, hence
    // every tie the optimizer breaks by index) does not depend on
    // thread timing. Nor do the lists of names written next to the
    // module in the whole-program mode.
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    lto_private.sort();
    asm_syms.sort();
    let asm: Vec<(String, String)> = parts.iter_mut().flat_map(|p| std::mem::take(&mut p.2)).collect();
    let (mut names, parts): (Vec<_>, Vec<_>) = parts.into_iter().map(|p| (p.0, p.1)).unzip();
    let mut module = crate::backend::ir::try_merge_modules(parts).unwrap_or_else(|err| dcx.fatal(err));
    // Each CGU brought its own copy of the constants it mentions.
    let mut opts = opts.expect("no modules");
    if !crate::env_flag("FORGE_NO_CONST_MERGE") {
        if opts.opt_level != crate::backend::OptLevel::O0 {
            crate::backend::ir::merge_identical_consts_with_statics(&mut module);
        } else {
            crate::backend::ir::merge_identical_consts(&mut module);
        }
    }
    // Every CGU of the crate is in the module: what only they could
    // reference is local now (dead once inlined everywhere, and free to
    // change its calling convention).
    if !crate::env_flag("FORGE_NO_INTERNALIZE") {
        for (i, d) in module.decls.funcs.iter_mut().enumerate() {
            if d.linkage == crate::backend::ir::Linkage::Hidden
                && module.bodies.get(i).is_some_and(|b| b.is_some())
                && private.contains(&d.name)
                && asm_syms.binary_search(&d.name).is_err()
            {
                d.linkage = crate::backend::ir::Linkage::Local;
            }
        }
    }
    opts.threads = 0;
    if crate::env_flag("FORGE_TIME") {
        eprintln!("[forge] linked {} CGUs into one module in {:?}", names.len(), t0.elapsed());
    }
    let mut fm = ForgeModule::new(module, opts);
    fm.dump_ir = dump_ir;
    fm.asm = asm;
    fm.asm_syms = asm_syms;
    fm.assembly_linker = assembly_linker;
    fm.lto = lto;
    fm.lto_private = lto_private;
    fm.whole_crate = true;
    (names.swap_remove(0), fm)
}

#[test]
fn msvc_assembly_uses_a_targeted_clang_driver() {
    let triple = "x86_64-pc-windows-msvc";
    for (cc, program) in [(None, "clang"), (Some("custom-clang".into()), "custom-clang")] {
        let cmd = assembler_command(triple, cc);
        assert_eq!(cmd.get_program(), program);
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-target", triple]);
    }
}

#[test]
fn msvc_assembly_without_clang_falls_back_to_rustc() {
    let rel_src = Path::new("dir").join("m.asm.s");
    let abs_src = std::env::temp_dir().join("dir").join("m.asm.s");
    let msvc = "x86_64-pc-windows-msvc";
    let expected_stub = "#![no_std]\ncore::arch::global_asm!(include_str!(\"m.asm.s\"), options(att_syntax, raw));\n";
    // A C compiler set or clang on PATH keeps the clang driver; other targets never use rustc.
    assert!(rustc_assembler(msvc, true, false, &rel_src).unwrap().is_none());
    assert!(rustc_assembler(msvc, false, true, &rel_src).unwrap().is_none());
    assert!(rustc_assembler("x86_64-pc-windows-gnu", false, false, &rel_src).unwrap().is_none());
    // Both relative and absolute source paths resolve via the sibling filename.
    for src in [&rel_src, &abs_src] {
        let stub = rustc_assembly_stub(src);
        assert!(!stub.contains("dir"), "{stub}");
        assert_eq!(stub, expected_stub);
    }
    // Only a rustc executable triggers the fallback, writing the stub next to `source`.
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Cleanup(std::env::temp_dir().join(format!("forge-msvc-rustc-asm-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let src = dir.0.join("m.asm.s");
    let stub_path = dir.0.join("m.asm.rs");
    assert!(rustc_assembler_with(msvc, false, false, Path::new("/usr/bin/cargo"), &src).unwrap().is_none());
    assert!(!stub_path.exists());
    let rustc = Path::new("/toolchain/bin/rustc");
    let cmd = rustc_assembler_with(msvc, false, false, rustc, &src).unwrap().expect("expected rustc fallback");
    assert_eq!(cmd.get_program(), rustc);
    let args: Vec<_> = cmd.get_args().collect();
    assert_eq!(
        args,
        [
            std::ffi::OsStr::new("--crate-type=lib"),
            std::ffi::OsStr::new("--emit=obj"),
            std::ffi::OsStr::new("--crate-name=forge_asm"),
            std::ffi::OsStr::new("-Cpanic=abort"),
            std::ffi::OsStr::new("--cap-lints=allow"),
            std::ffi::OsStr::new("--target"),
            std::ffi::OsStr::new(msvc),
            stub_path.as_os_str(),
        ]
    );
    assert_eq!(std::fs::read_to_string(&stub_path).unwrap(), expected_stub);
}

#[test]
fn cross_assembly_uses_the_targets_c_compiler() {
    let host = format!("{}-unknown-{}-gnu", std::env::consts::ARCH, std::env::consts::OS);
    let cross = if std::env::consts::ARCH == "aarch64" { "x86_64-unknown-linux-musl" } else { "aarch64-unknown-linux-musl" };
    assert!(!is_cross(&host));
    assert!(is_cross(cross));
    let underscored = format!("CC_{}", cross.replace('-', "_"));
    let cc = |triple: &str, set: &[(&str, &str)]| {
        target_cc(triple, |name| set.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(v)))
    };
    assert_eq!(cc(cross, &[("CC", "host-cc")]), Some("host-cc".into()));
    assert_eq!(cc(cross, &[("CC", "host-cc"), ("TARGET_CC", "t-cc")]), Some("t-cc".into()));
    assert_eq!(cc(cross, &[("TARGET_CC", "t-cc"), (&underscored, "u-cc")]), Some("u-cc".into()));
    // TARGET_CC only applies when cross compiling.
    assert_eq!(cc(&host, &[("TARGET_CC", "t-cc"), ("CC", "host-cc")]), Some("host-cc".into()));
    // An explicit non-Apple compiler is used as is (never passed `-target`, even on macOS hosts).
    let cmd = assembler_command(cross, Some("my-cc".into()));
    assert_eq!(cmd.get_program(), "my-cc");
    assert_eq!(cmd.get_args().count(), 0);
    let gcc = assembler_command("x86_64-unknown-linux-musl", Some("x86_64-linux-musl-gcc".into()));
    assert_eq!(gcc.get_program(), "x86_64-linux-musl-gcc");
    assert_eq!(gcc.get_args().count(), 0);
    // Apple targets still pass `-target`.
    let apple = assembler_command("aarch64-apple-darwin", None);
    assert_eq!(apple.get_args().collect::<Vec<_>>(), ["-target", "aarch64-apple-darwin"]);
}

#[test]
fn whole_program_keys_follow_the_export_contract() {
    use crate::lto::{Exports, Role};
    let m = crate::backend::ir::parse::parse_module("func @f() -> i64 export {\nblock0:\n  v0 = iconst.i64 1\n  return v0\n}\n").unwrap();
    let role = |exports: Option<Exports>, opaque_crates: usize| -> &'static Role {
        let is_dylib = exports.as_ref().is_some_and(|e| e.dylib_export_count().is_some());
        Box::leak(Box::new(Role::Link { paths: Vec::new(), helpers: Vec::new(), localize_statics: false, exports, opaque_crates, is_dylib }))
    };
    let dylib_role = |exports: Option<&[&str]>| -> &'static Role {
        role(exports.map(|e| Exports::new(e.iter().map(|s| s.to_string()))), 0)
    };
    let key = |lto: &'static Role| {
        let mut fm = ForgeModule::new(m.clone(), crate::backend::CompileOptions::default());
        fm.lto = lto;
        whole_program_key(&fm, "cgu", b"compiler", b"1")
    };
    let exe = key(dylib_role(None)).unwrap();
    let dylib = key(dylib_role(Some(&["f"]))).unwrap();
    assert_eq!(key(dylib_role(None)).unwrap(), exe);
    // The same module under a dylib's contract is another program.
    assert_ne!(exe, dylib);
    // The contract is a set: its order and repeats do not matter.
    assert_eq!(key(dylib_role(Some(&["f", "f"]))).unwrap(), dylib);
    assert_eq!(key(dylib_role(Some(&["g", "f"]))).unwrap(), key(dylib_role(Some(&["f", "g"]))).unwrap());
    assert_ne!(key(dylib_role(Some(&["f", "g"]))).unwrap(), dylib);
    // An empty contract is still a dylib's.
    assert_ne!(key(dylib_role(Some(&[]))).unwrap(), exe);
    // Filtering a dylib contract with `FORGE_DYLIB_EXPORTS` changes the key
    // (even when the matched symbol names happen to be identical).
    let filter_a = crate::lto::DylibExportFilter::parse("f").unwrap().unwrap();
    let filter_b = crate::lto::DylibExportFilter::parse("f*").unwrap().unwrap();
    let filtered_a = key(role(Some(Exports::new(["f".to_string(), "g".to_string()]).filter_with(filter_a)), 0)).unwrap();
    let filtered_b = key(role(Some(Exports::new(["f".to_string(), "g".to_string()]).filter_with(filter_b)), 0)).unwrap();
    assert_ne!(filtered_a, dylib);
    assert_ne!(filtered_a, filtered_b);
    // Opaque boundary pins change the executable's cache key too, and follow
    // set semantics regardless of order or duplicates.
    let opaque = key(role(Some(Exports::opaque_boundary(["f".to_string()])), 1)).unwrap();
    assert_ne!(exe, opaque);
    assert_eq!(opaque, key(role(Some(Exports::opaque_boundary(["f".to_string(), "f".to_string()])), 1)).unwrap());
    assert_ne!(opaque, key(role(Some(Exports::opaque_boundary(["f".to_string(), "g".to_string()])), 1)).unwrap());
    assert!(key(&Role::None).is_none());

    // PGO mode and profile content hash must distinguish LTO cache keys so plain,
    // instrumented, and profile-optimized objects never collide.
    let pgo_key = |pgo: crate::backend::PgoMode| {
        let opts = crate::backend::CompileOptions { pgo, ..Default::default() };
        let mut fm = ForgeModule::new(m.clone(), opts);
        fm.lto = dylib_role(None);
        whole_program_key(&fm, "cgu", b"compiler", b"1").unwrap()
    };
    let k_off = pgo_key(crate::backend::PgoMode::Off);
    let k_gen = pgo_key(crate::backend::PgoMode::Gen { output_path: "/tmp/pgo".into(), atomic: false });
    let k_gen_atomic = pgo_key(crate::backend::PgoMode::Gen { output_path: "/tmp/pgo".into(), atomic: true });
    let p1 = std::sync::Arc::new(crate::backend::ir::pgo::PgoProfile::from_entries(vec![
        crate::backend::ir::pgo::FuncProfile { name: "f".into(), cfg_hash: 1, num_blocks: 1, num_counters: 1, counters: vec![10] },
    ]));
    let p2 = std::sync::Arc::new(crate::backend::ir::pgo::PgoProfile::from_entries(vec![
        crate::backend::ir::pgo::FuncProfile { name: "f".into(), cfg_hash: 1, num_blocks: 1, num_counters: 1, counters: vec![20] },
    ]));
    let k_use1 = pgo_key(crate::backend::PgoMode::Use(p1));
    let k_use2 = pgo_key(crate::backend::PgoMode::Use(p2));
    assert_eq!(k_off, exe);
    assert_ne!(k_off, k_gen);
    assert_ne!(k_gen, k_gen_atomic);
    assert_ne!(k_off, k_use1);
    assert_ne!(k_gen, k_use1);
    assert_ne!(k_use1, k_use2);
}

/// Compiling a heap-allocating executable with `-C prefer-dynamic` links
/// dynamically against `libstd` (whose allocator shim exports `__rust_alloc`
/// etc. while keeping `__rdl_alloc` hidden on ELF). The executable must keep
/// calling `__rust_*` instead of redirecting to `__rdl_*`, and link and run
/// cleanly at both `-O0` and `-O2`.
#[test]
fn prefer_dynamic_executable_uses_dylib_allocator_shim() {
    use object::{Object as _, ObjectSymbol as _};
    use std::process::Command;

    let lib_name = if cfg!(target_os = "windows") {
        "rustc_codegen_forge.dll"
    } else if cfg!(target_os = "macos") {
        "librustc_codegen_forge.dylib"
    } else {
        "librustc_codegen_forge.so"
    };
    let plugin = std::env::var_os("FORGE_BACKEND")
        .map(PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            exe.ancestors().take(6).map(|d| d.join(lib_name)).find(|p| p.is_file())
        })
        .or_else(|| {
            let p = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target-plugin/release")
                .join(lib_name);
            p.is_file().then_some(p)
        });
    let Some(plugin) = plugin.filter(|p| p.is_file()) else {
        eprintln!("skipped: {lib_name} not built yet");
        return;
    };

    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let libdir_out = Command::new(&rustc).args(["--print", "target-libdir"]).output().unwrap();
    assert!(libdir_out.status.success(), "rustc --print target-libdir failed");
    let target_libdir = PathBuf::from(String::from_utf8_lossy(&libdir_out.stdout).trim());
    let has_dynamic_std = std::fs::read_dir(&target_libdir).ok().is_some_and(|entries| {
        entries.flatten().any(|e| {
            let name = e.file_name();
            let Some(name) = name.to_str() else { return false };
            if cfg!(target_os = "windows") {
                name.starts_with("std-") && name.ends_with(".dll")
            } else if cfg!(target_os = "macos") {
                name.starts_with("libstd-") && name.ends_with(".dylib")
            } else {
                name.starts_with("libstd-") && name.ends_with(".so")
            }
        })
    });
    if !has_dynamic_std {
        eprintln!("skipped: no dynamic libstd in {}", target_libdir.display());
        return;
    }

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Cleanup(std::env::temp_dir().join(format!("forge-prefer-dynamic-alloc-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();

    let rs_path = dir.0.join("alloc_dyn.rs");
    std::fs::write(
        &rs_path,
        r#"
use std::hint::black_box;

fn main() {
    let mut v: Vec<u64> = Vec::with_capacity(black_box(4));
    for i in 1..=black_box(16u64) {
        v.push(i);
    }
    let zeros = vec![0u8; black_box(64)];
    let mut s = String::from("sum=");
    let sum: u64 = v.iter().sum();
    s.push_str(&sum.to_string());
    let boxed = Box::new((s, zeros.len()));
    println!("{}:{}", boxed.0, boxed.1);
}
"#,
    )
    .unwrap();

    for opt in ["0", "2"] {
        let out_dir = dir.0.join(format!("o{opt}"));
        std::fs::create_dir_all(&out_dir).unwrap();
        let compile = Command::new(&rustc)
            .arg(format!("-Zcodegen-backend={}", plugin.display()))
            .args([
                "--edition=2024",
                "--crate-name=alloc_dyn",
                "-Cprefer-dynamic",
                "-Ccodegen-units=1",
                "--emit=obj,link",
            ])
            .arg(format!("-Copt-level={opt}"))
            .arg(&rs_path)
            .arg("--out-dir")
            .arg(&out_dir)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "rustc -Cprefer-dynamic -O{opt} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&compile.stdout),
            String::from_utf8_lossy(&compile.stderr),
        );

        let obj_path = {
            let o = out_dir.join("alloc_dyn.o");
            if o.is_file() { o } else { out_dir.join("alloc_dyn.obj") }
        };
        let obj_bytes = std::fs::read(&obj_path).unwrap();
        let obj = object::File::parse(obj_bytes.as_slice()).unwrap();
        for sym in obj.symbols() {
            let Ok(name) = sym.name() else { continue };
            for forbidden in ["__rdl_alloc", "__rdl_alloc_zeroed", "__rdl_dealloc", "__rdl_realloc"] {
                assert!(
                    !name.contains(forbidden),
                    "object for -Cprefer-dynamic -O{opt} must not reference `{forbidden}` (found `{name}`)"
                );
            }
        }

        let bin_name = if cfg!(target_os = "windows") { "alloc_dyn.exe" } else { "alloc_dyn" };
        let bin_path = out_dir.join(bin_name);
        let mut run = Command::new(&bin_path);
        if cfg!(target_os = "windows") {
            let mut paths = vec![target_libdir.clone()];
            if let Some(existing) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&existing));
            }
            run.env("PATH", std::env::join_paths(paths).unwrap());
        } else if cfg!(target_os = "macos") {
            run.env("DYLD_LIBRARY_PATH", &target_libdir);
        } else {
            run.env("LD_LIBRARY_PATH", &target_libdir);
        }
        let out = run.output().unwrap();
        assert!(
            out.status.success(),
            "running -Cprefer-dynamic -O{opt} binary failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "sum=136:64");
    }
}

/// `-Zfunction-sections=no` reaches the object writer: a crate's object
/// holds one `.text` section instead of one per function, and the merged
/// code still links and runs.
#[test]
fn function_sections_disabled_shares_the_text_section() {
    use std::process::Command;

    let lib_name = if cfg!(target_os = "windows") {
        "rustc_codegen_forge.dll"
    } else if cfg!(target_os = "macos") {
        "librustc_codegen_forge.dylib"
    } else {
        "librustc_codegen_forge.so"
    };
    let plugin = std::env::var_os("FORGE_BACKEND").map(PathBuf::from).or_else(|| {
        let exe = std::env::current_exe().ok()?;
        exe.ancestors().take(6).map(|d| d.join(lib_name)).find(|p| p.is_file())
    });
    let Some(plugin) = plugin.filter(|p| p.is_file()) else {
        eprintln!("skipped: {lib_name} not built yet");
        return;
    };
    if cfg!(target_os = "macos") {
        // Mach-O functions share one `__text` (subsections via symbols) with
        // or without the flag: there is no per-function section to split.
        eprintln!("skipped: function sections are a no-op on Mach-O");
        return;
    }
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Cleanup(std::env::temp_dir().join(format!("forge-function-sections-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let rs_path = dir.0.join("function_sections.rs");
    std::fs::write(
        &rs_path,
        r#"
#[inline(never)]
#[no_mangle]
pub fn alpha(x: u64) -> u64 {
    x.wrapping_mul(0x9e3779b97f4a7c15).rotate_left(17) ^ 0xdead_beef
}
#[inline(never)]
#[no_mangle]
pub fn beta(x: u64) -> u64 {
    x.wrapping_mul(0x94d049bb133111eb).rotate_left(31) + 7
}

fn main() {
    println!("{} {}", alpha(2), beta(3));
}
"#,
    )
    .unwrap();

    // The object's text sections, for a compile with `flag` and `emit`.
    let compile = |flag: Option<&str>, emit: &str, out: &std::path::Path| {
        let mut cmd = Command::new(&rustc);
        cmd.arg(format!("-Zcodegen-backend={}", plugin.display()))
            .args(["--edition=2021", "--crate-name=function_sections", "-Copt-level=2", "-Ccodegen-units=1"])
            .arg(format!("--emit={emit}"))
            .arg(&rs_path)
            .arg("-o")
            .arg(out);
        if let Some(flag) = flag {
            cmd.arg(flag);
        }
        let compile = cmd.output().unwrap();
        assert!(
            compile.status.success(),
            "rustc {flag:?} --emit={emit} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&compile.stdout),
            String::from_utf8_lossy(&compile.stderr),
        );
    };
    let text_sections = |path: &std::path::Path| -> Vec<String> {
        use object::{Object as _, ObjectSection as _};
        let bytes = std::fs::read(path).unwrap();
        let file = object::File::parse(&*bytes).unwrap();
        file.sections()
            .filter_map(|s| s.name().ok())
            .filter(|n| n.starts_with(".text"))
            .map(str::to_string)
            .collect()
    };

    // `.text.unlikely.` holds cold code in both modes; count the rest.
    let hot = |v: &[String]| v.iter().filter(|n| !n.starts_with(".text.unlikely")).count();
    let split = dir.0.join("split.o");
    compile(None, "obj", &split);
    let split = text_sections(&split);
    assert!(hot(&split) > 1, "without the flag every function has its own section: {split:?}");

    let shared = dir.0.join("shared.o");
    compile(Some("-Zfunction-sections=no"), "obj", &shared);
    let shared = text_sections(&shared);
    assert_eq!(hot(&shared), 1, "with the flag all functions share one `.text`: {shared:?}");

    // The merged sections still link and run.
    let exe = dir.0.join("shared");
    compile(Some("-Zfunction-sections=no"), "link", &exe);
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success(), "running the merged binary failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "16637982751713773106 11297731430843969183",
    );
}

/// `-Z merge-functions=disabled` stops identical code folding: two functions
/// with the same machine code keep distinct addresses, as they do with
/// LLVM's MergeFunctions pass off. Without it they are folded, as LLVM folds
/// them by default.
#[test]
fn merge_functions_disabled_keeps_function_addresses_distinct() {
    use std::process::Command;

    let lib_name = if cfg!(target_os = "windows") {
        "rustc_codegen_forge.dll"
    } else if cfg!(target_os = "macos") {
        "librustc_codegen_forge.dylib"
    } else {
        "librustc_codegen_forge.so"
    };
    let plugin = std::env::var_os("FORGE_BACKEND").map(PathBuf::from).or_else(|| {
        let exe = std::env::current_exe().ok()?;
        exe.ancestors().take(6).map(|d| d.join(lib_name)).find(|p| p.is_file())
    });
    let Some(plugin) = plugin.filter(|p| p.is_file()) else {
        eprintln!("skipped: {lib_name} not built yet");
        return;
    };
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Cleanup(std::env::temp_dir().join(format!("forge-merge-functions-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let rs_path = dir.0.join("merge_functions.rs");
    std::fs::write(
        &rs_path,
        r#"
use std::hint::black_box;

#[inline(never)]
#[no_mangle]
pub fn fold_a(x: u64) -> u64 {
    x.wrapping_mul(0x9e3779b97f4a7c15).rotate_left(17) ^ 0xdead_beef
}
#[inline(never)]
#[no_mangle]
pub fn fold_b(x: u64) -> u64 {
    x.wrapping_mul(0x9e3779b97f4a7c15).rotate_left(17) ^ 0xdead_beef
}

fn main() {
    // `black_box`: the addresses are compared at run time, not folded.
    let a = black_box(fold_a as usize);
    let b = black_box(fold_b as usize);
    println!("{}", a == b);
}
"#,
    )
    .unwrap();

    for (flag, folded) in [(None, true), (Some("-Zmerge-functions=disabled"), false)] {
        let exe = dir.0.join(if folded { "folded" } else { "distinct" });
        let mut cmd = Command::new(&rustc);
        cmd.arg(format!("-Zcodegen-backend={}", plugin.display()))
            .args(["--edition=2021", "--crate-name=merge_functions", "-Copt-level=2", "-Ccodegen-units=1"])
            .arg(&rs_path)
            .arg("-o")
            .arg(&exe);
        if let Some(flag) = flag {
            cmd.arg(flag);
        }
        let compile = cmd.output().unwrap();
        assert!(
            compile.status.success(),
            "rustc {flag:?} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&compile.stdout),
            String::from_utf8_lossy(&compile.stderr),
        );
        let run = Command::new(&exe).output().unwrap();
        assert!(run.status.success(), "running the {flag:?} binary failed");
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            folded.to_string(),
            "with {flag:?}, two identical functions {} share one address",
            if folded { "must" } else { "must not" },
        );
    }
}

/// Assembles the module's assembly text (`global_asm!` and the wrappers of
/// out-of-line `asm!` blocks, each wrapper once) with the system assembler
/// into an object next to the module's own. wasm32 assembly that only
/// defines tags is assembled here.
fn assemble_text(
    output_filenames: &rustc_session::config::OutputFilenames,
    name: &str,
    module: &ForgeModule,
) -> Result<Option<PathBuf>, String> {
    let asm = &module.asm;
    if asm.is_empty() {
        return Ok(None);
    }
    let mut text = String::new();
    let mut seen = FxHashSet::default();
    for (sym, t) in asm {
        if sym.is_empty() || seen.insert(sym) {
            text.push_str(t);
            text.push('\n');
        }
    }
    let triple = &module.opts.triple;
    // Role::Write excludes incremental builds, which restore the name `asm.o`.
    let generated = matches!(module.lto, crate::lto::Role::Write(_))
        && module.whole_crate && module.assembly_linker.is_none()
        && triple.starts_with("x86_64-") && triple.contains("-linux-")
        && module.asm_syms.is_empty() && asm.iter().all(|(sym, _)| sym.starts_with("__forge_asm_x86_"));
    let extension = if generated { crate::lto::GENERATED_ASM_EXT } else { "asm.o" };
    let object = output_filenames.temp_path_ext_for_cgu(extension, name);
    // Assembly that only defines tags (std's `__cpp_exception`) needs no
    // assembler, and the host's may not know wasm32 (Apple's clang, MSVC's).
    if triple.starts_with("wasm32-")
        && let Some(bytes) = crate::backend::assemble_wasm_tags(&text)
    {
        std::fs::write(&object, bytes).map_err(|e| format!("error writing assembly object file: {e}"))?;
        return Ok(Some(object));
    }
    let source = output_filenames.temp_path_ext_for_cgu("asm.s", name);
    std::fs::write(&source, text).map_err(|e| format!("error writing assembly file: {e}"))?;
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    if let Some(rustc) = &module.pinned_probe_assembler {
        // This always uses the admitted rustc's integrated assembler, never
        // CC/PATH selection. The child contains no Rust function bodies.
        let out = rustc_global_assembler("x86_64-unknown-none", rustc, &source)
            .and_then(|mut cmd| cmd.env_clear().arg("-o").arg(&object).output());
        let _ = std::fs::remove_file(source.with_extension("rs"));
        let _ = std::fs::remove_file(&source);
        return match out {
            Ok(out) if out.status.success() => Ok(Some(object)),
            Ok(_) | Err(_) => Err(format!("pinned stack-probe assembler refused CGU {name}")),
        };
    }
    // Both errors start like a failure of Forge's own code generation, so
    // `forge` gives the crate to LLVM, whose integrated assembler takes
    // what the system one may not (#258).
    let out = run_assembler(triple, &source, &object)
        .map_err(|e| format!("forge failed to compile {name}: cannot run the system assembler: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "forge failed to compile {name}: the system assembler failed on its assembly ({}):\n{}",
            source.display(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let _ = std::fs::remove_file(&source);
    Ok(Some(object))
}

/// rustc publishes the regular object for --emit=obj and inserts regular CGUs
/// into rlibs. When requested, put assembly in the same native object before
/// publication; section KEEP cannot select an otherwise lazy archive member.
/// The whole-program cache holds only the pre-join Rust object.
fn finish_assembly(
    output: &rustc_session::config::OutputFilenames,
    name: &str,
    object: &std::path::Path,
    assembly: Option<PathBuf>,
    linker: Option<&std::path::Path>,
    triple: &str,
    save_temps: bool,
) -> Result<Option<PathBuf>, String> {
    let (Some(asm), Some(linker)) = (&assembly, linker) else { return Ok(assembly) };
    let joined = output.temp_path_ext_for_cgu("joined.o", name);
    let mut cmd = std::process::Command::new(linker);
    if triple.contains("-apple-") {
        // A private external may be referenced by a different CGU or by
        // the eventual C linker. ld -r localizes it unless asked to keep it.
        cmd.args(["-target", triple, "-nostdlib", "-Wl,-r,-keep_private_externs"]);
    } else if triple == "x86_64-pc-windows-gnu" {
        cmd.args(["-nostdlib", "-r"]);
    } else {
        cmd.args(["-flavor", "gnu", "-r"]);
    }
    let out = run_object_tool(&mut cmd, &[object, asm], &joined)
        .map_err(|e| format!("cannot run {} to combine the objects for {name}: {e}", linker.display()))?;
    if !out.status.success() {
        return Err(format!("cannot combine the objects for {name}: {}", String::from_utf8_lossy(&out.stderr)));
    }
    // `ld -r` / `rust-lld -flavor gnu -r` keeps SHT_LLVM_ADDRSIG sections with
    // `sh_link = 0` and stale symbol indices, triggering noisy `lld --icf=safe`
    // warnings on final link. Neutralize them in the joined ELF object.
    if !triple.contains("-apple-") && !triple.contains("-windows-")
        && let Ok(mut joined_bytes) = std::fs::read(&joined)
    {
        forge::neutralize_unlinked_elf_addrsig(&mut joined_bytes);
        let _ = std::fs::write(&joined, &joined_bytes);
    }
    std::fs::rename(&joined, object).map_err(|e| format!("cannot publish the combined object for {name}: {e}"))?;
    if !save_temps {
        let _ = std::fs::remove_file(asm);
    }
    Ok(None)
}

/// The CGUs of an optimized crate that stay separate (`lto = "off"`) each
/// copy the bodies they share, which makes a large unwinding program much
/// larger for hardly any speed. Only where this is measured: AArch64 macOS.
fn inline_policy(module: &ForgeModule) -> crate::backend::InlinePolicy {
    if matches!(module.opts.inline_policy, crate::backend::InlinePolicy::Size | crate::backend::InlinePolicy::MinSize) {
        return module.opts.inline_policy;
    }
    let decls = &module.module.decls;
    let triple = &module.opts.triple;
    let measured = (triple.starts_with("arm64") || triple.starts_with("aarch64")) && triple.contains("-apple-macosx");
    if measured
        && !module.whole_crate
        && !decls.whole_program
        && decls.unwind
        && matches!(module.opts.opt_level, crate::backend::OptLevel::O3)
    {
        crate::backend::InlinePolicy::ShareCallees
    } else {
        crate::backend::InlinePolicy::Default
    }
}

/// `--emit=llvm-ir`: Forge has no LLVM IR, so the file rustc expects for a
/// regular codegen unit holds the unit's Forge IR as lowered from MIR. rustc
/// copies the file of a single unit to the crate's `.ll` output and fails
/// when it is missing.
fn emit_ir_text(
    output_filenames: &rustc_session::config::OutputFilenames,
    module: &ForgeModule,
    kind: ModuleKind,
    name: &str,
) -> Result<Option<PathBuf>, String> {
    if kind != ModuleKind::Regular || !output_filenames.outputs.contains_key(&OutputType::LlvmAssembly) {
        return Ok(None);
    }
    let path = output_filenames.temp_path_for_cgu(OutputType::LlvmAssembly, name);
    let text = ir_text(name, &module.module);
    std::fs::write(&path, text).map_err(|e| format!("error writing {}: {e}", path.display()))?;
    Ok(Some(path))
}

/// The text of an `--emit=llvm-ir` file.
fn ir_text(name: &str, module: &crate::backend::ir::Module) -> String {
    format!("; Forge IR of codegen unit {name} (rustc_codegen_forge emits no LLVM IR)\n{module}")
}

fn emit_module(
    output_filenames: &rustc_session::config::OutputFilenames,
    save_temps: bool,
    prof: &SelfProfilerRef,
    module: ForgeModule,
    kind: ModuleKind,
    name: String,
) -> Result<CompiledModule, String> {
    let mut module = module;
    if module.assembly_linker.is_some()
        && colocate_freestanding_x86_asm(&module.opts.triple)
        && matches!(module.lto, crate::lto::Role::Write(_))
    {
        // Forge's cross-crate LTO does not carry ordinary global assembly.
        // Once joined, no .asm.o tells the consumer to keep the archive opaque,
        // and literal asm need not name any Rust symbols via sym operands.
        // Do not publish deferred code or a mergeable sidecar. lto::role
        // has already removed any stale sidecar for this rlib.
        module.lto = &crate::lto::Role::None;
    }
    let ir_file = emit_ir_text(output_filenames, &module, kind, &name)?;
    let is_dylib = matches!(module.lto, crate::lto::Role::Link { is_dylib: true, .. });
    let mut cache = whole_program_cache(&module, &name);
    if let Some((object, hint)) = &cache {
        let tmp_file = output_filenames.temp_path_for_cgu(OutputType::Object, &name);
        let drop_path = is_dylib.then(|| crate::lto::linked_drop_path(&tmp_file));
        let cache_drop = is_dylib.then(|| crate::lto::cache_linked_drop_path(object));
        let cached_drop = match &cache_drop {
            Some(path) => crate::lto::cache_get_linked_drop(path),
            None => Some(Vec::new()),
        };
        if let Some(drop_payload) = cached_drop
            && let Some(len) = crate::lto::cache_get(object, &tmp_file)
        {
            // Its age is what `forge store gc` goes by.
            let now = std::time::SystemTime::now();
            let _ = std::fs::File::options().write(true).open(object).and_then(|f| f.set_modified(now));
            if let Some(path) = &cache_drop {
                let _ = std::fs::File::options().write(true).open(path).and_then(|f| f.set_modified(now));
            }
            crate::lto::cache_note(object, hint);
            if let Some(path) = &drop_path {
                crate::lto::write_linked_drop_bytes(path, &drop_payload)?;
            }
            if let crate::lto::Role::Link { paths, helpers, .. } = module.lto {
                remember_merged(paths, helpers);
            }
            let asm_object = assemble_text(output_filenames, &name, &module)?;
            let asm_object = finish_assembly(output_filenames, &name, &tmp_file, asm_object, module.assembly_linker.as_deref(), &module.opts.triple, save_temps)?;
            if crate::env_flag("FORGE_TIME") {
                eprintln!("[forge] cgu {name}: whole program from the store, {len} bytes");
            }
            return Ok(CompiledModule {
                name,
                kind,
                object: Some(tmp_file),
                global_asm_object: asm_object,
                dwarf_object: None,
                bytecode: None,
                assembly: None,
                llvm_ir: ir_file,
                #[cfg(not(forge_rustc_1_100))]
                links_from_incr_cache: Vec::new(),
            });
        }
        // A failed copy can leave a partial or read-only output behind.
        let _ = std::fs::remove_file(&tmp_file);
        if let Some(path) = &drop_path {
            let _ = std::fs::remove_file(path);
        }
    }
    whole_program(&mut module, &name, &mut cache)?;
    module.opts.inline_policy = inline_policy(&module);
    let t0 = Instant::now();
    if module.dump_ir {
        eprintln!("; ===== module {name} =====\n{}", module.module);
    }
    let n_funcs = module.module.defined_funcs().count();
    let is_whole_program = module.module.decls.whole_program;
    let dropped_linked = std::mem::take(&mut module.dropped_linked_symbols);
    let drop_payload = (is_whole_program && is_dylib).then(|| crate::lto::encode_linked_drop(&dropped_linked));
    let asm_object = assemble_text(output_filenames, &name, &module)?;
    // A library's module for the whole-program mode: what the optimizer
    // made of it before the late pipeline.
    let stub = crate::lto::stub().filter(|_| module.whole_crate && !module.dump_ir && module.assembly_linker.is_none());
    let hooked = module.whole_crate && matches!(module.lto, crate::lto::Role::Write(_)) && !lto_raw(&module);
    let mut library = match module.lto {
        crate::lto::Role::Write(path) if hooked && !module.dump_ir => {
            crate::lto::library::Entry::for_module(
                &module.module, &module.opts, &name, stub.as_deref(), &module.lto_private, &module.asm_syms,
            ).map(|entry| (entry, path))
        }
        _ => None,
    };
    let want_digest = library.is_some();
    let written_digest: std::cell::Cell<Option<[u8; 32]>> = std::cell::Cell::new(None);
    let write_lto = |m: &crate::backend::ir::Module| {
        let crate::lto::Role::Write(path) = module.lto else { return Err("missing library module path".into()) };
        let t = Instant::now();
        let target = stub.as_ref().map(|_| module.opts.triple.as_str());
        let (id, digest) = crate::lto::write_as_with_digest(
            path,
            m,
            &module.lto_private,
            &module.asm_syms,
            level_number(module.opts.opt_level),
            opt_size_of(module.opts.inline_policy),
            target,
            want_digest,
        )?;
        written_digest.set(digest);
        if crate::env_flag("FORGE_TIME") {
            eprintln!("[forge] {name}: wrote LTO module {} in {:?}", path.display(), t.elapsed());
        }
        Ok::<_, String>(id)
    };
    let tmp_file = output_filenames.temp_path_for_cgu(OutputType::Object, &name);
    let mut obj_written = false;
    let bytes = if let Some(bytes) = library.as_ref().and_then(|(entry, path)| entry.restore(path)) {
        library = None;
        if crate::env_flag("FORGE_TIME") {
            eprintln!("[forge] {name}: reused optimized library IR");
        }
        bytes
    } else if let (true, Some(marker)) = (hooked, stub.as_deref()) {
        let mut write_stub = |m: &crate::backend::ir::Module| write_lto(m).map(|id| format!("{marker}_{id}"));
        prof.generic_activity_with_arg("forge compile module", &*name)
            .run(|| crate::backend::compile_module_deferred_with_marker(module.module, &module.opts, &mut write_stub))
            .map_err(|e| format!("forge failed to compile {name}: {e}"))?
    } else {
        let mut written = Ok(());
        let mut hook = |m: &crate::backend::ir::Module| written = write_lto(m).map(drop);
        let hook: Option<&mut dyn FnMut(&crate::backend::ir::Module)> = if hooked { Some(&mut hook) } else { None };
        let body_cache = cache.as_ref().filter(|_| is_whole_program).and_then(|(object, _)| {
            let mut key = crate::lto::Key::new();
            key.field(std::env::var_os("__FORGE_LTO_CACHE_ID")?.as_encoded_bytes());
            key.field(module.opts.triple.as_bytes());
            key.field(name.as_bytes());
            Some(object.with_file_name(format!("{}.bodies", key.hex())))
        });
        let mut write_err: Option<std::io::Error> = None;
        let (bytes, _) = prof.generic_activity_with_arg("forge compile module", &*name)
            .run(|| forge_ir::body_cache::with_body_cache(body_cache, || {
                let res = crate::backend::compile_module_hooked(module.module, &module.opts, hook);
                if let Ok((bytes, _)) = &res {
                    if let (Some((object, hint)), true) = (&cache, is_whole_program) {
                        if let Some(payload) = drop_payload.as_deref() {
                            let cache_drop = crate::lto::cache_linked_drop_path(object);
                            if crate::lto::cache_put_linked_drop(&cache_drop, payload) {
                                crate::lto::cache_put(object, hint, bytes);
                            }
                        } else {
                            crate::lto::cache_put(object, hint, bytes);
                        }
                    }
                    // Overlap writing the object file to disk with any
                    // background FunctionCache publish threads.
                    match std::fs::write(&tmp_file, bytes) {
                        Ok(()) => obj_written = true,
                        Err(e) => write_err = Some(e),
                    }
                }
                res
            }))
            .map_err(|e| format!("forge failed to compile {name}: {e}"))?;
        if let Some(e) = write_err {
            return Err(format!("error writing object file: {e}"));
        }
        written?;
        bytes
    };
    if let Some((entry, path)) = library {
        if let Some(digest) = written_digest.get() {
            entry.publish_with_digest(&digest, &bytes);
        } else {
            entry.publish(path, &bytes);
        }
    }
    if !obj_written {
        std::fs::write(&tmp_file, &bytes).map_err(|e| format!("error writing object file: {e}"))?;
    }
    let drop_path = crate::lto::linked_drop_path(&tmp_file);
    if let Some(payload) = drop_payload.as_deref() {
        crate::lto::write_linked_drop_bytes(&drop_path, payload)?;
    } else {
        let _ = std::fs::remove_file(&drop_path);
    }
    let asm_object = finish_assembly(output_filenames, &name, &tmp_file, asm_object, module.assembly_linker.as_deref(), &module.opts.triple, save_temps)?;
    if crate::env_flag("FORGE_TIME") {
        eprintln!("[forge] cgu {name}: {n_funcs} fns, {} bytes, backend {:?}", bytes.len(), t0.elapsed());
    }
    Ok(CompiledModule {
        name,
        kind,
        object: Some(tmp_file),
        global_asm_object: asm_object,
        dwarf_object: None,
        bytecode: None,
        assembly: None,
        llvm_ir: ir_file,
        #[cfg(not(forge_rustc_1_100))]
        links_from_incr_cache: Vec::new(),
    })
}

#[derive(Copy, Clone)]
pub(crate) struct ForgeDriver;

impl ExtraBackendMethods for ForgeDriver {
    type Module = ForgeModule;

    fn codegen_allocator<'tcx>(&self, tcx: TyCtxt<'tcx>, _module_name: &str, methods: &[AllocatorMethod]) -> ForgeModule {
        let mut mcx = ModuleCx::new(tcx);
        crate::shims::codegen_allocator(&mut mcx, methods);
        ForgeModule::new(mcx.module, compile_options(tcx))
    }

    #[cfg(forge_rustc_1_100)]
    fn compile_codegen_unit(
        &self,
        tcx: TyCtxt<'_>,
        cgu_name: Symbol,
        _bitcode_needed: bool,
    ) -> (ModuleCodegen<ForgeModule>, u64) {
        compile_codegen_unit_impl(tcx, cgu_name)
    }

    #[cfg(not(forge_rustc_1_100))]
    fn compile_codegen_unit(
        &self,
        tcx: TyCtxt<'_>,
        cgu_name: Symbol,
    ) -> (ModuleCodegen<ForgeModule>, u64) {
        compile_codegen_unit_impl(tcx, cgu_name)
    }
}

fn compile_codegen_unit_impl(tcx: TyCtxt<'_>, cgu_name: Symbol) -> (ModuleCodegen<ForgeModule>, u64) {
    let start_time = Instant::now();
    let dep_node = tcx.codegen_unit(cgu_name).codegen_dep_node(tcx);
    let (module, _) = tcx.dep_graph.with_task(
        dep_node,
        tcx,
        || {
            let ahead = take_lowered_cgu(cgu_name).unwrap_or_else(|()| tcx.dcx().fatal(format!(
                "Forge audited CGU missing or already consumed: {cgu_name}"
            )));
            let m = ahead.unwrap_or_else(|| codegen_cgu(tcx, cgu_name));
            ModuleCodegen::new_regular(cgu_name.as_str().to_owned(), m)
        },
        Some(rustc_middle::dep_graph::hash_result),
    );
    let elapsed = start_time.elapsed();
    if crate::env_flag("FORGE_TIME") {
        eprintln!("[forge] cgu {cgu_name}: MIR->IR {elapsed:?}");
    }
    (module, elapsed.as_nanos() as u64)
}

fn run_thin_lto_impl(
    prof: &SelfProfilerRef,
    dcx: rustc_errors::DiagCtxtHandle<'_>,
    modules: Vec<ThinLtoInput<ForgeDriver>>,
) -> (Vec<ThinModule<ForgeDriver>>, Vec<WorkProduct>) {
    let _timer = prof.generic_activity("forge_link_cgus");
    let inputs = modules.into_iter().map(|input| {
        let ThinLtoInput::Red { name, buffer: SerializedModule::Local(buf) } = input else {
            dcx.fatal("rustc_codegen_forge: cached LTO modules are not supported");
        };
        (name, buf.0.into_inner().unwrap().expect("module taken twice"))
    }).collect();
    let (name, fm) = link_cgus(dcx, inputs);
    let merged = ForgeBuffer(std::sync::Mutex::new(Some(fm)));
    let name = std::ffi::CString::new(name).unwrap();
    let shared = Arc::new(ThinShared { data: (), modules: vec![SerializedModule::Local(merged)], module_names: vec![name] });
    (vec![ThinModule { shared, idx: 0 }], vec![])
}

impl WriteBackendMethods for ForgeDriver {
    type Module = ForgeModule;
    type ModuleBuffer = ForgeBuffer;
    type TargetMachine = ();
    type ThinData = ();

    #[cfg(forge_rustc_2026_11_09)]
    fn target_machine_factory(&self, _sess: &Session) -> TargetMachineFactoryFn<Self> {
        Arc::new(|_, _| ())
    }

    #[cfg(all(forge_rustc_1_100, not(forge_rustc_2026_11_09)))]
    fn target_machine_factory(&self, _sess: &Session, _opt_level: OptLevel) -> TargetMachineFactoryFn<Self> {
        Arc::new(|_, _| ())
    }

    #[cfg(not(forge_rustc_1_100))]
    fn target_machine_factory(&self, _sess: &Session, _opt_level: OptLevel, _target_features: &[String]) -> TargetMachineFactoryFn<Self> {
        Arc::new(|_, _| ())
    }

    /// `-C lto=fat` (cargo's `lto = true`): every CGU of the crate, and its
    /// allocator shim, in one module, which the whole-program step (see
    /// `crate::lto`) links with its dependencies' Forge IR. What has none
    /// is linked from its rlib (`crate::lto::relink_upstream_objects`).
    fn optimize_and_codegen_fat_lto(
        sess: &Session,
        cgcx: &CodegenContext,
        shared_emitter: &SharedEmitter,
        _tm_factory: TargetMachineFactoryFn<Self>,
        _exported_symbols_for_lto: &[String],
        _each_linked_rlib_for_lto: &[PathBuf],
        modules: Vec<FatLtoInput<Self>>,
    ) -> CompiledModule {
        let dcx = DiagCtxt::new(Box::new(shared_emitter.clone()));
        let dcx = dcx.handle();
        let _timer = sess.prof.generic_activity("forge_link_cgus");
        let inputs = modules.into_iter().map(|input| match input {
            FatLtoInput::InMemory(m) => (m.name, m.module_llvm),
            FatLtoInput::Serialized { .. } => dcx.fatal("rustc_codegen_forge: cached LTO modules are not supported"),
        }).collect();
        let (name, module) = link_cgus(dcx, inputs);
        emit_module(&cgcx.output_filenames, cgcx.save_temps, &sess.prof, module, ModuleKind::Regular, name)
            .unwrap_or_else(|err| dcx.fatal(err))
    }

    #[cfg(forge_rustc_1_102)]
    fn run_thin_lto(
        _cgcx: &CodegenContext,
        prof: &SelfProfilerRef,
        _incr_comp_session: Option<&BorrowedIncrCompSession>,
        dcx: rustc_errors::DiagCtxtHandle<'_>,
        _exported_symbols_for_lto: &[String],
        _each_linked_rlib_for_lto: &[PathBuf],
        modules: Vec<ThinLtoInput<Self>>,
    ) -> (Vec<ThinModule<Self>>, Vec<WorkProduct>) {
        run_thin_lto_impl(prof, dcx, modules)
    }

    #[cfg(not(forge_rustc_1_102))]
    fn run_thin_lto(
        _cgcx: &CodegenContext,
        prof: &SelfProfilerRef,
        dcx: rustc_errors::DiagCtxtHandle<'_>,
        _exported_symbols_for_lto: &[String],
        _each_linked_rlib_for_lto: &[PathBuf],
        modules: Vec<ThinLtoInput<Self>>,
    ) -> (Vec<ThinModule<Self>>, Vec<WorkProduct>) {
        run_thin_lto_impl(prof, dcx, modules)
    }

    fn optimize(
        _cgcx: &CodegenContext,
        _prof: &SelfProfilerRef,
        _shared_emitter: &SharedEmitter,
        _module: &mut ModuleCodegen<Self::Module>,
        _config: &ModuleConfig,
    ) {
    }

    fn optimize_and_codegen_thin(
        cgcx: &CodegenContext,
        prof: &SelfProfilerRef,
        shared_emitter: &SharedEmitter,
        _tm_factory: TargetMachineFactoryFn<Self>,
        thin: ThinModule<Self>,
    ) -> CompiledModule {
        let dcx = DiagCtxt::new(Box::new(shared_emitter.clone()));
        let SerializedModule::Local(buf) = &thin.shared.modules[thin.idx] else { unreachable!() };
        let module = buf.0.lock().unwrap().take().expect("module taken twice");
        emit_module(&cgcx.output_filenames, cgcx.save_temps, prof, module, ModuleKind::Regular, thin.name().to_owned())
            .unwrap_or_else(|err| dcx.handle().fatal(err))
    }

    fn codegen(
        cgcx: &CodegenContext,
        prof: &SelfProfilerRef,
        shared_emitter: &SharedEmitter,
        module: ModuleCodegen<Self::Module>,
        _config: &ModuleConfig,
    ) -> CompiledModule {
        let dcx = DiagCtxt::new(Box::new(shared_emitter.clone()));
        emit_module(&cgcx.output_filenames, cgcx.save_temps, prof, module.module_llvm, module.kind, module.name)
            .unwrap_or_else(|err| dcx.handle().fatal(err))
    }

    fn serialize_module(module: Self::Module, _is_thin: bool) -> Self::ModuleBuffer {
        ForgeBuffer(std::sync::Mutex::new(Some(module)))
    }
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_rint_stage<'tcx>(
    tcx: TyCtxt<'tcx>,
    stage: &rustc_data_structures::fx::FxHashSet<rustc_middle::ty::Instance<'tcx>>,
    div: rustc_middle::ty::Instance<'tcx>,
    tracked: [rustc_middle::ty::Instance<'tcx>; 2],
    groups: std::collections::BTreeMap<u8, Vec<(rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage)>>,
) -> Result<(), forge::Error> {
    use object::{Object, ObjectSymbol};
    let fail = |s: &str| forge::Error(format!("original rounding stage: {s}"));
    let mut options = compile_options(tcx);
    options.verify = true;
    let export = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_TEST_OBJECTS");
    let mut outputs = Vec::new();
    for (group, items) in groups {
        let mut cx = ModuleCx::new(tcx);
        cx.quad_rint_stage = stage.clone();
        cx.quad_rint_tracked.extend(tracked);
        cx.quad_div_stage.insert(div);
        for &(item, linkage) in &items { cx.declare_instance(item, linkage); }
        for &(item, _) in &items {
            eprintln!("QRI_STAGE_LOWER\t{group:02}\t{}", crate::instance_symbol_name(tcx, item));
            crate::base::codegen_fn(&mut cx, item);
        }
        cx.finalize_constants();
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        let bytes = crate::backend::compile_module(cx.module, &options)
            .map_err(|e| fail(&format!("native .{group:02}: {e}")))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
            || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected native object format")); }
        for symbol in obj.symbols().filter(|s| s.is_undefined()) {
            if let Ok(name) = symbol.name() && !name.is_empty() {
                eprintln!("QRI_STAGE_IMPORT\t{group:02}\t{name}");
            }
        }
        eprintln!("QRI_STAGE_NATIVE\t{group:02}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
        if export { outputs.push((group, bytes)); }
    }
    if export {
        use std::io::Write;
        let dir = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output dir"))?
            .join("rounding-witness");
        std::fs::create_dir(&dir).map_err(|e| fail(&e.to_string()))?;
        for (cgu, bytes) in outputs {
            std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("rint-{cgu:02}.o")))
                .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
        }
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_original_fmod_stage<'tcx>(
    tcx: TyCtxt<'tcx>,
    stage: rustc_data_structures::fx::FxHashSet<rustc_middle::ty::Instance<'tcx>>,
    div: rustc_middle::ty::Instance<'tcx>,
    mul: Option<rustc_middle::ty::Instance<'tcx>>,
    groups: std::collections::BTreeMap<u8, Vec<(rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage)>>,
    int_only: bool,
) -> Result<(), forge::Error> {
    use object::{Object, ObjectSymbol};
    let fail = |s: &str| forge::Error(format!("original fmod stage: {s}"));
    let mut options = compile_options(tcx);
    options.verify = true;
    let export = int_only || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_STAGE_OBJECTS");
    let mut objects = Vec::new();
    for (group, items) in groups {
        let mut cx = ModuleCx::new(tcx);
        if !int_only {
            cx.quad_fmod_stage = stage.clone();
            cx.quad_rint_tracked.extend(mul);
            cx.quad_div_stage.insert(div);
        }
        for &(item, linkage) in &items { cx.declare_instance(item, linkage); }
        for &(item, _) in &items {
            eprintln!("QFM_STAGE_LOWER\t{group:02}\t{}", crate::instance_symbol_name(tcx, item));
            crate::base::codegen_fn(&mut cx, item);
        }
        cx.finalize_constants();
        if !cx.asm.is_empty() || !cx.asm_syms.is_empty() {
            return Err(fail("unexpected out-of-line assembly or symbol"));
        }
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        let bytes = crate::backend::compile_module(cx.module, &options)
            .map_err(|e| fail(&format!("native .{group:02}: {e}")))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
            || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected native object format")); }
        for symbol in obj.symbols().filter(|s| s.is_undefined()) {
            if let Ok(name) = symbol.name() && !name.is_empty() {
                eprintln!("QFM_STAGE_IMPORT\t{group:02}\t{name}");
            }
        }
        eprintln!("QFM_STAGE_NATIVE\t{group:02}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
        if export { objects.push((group, bytes)); }
    }
    if export {
        use std::io::Write;
        let dir = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
            .join(if int_only { "fmod-int-witness" } else { "fmod-witness" });
        std::fs::create_dir(&dir).map_err(|e| fail(&e.to_string()))?;
        for (group, bytes) in objects {
            std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{}-{group:02}.o", if int_only { "int" } else { "fmod" })))
                .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
        }
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_constructor<'tcx>(
    tcx: TyCtxt<'tcx>,
    constructor: rustc_middle::ty::Instance<'tcx>,
) -> Result<(), forge::Error> {
    use forge_ir::{Linkage, Type};
    use object::{Object, ObjectSymbol};
    use std::io::Write;
    let fail = |s: &str| forge::Error(format!("Complex constructor: {s}"));
    let before = ModuleCx::new(tcx);
    let old = crate::abi::sig_from_fn_abi(tcx, before.fn_abi(constructor));
    let mut cx = ModuleCx::new(tcx);
    cx.quad_complex_constructor = Some(constructor);
    let root = cx.declare_instance(constructor, Linkage::Hidden);
    crate::base::codegen_fn(&mut cx, constructor);
    cx.finalize_constants();
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let decl = cx.module.decls.func(root);
    if cx.module.defined_funcs().count() != 1 || !decl.nounwind || !decl.sig.returns.is_empty()
        || !old.returns.is_empty() || old.params.len() != 3 || decl.sig.params.len() != 5
        || old.params[0] != decl.sig.params[0]
        || !decl.sig.params[1..].iter().map(|x| x.ty).eq([Type::I64; 4])
        || !cx.module.decls.datas.is_empty() || !cx.asm.is_empty()
    { return Err(fail(&format!("expected one original sret pointer and four native scalar limbs: {:?} -> {:?}, nounwind={}", old, decl.sig, decl.nounwind))); }
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    if obj.architecture() != object::Architecture::X86_64 || obj.format() != object::BinaryFormat::Elf
        || obj.kind() != object::ObjectKind::Relocatable || obj.symbols().any(|s| s.is_undefined() && s.name().is_ok_and(|n| !n.is_empty()))
        || !obj.symbols().filter(|s| s.is_definition() && s.is_global()).filter_map(|s| s.name().ok())
            .eq([crate::instance_symbol_name(tcx, constructor)])
    { return Err(fail("unexpected object owner or import")); }
    eprintln!("QCD_CONSTRUCTOR_NATIVE	{}	{}", bytes.len(), blake3::hash(&bytes).to_hex());
    let dir = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?;
    std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join("complex-new-08.o"))
        .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_boundary<'tcx>(
    tcx: TyCtxt<'tcx>,
    public: rustc_middle::ty::Instance<'tcx>,
    generic: rustc_middle::ty::Instance<'tcx>,
    div: rustc_middle::ty::Instance<'tcx>,
    tracked: [rustc_middle::ty::Instance<'tcx>; 3],
    types: rustc_data_structures::fx::FxHashSet<rustc_middle::ty::Instance<'tcx>>,
    items: &[(rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage)],
    witness: bool,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Type};
    use object::{Object, ObjectSymbol};
    let fail = |s: &str| forge::Error(format!("Complex boundary: {s}"));
    let mut cx = ModuleCx::new(tcx);
    cx.quad_complex_stage = types;
    cx.quad_div_stage.insert(div);
    cx.quad_rint_tracked.extend(tracked);
    for &(i, linkage) in items { cx.declare_instance(i, linkage); }
    for &(i, _) in items { crate::base::codegen_fn(&mut cx, i); }
    cx.finalize_constants();
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let public_id = cx.instances[&public];
    let generic_id = cx.instances[&generic];
    let original = ModuleCx::new(tcx);
    for (root, id) in [(public, public_id), (generic, generic_id)] {
        let old = crate::abi::sig_from_fn_abi(tcx, original.fn_abi(root));
        let decl = cx.module.decls.func(id);
        if decl.sig.params.len() != 9 || !decl.sig.returns.is_empty()
            || old.params.len() != 5 || old.params[0] != decl.sig.params[0]
            || !decl.sig.params[1..].iter().map(|slot| slot.ty).eq([Type::I64; 8])
        { return Err(fail("complex call must carry one unchanged sret pointer and eight integer limbs")); }
    }
    let div_id = cx.instances[&div];
    let leaves = tracked.map(|i| cx.instances[&i]);
    let mut edges = [0u8; 4];
    for (id, body) in cx.module.defined_funcs() {
        for (_, inst) in body.layout_insts() {
            let InstData::Call { callee, .. } = *body.inst(inst) else { continue; };
            if let Some(k) = [div_id, leaves[0], leaves[1], leaves[2]].iter().position(|&x| x == callee) {
                if id != generic_id { return Err(fail("unreviewed arithmetic owner")); }
                edges[k] += 1;
            }
        }
    }
    if edges != [2, 4, 3, 20] { return Err(fail(&format!("changed exact arithmetic edges {edges:?}"))); }
    eprintln!("QCD_STAGE_ARITH	2	4	3	20");
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    if obj.architecture() != object::Architecture::X86_64 || obj.format() != object::BinaryFormat::Elf
        || obj.kind() != object::ObjectKind::Relocatable
    { return Err(fail("unexpected object format")); }
    for s in obj.symbols().filter(|s| s.is_undefined()) {
        if let Ok(n) = s.name() && !n.is_empty() { eprintln!("QCD_STAGE_IMPORT	{n}"); }
    }
    eprintln!("QCD_STAGE_NATIVE	{}	{}", bytes.len(), blake3::hash(&bytes).to_hex());
    if witness {
        use std::io::Write;
        let public: Vec<_> = obj.symbols().filter(|sym| sym.is_global() && sym.is_definition()).collect();
        if !matches!(public.as_slice(), [sym] if sym.is_weak() && sym.name().is_ok_and(|n| n == "__rust_divtc3"))
            || blake3::hash(&bytes).to_hex().as_str() != "ae6f8e4844e77741c863465c827fdedb3550aa88cba9a9250d0c1e16c7a47f94"
        { return Err(fail("changed sealed boundary object or weak owner")); }
        let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
            .join("complex-div-06.o");
        std::fs::OpenOptions::new().write(true).create_new(true).open(out)
            .and_then(|mut file| file.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_comparisons<'tcx>(
    tcx: TyCtxt<'tcx>,
    routes: [(rustc_middle::ty::Instance<'tcx>, rustc_middle::ty::Instance<'tcx>, rustc_middle::mir::BinOp, usize, bool, &str); 4],
    trait_leaf: Option<rustc_middle::ty::Instance<'tcx>>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
    use rustc_target::callconv::PassMode;
    use std::io::Write;
    let fail = |s: &str| forge::Error(format!("original complex comparisons: {s}"));
    let mut options = compile_options(tcx);
    options.verify = true;
    let mut objects = Vec::new();
    for (caller, target, op, edge_count, scalar, file) in routes {
        let mut cx = ModuleCx::new(tcx);
        let stock = ModuleCx::new(tcx).fn_abi(caller);
        if stock.conv != rustc_abi::CanonAbi::Rust || stock.c_variadic || stock.can_unwind
            || stock.args.len() != if scalar { 1 } else { 2 }
            || stock.ret.layout.ty != tcx.types.bool || !matches!(stock.ret.mode, PassMode::Direct(_))
            || !stock.args.iter().all(|a| if scalar {
                a.layout.ty == tcx.types.f128 && a.layout.size.bytes() == 16 &&
                    matches!(a.mode, PassMode::Direct(_))
            } else {
                matches!(a.layout.ty.kind(), rustc_middle::ty::Ref(_, t, rustc_hir::Mutability::Not) if *t == tcx.types.f128)
                    && a.layout.size.bytes() == 8
                    && matches!(&a.mode, PassMode::Direct(attrs)
                        if attrs.pointee_align.is_some_and(|align| align.bytes() == 16))
            })
        { return Err(fail("changed original argument or bool return ABI")); }
        cx.quad_cmp_stage.insert(target);
        cx.quad_complex_cmp.insert(caller, (target, op));
        let callee = cx.declare_instance(target, Linkage::Import);
        let wrapper = trait_leaf.filter(|_| file == "is-infinite.o");
        if wrapper.is_some() { cx.quad_complex_stage.insert(caller); }
        let id = cx.declare_instance(caller, if wrapper.is_some() { Linkage::Local } else { Linkage::Hidden });
        let outer = wrapper.map(|outer| {
            cx.quad_complex_stage.insert(outer);
            cx.declare_instance(outer, Linkage::Hidden)
        });
        crate::base::codegen_fn(&mut cx, caller);
        if let Some(outer) = wrapper { crate::base::codegen_fn(&mut cx, outer); }
        cx.finalize_constants();
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        let leaf = cx.module.decls.func(id);
        let root = cx.module.decls.func(callee);
        if !leaf.nounwind || !root.nounwind
            || !leaf.sig.params.iter().map(|a| a.ty).eq([Type::I64; 2])
            || !leaf.sig.returns.iter().map(|a| a.ty).eq([Type::I8])
            || !root.sig.params.iter().map(|a| a.ty).eq([Type::I64; 4])
            || !root.sig.returns.iter().map(|a| a.ty).eq([Type::I64])
            || (!scalar && leaf.sig != crate::abi::sig_from_fn_abi(tcx, stock))
            || !cx.asm.is_empty() || !cx.asm_syms.is_empty() || !cx.module.decls.datas.is_empty()
        { return Err(fail(&format!("changed call ABI in {file}: {:?} -> {:?}", leaf.sig, root.sig))); }
        let defs: Vec<_> = cx.module.defined_funcs().collect();
        if defs.len() != 1 + usize::from(outer.is_some()) { return Err(fail("unexpected comparison definition count")); }
        let calls_of = |needle| -> Result<Vec<_>, forge::Error> {
            let (_, code) = defs.iter().find(|(id, _)| *id == needle).ok_or_else(|| fail("missing comparison body"))?;
            Ok(code.layout_insts().filter_map(|(_, site)| match *code.inst(site) {
                InstData::Call { callee, .. } => Some(callee), _ => None,
            }).collect())
        };
        if let Some(outer) = outer {
            let sig = &cx.module.decls.func(outer).sig;
            let calls = calls_of(outer)?;
            if sig.params != leaf.sig.params || sig.returns != leaf.sig.returns || calls != [id] {
                return Err(fail(&format!("infinity trait wrapper: signature {sig:?} vs {:?}, calls {calls:?} expected {id:?}", leaf.sig)));
            }
        }
        let calls = calls_of(id)?;
        if calls.len() != edge_count || !calls.iter().all(|&c| c == callee) {
            return Err(fail(&format!("changed comparison calls in {file}: {}", calls.len())));
        }
        let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
            || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected object format")); }
        let own = crate::instance_symbol_name(tcx, wrapper.unwrap_or(caller));
        let dep = crate::instance_symbol_name(tcx, target);
        let defs: Vec<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global()).filter_map(|s| s.name().ok()).collect();
        let imports: Vec<_> = obj.symbols().filter(|s| s.is_undefined()).filter_map(|s| s.name().ok()).filter(|n| !n.is_empty()).collect();
        let relocs = obj.sections().filter(|s| s.kind() == object::SectionKind::Text)
            .flat_map(|s| s.relocations()).filter(|(_, r)| matches!(r.target(), RelocationTarget::Symbol(i)
                if obj.symbol_by_index(i).ok().and_then(|s| s.name().ok()) == Some(dep))).count();
        // Native simplification may reduce repeated calls, but neither add
        // dependencies nor erase the only relocation into the real owner.
        if defs != [own] || imports != [dep] || relocs == 0 || relocs > edge_count {
            return Err(fail(&format!("changed native owner or relocation in {file}")));
        }
        eprintln!("QCD_CMP_NATIVE\t{file}\t{own}\t{dep}\t{edge_count}\t{relocs}\t{}", blake3::hash(&bytes).to_hex());
        objects.push((file, bytes));
    }
    let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
        .join("complex-cmp-witness");
    std::fs::create_dir(&out).map_err(|e| fail(&e.to_string()))?;
    for (file, bytes) in objects {
        std::fs::OpenOptions::new().write(true).create_new(true).open(out.join(file))
            .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_scale<'tcx>(
    tcx: TyCtxt<'tcx>,
    scale: rustc_middle::ty::Instance<'tcx>,
    assign: rustc_middle::ty::Instance<'tcx>,
    mul: rustc_middle::ty::Instance<'tcx>,
    parts: rustc_middle::ty::Instance<'tcx>,
    providers: Option<[(u8, rustc_middle::ty::Instance<'tcx>); 9]>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, Type};
    use object::{Object, ObjectSymbol};
    let fail = |why: &str| forge::Error(format!("original complex scaling: {why}"));
    let mut cx = ModuleCx::new(tcx);
    cx.quad_complex_stage.extend([scale, parts]);
    cx.quad_complex_scale_assign = Some(assign);
    cx.quad_rint_tracked.insert(mul);
    let entry = cx.declare_instance(scale, Linkage::Hidden);
    let imports = [assign, mul].map(|i| cx.declare_instance(i, Linkage::Import));
    crate::base::codegen_fn(&mut cx, scale);
    cx.finalize_constants();
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let sig = &cx.module.decls.func(entry).sig;
    if !sig.params.iter().map(|slot| slot.ty).eq([Type::I64, Type::I64, Type::I32])
        || !sig.returns.iter().map(|slot| slot.ty).eq([Type::I64; 2])
        || !cx.asm.is_empty() || !cx.asm_syms.is_empty()
    { return Err(fail(&format!("expected scalar limbs plus i32 exponent: {sig:?}"))); }
    let defs: Vec<_> = cx.module.defined_funcs().collect();
    let [(id, body)] = defs.as_slice() else { return Err(fail("expected exactly one native definition")); };
    let mut edges = [0; 2];
    for (_, i) in body.layout_insts() {
        if let InstData::Call { callee, .. } = *body.inst(i)
            && let Some(k) = imports.iter().position(|&dep| dep == callee)
        { edges[k] += 1; }
    }
    if *id != entry || edges != [6, 2] { return Err(fail(&format!("changed MulAssign/Mul edges: {edges:?}"))); }
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
        || obj.architecture() != object::Architecture::X86_64
        || !obj.symbols().filter(|s| s.is_definition() && s.is_global()).filter_map(|s| s.name().ok())
            .eq([crate::instance_symbol_name(tcx, scale)])
    { return Err(fail("unexpected original scale object format or owner")); }
    for sym in obj.symbols().filter(|s| s.is_undefined()) {
        if let Ok(name) = sym.name() && !name.is_empty() { eprintln!("QCD_SCALE_IMPORT\t{name}"); }
    }
    eprintln!("QCD_SCALE_ARITH\t6\t2");
    eprintln!("QCD_SCALE_NATIVE\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    let Some(providers) = providers else { return Ok(()); };
    use std::collections::BTreeSet;
    use std::io::Write;
    let mut objects = vec![(9, bytes)];
    let mut bodies = BTreeSet::new();
    let mut dependencies = BTreeSet::new();
    let expected_external = [assign, mul].into_iter()
        .map(|i| crate::instance_symbol_name(tcx, i)).collect::<BTreeSet<_>>();
    for group in [0, 1, 3, 14] {
        let mut cx = ModuleCx::new(tcx);
        cx.quad_complex_stage.extend(providers.map(|(_, i)| i));
        let members: Vec<_> = providers.iter().filter_map(|&(g, i)| (g == group).then_some(i)).collect();
        for &i in &members { cx.declare_instance(i, Linkage::Hidden); }
        for &i in &members { crate::base::codegen_fn(&mut cx, i); }
        cx.finalize_constants();
        if !cx.asm.is_empty() || !cx.asm_syms.is_empty()
            || cx.module.decls.datas.iter().any(|d| d.linkage != Linkage::Local || d.kind != forge_ir::DataKind::ReadOnly)
        {
            return Err(fail(&format!("unexpected .{group:02} provider data or assembly")));
        }
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&format!(".{group:02}: {e}")))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        if obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
            || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected provider object type")); }
        let expected = members.iter().map(|&i| crate::instance_symbol_name(tcx, i)).collect::<BTreeSet<_>>();
        let actual = obj.symbols().filter(|s| s.is_definition() && s.is_global())
            .filter_map(|s| s.name().ok()).collect::<BTreeSet<_>>();
        if actual != expected { return Err(fail("changed provider ownership")); }
        bodies.extend(expected);
        for sym in obj.symbols().filter(|s| s.is_undefined()) {
            if let Ok(name) = sym.name() && !name.is_empty() {
                dependencies.insert(name.to_owned());
                eprintln!("QCD_SCALE_PROVIDER_IMPORT\t{group:02}\t{name}");
            }
        }
        eprintln!("QCD_SCALE_PROVIDER\t{group:02}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
        objects.push((group, bytes));
    }
    let root = object::File::parse(&*objects[0].1).map_err(|e| fail(&e.to_string()))?;
    for sym in root.symbols().filter(|s| s.is_undefined()) {
        if let Ok(name) = sym.name() && !name.is_empty() { dependencies.insert(name.to_owned()); }
    }
    let unresolved = dependencies.iter().map(String::as_str).filter(|name| !bodies.contains(name)).collect::<BTreeSet<_>>();
    if unresolved != expected_external { return Err(fail(&format!("unexpected unresolved scaling providers {unresolved:?}"))); }
    let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
        .join("complex-scale-witness");
    std::fs::create_dir(&out).map_err(|e| fail(&e.to_string()))?;
    for (group, bytes) in objects {
        std::fs::OpenOptions::new().write(true).create_new(true).open(out.join(format!("scale-{group:02}.o")))
            .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    }
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_sign<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    items: [(rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage); 4],
) -> Result<(), forge::Error> {
    use forge_ir::{Linkage, Type};
    use object::{Object, ObjectSymbol};
    use std::collections::BTreeSet;
    use std::io::Write;
    let fail = |why: &str| forge::Error(format!("original complex sign: {why}"));
    let mut cx = ModuleCx::new(tcx);
    cx.quad_complex_stage.extend(items.map(|(item, _)| item));
    for (i, (item, linkage)) in items.into_iter().enumerate() {
        let decl = cx.declare_instance(item, linkage);
        let sig = &cx.module.decls.func(decl).sig;
        if !sig.params.iter().map(|p| p.ty).eq(std::iter::repeat_n(Type::I64, 2 + 2 * (i % 2)))
            || !sig.returns.iter().map(|p| p.ty).eq([Type::I64; 2])
        { return Err(fail("unexpected integer transport")); }
    }
    for (item, _) in items { crate::base::codegen_fn(&mut cx, item); }
    cx.finalize_constants();
    if cx.module.defined_funcs().count() != 4 || !cx.asm.is_empty() || !cx.asm_syms.is_empty()
        || !cx.module.decls.datas.is_empty()
    { return Err(fail("unexpected original sign closure")); }
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    let expected: BTreeSet<_> = items.into_iter().filter(|(_, link)| *link == Linkage::Hidden)
        .map(|(i, _)| crate::instance_symbol_name(tcx, i)).collect();
    let actual: BTreeSet<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global())
        .filter_map(|s| s.name().ok()).collect();
    if expected != actual || obj.format() != object::BinaryFormat::Elf
        || obj.kind() != object::ObjectKind::Relocatable || obj.architecture() != object::Architecture::X86_64
        || obj.symbols().any(|s| s.is_undefined() && s.name().is_ok_and(|n| !n.is_empty()))
    { return Err(fail("unexpected global ownership, imports or object type")); }
    eprintln!("QCD_SIGN_NATIVE\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
        .join("complex-sign-00.o");
    std::fs::OpenOptions::new().write(true).create_new(true).open(out)
        .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_finite<'tcx>(
    tcx: TyCtxt<'tcx>,
    items: [(rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage); 6],
    routes: [(rustc_middle::ty::Instance<'tcx>, rustc_middle::ty::Instance<'tcx>, rustc_middle::mir::BinOp); 2],
    abs: rustc_middle::ty::Instance<'tcx>,
    mul: rustc_middle::ty::Instance<'tcx>,
) -> Result<(), forge::Error> {
    use forge_ir::{Linkage, Type};
    use object::{Object, ObjectSymbol};
    use std::collections::BTreeSet;
    use std::io::Write;
    let fail = |s: &str| forge::Error(format!("original complex finite/max: {s}"));
    let mut cx = ModuleCx::new(tcx);
    cx.quad_complex_stage.extend(items.map(|(item, _)| item));
    cx.quad_complex_stage.insert(abs);
    cx.quad_rint_tracked.insert(mul);
    for (leaf, target, op) in routes {
        cx.quad_cmp_stage.insert(target);
        cx.quad_complex_cmp.insert(leaf, (target, op));
    }
    let imports = [abs, mul, routes[0].1, routes[1].1];
    for item in imports { cx.declare_instance(item, Linkage::Import); }
    for (i, (item, linkage)) in items.into_iter().enumerate() {
        let decl = cx.declare_instance(item, linkage);
        let func = cx.module.decls.func(decl);
        let returns = if matches!(i, 1 | 3) { &[Type::I64; 2][..] } else { &[Type::I8][..] };
        if !func.sig.params.iter().map(|p| p.ty).eq(std::iter::repeat_n(Type::I64, if i == 1 { 4 } else { 2 }))
            || !func.sig.returns.iter().map(|p| p.ty).eq(returns.iter().copied())
        { return Err(fail(&format!("unexpected finite/max transport in item {i}: {:?}", func.sig))); }
    }
    for (item, _) in items { crate::base::codegen_fn(&mut cx, item); }
    cx.finalize_constants();
    if cx.module.defined_funcs().count() != items.len() || !cx.asm.is_empty() || !cx.asm_syms.is_empty() {
        return Err(fail("unexpected original finite/max closure"));
    }
    forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
    let mut options = compile_options(tcx);
    options.verify = true;
    let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
    let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
    let expected: BTreeSet<_> = items.into_iter().filter(|(_, link)| *link == Linkage::Hidden)
        .map(|(i, _)| crate::instance_symbol_name(tcx, i)).collect();
    let actual: BTreeSet<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global())
        .filter_map(|s| s.name().ok()).collect();
    let expected_imports: BTreeSet<_> = imports.map(|i| crate::instance_symbol_name(tcx, i)).into_iter().collect();
    let actual_imports: BTreeSet<_> = obj.symbols().filter(|s| s.is_undefined())
        .filter_map(|s| s.name().ok()).filter(|n| !n.is_empty()).collect();
    if expected != actual || expected_imports != actual_imports
        || obj.format() != object::BinaryFormat::Elf || obj.kind() != object::ObjectKind::Relocatable
        || obj.architecture() != object::Architecture::X86_64
    { return Err(fail(&format!("unexpected ownership, imports or object type: {actual:?} {actual_imports:?}"))); }
    for name in actual_imports { eprintln!("QCD_FINITE_IMPORT\t{name}"); }
    eprintln!("QCD_FINITE_NATIVE\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
    let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
        .join("complex-finite-00.o");
    std::fs::OpenOptions::new().write(true).create_new(true).open(out)
        .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
    Ok(())
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_complex_ilogb_stage<'tcx>(
    tcx: TyCtxt<'tcx>,
    groups: [(u8, [(rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage); 3]); 2],
    providers: Option<Vec<(u8, rustc_middle::ty::Instance<'tcx>, forge_ir::Linkage)>>,
) -> Result<(), forge::Error> {
    use forge_ir::{InstData, Linkage, MemFlags, Type};
    use object::{Object, ObjectSymbol};
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::Write;
    let fail = |why: &str| forge::Error(format!("original complex ilogb: {why}"));
    let mut options = compile_options(tcx);
    options.verify = true;
    let native = providers.is_some();
    let mut ordered = groups.map(|(g, a)| (g, Vec::from(a))).to_vec();
    let mut extra = BTreeMap::<_, Vec<_>>::new();
    for (group, item, link) in providers.into_iter().flatten() {
        extra.entry(group).or_default().push((item, link));
    }
    ordered.extend(extra);
    let mut objects = Vec::new();
    let mut defined = BTreeSet::new();
    let mut unresolved = BTreeSet::new();
    for (group, items) in ordered {
        let mut cx = ModuleCx::new(tcx);
        cx.quad_complex_stage.extend([groups[0].1[0].0, groups[1].1[0].0, groups[1].1[1].0, groups[1].1[2].0]);
        let ids: Vec<_> = items.iter().map(|&(i, link)| cx.declare_instance(i, link)).collect();
        if group == 12 {
            let sig = &cx.module.decls.func(ids[0]).sig;
            if !sig.params.iter().map(|p| p.ty).eq([Type::I64; 2])
                || !sig.returns.iter().map(|p| p.ty).eq([Type::I32])
            { return Err(fail(&format!("changed scalar wire signature: {sig:?}"))); }
        }
        for &(i, _) in &items { crate::base::codegen_fn(&mut cx, i); }
        cx.finalize_constants();
        if !cx.asm.is_empty() || !cx.asm_syms.is_empty()
            || cx.module.defined_funcs().count() != items.len()
            || cx.module.decls.datas.iter().any(|d| d.linkage != Linkage::Local || d.kind != forge_ir::DataKind::ReadOnly)
        { return Err(fail("unexpected ilogb definitions, assembly or data")); }
        if group == 12 {
            let mut access = 0;
            let mut calls = 0;
            for (id, body) in cx.module.defined_funcs() {
                for (_, inst) in body.layout_insts() {
                    match *body.inst(inst) {
                        InstData::Call { callee, .. } if id == ids[0] && callee == ids[1] => calls += 1,
                        InstData::Load { flags, .. } if id == ids[1] && flags.contains(MemFlags::VOLATILE) => {
                            if !body.inst_results(inst).map(|v| body.value_type(v)).eq([Type::F64]) {
                                return Err(fail("changed original volatile f64 width"));
                            }
                            access += 1;
                        }
                        _ => {}
                    }
                }
            }
            if (calls, access) != (2, 1) {
                return Err(fail(&format!("changed two force-eval calls or their one volatile load: {calls}/{access}")));
            }
            eprintln!("QCD_ILOGB_VOLATILE\t2\t1\t8");
        }
        forge_ir::verify::verify_module(&cx.module).map_err(|e| fail(&e.to_string()))?;
        let bytes = crate::backend::compile_module(cx.module, &options).map_err(|e| fail(&e.to_string()))?;
        let obj = object::File::parse(&*bytes).map_err(|e| fail(&e.to_string()))?;
        let expected: BTreeSet<_> = items.into_iter().filter(|(_, link)| *link == Linkage::Hidden)
            .map(|(i, _)| crate::instance_symbol_name(tcx, i)).collect();
        let actual: BTreeSet<_> = obj.symbols().filter(|s| s.is_definition() && s.is_global())
            .filter_map(|s| s.name().ok()).collect();
        if expected != actual || obj.format() != object::BinaryFormat::Elf
            || obj.kind() != object::ObjectKind::Relocatable || obj.architecture() != object::Architecture::X86_64
        { return Err(fail("unexpected ilogb ELF ownership or target")); }
        let imports: BTreeSet<_> = obj.symbols().filter(|s| s.is_undefined())
            .filter_map(|s| s.name().ok()).filter(|s| !s.is_empty()).collect();
        for name in imports {
            eprintln!("QCD_ILOGB_IMPORT\t{group:02}\t{name}");
            unresolved.insert(name.to_owned());
        }
        for name in expected {
            if !defined.insert(name) { return Err(fail("duplicate hidden ilogb provider")); }
        }
        eprintln!("QCD_ILOGB_STAGE\t{group:02}\t{}\t{}", bytes.len(), blake3::hash(&bytes).to_hex());
        objects.push((group, bytes));
    }
    if native {
        let unresolved = unresolved.iter().map(String::as_str).filter(|s| !defined.contains(s)).collect::<Vec<_>>();
        if !unresolved.is_empty() { return Err(fail(&format!("unexpected unresolved exponent imports: {unresolved:?}"))); }
        let out = tcx.sess.io.output_dir.as_ref().ok_or_else(|| fail("missing private output directory"))?
            .join("complex-ilogb-witness");
        std::fs::create_dir(&out).map_err(|e| fail(&e.to_string()))?;
        for (group, bytes) in objects {
            std::fs::OpenOptions::new().write(true).create_new(true).open(out.join(format!("ilogb-{group:02}.o")))
                .and_then(|mut f| f.write_all(&bytes)).map_err(|e| fail(&e.to_string()))?;
        }
    }
    Ok(())
}
