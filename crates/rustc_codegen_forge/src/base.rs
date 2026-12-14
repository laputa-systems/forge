//! MIR -> Forge IR lowering of a function body.

use std::cell::RefCell;
use std::sync::Arc;

use forge_ir::builder::{FunctionBuilder, SsaState};
use forge_ir::{
    AbiParam, Block, DataId, FuncId, InlineHint, IntCC, LifetimeKind, Linkage, MemFlags, MemOpKind, Signature,
    StackSlot, Symbol as IrSym, Type, UnaryOp, Value,
};
use rustc_abi::{BackendRepr, FieldIdx, Primitive, Scalar, Size, TagEncoding, VariantIdx, Variants};
use rustc_attr_ir::lang_items::LangItem;
use rustc_data_structures::fx::{FxHashMap, FxHashSet};
use rustc_index::{Idx, IndexVec};
use rustc_middle::middle::codegen_fn_attrs::CodegenFnAttrFlags;
use rustc_middle::mir::interpret::AllocId;
use rustc_middle::mir::visit::{MutatingUseContext, NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::mir::{self, *};
use rustc_middle::ty::adjustment::PointerCoercion;
use rustc_middle::ty::layout::{
    self, FnAbiError, FnAbiOf, FnAbiOfHelpers, FnAbiRequest, HasTypingEnv, LayoutError, LayoutOf, LayoutOfHelpers,
    TyAndLayout,
};
#[cfg(all(forge_rustc_1_100, not(forge_rustc_1_102)))]
use rustc_middle::ty::consts::ConstExt;
use rustc_middle::ty::{self, Instance, InstanceKind, Ty, TyCtxt, TypeFoldable, TypeVisitableExt};
use rustc_span::{BytePos, SourceFile, Span, Spanned};
use rustc_target::callconv::FnAbi;
use rustc_target::spec::{HasTargetSpec, Target};

use crate::place::{CPlace, CValue, Pointer, bug};

// ============================================================== module context

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) enum TodoItem {
    Alloc(AllocId),
    Static(rustc_hir::def_id::DefId),
}

/// Per-CGU state: the Forge module being built plus caches.
pub(crate) struct ModuleCx<'tcx> {
    pub tcx: TyCtxt<'tcx>,
    pub module: forge_ir::Module,
    pub instances: FxHashMap<Instance<'tcx>, FuncId>,
    pub statics: FxHashMap<rustc_hir::def_id::DefId, (DataId, bool)>,
    pub anon_allocs: FxHashMap<AllocId, DataId>,
    pub weak_import_cells: FxHashMap<IrSym, DataId>,
    pub todo: Vec<TodoItem>,
    pub done: FxHashSet<TodoItem>,
    pub ssa: SsaState,
    pub dump_ir: Option<String>,
    /// Source file start in rustc's source map to file index in this CGU's line table.
    debug_files: FxHashMap<BytePos, u32>,
    /// Displayed file name to file index in `module.decls.debug.files`.
    debug_file_names: FxHashMap<String, u32>,
    /// Last looked-up `(SourceFile, file_index)` to avoid repeated SourceMap binary searches.
    last_debug_file: Option<(Arc<SourceFile>, u32)>,
    /// Last looked-up line byte range `(lo, hi, file_index, line_1based)`.
    last_debug_line: Option<(BytePos, BytePos, u32, u32)>,
    /// Cached `def_path_str` per `DefId` (shared across monomorphizations of the same item).
    def_path_names: FxHashMap<rustc_hir::def_id::DefId, String>,
    /// Cached `fp16` target-feature check per `DefId` (AArch64 only, when `explicit_fp16` is `None`).
    fp16_defs: FxHashMap<rustc_hir::def_id::DefId, bool>,
    /// Cached per-function target features beyond the session baseline, keyed by `DefId`.
    target_feature_defs: FxHashMap<rustc_hir::def_id::DefId, Option<Box<forge_ir::TargetFeatures>>>,
    /// Session-wide x86 AVX-family features (`-Ctarget-feature=+avx/+avx2/+fma`),
    /// if any, so `forge-x86_64` sees AVX/FMA even on functions without `#[target_feature]`.
    sess_x86_avx_feats: Option<Box<forge_ir::TargetFeatures>>,
    /// Cached bitmask of `std_detect` x86 `Feature` discriminants kept by `codegen_cpuid`.
    pub(crate) x86_detect_kept_mask: Option<Option<u128>>,
    /// Per-CGU caches for rustc's `layout_of` and `fn_abi_of_instance` queries.
    layouts: RefCell<FxHashMap<Ty<'tcx>, TyAndLayout<'tcx>>>,
    fn_abis: RefCell<FxHashMap<Instance<'tcx>, &'tcx FnAbi<'tcx, Ty<'tcx>>>>,
    pub(crate) quad_cmp_stage: FxHashSet<Instance<'tcx>>,
    pub(crate) quad_cmp_projection: bool,
    pub(crate) quad_cmp_projected_sites: u8,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_div_stage: FxHashSet<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_div_projected_sites: u16,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_div_primitive: Option<(Instance<'tcx>, Instance<'tcx>)>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_complex_stage: FxHashSet<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_complex_constructor: Option<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_fmod_stage: FxHashSet<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_rint_stage: FxHashSet<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_rint_tracked: FxHashSet<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_rint_eq: Option<(Instance<'tcx>, Instance<'tcx>)>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_complex_cmp: FxHashMap<Instance<'tcx>, (Instance<'tcx>, BinOp)>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_complex_scale_assign: Option<Instance<'tcx>>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_rint_arithmetic: Option<(Instance<'tcx>, Instance<'tcx>, BinOp)>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_mul_assign_primitive: Option<(Instance<'tcx>, Instance<'tcx>)>,
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    pub(crate) quad_pow_stage: FxHashSet<Instance<'tcx>>,
    /// Hoisted `+fp16` / `-fp16` from `-C target-feature` (AArch64 only).
    explicit_fp16: Option<bool>,
    /// `-Z stack-protector`, given to every function (the backend decides
    /// from the optimized body which ones get a canary).
    stack_protector: forge_ir::StackProtector,
    /// Panics unwind (`-Cpanic=unwind`): calls get unwind edges to the MIR
    /// cleanup blocks. With `panic=abort` no call unwinds and cleanup
    /// blocks are dead.
    pub unwind: bool,
    /// Unwinding goes through MSVC C++ EH funclets (`x86_64-pc-windows-msvc`,
    /// in the backend): as rustc does there, a terminate pad
    /// catches everything, and a call in cleanup code needs none.
    pub msvc_eh: bool,
    /// Assembly for the system assembler: `global_asm!` (no name) and the
    /// wrappers of out-of-line `asm!` blocks (by symbol name).
    pub asm: Vec<(String, String)>,
    /// Functions and statics the assembly names (`sym` operands): they
    /// must stay visible to the linker, the assembly being its own object.
    pub asm_syms: Vec<String>,
}

impl<'tcx> ModuleCx<'tcx> {
    pub fn new(tcx: TyCtxt<'tcx>) -> Self {
        let dump_ir = if crate::env_flag("FORGE_DUMP_IR") {
            Some(std::env::var("FORGE_DUMP_FILTER").unwrap_or_default())
        } else {
            None
        };
        // Landing pads need the LSDA and personality in the object's unwind
        // tables (Mach-O, ELF and MinGW x64), or MSVC C++ EH funclets (MSVC
        // x64); on wasm32 they are `try_table`s, which need the
        // `exception-handling` feature (`init` refuses to unwind without
        // it). Elsewhere panics keep the old behaviour (no cleanup code:
        // build with `-Cpanic=abort`).
        let msvc = tcx.sess.target.llvm_target == "x86_64-pc-windows-msvc";
        let wasm = tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32;
        let native = (tcx.sess.target.llvm_target.contains("apple") || tcx.sess.target.llvm_target.contains("linux")
                || tcx.sess.target.llvm_target == "x86_64-pc-windows-gnu" || msvc)
            && matches!(tcx.sess.target.arch, rustc_target::spec::Arch::AArch64 | rustc_target::spec::Arch::X86_64);
        let wasm_eh = wasm && tcx.sess.internal_target_features.contains(&rustc_span::Symbol::intern("exception-handling"));
        let unwind = tcx.sess.panic_strategy().unwinds() && (native || wasm_eh) && !crate::env_flag("FORGE_NO_UNWIND");
        let explicit_fp16 = if tcx.sess.target.arch == rustc_target::spec::Arch::AArch64 {
            tcx.sess.opts.cg.target_feature.split(',').rev().find_map(|f| match f {
                "+fp16" => Some(true),
                "-fp16" => Some(false),
                _ => None,
            })
        } else {
            None
        };
        // `Session::stack_protector` is `None` on targets without support
        // (rustc warns about the flag there). Since nightly-2026-11-13 rustc
        // has no `basic` mode; the IR's `Basic` serves Forge IR written by hand.
        let stack_protector = match tcx.sess.stack_protector() {
            rustc_target::spec::StackProtector::None => forge_ir::StackProtector::None,
            #[cfg(not(forge_rustc_2026_11_09))]
            rustc_target::spec::StackProtector::Basic => forge_ir::StackProtector::Basic,
            rustc_target::spec::StackProtector::Strong => forge_ir::StackProtector::Strong,
            rustc_target::spec::StackProtector::All => forge_ir::StackProtector::All,
        };
        let mut module = forge_ir::Module::new();
        module.decls.ptr_32 = tcx.sess.target.pointer_width == 32;
        // The optional wasm features (`simd128`, ...) in the session's
        // features: what `cfg(target_feature)` sees.
        if tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32 {
            for (feature, name, _) in forge_ir::WasmFeatures::ALL {
                if tcx.sess.internal_target_features.contains(&rustc_span::Symbol::intern(name)) {
                    module.decls.wasm_features.insert(feature);
                }
            }
        }
        module.decls.unwind = unwind;
        module.decls.no_trap_after_noreturn = true;
        module.decls.unreachable_traps = !crate::env_flag("FORGE_KEEP_UNREACHABLE");
        module.decls.commute_float_nans = true;
        if tcx.sess.opts.debuginfo != rustc_session::config::DebugInfo::None && !crate::env_flag("FORGE_NO_DEBUGINFO") {
            module.decls.debug = Some(Box::new(forge_ir::DebugInfo {
                producer: "forge (rustc_codegen_forge)".to_string(),
                name: tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE).to_string(),
                comp_dir: tcx.sess.source_map().working_dir().path(rustc_span::RemapPathScopeComponents::DEBUGINFO).to_string_lossy().into_owned(),
                files: Vec::new(),
                funcs: Vec::new(),
            }));
        }
        let sess_x86_avx_feats = if tcx.sess.target.arch == rustc_target::spec::Arch::X86_64 {
            let list: Vec<String> = tcx
                .asm_target_features(rustc_hir::def_id::CRATE_DEF_ID.to_def_id())
                .iter()
                .map(|f| f.as_str())
                .filter(|f| {
                    matches!(
                        *f,
                        "avx" | "avx2" | "fma" | "f16c" | "vaes" | "vpclmulqdq" | "avx512f" | "avx512bw" | "avx512vl" | "avx512dq" | "avx512ifma"
                    )
                })
                .map(str::to_string)
                .collect();
            forge_ir::TargetFeatures::new(list)
        } else {
            None
        };
        ModuleCx {
            tcx,
            unwind,
            msvc_eh: unwind && msvc,
            asm: Vec::new(),
            asm_syms: Vec::new(),
            module,
            instances: FxHashMap::default(),
            statics: FxHashMap::default(),
            anon_allocs: FxHashMap::default(),
            weak_import_cells: FxHashMap::default(),
            todo: Vec::new(),
            done: FxHashSet::default(),
            ssa: SsaState::default(),
            dump_ir,
            debug_files: FxHashMap::default(),
            debug_file_names: FxHashMap::default(),
            last_debug_file: None,
            last_debug_line: None,
            def_path_names: FxHashMap::default(),
            fp16_defs: FxHashMap::default(),
            target_feature_defs: FxHashMap::default(),
            sess_x86_avx_feats,
            x86_detect_kept_mask: None,
            layouts: RefCell::new(FxHashMap::default()),
            fn_abis: RefCell::new(FxHashMap::default()),
            quad_cmp_stage: FxHashSet::default(),
            quad_cmp_projection: false,
            quad_cmp_projected_sites: 0,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_div_stage: FxHashSet::default(),
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_div_projected_sites: 0,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_div_primitive: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_complex_stage: FxHashSet::default(),
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_complex_constructor: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_fmod_stage: FxHashSet::default(),
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_rint_stage: FxHashSet::default(),
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_rint_tracked: FxHashSet::default(),
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_rint_eq: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_complex_cmp: FxHashMap::default(),
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_complex_scale_assign: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_rint_arithmetic: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_mul_assign_primitive: None,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            quad_pow_stage: FxHashSet::default(),
            explicit_fp16,
            stack_protector,
        }
    }

    pub fn reserve_mono_items(&mut self, count: usize) {
        self.instances.reserve(count);
        self.module.decls.funcs.reserve(count);
        self.module.bodies.reserve(count);
        if let Some(dbg) = self.module.decls.debug.as_mut() {
            dbg.funcs.reserve(count);
        }
    }

    #[inline]
    pub fn layout_of(&self, ty: Ty<'tcx>) -> TyAndLayout<'tcx> {
        self.spanned_layout_of(ty, rustc_span::DUMMY_SP)
    }

    #[inline]
    pub fn spanned_layout_of(&self, ty: Ty<'tcx>, span: Span) -> TyAndLayout<'tcx> {
        if let Some(&layout) = self.layouts.borrow().get(&ty) {
            return layout;
        }
        let layout = FullyMonomorphizedLayoutCx(self.tcx).spanned_layout_of(ty, span);
        self.layouts.borrow_mut().insert(ty, layout);
        layout
    }

    pub fn fn_abi(&self, instance: Instance<'tcx>) -> &'tcx FnAbi<'tcx, Ty<'tcx>> {
        if let Some(&abi) = self.fn_abis.borrow().get(&instance) {
            return abi;
        }
        let abi = FullyMonomorphizedLayoutCx(self.tcx).fn_abi_of_instance(instance, ty::List::empty());
        let mut wire = crate::abi::native_fn_abi(self.tcx, abi, self.quad_cmp_stage.contains(&instance));
        #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
        if self.quad_div_stage.contains(&instance) {
            wire = self.tcx.arena.alloc(crate::abi::pinned_div_wire_abi(self.tcx, abi));
        }
        #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
        if self.quad_mul_assign_primitive.is_some_and(|(caller, _)| caller == instance)
            || self.quad_complex_scale_assign == Some(instance) {
            wire = self.tcx.arena.alloc(crate::abi::pinned_mul_assign_wire_abi(self.tcx, abi));
        }
        #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
        if self.quad_pow_stage.contains(&instance) {
            wire = self.tcx.arena.alloc(crate::abi::pinned_pow_wire_abi(self.tcx, abi));
        }
        #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
        if self.quad_rint_tracked.contains(&instance) || self.quad_rint_arithmetic.is_some_and(|(caller, _, _)| caller == instance) {
            wire = self.tcx.arena.alloc(crate::abi::pinned_rint_arithmetic_abi(self.tcx, abi));
        }
        #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
        if self.quad_complex_cmp.contains_key(&instance)
            || self.quad_complex_constructor == Some(instance)
            || self.quad_rint_stage.contains(&instance) || ((self.quad_fmod_stage.contains(&instance) || self.quad_complex_stage.contains(&instance))
            && crate::abi::has_direct_fmod_quad(self.tcx, abi)) {
            wire = self.tcx.arena.alloc(crate::abi::pinned_rint_stage_abi(self.tcx, abi));
        }
        let abi = wire;
        self.fn_abis.borrow_mut().insert(instance, abi);
        abi
    }

    /// Declares `instance` with the given linkage (or upgrades an import).
    pub fn declare_instance(&mut self, instance: Instance<'tcx>, linkage: Linkage) -> FuncId {
        let attrs = self.tcx.codegen_instance_attrs(instance.def);
        self.declare_instance_with_attrs(instance, linkage, &attrs)
    }

    /// Like [`Self::declare_instance`], reusing already-fetched `codegen_instance_attrs`.
    pub fn declare_instance_with_attrs(
        &mut self,
        instance: Instance<'tcx>,
        linkage: Linkage,
        attrs: &rustc_middle::middle::codegen_fn_attrs::CodegenFnAttrs,
    ) -> FuncId {
        let tcx = self.tcx;
        let name = crate::instance_symbol_name(tcx, instance);
        let fn_abi = self.fn_abi(instance);
        let sig = crate::abi::sig_from_fn_abi(tcx, fn_abi);
        let id = self.module.declare_func(name, sig, linkage);
        let target_features = if !attrs.target_features.is_empty() {
            let sess_feats = tcx.asm_target_features(rustc_hir::def_id::CRATE_DEF_ID.to_def_id());
            let sess_avx = self.sess_x86_avx_feats.as_deref();
            self.target_feature_defs
                .entry(instance.def_id())
                .or_insert_with(|| {
                    let list: Vec<String> = tcx
                        .asm_target_features(instance.def_id())
                        .iter()
                        .copied()
                        .chain(attrs.target_features.iter().map(|f| f.name))
                        .filter(|f| !sess_feats.contains(f))
                        .map(|f| f.as_str().to_string())
                        .chain(sess_avx.into_iter().flat_map(|tf| tf.as_slice().iter().cloned()))
                        .collect();
                    forge_ir::TargetFeatures::new(list)
                })
                .clone()
        } else {
            self.sess_x86_avx_feats.clone()
        };
        let decl = &mut self.module.decls.funcs[id.index()];
        if tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32 {
            let def_id = instance.def_id();
            // `#[target_feature(enable = "atomics")]` on a function this
            // module defines: the module has the feature, as an LLVM
            // object has every feature one of its functions enables. Its
            // atomic operations are then real ones and its thread-locals
            // per thread, and its object says so.
            if linkage.is_definition() && attrs.target_features.iter().any(|f| f.name.as_str() == "atomics") {
                self.module.decls.wasm_features.insert(forge_ir::WasmFeatures::ATOMICS);
            }
            if let Some(module) = tcx.wasm_import_module_map(def_id.krate).get(&def_id) {
                let name = attrs.symbol_name.unwrap_or_else(|| tcx.item_name(def_id));
                let name = name.as_str().strip_prefix('\x01').unwrap_or(name.as_str()).to_string();
                decl.wasm_import = Some(Box::new(forge_ir::WasmImport { module: module.clone(), name }));
            }
        }
        use rustc_attr_ir::InlineAttr;
        decl.inline = match attrs.inline {
            InlineAttr::None => InlineHint::None,
            InlineAttr::Hint => InlineHint::Hint,
            InlineAttr::Always | InlineAttr::Force { .. } => InlineHint::Always,
            InlineAttr::Never => InlineHint::Never,
        };
        decl.cold = attrs.flags.contains(CodegenFnAttrFlags::COLD);
        decl.drop_glue = matches!(instance.def, ty::InstanceKind::Shim(ty::ShimKind::DropGlue(..)));
        if let Some(align) = attrs.alignment {
            decl.align = decl.align.max(align.bytes() as u32);
        }
        if target_features.is_some() || linkage.is_definition() {
            decl.target_features = target_features;
        }
        if self.unwind {
            // A diverging function may still unwind into its caller's
            // landing pads: `noreturn` (nothing of the caller runs after
            // the call) does not hold.
            decl.cold |= fn_abi.ret.layout.is_uninhabited();
            decl.nounwind = !fn_abi.can_unwind || std_leaf_never_unwinds(tcx, instance);
        } else {
            decl.noreturn = fn_abi.ret.layout.is_uninhabited();
            // Scratch archive admission checks the real callee contract even
            // on a target that emits no unwind CFG. Preserve rustc's proven
            // fact for local definitions and imports whose exact original
            // comparator owner and typed proof are in this CGU route.
            // Missing unwind tables alone never prove an import nounwind.
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            if ((instance.def_id().is_local()
                && (linkage.is_definition() || self.quad_cmp_stage.contains(&instance) || self.quad_div_stage.contains(&instance)))
                || (linkage.is_definition()
                    && (self.quad_mul_assign_primitive.is_some_and(|(caller, _)| caller == instance)
                        || self.quad_rint_arithmetic.is_some_and(|(caller, _, _)| caller == instance)
                        || self.quad_rint_eq.is_some_and(|(caller, _)| caller == instance)
                        || self.quad_complex_cmp.contains_key(&instance)
                        || self.quad_complex_constructor == Some(instance))))
                && tcx.sess.target.llvm_target == "x86_64-unknown-none-elf"
                && tcx.is_compiler_builtins(rustc_hir::def_id::LOCAL_CRATE)
                && std::env::var_os(crate::BUILTINS_SCRATCH).is_some()
            {
                decl.nounwind = !fn_abi.can_unwind;
            }
        }
        self.instances.insert(instance, id);
        id
    }

    /// Function id for calling `instance` (declared as an import if not
    /// defined in this CGU).
    pub fn get_func(&mut self, instance: Instance<'tcx>) -> FuncId {
        if let Some(&id) = self.instances.get(&instance) {
            return id;
        }
        self.declare_instance(instance, Linkage::Import)
    }

    /// Declares an external C function by name.
    pub fn lib_func(&mut self, name: &str, params: &[Type], returns: &[Type]) -> FuncId {
        if let Some(id) = self.module.decls.func_by_name(name)
            && self.module.decls.func(id).linkage != Linkage::WeakImport
        {
            return id;
        }
        let mut sig = Signature::new(params, returns);
        // Apple arm64: caller extends narrow int args.
        for p in &mut sig.params {
            if p.ty.is_int() && p.ty.bits() < 32 {
                p.ext = forge_ir::ArgExt::Zext;
            }
        }
        let id = self.module.declare_func(name, sig, Linkage::Import);
        // C functions do not unwind (the unwinder's own entry point aside).
        self.module.decls.funcs[id.index()].nounwind = name != "_Unwind_Resume";
        id
    }

    pub fn finalize_constants(&mut self) {
        crate::constant::define_all_allocs(self);
    }
}

// ============================================================ function context

pub(crate) struct FunctionCx<'m, 'f, 'tcx> {
    pub mcx: &'m mut ModuleCx<'tcx>,
    pub tcx: TyCtxt<'tcx>,
    pub instance: Instance<'tcx>,
    pub mir: &'tcx Body<'tcx>,
    pub fn_abi: &'tcx FnAbi<'tcx, Ty<'tcx>>,
    pub bcx: FunctionBuilder<'f>,
    pub block_map: IndexVec<BasicBlock, Block>,
    pub local_map: IndexVec<Local, CPlace<'tcx>>,
    pub caller_location: Option<CValue<'tcx>>,
    /// Emit `nonnull` markers (only when optimizing).
    pub emit_nonnull: bool,
    /// Where a call of the terminator being translated unwinds to.
    pub unwind_dest: Option<Block>,
    /// Landing pad per MIR cleanup block.
    pub landing_pads: FxHashMap<BasicBlock, Block>,
    /// Landing pad of `UnwindAction::Terminate`, per reason.
    pub terminate_pads: Vec<(UnwindTerminateReason, Block)>,
    /// The exception pointer on its way from a landing pad to `resume`.
    pub exc_var: Option<forge_ir::builder::Variable>,
    /// Per MIR local: the stack slot of its own whose `StorageLive` and
    /// `StorageDead` become lifetime markers (when optimizing; empty
    /// otherwise). The backend then lets slots whose lifetimes never
    /// overlap share their storage.
    pub storage_slots: IndexVec<Local, Option<StackSlot>>,
    /// Most recently resolved `(span, packed_loc)` for debug line stamping.
    last_debug_span: Option<(Span, u64)>,
    /// The x86 widen, compute and narrow chains of the body, lowered to one
    /// packed instruction each (`crate::simd::find_chains`).
    pub widening: Option<Box<crate::simd::WideningChains>>,
}

impl<'tcx> LayoutOfHelpers<'tcx> for FunctionCx<'_, '_, 'tcx> {
    #[inline]
    fn handle_layout_err(&self, err: LayoutError<'tcx>, span: Span, ty: Ty<'tcx>) -> ! {
        FullyMonomorphizedLayoutCx(self.tcx).handle_layout_err(err, span, ty)
    }
}

impl<'tcx> FnAbiOfHelpers<'tcx> for FunctionCx<'_, '_, 'tcx> {
    #[inline]
    fn handle_fn_abi_err(&self, err: FnAbiError<'tcx>, span: Span, req: FnAbiRequest<'tcx>) -> ! {
        FullyMonomorphizedLayoutCx(self.tcx).handle_fn_abi_err(err, span, req)
    }
}

impl<'tcx> layout::HasTyCtxt<'tcx> for FunctionCx<'_, '_, 'tcx> {
    fn tcx<'b>(&'b self) -> TyCtxt<'tcx> {
        self.tcx
    }
}

impl<'tcx> rustc_abi::HasDataLayout for FunctionCx<'_, '_, 'tcx> {
    fn data_layout(&self) -> &rustc_abi::TargetDataLayout {
        &self.tcx.data_layout
    }
}

impl<'tcx> layout::HasTypingEnv<'tcx> for FunctionCx<'_, '_, 'tcx> {
    fn typing_env(&self) -> ty::TypingEnv<'tcx> {
        ty::TypingEnv::fully_monomorphized()
    }
}

impl<'tcx> HasTargetSpec for FunctionCx<'_, '_, 'tcx> {
    fn target_spec(&self) -> &Target {
        &self.tcx.sess.target
    }
}

pub(crate) struct FullyMonomorphizedLayoutCx<'tcx>(pub TyCtxt<'tcx>);

impl<'tcx> LayoutOfHelpers<'tcx> for FullyMonomorphizedLayoutCx<'tcx> {
    #[inline]
    fn handle_layout_err(&self, err: LayoutError<'tcx>, span: Span, ty: Ty<'tcx>) -> ! {
        let message = if let LayoutError::SizeOverflow(_) | LayoutError::InvalidSimd { .. } | LayoutError::ReferencesError(_) = err {
            err.to_string()
        } else {
            format!("failed to get layout for `{}`: {}", ty, err)
        };
        // A layout no place in the source asked for (`layout_of`): rustc
        // reports it with no place, where a dummy span is line 1, column 1
        // of the crate to whoever reads the diagnostic as JSON.
        if span.is_dummy() { self.0.sess.dcx().fatal(message) } else { self.0.sess.dcx().span_fatal(span, message) }
    }
}

impl<'tcx> FnAbiOfHelpers<'tcx> for FullyMonomorphizedLayoutCx<'tcx> {
    #[inline]
    fn handle_fn_abi_err(&self, err: FnAbiError<'tcx>, span: Span, req: FnAbiRequest<'tcx>) -> ! {
        #[cfg(forge_rustc_1_100)]
        {
            layout::codegen_handle_fn_abi_err(self.0, err, span, req).raise_fatal()
        }
        #[cfg(not(forge_rustc_1_100))]
        {
            let FnAbiError::Layout(err) = err;
            self.0.sess.dcx().span_fatal(span, format!("failed to get fn abi for `{req:?}`: {err}"))
        }
    }
}

impl<'tcx> layout::HasTyCtxt<'tcx> for FullyMonomorphizedLayoutCx<'tcx> {
    fn tcx<'b>(&'b self) -> TyCtxt<'tcx> {
        self.0
    }
}

impl<'tcx> rustc_abi::HasDataLayout for FullyMonomorphizedLayoutCx<'tcx> {
    fn data_layout(&self) -> &rustc_abi::TargetDataLayout {
        &self.0.data_layout
    }
}

impl<'tcx> layout::HasTypingEnv<'tcx> for FullyMonomorphizedLayoutCx<'tcx> {
    fn typing_env(&self) -> ty::TypingEnv<'tcx> {
        ty::TypingEnv::fully_monomorphized()
    }
}

impl<'tcx> HasTargetSpec for FullyMonomorphizedLayoutCx<'tcx> {
    fn target_spec(&self) -> &Target {
        &self.0.sess.target
    }
}

pub(crate) fn scalar_to_ir(tcx: TyCtxt<'_>, s: Scalar) -> Type {
    try_scalar_to_ir(tcx, s).unwrap_or_else(|| match s.primitive() {
        // Names the plugin: the wrapper then compiles the crate with LLVM.
        Primitive::Float(rustc_abi::Float::F16) => tcx.dcx().fatal(format!(
            "rustc_codegen_forge: scalar f16 is only supported on AArch64 and x86_64 targets, not `{}`",
            tcx.sess.target.llvm_target
        )),
        other => tcx.dcx().fatal(format!("{other:?} is not supported by rustc_codegen_forge")),
    })
}

#[inline]
pub(crate) fn ptr_ty(tcx: TyCtxt<'_>) -> Type {
    if tcx.sess.target.pointer_width == 32 { Type::I32 } else { Type::I64 }
}

pub(crate) fn try_scalar_to_ir(tcx: TyCtxt<'_>, s: Scalar) -> Option<Type> {
    use rustc_abi::{Float, Integer};
    Some(match s.primitive() {
        Primitive::Int(i, _) => match i {
            Integer::I8 => Type::I8,
            Integer::I16 => Type::I16,
            Integer::I32 => Type::I32,
            Integer::I64 => Type::I64,
            Integer::I128 => Type::I128,
        },
        Primitive::Float(f) => match f {
            Float::F16 if matches!(tcx.sess.target.arch, rustc_target::spec::Arch::AArch64 | rustc_target::spec::Arch::X86_64) => Type::F16,
            Float::F32 => Type::F32,
            Float::F64 => Type::F64,
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            Float::F128 if crate::scratch_quad_transport() || quad_wire_body_active() => Type::I128,
            Float::F128 if matches!(tcx.sess.target.arch, rustc_target::spec::Arch::AArch64 | rustc_target::spec::Arch::X86_64) => Type::V128,
            _ => return None,
        },
        Primitive::Pointer(_) => ptr_ty(tcx),
    })
}

impl<'tcx> FunctionCx<'_, '_, 'tcx> {
    #[inline]
    pub fn layout_of(&self, ty: Ty<'tcx>) -> TyAndLayout<'tcx> {
        self.mcx.layout_of(ty)
    }

    pub fn spanned_layout_of(&self, ty: Ty<'tcx>, span: Span) -> TyAndLayout<'tcx> {
        self.mcx.spanned_layout_of(ty, span)
    }

    #[inline]
    pub fn monomorphize<T>(&self, value: T) -> T
    where
        T: TypeFoldable<TyCtxt<'tcx>> + Copy,
    {
        if !value.has_type_flags(ty::TypeFlags::all().difference(ty::TypeFlags::HAS_RE_ERASED)) {
            return value;
        }
        self.instance.instantiate_mir_and_normalize_erasing_regions(
            self.tcx,
            self.typing_env(),
            ty::EarlyBinder::bind(self.tcx, value),
        )
    }

    #[inline]
    pub fn ptr_ty(&self) -> Type {
        ptr_ty(self.tcx)
    }

    #[inline]
    pub fn scalar_ty(&self, s: Scalar) -> Type {
        scalar_to_ir(self.tcx, s)
    }

    /// Load flags implied by a scalar's validity range (`bool`: 0 or 1).
    pub fn scalar_load_flags(&self, s: Scalar) -> MemFlags {
        match s {
            Scalar::Initialized { value: Primitive::Int(rustc_abi::Integer::I8, _), valid_range }
                if valid_range.start == 0 && valid_range.end == 1 =>
            {
                MemFlags::BOOL
            }
            _ => MemFlags::default(),
        }
    }

    /// Wraps `v` in a `nonnull` marker if values of scalar `s` can never be
    /// zero (references, `NonNull`, `Box`, `NonZero*`), so the optimizer can
    /// fold the null checks of `Option<&T>` and friends.
    pub fn mark_nonnull(&mut self, v: Value, s: Scalar) -> Value {
        if !self.emit_nonnull || !matches!(s.primitive(), Primitive::Pointer(_) | Primitive::Int(..)) {
            return v;
        }
        let ty = self.bcx.ty(v);
        if !ty.is_int() || ty.bits() > 64 || s.valid_range(&self.tcx).contains(0) {
            return v;
        }
        match self.bcx.func.value_inst_data(v) {
            Some(forge_ir::InstData::Iconst { .. })
            | Some(forge_ir::InstData::StackAddr { .. })
            | Some(forge_ir::InstData::SymbolAddr { .. })
            | Some(forge_ir::InstData::Unary { op: UnaryOp::NonNull, .. }) => v,
            _ => self.bcx.unary(UnaryOp::NonNull, ty, v),
        }
    }

    /// Applies [`Self::mark_nonnull`] to the scalar(s) of a by-value `CValue`.
    pub fn mark_value(&mut self, v: CValue<'tcx>) -> CValue<'tcx> {
        let layout = v.layout();
        match layout.backend_repr {
            BackendRepr::Scalar(s) => match v.try_scalar() {
                Some(x) => CValue::by_val(self.mark_nonnull(x, s), layout),
                None => v,
            },
            BackendRepr::ScalarPair { a, b, .. } => match v.try_scalar_pair() {
                Some((x, y)) => {
                    let x = self.mark_nonnull(x, a);
                    let y = self.mark_nonnull(y, b);
                    CValue::by_val_pair(x, y, layout)
                }
                None => v,
            },
            _ => v,
        }
    }

    pub fn type_has_metadata(&self, ty: Ty<'tcx>) -> bool {
        self.tcx.type_has_metadata(ty, self.typing_env())
    }

    #[inline]
    pub fn get_block(&self, bb: BasicBlock) -> Block {
        self.block_map[bb]
    }

    /// How a field of `parent` maps onto parent's SSA components:
    /// `Some(0)`/`Some(1)` = scalar component a/b, `Some(2)` = the whole pair.
    pub fn scalar_projection(
        &self,
        parent: TyAndLayout<'tcx>,
        field: TyAndLayout<'tcx>,
        offset: Size,
    ) -> Option<u8> {
        match (parent.backend_repr, field.backend_repr) {
            (BackendRepr::Scalar(_), BackendRepr::Scalar(_)) if offset == Size::ZERO && field.size == parent.size => {
                Some(0)
            }
            (BackendRepr::ScalarPair { a, b, b_offset }, BackendRepr::Scalar(fs)) => {
                let dl = &self.tcx.data_layout;
                if offset == Size::ZERO && fs.size(dl) == a.size(dl) {
                    Some(0)
                } else if offset == b_offset && fs.size(dl) == b.size(dl) {
                    Some(1)
                } else {
                    None
                }
            }
            (BackendRepr::ScalarPair { b_offset: pb, .. }, BackendRepr::ScalarPair { b_offset: fb, .. })
                if offset == Size::ZERO && field.size == parent.size && pb == fb =>
            {
                Some(2)
            }
            _ => None,
        }
    }

    pub fn create_stack_slot(&mut self, size: u32, align: u32) -> Pointer {
        // Keep x86 vector slots visible to promotion and copy propagation.
        // The backend aligns surviving slots inside a fixed frame on Win64
        // (for SEH), and realigns the frame on System V.
        let native_slot = self.tcx.sess.target.arch == rustc_target::spec::Arch::X86_64
            && (align <= 4096 || (!self.tcx.sess.target.is_like_windows && align <= (1 << 29)));
        if align <= 16 || native_slot {
            let ss = self.bcx.func.create_stack_slot(size.max(1), align);
            Pointer::stack_slot(ss)
        } else {
            // Over-aligned: allocate extra space and realign dynamically.
            let padded = size.checked_add(align).unwrap_or_else(|| {
                self.tcx.sess.dcx().fatal(format!("stack slot of {size} bytes aligned to {align} exceeds 4 GiB"))
            });
            let ss = self.bcx.func.create_stack_slot(padded, 16);
            let ptr_ty = self.ptr_ty();
            let base = self.bcx.stack_addr(ss, 0);
            let mask = self.bcx.iconst(ptr_ty, (align - 1) as i64);
            let t = self.bcx.iadd(base, mask);
            let m = self.bcx.iconst(ptr_ty, !((align as i64) - 1));
            Pointer::new(self.bcx.band(t, m))
        }
    }

    /// Integer/float/pointer constant of a scalar layout.
    pub fn const_scalar_value(&mut self, layout: TyAndLayout<'tcx>, bits: u128) -> Value {
        let ty = match layout.backend_repr {
            BackendRepr::Scalar(s) => self.scalar_ty(s),
            _ => Type::int(layout.size.bits() as u32).unwrap_or_else(|| bug(format_args!("const of {:?}", layout.ty))),
        };
        self.iconst_bits(ty, bits)
    }

    pub fn iconst_bits(&mut self, ty: Type, bits: u128) -> Value {
        match ty {
            Type::V128 => self.bcx.vconst(bits),
            Type::F16 => self.bcx.fconst_bits(Type::F16, bits as u16 as u64),
            Type::F32 => self.bcx.fconst_bits(Type::F32, bits as u32 as u64),
            Type::F64 => self.bcx.fconst_bits(Type::F64, bits as u64),
            Type::I128 => {
                if (bits as i128) == (bits as i64 as i128) {
                    self.bcx.iconst(Type::I128, bits as i64)
                } else {
                    // lo | (hi << 64)
                    let lo = self.bcx.iconst(Type::I64, bits as u64 as i64);
                    let hi = self.bcx.iconst(Type::I64, (bits >> 64) as u64 as i64);
                    let lo = self.bcx.unary(UnaryOp::Uext, Type::I128, lo);
                    let hi = self.bcx.unary(UnaryOp::Uext, Type::I128, hi);
                    let s = self.bcx.iconst(Type::I128, 64);
                    let hi = self.bcx.ishl(hi, s);
                    self.bcx.bor(lo, hi)
                }
            }
            _ => self.bcx.iconst(ty, bits as u64 as i64),
        }
    }

    /// Memory copy of a constant number of bytes.
    pub fn emit_memcpy(&mut self, dst: Pointer, src: Pointer, size: u64, align: u64) {
        if size == 0 {
            return;
        }
        // Small copies: explicit loads/stores (the optimizer can promote them).
        // AArch64 (like x86-64) handles unaligned accesses in hardware, so use
        // the widest chunks regardless of alignment: 8, then 4/2/1 for the tail.
        let unaligned_ok = self.tcx.sess.target.arch == rustc_target::spec::Arch::AArch64
            || self.tcx.sess.target.arch == rustc_target::spec::Arch::X86_64
            || self.tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32;
        // On wasm32 an 8-byte chunk of a 4-aligned aggregate straddles two
        // `usize` fields (a `Range`, a slice iterator): SROA would then pack
        // both into one `i64` and hide the loop index from the loop passes.
        // Only copies between stack slots (what SROA promotes) are split,
        // and only at O2/O3, where the loop vectorizer runs: elsewhere the
        // wider chunks are fewer instructions.
        use rustc_session::config::OptLevel;
        let stack_copy = matches!((dst.base, src.base), (crate::place::PointerBase::Stack(_), crate::place::PointerBase::Stack(_)));
        let speed = matches!(self.tcx.sess.opts.optimize, OptLevel::More | OptLevel::Aggressive);
        let widest = if self.tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32 && stack_copy && speed { align.clamp(4, 8) } else { 8 };
        if size <= 64 {
            let mut off = 0;
            while off < size {
                let rem = size - off;
                let unit = [8u64, 4, 2, 1]
                    .into_iter()
                    .find(|&u| u <= widest && u <= rem && (unaligned_ok || (align >= u && off % u == 0)))
                    .unwrap_or(1);
                let ty = Type::int((unit * 8) as u32).unwrap();
                let flags = if align >= unit { MemFlags::ALIGNED } else { MemFlags::default() };
                let v = src.offset_i64(self, off as i64).load(self, ty, flags);
                dst.offset_i64(self, off as i64).store(self, v, flags);
                off += unit;
            }
            return;
        }
        let d = dst.get_addr(self);
        let s = src.get_addr(self);
        let len = self.bcx.iconst(self.ptr_ty(), size as i64);
        self.bcx.memop(MemOpKind::Copy, d, s, len);
    }

    pub fn get_local_place(&self, local: Local) -> CPlace<'tcx> {
        self.local_map[local]
    }

    pub fn get_caller_location(&mut self, source_info: mir::SourceInfo) -> CValue<'tcx> {
        let caller_location = self.caller_location;
        self.mir.caller_location_span(source_info, caller_location, self.tcx, |span| {
            let const_loc = self.tcx.span_as_caller_location(span);
            crate::constant::codegen_const_value(self, const_loc, self.tcx.caller_location_ty())
        })
    }

    pub fn symbol_addr(&mut self, sym: IrSym) -> Value {
        self.bcx.symbol_addr(sym, 0)
    }

    /// Calls a libc/compiler-builtins function by name.
    pub fn lib_call(&mut self, name: &str, params: &[Type], returns: &[Type], args: &[Value]) -> smallvec::SmallVec<[Value; 2]> {
        let id = self.mcx.lib_func(name, params, returns);
        let inst = self.bcx.call(id, args, returns);
        self.bcx.func.inst_results(inst).collect()
    }
}

// ================================================================ SSA analysis

struct SsaAnalysis<'a, 'm, 'f, 'tcx> {
    fx: &'a FunctionCx<'m, 'f, 'tcx>,
    locals: IndexVec<Local, LocalInfo<'tcx>>,
}

#[derive(Copy, Clone)]
pub(crate) struct LocalInfo<'tcx> {
    pub layout: TyAndLayout<'tcx>,
    pub needs_address: bool,
}

impl<'tcx> LocalInfo<'tcx> {
    fn new(layout: TyAndLayout<'tcx>) -> Self {
        let needs_address = !matches!(layout.backend_repr, BackendRepr::Scalar(_) | BackendRepr::ScalarPair { .. });
        Self { layout, needs_address }
    }
}

impl<'tcx> Visitor<'tcx> for SsaAnalysis<'_, '_, '_, 'tcx> {
    fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, _location: Location) {
        let local = &mut self.locals[place.local];
        if local.needs_address {
            return;
        }
        match context {
            PlaceContext::NonMutatingUse(
                NonMutatingUseContext::SharedBorrow | NonMutatingUseContext::FakeBorrow | NonMutatingUseContext::RawBorrow,
            )
            | PlaceContext::MutatingUse(
                MutatingUseContext::Borrow
                | MutatingUseContext::RawBorrow
                | MutatingUseContext::Drop
                | MutatingUseContext::AsmOutput,
            ) => {
                local.needs_address = true;
                return;
            }
            _ => {}
        }
        if place.projection.is_empty() || matches!(place.projection.first(), Some(PlaceElem::Deref)) {
            return;
        }
        // Projections must stay within the SSA components of the local.
        let fx = self.fx;
        let mut layout = local.layout;
        for elem in place.projection {
            match elem {
                PlaceElem::Deref => return, // the rest is memory
                PlaceElem::Field(f, _) => {
                    let fl = layout.field(fx, f.index());
                    if fl.is_zst() {
                        return;
                    }
                    if fx.scalar_projection(layout, fl, layout.fields.offset(f.index())).is_none() {
                        local.needs_address = true;
                        return;
                    }
                    layout = fl;
                }
                PlaceElem::Downcast(_, v) => layout = layout.for_variant(fx, v),
                PlaceElem::OpaqueCast(_) | PlaceElem::UnwrapUnsafeBinder(_) => {
                    local.needs_address = true;
                    return;
                }
                _ => {
                    local.needs_address = true;
                    return;
                }
            }
        }
    }
}

// =================================================================== codegen_fn

/// Index of the file of `span` in the module's debug info, its line and
/// its column (1-based, in bytes from the start of the line, as with the
/// LLVM backend: no scan of the source text; 0 for a position without a
/// line).
pub(crate) fn debug_loc(mcx: &mut ModuleCx<'_>, span: Span) -> Option<(u32, u32, u32)> {
    if span.is_dummy() || mcx.module.decls.debug.is_none() {
        return None;
    }
    let pos = span.lo();
    if let Some((lo, hi, file, line)) = mcx.last_debug_line
        && pos >= lo
        && pos < hi
    {
        return Some((file, line, (pos - lo).0 + 1));
    }
    if let Some((ref sf, file)) = mcx.last_debug_file
        && pos >= sf.start_pos
        && pos < sf.end_position()
    {
        let (line, col) = match sf.lookup_line(sf.relative_position(pos)) {
            Some(idx) => {
                let bounds = sf.line_bounds(idx);
                let line = (idx + 1) as u32;
                mcx.last_debug_line = Some((bounds.start, bounds.end, file, line));
                (line, (pos - bounds.start).0 + 1)
            }
            None => (0, 0),
        };
        return Some((file, line, col));
    }
    let dbg = mcx.module.decls.debug.as_mut()?;
    let (source, line_idx) = match mcx.tcx.sess.source_map().lookup_line(pos) {
        Ok(loc) => (loc.sf, Some(loc.line)),
        Err(empty_file) => (empty_file, None),
    };
    let remapped = !mcx.tcx.sess.opts.remap_path_prefix.is_empty()
        || mcx.tcx.sess.opts.unstable_opts.remap_cwd_prefix.is_some();
    let file = *mcx.debug_files.entry(source.start_pos).or_insert_with(|| {
        // `--remap-path-prefix` decides, as with the other backends. Without
        // it the standard library's sources keep their local names.
        let name = if remapped {
            source.name.display(rustc_span::RemapPathScopeComponents::DEBUGINFO).to_string()
        } else {
            source.name.prefer_local_unconditionally().to_string()
        };
        // Different source files can have the same displayed name.
        *mcx.debug_file_names.entry(name).or_insert_with_key(|name| {
            dbg.files.push(name.clone());
            (dbg.files.len() - 1) as u32
        })
    });
    let (line, col) = match line_idx {
        Some(idx) => {
            let bounds = source.line_bounds(idx);
            let line = (idx + 1) as u32;
            mcx.last_debug_line = Some((bounds.start, bounds.end, file, line));
            (line, (pos - bounds.start).0 + 1)
        }
        None => (0, 0),
    };
    mcx.last_debug_file = Some((source, file));
    Some((file, line, col))
}

/// Stamps instructions in `[before..after)` with the packed source location
/// of `span` (only called when `after > before`).
#[inline]
fn stamp_debug_loc(fx: &mut FunctionCx<'_, '_, '_>, before: usize, after: usize, span: Span) {
    if fx.bcx.func.locs.len() < before {
        fx.bcx.func.locs.resize(before, 0);
    }
    let loc = if let Some((prev_span, prev_loc)) = fx.last_debug_span
        && prev_span == span
    {
        prev_loc
    } else {
        // A statement from a macro expansion is at the macro's use (what
        // `#[collapse_debuginfo]` asks for, as with the LLVM backend).
        let collapsed = if span.is_dummy() || span.ctxt() == fx.mir.span.ctxt() {
            span
        } else {
            rustc_span::hygiene::walk_chain_collapsed(span, fx.mir.span)
        };
        let loc = match debug_loc(fx.mcx, collapsed) {
            Some((file, line, col)) => forge_ir::pack_loc(file, line, col),
            None => 0,
        };
        fx.last_debug_span = Some((span, loc));
        loc
    };
    fx.bcx.func.locs.resize(after, loc);
}

/// A function's name as LLVM's CodeView has it: its scope's path, its
/// name and its generic arguments, as in
/// `core::fmt::rt::Argument::new_display<u32>`. An inherent method is
/// scoped by its self type, as `rustc_codegen_llvm` scopes it.
fn codeview_name<'tcx>(tcx: TyCtxt<'tcx>, instance: Instance<'tcx>) -> String {
    use rustc_codegen_ssa::debuginfo::type_names;
    let def_id = instance.def_id();
    let typing_env = ty::TypingEnv::fully_monomorphized();
    let mut name = String::with_capacity(64);
    let self_ty = tcx.inherent_impl_of_assoc(def_id).map(|imp| {
        tcx.instantiate_and_normalize_erasing_regions(instance.args, typing_env, tcx.type_of(imp))
    });
    match self_ty.as_ref().map(|t| (t, t.kind())) {
        Some((&t, &ty::Adt(def, _))) if !def.is_box() => {
            if tcx.sess.opts.debuginfo == rustc_session::config::DebugInfo::Full && !t.has_param() {
                name.push_str(&type_names::compute_debuginfo_type_name(tcx, t, true));
            } else {
                type_names::push_item_name(tcx, def.did(), true, &mut name);
            }
        }
        _ => {
            if let Some(index) = tcx.def_key(def_id).parent {
                type_names::push_item_name(tcx, rustc_hir::def_id::DefId { krate: def_id.krate, index }, true, &mut name);
            }
        }
    }
    if !name.is_empty() {
        name.push_str("::");
    }
    type_names::push_item_name(tcx, def_id, false, &mut name);
    // A closure has the generic arguments of the function it is in. An
    // instance's arguments are not always normalized: a provided trait
    // method reached through an impl has the impl's trait arguments, as
    // `<I as Stream>::Slice` for `impl<I: Stream> Parser<I, I::Slice>`, and
    // `push_generic_args` asserts that they are (#1243). They are normalized
    // first, as `rustc_codegen_llvm` does.
    let generics = tcx.generics_of(tcx.typeck_root_def_id(def_id));
    let args = instance.args.truncate_to(tcx, generics);
    let args = tcx.normalize_erasing_regions(typing_env, ty::Unnormalized::new_wip(args));
    type_names::push_generic_args(tcx, args, &mut name);
    name
}

fn record_debug_fn<'tcx>(mcx: &mut ModuleCx<'tcx>, instance: Instance<'tcx>, func: FuncId, symbol_name: &str, span: Span) {
    let Some((file, line, _)) = debug_loc(mcx, span) else { return };
    let tcx = mcx.tcx;
    // MSVC debug info is CodeView, which names a function by its full path.
    let name = if tcx.sess.target.is_like_msvc {
        codeview_name(tcx, instance)
    } else {
        mcx.def_path_names
            .entry(instance.def_id())
            .or_insert_with(|| rustc_middle::ty::print::with_no_trimmed_paths!(tcx.def_path_str(instance.def_id())))
            .clone()
    };
    let dbg = mcx.module.decls.debug.as_mut().unwrap();
    dbg.funcs.push(forge_ir::DebugFunc {
        func,
        name,
        linkage_name: symbol_name.strip_prefix('\x01').unwrap_or(symbol_name).to_string(),
        file,
        line,
    });
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
thread_local! {
    static QUAD_WIRE_BODY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn quad_wire_body_active() -> bool {
    QUAD_WIRE_BODY.get()
}

pub(crate) fn codegen_fn<'tcx>(mcx: &mut ModuleCx<'tcx>, instance: Instance<'tcx>) {
    #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
    let _quad_scope = {
        struct Scope(bool);
        impl Drop for Scope {
            fn drop(&mut self) { QUAD_WIRE_BODY.set(self.0); }
        }
        Scope(QUAD_WIRE_BODY.replace(mcx.quad_cmp_stage.contains(&instance) || mcx.quad_div_stage.contains(&instance)
            || mcx.quad_complex_stage.contains(&instance)
            || mcx.quad_complex_constructor == Some(instance)
            || mcx.quad_complex_cmp.contains_key(&instance)
            || mcx.quad_fmod_stage.contains(&instance)
            || mcx.quad_rint_stage.contains(&instance)
            || mcx.quad_pow_stage.contains(&instance)
            || mcx.quad_mul_assign_primitive.is_some_and(|(caller, _)| caller == instance)
            || mcx.quad_rint_arithmetic.is_some_and(|(caller, _, _)| caller == instance)
            || mcx.quad_rint_eq.is_some_and(|(caller, _)| caller == instance)))
    };

    let tcx = mcx.tcx;
    let func_id = mcx.get_func(instance);
    let mir = tcx.instance_mir(instance.def);
    let fn_abi = mcx.fn_abi(instance);
    let decl = mcx.module.decls.func(func_id);

    let mut func = forge_ir::Function::new_with_ptr(decl.name.clone(), decl.sig.clone(), mcx.module.decls.ptr_32);
    let blocks = mir.basic_blocks.len();
    let est_stmts: usize = mir.basic_blocks.iter().map(|bb| bb.statements.len() + 1).sum();
    let est_insts = (est_stmts * 2).max(16);
    func.blocks.reserve(blocks);
    func.layout.reserve(blocks);
    func.insts.reserve(est_insts);
    func.results.reserve(est_insts);
    func.values.reserve(est_insts);
    func.pool.reserve(est_insts);
    if tcx.sess.target.arch == rustc_target::spec::Arch::AArch64 {
        let fp16 = match mcx.explicit_fp16 {
            Some(v) => v,
            None => *mcx
                .fp16_defs
                .entry(instance.def_id())
                .or_insert_with(|| tcx.asm_target_features(instance.def_id()).iter().any(|f| f.as_str() == "fp16")),
        };
        func.aarch64_fp16 = Some(fp16);
    }
    func.stack_protector = mcx.stack_protector;
    if mcx.module.decls.debug.is_some() {
        func.locs.reserve(est_insts);
        record_debug_fn(mcx, instance, func_id, &func.name, mir.span);
    }
    let mut ssa = std::mem::take(&mut mcx.ssa);
    {
        let mut bcx = FunctionBuilder::new(&mut func, &mut ssa);
        let block_map: IndexVec<BasicBlock, Block> = mir.basic_blocks.indices().map(|_| bcx.create_block()).collect();
        // MIR's start block has no predecessors. Define the ABI parameters
        // there so even a leaf function needs just one Forge block.
        let start_block = block_map[START_BLOCK];
        let mut fx = FunctionCx {
            mcx: &mut *mcx,
            tcx,
            instance,
            mir,
            fn_abi,
            bcx,
            block_map,
            local_map: IndexVec::with_capacity(mir.local_decls.len()),
            caller_location: None,
            emit_nonnull: tcx.sess.opts.optimize != rustc_session::config::OptLevel::No,
            unwind_dest: None,
            landing_pads: FxHashMap::default(),
            terminate_pads: Vec::new(),
            exc_var: None,
            storage_slots: IndexVec::new(),
            last_debug_span: None,
            widening: None,
        };
        codegen_fn_body(&mut fx, start_block);
        fx.bcx.finalize();
    }
    if mcx.unwind {
        // One landing-pad block per unwind edge, without block arguments:
        // the optimizer then never has to compute anything "on" an unwind
        // edge (which leaves from the middle of its block).
        forge_ir::unwind::split_unwind_edges(&mut func);
    }
    mcx.ssa = ssa;
    if tcx.sess.opts.optimize != rustc_session::config::OptLevel::No {
        mark_pointer_params(tcx, &mut func, fn_abi);
    }

    if let Some(filter) = &mcx.dump_ir
        && func.name.contains(filter.as_str())
    {
        eprintln!("{}", forge_ir::print::function_to_string(&func, Some(&mcx.module.decls)));
    }
    // (Per function: the environment is read once.)
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if (cfg!(debug_assertions) || *VERIFY.get_or_init(|| crate::env_flag("FORGE_VERIFY")))
        && let Err(e) = forge_ir::verify::verify_function(&func, Some(&mcx.module.decls))
    {
        eprintln!("{}", forge_ir::print::function_to_string(&func, Some(&mcx.module.decls)));
        tcx.dcx().fatal(format!("{e}"));
    }
    mcx.module.define_func(func_id, func);
}

/// Records what rustc guarantees about the memory behind each pointer
/// parameter, see [`crate::abi::PointerFacts`]. The `ro_args` pass flags
/// loads through the readonly ones `readonly notrap scoped` (also after
/// inlining), so LICM can hoist them, e.g. a sort pivot.
fn mark_pointer_params<'tcx>(
    tcx: TyCtxt<'tcx>,
    func: &mut forge_ir::Function,
    fn_abi: &rustc_target::callconv::FnAbi<'tcx, rustc_middle::ty::Ty<'tcx>>,
) {
    if fn_abi.c_variadic {
        return;
    }
    let Some(entry) = func.entry_block() else { return };
    let num_params = func.block_params(entry).len();
    crate::abi::for_each_pointer_fact(tcx, fn_abi, num_params, |idx, facts| {
        if facts.noalias {
            func.noalias_args.push(idx);
        }
        if facts.dereferenceable > 0 {
            func.deref_args.push((idx, facts.dereferenceable));
            if facts.readonly {
                func.ro_args.push((idx, facts.dereferenceable));
            }
        }
    });
}

/// Leaf functions of std's runtime that never unwind. They are not
/// generic and not `#[inline]`: a program calls the copy compiled into
/// libstd, whose body Forge never sees, so nothing infers it (LLVM does,
/// from std's bitcode, when std takes part in LTO). Every `MutexGuard`
/// drop calls the first two; a landing pad for them is dead code.
///
/// * `panic_count::is_zero_slow_path` reads a `const` thread-local `Cell`
///   that has no destructor (`LocalKey::with` cannot fail on those);
/// * the pthread mutex `unlock` and both `drop`s are libc calls
///   (`pthread_mutex_unlock`, `_trylock`, `_destroy`) whose results only
///   `debug_assert!`s read, off in the libstd that ships.
///
/// Matched by the path of the function or, for a method, of its type.
fn std_leaf_never_unwinds<'tcx>(tcx: TyCtxt<'tcx>, instance: Instance<'tcx>) -> bool {
    let did = instance.def_id();
    if did.is_local() || !matches!(instance.def, ty::InstanceKind::Item(_)) || tcx.crate_name(did.krate) != rustc_span::sym::std {
        return false;
    }
    let Some(name) = tcx.opt_item_name(did) else { return false };
    if !matches!(name.as_str(), "is_zero_slow_path" | "unlock" | "drop") {
        return false;
    }
    // Only the libstd that ships with the toolchain (debug assertions off,
    // checked above): a std built from source (`-Zbuild-std`,
    // `FORGE_BUILD_STD`) may have its `debug_assert!`s on, and those panic.
    let src = tcx.used_crate_source(did.krate);
    if !src.rlib.as_ref().is_some_and(|p| p.to_string_lossy().contains("/lib/rustlib/")) {
        return false;
    }
    let parent = tcx.parent(did);
    let owner = if matches!(tcx.def_kind(parent), rustc_hir::def::DefKind::Impl { .. }) {
        match tcx.type_of(parent).skip_binder().kind() {
            ty::Adt(adt, _) => adt.did(),
            _ => return false,
        }
    } else {
        parent
    };
    let owner = tcx.def_path(owner).to_string_no_crate_verbose();
    matches!(
        (owner.as_str(), name.as_str()),
        ("::panicking::panic_count", "is_zero_slow_path")
            | ("::sys::pal::unix::sync::mutex::Mutex", "unlock" | "drop")
            | ("::sys::sync::mutex::pthread::Mutex", "drop")
    )
}

/// An `assume` whose condition is known to be false in this session.
fn assumes_false<'tcx>(fx: &FunctionCx<'_, '_, 'tcx>, stmt: &Statement<'tcx>) -> bool {
    match &stmt.kind {
        StatementKind::Intrinsic(i) => match &**i {
            NonDivergingIntrinsic::Assume(Operand::RuntimeChecks(c)) => !c.value(fx.tcx.sess),
            _ => false,
        },
        _ => false,
    }
}

fn codegen_fn_body<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, start_block: Block) {
    // Entry block params = function params.
    for i in 0..fx.bcx.func.sig.params.len() {
        let ty = fx.bcx.func.sig.params[i].ty;
        fx.bcx.append_block_param(start_block, ty);
    }
    fx.bcx.switch_to_block(start_block);
    fx.bcx.seal_block(start_block);
    // Compute each local's layout once for both SSA analysis and the
    // prelude. Stop before querying any temporary of an uncallable body.
    let mut locals = IndexVec::with_capacity(fx.mir.local_decls.len());
    locals.push(LocalInfo::new(fx.fn_abi.ret.layout));
    for (local, decl) in fx.mir.local_decls.iter_enumerated().skip(1) {
        let layout = fx.spanned_layout_of(fx.monomorphize(decl.ty), decl.source_info.span);
        if local.index() <= fx.mir.arg_count && layout.is_uninhabited() {
            fx.bcx.trap(1);
            return;
        }
        locals.push(LocalInfo::new(layout));
    }
    let mut analysis = SsaAnalysis { fx, locals };
    analysis.visit_body(fx.mir);
    let locals = analysis.locals;
    crate::abi::codegen_fn_prelude(fx, start_block, locals);

    fx.widening = crate::simd::find_chains(fx);
    let reachable = traversal::mono_reachable_as_bitset(fx.mir, fx.tcx, fx.instance);
    let predecessors = fx.mir.basic_blocks.predecessors();
    for (bb, bb_data) in fx.mir.basic_blocks.iter_enumerated() {
        let block = fx.get_block(bb);
        fx.bcx.switch_to_block(block);
        // Lowering an incoming MIR edge can introduce intermediate Forge
        // blocks (e.g. landing pads), but emits the whole edge before it
        // moves to the next MIR block. Read directly through completed
        // predecessors instead of building and then removing trivial phis.
        if bb != START_BLOCK && predecessors[bb].iter().all(|&pred| pred < bb) {
            fx.bcx.seal_block(block);
        }
        if !reachable.contains(bb) || (bb_data.is_cleanup && !fx.mcx.unwind) {
            // panic=abort: cleanup blocks are dead.
            fx.bcx.set_cold(block);
            fx.bcx.trap(1);
            continue;
        }
        if bb_data.is_cleanup {
            fx.bcx.set_cold(block);
        }
        if bb_data.statements.iter().any(|s| assumes_false(fx, s)) {
            // `assume(false)`: reaching the block is UB. This is how MIR
            // spells a disabled `if ub_checks() { precondition_check() }`
            // whose else branch was unreachable.
            fx.bcx.set_cold(block);
            fx.bcx.trap(1);
            continue;
        }
        let debug = fx.mcx.module.decls.debug.is_some();
        if debug {
            for stmt in &bb_data.statements {
                let before = fx.bcx.func.insts.len();
                codegen_stmt(fx, stmt);
                let after = fx.bcx.func.insts.len();
                if after > before {
                    stamp_debug_loc(fx, before, after, stmt.source_info.span);
                }
            }
            let before = fx.bcx.func.insts.len();
            codegen_terminator(fx, bb, bb_data);
            let after = fx.bcx.func.insts.len();
            if after > before {
                stamp_debug_loc(fx, before, after, bb_data.terminator().source_info.span);
            }
        } else {
            for stmt in &bb_data.statements {
                codegen_stmt(fx, stmt);
            }
            codegen_terminator(fx, bb, bb_data);
        }
    }
}

/// The exception pointer variable of the function.
fn exc_var(fx: &mut FunctionCx<'_, '_, '_>) -> forge_ir::builder::Variable {
    if let Some(v) = fx.exc_var {
        return v;
    }
    let v = fx.bcx.declare_var(fx.ptr_ty());
    fx.exc_var = Some(v);
    v
}

/// Declares the personality routine of the functions with landing pads.
pub(crate) fn declare_personality(fx: &mut FunctionCx<'_, '_, '_>) {
    // WebAssembly has no unwind tables for a personality to read: the
    // engine finds the `try_table` that catches.
    if fx.mcx.module.decls.personality.is_some() || fx.tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32 {
        return;
    }
    let id = match fx.tcx.lang_items().eh_personality() {
        Some(def_id) => fx.mcx.get_func(Instance::mono(fx.tcx, def_id)),
        None => fx.mcx.module.declare_func("rust_eh_personality", Signature::default(), Linkage::Import),
    };
    fx.mcx.module.decls.personality = Some(id);
}

/// The block a call of the current terminator unwinds to, if it needs one.
fn unwind_block<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, action: UnwindAction, span: Span) -> Option<Block> {
    if !fx.mcx.unwind {
        return None;
    }
    let saved = fx.bcx.current_block();
    let pad = match action {
        UnwindAction::Continue | UnwindAction::Unreachable => return None,
        UnwindAction::Cleanup(bb) => {
            if let Some(&b) = fx.landing_pads.get(&bb) {
                return Some(b);
            }
            let pad = fx.bcx.create_block();
            fx.bcx.set_cold(pad);
            fx.bcx.switch_to_block(pad);
            let e = fx.bcx.landingpad();
            let var = exc_var(fx);
            fx.bcx.def_var(var, e);
            let target = fx.get_block(bb);
            fx.bcx.jump(target, &[]);
            fx.landing_pads.insert(bb, pad);
            pad
        }
        UnwindAction::Terminate(reason) => {
            if let Some(&(_, b)) = fx.terminate_pads.iter().find(|(r, _)| *r == reason) {
                return Some(b);
            }
            let pad = fx.bcx.create_block();
            fx.bcx.set_cold(pad);
            fx.bcx.switch_to_block(pad);
            fx.bcx.landingpad();
            codegen_panic_inner(fx, reason.lang_item(), &[], span);
            fx.terminate_pads.push((reason, pad));
            pad
        }
    };
    declare_personality(fx);
    if let Some(b) = saved {
        fx.bcx.switch_to_block(b);
    }
    Some(pad)
}

/// The type descriptor that the `catch (rust_panic&)` handler of
/// `catch_unwind` names on MSVC ([`forge_ir::unwind::MSVC_CATCH_TYPEINFO`]):
/// std's `TypeDescriptor` for panics (`panic_unwind/src/seh.rs`), which
/// `__CxxFrameHandler3` matches by name. One copy per link, as rustc's
/// `__rust_panic_type_info`.
pub(crate) fn define_msvc_catch_typeinfo(mcx: &mut ModuleCx<'_>) {
    use forge_ir::{DataKind, DataReloc, Linkage, Symbol};
    let name = forge_ir::unwind::MSVC_CATCH_TYPEINFO;
    if mcx.module.decls.data_by_name(name).is_some_and(|d| mcx.module.decls.data(d).linkage == Linkage::Weak) {
        return;
    }
    let vtable = mcx.module.declare_data("??_7type_info@@6B@", Linkage::Import, DataKind::ReadOnly);
    let id = mcx.module.declare_data(name, Linkage::Weak, DataKind::ReadOnly);
    let d = &mut mcx.module.decls.datas[id.index()];
    d.align = 8;
    d.bytes = [&[0u8; 16][..], b"rust_panic\0"].concat();
    d.relocs = vec![DataReloc { offset: 0, target: Symbol::Data(vtable), addend: 0 }];
}

/// Ends the current block after a call that may unwind to the current
/// unwind destination; the code that follows runs when the call returns.
pub(crate) fn invoke_after_call(fx: &mut FunctionCx<'_, '_, '_>, can_unwind: bool) {
    if let Some(pad) = fx.unwind_dest
        && can_unwind
    {
        let cont = fx.bcx.create_block();
        // On MSVC a terminate pad is `catch (...)`, as rustc makes it: the
        // CRT would otherwise terminate without it when nothing catches.
        let catch = fx.mcx.msvc_eh && fx.terminate_pads.iter().any(|&(_, b)| b == pad);
        fx.bcx.invoke(cont, pad, catch);
        fx.bcx.switch_to_block(cont);
        fx.bcx.seal_block(cont);
    }
}

fn codegen_terminator<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, bb: BasicBlock, bb_data: &'tcx BasicBlockData<'tcx>) {
    if fx.widening.is_some() && crate::simd::codegen_chain_step(fx, bb) {
        return;
    }
    let source_info = bb_data.terminator().source_info;
    fx.unwind_dest = match &bb_data.terminator().kind {
        // On MSVC an exception that leaves cleanup code terminates in the
        // CRT: a call there that must not unwind needs no terminate pad.
        TerminatorKind::Call { unwind: UnwindAction::Terminate(_), .. }
        | TerminatorKind::Drop { unwind: UnwindAction::Terminate(_), .. }
        | TerminatorKind::Assert { unwind: UnwindAction::Terminate(_), .. }
        | TerminatorKind::InlineAsm { unwind: UnwindAction::Terminate(_), .. }
            if fx.mcx.msvc_eh && bb_data.is_cleanup =>
        {
            None
        }
        TerminatorKind::Call { unwind, .. }
        | TerminatorKind::Drop { unwind, .. }
        | TerminatorKind::Assert { unwind, .. }
        | TerminatorKind::InlineAsm { unwind, .. } => {
            unwind_block(fx, *unwind, source_info.span)
        }
        _ => None,
    };
    codegen_terminator_inner(fx, bb, bb_data);
    fx.unwind_dest = None;
}

/// Whether the function being lowered may use `return_call`: the session's
/// `tail-call` feature (`-Ctarget-feature=+tail-call`,
/// `-Ctarget-cpu=bleeding-edge`), or its own
/// `#[target_feature(enable = "tail-call")]`.
fn wasm_tail_call_enabled(fx: &FunctionCx<'_, '_, '_>) -> bool {
    fx.mcx.module.decls.wasm_features.contains(forge_ir::WasmFeatures::TAIL_CALL)
        || fx.tcx.codegen_instance_attrs(fx.instance.def).target_features.iter().any(|f| f.name.as_str() == "tail-call")
}

fn codegen_terminator_inner<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, bb: BasicBlock, bb_data: &'tcx BasicBlockData<'tcx>) {
    let source_info = bb_data.terminator().source_info;
    match &bb_data.terminator().kind {
        TerminatorKind::Goto { target, .. } => {
            let block = fx.get_block(*target);
            fx.bcx.jump(block, &[]);
        }
        TerminatorKind::Return => crate::abi::codegen_return(fx),
        TerminatorKind::Assert { cond, expected, msg, target, unwind: _ } => {
            if !fx.tcx.sess.overflow_checks() && msg.is_optional_overflow_check() {
                let target = fx.get_block(*target);
                fx.bcx.jump(target, &[]);
                return;
            }
            let cond = codegen_operand(fx, cond).load_scalar(fx);
            let target = fx.get_block(*target);
            let failure = fx.bcx.create_block();
            fx.bcx.set_cold(failure);
            if *expected {
                fx.bcx.brif(cond, target, &[], failure, &[]);
            } else {
                fx.bcx.brif(cond, failure, &[], target, &[]);
            }
            fx.bcx.switch_to_block(failure);
            fx.bcx.seal_block(failure);
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            if crate::pinned_quad_add_object() || crate::pinned_quad_mul_object() || crate::pinned_quad_cmp_object() || crate::pinned_quad_narrow_object() || crate::pinned_quad_width_object() || crate::pinned_quad_fix_object() || crate::pinned_quad_fixti_object() || crate::pinned_quad_floatti_object() || crate::pinned_quad_si_object() {
                let lang_item = match &**msg {
                    AssertKind::BoundsCheck { .. } => LangItem::PanicBoundsCheck,
                    AssertKind::MisalignedPointerDereference { .. } => LangItem::PanicMisalignedPointerDereference,
                    _ => msg.panic_function(),
                };
                let def = fx.tcx.require_lang_item(lang_item, source_info.span);
                let panic = Instance::mono(fx.tcx, def);
                if rustc_codegen_ssa::base::is_call_from_compiler_builtins_to_upstream_monomorphization(fx.tcx, panic) {
                    fx.bcx.trap(2);
                    return;
                }
            }
            #[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
            if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_ADD_INSTANCE")
                && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
                && quad_instance_hash(fx.tcx, fx.instance) == PINNED_QUAD_NORMALIZE
                && matches!(&**msg, AssertKind::Overflow(BinOp::Shl, _, _))
            {
                // Same trap as codegen_panic_inner, but prove it before
                // materializing the unused caller-location allocation.
                let def = fx.tcx.require_lang_item(LangItem::PanicShlOverflow, source_info.span);
                let panic = Instance::mono(fx.tcx, def);
                if rustc_codegen_ssa::base::is_call_from_compiler_builtins_to_upstream_monomorphization(fx.tcx, panic) {
                    fx.bcx.trap(2);
                    return;
                }
            }
            match &**msg {
                AssertKind::BoundsCheck { len, index } => {
                    let len = codegen_operand(fx, len).load_scalar(fx);
                    let index = codegen_operand(fx, index).load_scalar(fx);
                    let location = fx.get_caller_location(source_info).load_scalar(fx);
                    codegen_panic_inner(fx, LangItem::PanicBoundsCheck, &[index, len, location], source_info.span);
                }
                AssertKind::MisalignedPointerDereference { required, found } => {
                    let required = codegen_operand(fx, required).load_scalar(fx);
                    let found = codegen_operand(fx, found).load_scalar(fx);
                    let location = fx.get_caller_location(source_info).load_scalar(fx);
                    codegen_panic_inner(
                        fx,
                        LangItem::PanicMisalignedPointerDereference,
                        &[required, found, location],
                        source_info.span,
                    );
                }
                AssertKind::NullPointerDereference => {
                    let location = fx.get_caller_location(source_info).load_scalar(fx);
                    codegen_panic_inner(fx, LangItem::PanicNullPointerDereference, &[location], source_info.span);
                }
                AssertKind::NullReferenceConstructed => {
                    let location = fx.get_caller_location(source_info).load_scalar(fx);
                    codegen_panic_inner(fx, LangItem::PanicNullReferenceConstructed, &[location], source_info.span);
                }
                AssertKind::InvalidEnumConstruction(source) => {
                    let source = codegen_operand(fx, source).load_scalar(fx);
                    let location = fx.get_caller_location(source_info).load_scalar(fx);
                    codegen_panic_inner(
                        fx,
                        LangItem::PanicInvalidEnumConstruction,
                        &[source, location],
                        source_info.span,
                    );
                }
                _ => {
                    let location = fx.get_caller_location(source_info).load_scalar(fx);
                    codegen_panic_inner(fx, msg.panic_function(), &[location], source_info.span);
                }
            }
        }
        TerminatorKind::SwitchInt { discr, targets } => {
            let discr = codegen_operand(fx, discr);
            let switch_ty = discr.layout().ty;
            let discr = discr.load_scalar(fx);
            let otherwise = fx.get_block(targets.otherwise());
            let n = targets.iter().count();
            if n == 1 {
                let (val, b) = targets.iter().next().unwrap();
                let b = fx.get_block(b);
                if val == 0 {
                    // discr == 0 ? b : otherwise
                    fx.bcx.brif(discr, otherwise, &[], b, &[]);
                } else if val == 1 && switch_ty == fx.tcx.types.bool {
                    fx.bcx.brif(discr, b, &[], otherwise, &[]);
                } else {
                    let c = fx.iconst_bits(fx.bcx.ty(discr), val);
                    let cmp = fx.bcx.icmp(IntCC::Eq, discr, c);
                    fx.bcx.brif(cmp, b, &[], otherwise, &[]);
                }
            } else {
                let ty = fx.bcx.ty(discr);
                if ty == Type::I128 {
                    // Lower to a compare chain.
                    for (val, b) in targets.iter() {
                        let b = fx.get_block(b);
                        let c = fx.iconst_bits(Type::I128, val);
                        let cmp = fx.bcx.icmp(IntCC::Eq, discr, c);
                        let next = fx.bcx.create_block();
                        fx.bcx.brif(cmp, b, &[], next, &[]);
                        fx.bcx.switch_to_block(next);
                        fx.bcx.seal_block(next);
                    }
                    fx.bcx.jump(otherwise, &[]);
                } else {
                    let cases: Vec<(u64, Block)> =
                        targets.iter().map(|(v, b)| ((v as u64) & ty.mask(), fx.get_block(b))).collect();
                    fx.bcx.switch(discr, &cases, otherwise);
                }
            }
        }
        TerminatorKind::Call { func, args, destination, target, fn_span, .. } => {
            crate::abi::codegen_terminator_call(
                fx,
                mir::SourceInfo { span: *fn_span, ..source_info },
                func,
                args,
                *destination,
                *target,
                bb,
            );
        }
        TerminatorKind::TailCall { func, args, fn_span } => {
            // `become` of a `#[track_caller]` function gives it no caller
            // to track: rustc's backends say so where they emit the call.
            if let ty::FnDef(def_id, fn_args) = *fx.monomorphize(func.ty(fx.mir, fx.tcx)).kind()
                && Instance::expect_resolve(fx.tcx, fx.typing_env(), def_id, fn_args.no_bound_vars().unwrap(), *fn_span).def.requires_caller_location(fx.tcx)
                && let Some(hir_id) = source_info.scope.lint_root(&fx.mir.source_scopes)
            {
                fx.tcx.emit_node_lint(
                    rustc_lint_defs::builtin::TAIL_CALL_TRACK_CALLER,
                    hir_id,
                    rustc_errors::DiagDecorator(|d| {
                        d.primary_message("tail calling a function marked with `#[track_caller]` has no special effect").span(*fn_span);
                    }),
                );
            }
            let source_info = mir::SourceInfo { span: *fn_span, ..source_info };
            // wasm32 has no tail call unless the feature gives it one, and
            // a call that keeps its caller's frame overflows the stack of a
            // program written for one that does not: refuse it (LLVM does),
            // or mark the call for `forge-wasm` to guarantee.
            if fx.tcx.sess.target.arch == rustc_target::spec::Arch::Wasm32 {
                if !wasm_tail_call_enabled(fx) {
                    fx.tcx.dcx().span_fatal(*fn_span, "explicit tail calls need -Ctarget-feature=+tail-call on wasm32");
                }
                // No copy of this function elsewhere: its tail calls would
                // not be in tail position there.
                let id = fx.mcx.get_func(fx.instance);
                fx.mcx.module.decls.funcs[id.index()].inline = InlineHint::Never;
            }
            crate::abi::codegen_tail_call(fx, source_info, func, args);
        }
        TerminatorKind::InlineAsm { template, operands, options, targets, .. } => {
            codegen_inline_asm(fx, source_info.span, template, operands, *options, targets);
        }
        TerminatorKind::UnwindTerminate(reason) => {
            codegen_panic_inner(fx, reason.lang_item(), &[], source_info.span);
        }
        TerminatorKind::UnwindResume if fx.mcx.unwind => {
            let b = fx.bcx.current_block().unwrap();
            fx.bcx.set_cold(b);
            let var = exc_var(fx);
            let e = fx.bcx.use_var(var);
            let ptr = fx.ptr_ty();
            let id = fx.mcx.lib_func("_Unwind_Resume", &[ptr], &[]);
            fx.mcx.module.decls.funcs[id.index()].cold = true;
            fx.bcx.call(id, &[e], &[]);
            fx.bcx.trap(1);
        }
        TerminatorKind::UnwindResume | TerminatorKind::Unreachable => {
            let b = fx.bcx.current_block().unwrap();
            fx.bcx.set_cold(b);
            fx.bcx.trap(1);
        }
        TerminatorKind::Yield { .. }
        | TerminatorKind::FalseEdge { .. }
        | TerminatorKind::FalseUnwind { .. }
        | TerminatorKind::CoroutineDrop => bug(format_args!("shouldn't exist at codegen {:?}", bb_data.terminator())),
        TerminatorKind::Drop { place, target, .. } => {
            let drop_place = codegen_place(fx, *place);
            crate::abi::codegen_drop(fx, source_info, drop_place, *target);
        }
    }
}

fn codegen_stmt<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, stmt: &Statement<'tcx>) {
    match &stmt.kind {
        StatementKind::SetDiscriminant { place, variant_index } => {
            let place = codegen_place(fx, **place);
            codegen_set_discriminant(fx, place, *variant_index);
        }
        StatementKind::Assign(to_place_and_rval) => {
            let lval = codegen_place(fx, to_place_and_rval.0);
            codegen_rvalue(fx, lval, &to_place_and_rval.1);
        }
        &StatementKind::StorageLive(local) | &StatementKind::StorageDead(local) => {
            if let Some(&Some(slot)) = fx.storage_slots.get(local) {
                let kind =
                    if matches!(stmt.kind, StatementKind::StorageLive(_)) { LifetimeKind::Start } else { LifetimeKind::End };
                fx.bcx.lifetime(kind, slot);
            }
        }
        StatementKind::ConstEvalCounter
        | StatementKind::Nop
        | StatementKind::FakeRead(..)
        | StatementKind::PlaceMention(..)
        | StatementKind::BackwardIncompatibleDropHint { .. }
        | StatementKind::AscribeUserType(..)
        | StatementKind::Coverage(..) => {}
        StatementKind::Intrinsic(intrinsic) => match &**intrinsic {
            NonDivergingIntrinsic::Assume(_) => {}
            NonDivergingIntrinsic::CopyNonOverlapping(mir::CopyNonOverlapping { src, dst, count }) => {
                let dst = codegen_operand(fx, dst);
                let pointee = dst.layout().ty.builtin_deref(true).unwrap();
                let elem_size = fx.layout_of(pointee).size.bytes();
                let dst = dst.load_scalar(fx);
                let src = codegen_operand(fx, src).load_scalar(fx);
                let count = codegen_operand(fx, count).load_scalar(fx);
                let bytes = fx.bcx.imul_imm(count, elem_size as i64);
                fx.bcx.memop(MemOpKind::Copy, dst, src, bytes);
            }
        },
    }
}

fn codegen_rvalue<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, lval: CPlace<'tcx>, rvalue: &Rvalue<'tcx>) {
    let dest_layout = lval.layout();
    match *rvalue {
        Rvalue::Use(Operand::Constant(ref c), _) => crate::constant::write_constant_operand(fx, lval, c),
        Rvalue::Use(ref operand, _) => {
            let val = codegen_operand(fx, operand);
            lval.write_cvalue(fx, val);
        }
        Rvalue::Ref(_, _, place) | Rvalue::RawPtr(_, place) => {
            let place = codegen_place(fx, place);
            let r = place.place_ref(fx, dest_layout);
            lval.write_cvalue(fx, r);
        }
        Rvalue::Reborrow(_, _, place) => {
            let cplace = codegen_place(fx, place);
            let val = cplace.to_cvalue(fx);
            lval.write_cvalue_transmute(fx, val);
        }
        Rvalue::ThreadLocalRef(def_id) => {
            let val = crate::constant::codegen_tls_ref(fx, def_id, dest_layout);
            lval.write_cvalue(fx, val);
        }
        Rvalue::BinaryOp(bin_op, ref lhs_rhs) => {
            let lhs = codegen_operand(fx, &lhs_rhs.0);
            let rhs = codegen_operand(fx, &lhs_rhs.1);
            let res = if let Some(op) = bin_op.overflowing_to_wrapping() {
                crate::num::codegen_checked_int_binop(fx, op, lhs, rhs)
            } else {
                crate::num::codegen_binop(fx, bin_op, lhs, rhs)
            };
            lval.write_cvalue(fx, res);
        }
        Rvalue::UnaryOp(un_op, ref operand) => {
            let operand = codegen_operand(fx, operand);
            let layout = operand.layout();
            let res = match un_op {
                UnOp::Not => {
                    let val = operand.load_scalar(fx);
                    match layout.ty.kind() {
                        ty::Bool => {
                            let one = fx.bcx.iconst(Type::I8, 1);
                            CValue::by_val(fx.bcx.bxor(val, one), layout)
                        }
                        ty::Uint(_) | ty::Int(_) => {
                            let ty = fx.bcx.ty(val);
                            CValue::by_val(fx.bcx.unary(UnaryOp::Bnot, ty, val), layout)
                        }
                        _ => bug(format_args!("Not on {:?}", layout.ty)),
                    }
                }
                UnOp::Neg => {
                    let val = operand.load_scalar(fx);
                    let ty = fx.bcx.ty(val);
                    match layout.ty.kind() {
                        ty::Int(_) => CValue::by_val(fx.bcx.unary(UnaryOp::Ineg, ty, val), layout),
                        ty::Float(ty::FloatTy::F128) if ty == Type::V128 => {
                            let bits = fx.bitcast_to(val, Type::I128);
                            let sign = fx.iconst_bits(Type::I128, 1 << 127);
                            let bits = fx.bcx.bxor(bits, sign);
                            CValue::by_val(fx.bitcast_to(bits, ty), layout)
                        }
                        ty::Float(_) => CValue::by_val(fx.bcx.unary(UnaryOp::Fneg, ty, val), layout),
                        _ => bug(format_args!("Neg on {:?}", layout.ty)),
                    }
                }
                UnOp::PtrMetadata => match layout.backend_repr {
                    BackendRepr::Scalar(_) => CValue::zst(dest_layout),
                    BackendRepr::ScalarPair { .. } => CValue::by_val(operand.load_scalar_pair(fx).1, dest_layout),
                    _ => bug(format_args!("PtrMetadata of {:?}", layout.ty)),
                },
            };
            lval.write_cvalue(fx, res);
        }
        Rvalue::Cast(CastKind::PointerCoercion(PointerCoercion::ReifyFnPointer(_), _), ref operand, _) => {
            let from_ty = fx.monomorphize(operand.ty(&fx.mir.local_decls, fx.tcx));
            match *from_ty.kind() {
                ty::FnDef(def_id, args) => {
                    let instance =
                        Instance::resolve_for_fn_ptr(fx.tcx, fx.typing_env(), def_id, args.no_bound_vars().unwrap())
                            .unwrap();
                    let fid = fx.mcx.get_func(instance);
                    let addr = fx.symbol_addr(IrSym::Func(fid));
                    lval.write_cvalue(fx, CValue::by_val(addr, dest_layout));
                }
                _ => bug(format_args!("ReifyFnPointer on {:?}", from_ty)),
            }
        }
        Rvalue::Cast(CastKind::PointerCoercion(PointerCoercion::UnsafeFnPointer, _), ref operand, _) => {
            let operand = codegen_operand(fx, operand);
            lval.write_cvalue(fx, operand.transmute_layout(dest_layout));
        }
        Rvalue::Cast(
            CastKind::PointerCoercion(PointerCoercion::MutToConstPointer | PointerCoercion::ArrayToPointer, _),
            ..,
        ) => bug(format_args!("{rvalue:?} should not appear in codegen")),
        Rvalue::Cast(
            CastKind::IntToInt
            | CastKind::FloatToFloat
            | CastKind::FloatToInt
            | CastKind::IntToFloat
            | CastKind::FnPtrToPtr
            | CastKind::PtrToPtr
            | CastKind::PointerExposeProvenance
            | CastKind::PointerWithExposedProvenance,
            ref operand,
            to_ty,
        ) => {
            let operand = codegen_operand(fx, operand);
            let from_ty = operand.layout().ty;
            let to_ty = fx.monomorphize(to_ty);
            let is_wide = |fx: &FunctionCx<'_, '_, 'tcx>, layout: TyAndLayout<'tcx>| {
                matches!(layout.backend_repr, BackendRepr::ScalarPair { .. })
                    && layout.ty.builtin_deref(true).is_some_and(|p| fx.type_has_metadata(p))
            };
            if is_wide(fx, operand.layout()) {
                if is_wide(fx, dest_layout) {
                    lval.write_cvalue(fx, operand.transmute_layout(dest_layout));
                } else {
                    let (ptr, _) = operand.load_scalar_pair(fx);
                    lval.write_cvalue(fx, CValue::by_val(ptr, dest_layout));
                }
            } else {
                let from = operand.load_scalar(fx);
                let to_ir = match dest_layout.backend_repr {
                    BackendRepr::Scalar(s) => fx.scalar_ty(s),
                    _ => bug(format_args!("cast to non-scalar {to_ty:?}")),
                };
                let res = crate::num::int_or_float_cast(fx, from, type_sign(from_ty), to_ir, type_sign(to_ty));
                lval.write_cvalue(fx, CValue::by_val(res, dest_layout));
            }
        }
        Rvalue::Cast(CastKind::PointerCoercion(PointerCoercion::ClosureFnPointer(_), _), ref operand, _) => {
            let operand = codegen_operand(fx, operand);
            match *operand.layout().ty.kind() {
                ty::Closure(def_id, args) => {
                    let instance = Instance::resolve_closure(fx.tcx, def_id, args, ty::ClosureKind::FnOnce);
                    let fid = fx.mcx.get_func(instance);
                    let addr = fx.symbol_addr(IrSym::Func(fid));
                    lval.write_cvalue(fx, CValue::by_val(addr, dest_layout));
                }
                _ => bug(format_args!("{} cannot be cast to a fn ptr", operand.layout().ty)),
            }
        }
        Rvalue::Cast(CastKind::PointerCoercion(PointerCoercion::Unsize, _), ref operand, _) => {
            let operand = codegen_operand(fx, operand);
            coerce_unsized_into(fx, operand, lval);
        }
        Rvalue::Cast(CastKind::Transmute | CastKind::BoxDerefTransmute | CastKind::Subtype, ref operand, _) => {
            let operand = codegen_operand(fx, operand);
            lval.write_cvalue_transmute(fx, operand);
        }
        Rvalue::Discriminant(place) => {
            let place = codegen_place(fx, place);
            let value = place.to_cvalue(fx);
            codegen_get_discriminant(fx, lval, value, dest_layout);
        }
        Rvalue::Repeat(ref operand, times) => {
            let times = fx.monomorphize(times).try_to_target_usize(fx.tcx).expect("monomorphic const");
            let operand = if let Operand::Constant(c) = operand {
                let (val, ty) = crate::constant::eval_constant(fx, c);
                if dest_layout.is_zst() || val.all_bytes_uninit(fx.tcx) {
                    return;
                }
                // An integer bit pattern (including the bits of a float)
                // covers the whole element. Never splat pointer provenance
                // or the arbitrary bytes of padding and uninitialized data.
                if let Some(int) = val.try_to_scalar_int()
                    && int.size().bytes().checked_mul(times) == Some(dest_layout.size.bytes())
                {
                    let bits = int.to_bits(int.size());
                    let byte = bits as u8;
                    if bits == int.size().truncate(u128::from_le_bytes([byte; 16])) {
                        let dst = lval.to_ptr().get_addr(fx);
                        let v = fx.bcx.iconst(Type::I8, i64::from(byte));
                        let len = fx.bcx.iconst(fx.ptr_ty(), dest_layout.size.bytes() as i64);
                        fx.bcx.memop(MemOpKind::Set, dst, v, len);
                        return;
                    }
                }
                crate::constant::codegen_const_value(fx, val, ty)
            } else {
                codegen_operand(fx, operand)
            };
            if dest_layout.is_zst() {
                return;
            }
            if let Some(shape) = match dest_layout.size.bytes() {
                32 if crate::simd::v256_avx2_enabled(fx) => crate::simd::v256_splat_shape(operand.layout().ty),
                64 if crate::simd::v512_enabled(fx) => crate::simd::v512_splat_shape(operand.layout().ty),
                _ => None,
            } && operand.layout().backend_repr.is_scalar()
                && times == shape.lanes() as u64
            {
                let scalar = operand.load_scalar(fx);
                let v = fx.bcx.splat(shape, scalar);
                lval.write_cvalue(fx, crate::place::CValue::by_val(v, dest_layout));
                return;
            }
            let elem_size = operand.layout().size.bytes();
            if elem_size == 1 {
                // A one-byte element need not be a scalar (`MaybeUninit<AtomicU8>`
                // is a union in memory): then its byte is read from memory.
                let val = if operand.layout().backend_repr.is_scalar() {
                    let val = operand.load_scalar(fx);
                    fx.bitcast_to(val, Type::I8)
                } else {
                    let ptr = operand.force_stack(fx).0;
                    ptr.load(fx, Type::I8, forge_ir::MemFlags::default())
                };
                let addr = lval.to_ptr().get_addr(fx);
                let len = fx.bcx.iconst(fx.ptr_ty(), times as i64);
                fx.bcx.memop(MemOpKind::Set, addr, val, len);
            } else if times <= 8 {
                for i in 0..times {
                    let to = lval.place_constant_index(fx, i);
                    to.write_cvalue(fx, operand);
                }
            } else {
                let loop_block = fx.bcx.create_block();
                let body = fx.bcx.create_block();
                let done = fx.bcx.create_block();
                let ptr = fx.ptr_ty();
                let index = fx.bcx.append_block_param(loop_block, ptr);
                let zero = fx.bcx.iconst(ptr, 0);
                fx.bcx.jump(loop_block, &[zero]);
                fx.bcx.switch_to_block(loop_block);
                let c = fx.bcx.icmp_imm(IntCC::Eq, index, times as i64);
                fx.bcx.brif(c, done, &[], body, &[]);
                fx.bcx.switch_to_block(body);
                fx.bcx.seal_block(body);
                let to = lval.place_index(fx, index);
                to.write_cvalue(fx, operand);
                let next = fx.bcx.iadd_imm(index, 1);
                fx.bcx.jump(loop_block, &[next]);
                fx.bcx.seal_block(loop_block);
                fx.bcx.switch_to_block(done);
                fx.bcx.seal_block(done);
            }
        }
        Rvalue::Aggregate(ref kind, ref operands) if matches!(**kind, AggregateKind::RawPtr(..)) => {
            let [data, meta] = &*operands.raw else { bug(format_args!("RawPtr fields")) };
            let data = codegen_operand(fx, data);
            let meta = codegen_operand(fx, meta);
            let v = if meta.layout().is_zst() {
                data.transmute_layout(dest_layout)
            } else {
                let d = data.load_scalar(fx);
                let m = meta.load_scalar(fx);
                CValue::by_val_pair(d, m, dest_layout)
            };
            lval.write_cvalue(fx, v);
        }
        Rvalue::Aggregate(ref kind, ref operands) => {
            let wide = match dest_layout.size.bytes() {
                32 if crate::simd::v256_avx2_enabled(fx) => Some(256),
                64 if crate::simd::v512_enabled(fx) => Some(512),
                _ => None,
            };
            if let Some(bits) = wide
                && (matches!(**kind, mir::AggregateKind::Array(_)) || dest_layout.ty.is_simd())
                && let Some(first) = operands.raw.first()
                && let Operand::Copy(p0) | Operand::Move(p0) = first
                && operands.raw.iter().all(|o| matches!(o, Operand::Copy(p) | Operand::Move(p) if p == p0))
                && let Some(shape) = crate::simd::v256_splat_shape(fx.monomorphize(first.ty(fx.mir, fx.tcx)))
                    .and_then(|s| if bits == 512 { s.wider() } else { Some(s) })
                && operands.raw.len() == shape.lanes() as usize
            {
                let scalar = codegen_operand(fx, first).load_scalar(fx);
                let v = fx.bcx.splat(shape, scalar);
                lval.write_cvalue(fx, crate::place::CValue::by_val(v, dest_layout));
                return;
            }
            let (variant_index, variant_dest, active_field_index) = match **kind {
                mir::AggregateKind::Adt(_, variant_index, _, _, active_field_index) => {
                    (variant_index, lval.downcast_variant(fx, variant_index), active_field_index)
                }
                _ => (rustc_abi::FIRST_VARIANT, lval, None),
            };
            // Scalar-pair aggregates written to SSA vars: build the pair directly.
            for (i, operand) in operands.iter_enumerated() {
                let field_index = active_field_index.unwrap_or(i);
                let field = |fx: &mut FunctionCx<'_, '_, 'tcx>| {
                    if let mir::AggregateKind::Array(_) = **kind {
                        variant_dest.place_constant_index(fx, u64::from(field_index.as_u32()))
                    } else {
                        variant_dest.place_field(fx, field_index)
                    }
                };
                if let Operand::Constant(c) = operand {
                    let to = field(fx);
                    crate::constant::write_constant_operand(fx, to, c);
                    continue;
                }
                let operand = codegen_operand(fx, operand);
                let to = field(fx);
                to.write_cvalue(fx, operand);
            }
            codegen_set_discriminant(fx, lval, variant_index);
        }
        Rvalue::WrapUnsafeBinder(ref operand, _) => {
            let operand = codegen_operand(fx, operand);
            lval.write_cvalue_transmute(fx, operand);
        }
        Rvalue::CopyForDeref(_) => bug(format_args!("CopyForDeref in codegen")),
    }
}

pub(crate) fn type_sign(ty: Ty<'_>) -> bool {
    matches!(ty.kind(), ty::Int(..))
}

fn codegen_array_len<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, place: CPlace<'tcx>) -> Value {
    match *place.layout().ty.kind() {
        ty::Array(_, len) => {
            let len = fx.monomorphize(len).try_to_target_usize(fx.tcx).expect("monomorphic const") as i64;
            fx.bcx.iconst(fx.ptr_ty(), len)
        }
        ty::Slice(_) | ty::Str => place.to_ptr_unsized().1,
        _ => bug(format_args!("array len of {:?}", place.layout().ty)),
    }
}

pub(crate) fn codegen_place<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, place: Place<'tcx>) -> CPlace<'tcx> {
    let mut cplace = fx.get_local_place(place.local);
    for elem in place.projection {
        match elem {
            PlaceElem::Deref => cplace = cplace.place_deref(fx),
            PlaceElem::OpaqueCast(ty) => bug(format_args!("OpaqueCast({ty}) in codegen")),
            #[cfg(forge_rustc_1_100)]
            PlaceElem::PhantomDeref => bug(format_args!("PhantomDeref in codegen")),
            PlaceElem::UnwrapUnsafeBinder(ty) => {
                let ty = fx.monomorphize(ty);
                cplace = cplace.place_transmute_type(fx, ty);
            }
            PlaceElem::Field(field, _) => cplace = cplace.place_field(fx, field),
            PlaceElem::Index(local) => {
                let index = fx.get_local_place(local).to_cvalue(fx).load_scalar(fx);
                cplace = cplace.place_index(fx, index);
            }
            PlaceElem::ConstantIndex { offset, from_end: false, .. } => cplace = cplace.place_constant_index(fx, offset),
            PlaceElem::ConstantIndex { offset, from_end: true, .. } => {
                let len = codegen_array_len(fx, cplace);
                let index = fx.bcx.iadd_imm(len, -(offset as i64));
                cplace = cplace.place_index(fx, index);
            }
            PlaceElem::Subslice { from, to, from_end } => match cplace.layout().ty.kind() {
                ty::Array(elem_ty, _) => {
                    let elem_layout = fx.layout_of(*elem_ty);
                    let ptr = cplace.to_ptr();
                    let p = ptr.offset_i64(fx, elem_layout.size.bytes() as i64 * from as i64);
                    cplace = CPlace::for_ptr(p, fx.layout_of(Ty::new_array(fx.tcx, *elem_ty, to - from)));
                }
                ty::Slice(elem_ty) => {
                    assert!(from_end);
                    let elem_layout = fx.layout_of(*elem_ty);
                    let (ptr, len) = cplace.to_ptr_unsized();
                    let p = ptr.offset_i64(fx, elem_layout.size.bytes() as i64 * from as i64);
                    let l = fx.bcx.iadd_imm(len, -((from + to) as i64));
                    cplace = CPlace::for_ptr_with_extra(p, l, cplace.layout());
                }
                _ => unreachable!(),
            },
            PlaceElem::Downcast(_, variant) => cplace = cplace.downcast_variant(fx, variant),
        }
    }
    cplace
}

pub(crate) fn codegen_operand<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, operand: &Operand<'tcx>) -> CValue<'tcx> {
    match operand {
        Operand::Move(place) | Operand::Copy(place) => {
            let cplace = codegen_place(fx, *place);
            cplace.to_cvalue(fx)
        }
        Operand::Constant(const_) => crate::constant::codegen_constant_operand(fx, const_),
        Operand::RuntimeChecks(checks) => {
            let val = checks.value(fx.tcx.sess);
            let layout = fx.layout_of(fx.tcx.types.bool);
            CValue::const_val(fx, layout, val as u128)
        }
    }
}

// ===================================================================== panics

pub(crate) fn codegen_panic_nounwind<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, msg_str: &str, span: Span) {
    let msg_ptr = crate::constant::pointer_for_anonymous_str(fx, msg_str);
    let msg_len = fx.bcx.iconst(fx.ptr_ty(), msg_str.len() as i64);
    codegen_panic_inner(fx, LangItem::PanicNounwind, &[msg_ptr, msg_len], span);
}

pub(crate) fn codegen_panic_inner<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, lang_item: LangItem, args: &[Value], span: Span) {
    let cur = fx.bcx.current_block().unwrap();
    fx.bcx.set_cold(cur);
    let def_id = fx.tcx.require_lang_item(lang_item, span);
    let instance = Instance::mono(fx.tcx, def_id);
    if rustc_codegen_ssa::base::is_call_from_compiler_builtins_to_upstream_monomorphization(fx.tcx, instance) {
        fx.bcx.trap(2);
        return;
    }
    let symbol_name = crate::instance_symbol_name(fx.tcx, instance);
    let sig = Signature {
        params: args.iter().map(|&a| AbiParam::new(fx.bcx.ty(a))).collect(),
        returns: vec![],
        ..Default::default()
    };
    let id = fx.mcx.module.declare_func(symbol_name, sig, Linkage::Import);
    fx.mcx.module.decls.funcs[id.index()].cold = true;
    if fx.mcx.unwind {
        let can_unwind = fx.mcx.fn_abi(instance).can_unwind;
        fx.mcx.module.decls.funcs[id.index()].nounwind |= !can_unwind;
        fx.bcx.call(id, args, &[]);
        invoke_after_call(fx, can_unwind);
    } else {
        fx.mcx.module.decls.funcs[id.index()].noreturn = true;
        fx.bcx.call(id, args, &[]);
    }
    fx.bcx.trap(1);
}

// ================================================================ ADT helpers

pub(crate) fn codegen_set_discriminant<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, place: CPlace<'tcx>, variant_index: VariantIdx) {
    let layout = place.layout();
    if layout.is_variant_uninhabited(variant_index) {
        return;
    }
    match layout.variants {
        Variants::Empty => unreachable!(),
        Variants::Single { index } => assert_eq!(index, variant_index),
        Variants::Multiple { tag: _, tag_field, tag_encoding: TagEncoding::Direct, variants: _ } => {
            let ptr = place.place_field(fx, tag_field);
            let to = layout.ty.discriminant_for_variant(fx.tcx, variant_index).unwrap().val;
            let to = ptr.layout().size.truncate(to);
            let v = fx.const_scalar_value(ptr.layout(), to);
            ptr.write_cvalue(fx, CValue::by_val(v, ptr.layout()));
        }
        Variants::Multiple {
            tag: _,
            tag_field,
            tag_encoding: TagEncoding::Niche { untagged_variant, ref niche_variants, niche_start },
            variants: _,
        } => {
            if variant_index != untagged_variant {
                let niche = place.place_field(fx, tag_field);
                let niche_value = variant_index.as_u32() - niche_variants.start.as_u32();
                let niche_value = (niche_value as u128).wrapping_add(niche_start);
                let niche_value = niche.layout().size.truncate(niche_value);
                let v = fx.const_scalar_value(niche.layout(), niche_value);
                niche.write_cvalue(fx, CValue::by_val(v, niche.layout()));
            }
        }
    }
}

pub(crate) fn codegen_get_discriminant<'tcx>(
    fx: &mut FunctionCx<'_, '_, 'tcx>,
    dest: CPlace<'tcx>,
    value: CValue<'tcx>,
    dest_layout: TyAndLayout<'tcx>,
) {
    let layout = value.layout();
    if layout.is_uninhabited() {
        return;
    }
    let cast_to = match dest_layout.backend_repr {
        BackendRepr::Scalar(s) => fx.scalar_ty(s),
        _ => bug(format_args!("discriminant dest")),
    };
    let (tag_scalar, tag_field, tag_encoding) = match &layout.variants {
        Variants::Empty => unreachable!(),
        Variants::Single { index } => {
            let discr_val = layout
                .ty
                .discriminant_for_variant(fx.tcx, *index)
                .map_or(u128::from(index.as_u32()), |discr| discr.val);
            let v = fx.iconst_bits(cast_to, dest_layout.size.truncate(discr_val));
            dest.write_cvalue(fx, CValue::by_val(v, dest_layout));
            return;
        }
        Variants::Multiple { tag, tag_field, tag_encoding, variants: _ } => (tag, *tag_field, tag_encoding),
    };
    let tag = value.value_field(fx, tag_field);
    let tag = tag.load_scalar(fx);
    let tag_ty = fx.bcx.ty(tag);
    let tag = if tag_ty == Type::V128 {
        fx.bitcast_to(tag, Type::I128)
    } else if tag_ty.is_float() {
        fx.bitcast_to(tag, tag_ty.as_int())
    } else {
        tag
    };
    match *tag_encoding {
        TagEncoding::Direct => {
            let signed = match tag_scalar.primitive() {
                Primitive::Int(_, signed) => signed,
                _ => false,
            };
            let val = fx.bcx.int_cast(tag, cast_to, signed);
            dest.write_cvalue(fx, CValue::by_val(val, dest_layout));
        }
        TagEncoding::Niche { untagged_variant, ref niche_variants, niche_start } => {
            let relative_max = niche_variants.last.as_u32() - niche_variants.start.as_u32();
            let tag_ty = fx.bcx.ty(tag);
            let ns = fx.iconst_bits(tag_ty, niche_start & mask128(tag_ty));
            // For Option and other binary enums the predicate itself is
            // the discriminant. Its polarity follows the layout.
            let tagged = niche_variants.start.as_u32();
            if relative_max == 0 && matches!((tagged, untagged_variant.as_u32()), (0, 1) | (1, 0)) {
                let cc = if tagged == 1 { IntCC::Eq } else { IntCC::Ne };
                let bit = fx.bcx.icmp(cc, tag, ns);
                let discr = fx.bcx.int_cast(bit, cast_to, false);
                dest.write_cvalue(fx, CValue::by_val(discr, dest_layout));
                return;
            }
            let (is_niche, tagged_discr, delta) = if relative_max == 0 {
                let is_niche = fx.bcx.icmp(IntCC::Eq, tag, ns);
                let tagged = fx.bcx.iconst(cast_to, i64::from(tagged));
                (is_niche, tagged, 0)
            } else {
                let relative = fx.bcx.isub(tag, ns);
                let cast_tag = fx.bcx.int_cast(relative, cast_to, false);
                let rm = fx.iconst_bits(tag_ty, relative_max as u128);
                let is_niche = fx.bcx.icmp(IntCC::Ule, relative, rm);
                (is_niche, cast_tag, i64::from(tagged))
            };
            let tagged_discr = if delta == 0 { tagged_discr } else { fx.bcx.iadd_imm(tagged_discr, delta) };
            let untagged = fx.bcx.iconst(cast_to, untagged_variant.as_u32() as i64);
            let discr = fx.bcx.select(is_niche, tagged_discr, untagged);
            dest.write_cvalue(fx, CValue::by_val(discr, dest_layout));
        }
    }
}

fn mask128(ty: Type) -> u128 {
    if ty.bits() >= 128 { u128::MAX } else { (1u128 << ty.bits()) - 1 }
}

pub(crate) fn vtable_flags() -> MemFlags {
    MemFlags::trusted().with(MemFlags::READONLY)
}

pub(crate) fn vtable_entry(fx: &mut FunctionCx<'_, '_, '_>, vtable: Value, idx: usize) -> Value {
    let ptr = fx.ptr_ty();
    fx.bcx.load(ptr, vtable_flags(), vtable, (idx * ptr.bytes() as usize) as i32)
}

/// Computes `(size, align)` of a possibly unsized value.
pub(crate) fn size_and_align_of<'tcx>(
    fx: &mut FunctionCx<'_, '_, 'tcx>,
    layout: TyAndLayout<'tcx>,
    info: Option<Value>,
) -> (Value, Value) {
    let ptr = fx.ptr_ty();
    if layout.is_sized() {
        return (
            fx.bcx.iconst(ptr, layout.size.bytes() as i64),
            fx.bcx.iconst(ptr, layout.align.bytes() as i64),
        );
    }
    let ty = layout.ty;
    match ty.kind() {
        ty::Dynamic(..) => (
            vtable_entry(fx, info.unwrap(), ty::COMMON_VTABLE_ENTRIES_SIZE),
            vtable_entry(fx, info.unwrap(), ty::COMMON_VTABLE_ENTRIES_ALIGN),
        ),
        ty::Slice(_) | ty::Str => {
            let unit = layout.field(fx, 0);
            (
                fx.bcx.imul_imm(info.unwrap(), unit.size.bytes() as i64),
                fx.bcx.iconst(ptr, unit.align.bytes() as i64),
            )
        }
        ty::Adt(..) | ty::Tuple(..) => {
            let i = layout.fields.count() - 1;
            let unsized_offset_unadjusted = fx.bcx.iconst(ptr, layout.fields.offset(i).bytes() as i64);
            let sized_align = fx.bcx.iconst(ptr, layout.align.bytes() as i64);
            let field_layout = layout.field(fx, i);
            let (unsized_size, mut unsized_align) = size_and_align_of(fx, field_layout, info);
            if let ty::Adt(def, _) = ty.kind()
                && let Some(packed) = def.repr().pack
            {
                let packed = fx.bcx.iconst(ptr, packed.bytes() as i64);
                let cmp = fx.bcx.icmp(IntCC::Ult, unsized_align, packed);
                unsized_align = fx.bcx.select(cmp, unsized_align, packed);
            }
            let cmp = fx.bcx.icmp(IntCC::Ugt, sized_align, unsized_align);
            let full_align = fx.bcx.select(cmp, sized_align, unsized_align);
            let full_size = fx.bcx.iadd(unsized_offset_unadjusted, unsized_size);
            let addend = fx.bcx.iadd_imm(full_align, -1);
            let add = fx.bcx.iadd(full_size, addend);
            let neg = fx.bcx.unary(UnaryOp::Ineg, ptr, full_align);
            let full_size = fx.bcx.band(add, neg);
            (full_size, full_align)
        }
        // An extern type has neither: asking is a panic when the code runs, as with rustc.
        ty::Foreign(_) => {
            use rustc_middle::ty::print::{with_no_trimmed_paths, with_no_visible_paths};
            let msg = with_no_visible_paths!(with_no_trimmed_paths!(format!(
                "attempted to compute the size or alignment of extern type `{ty}`"
            )));
            codegen_panic_nounwind(fx, &msg, rustc_span::DUMMY_SP);
            // The panic ended the block: what the caller makes of the answer is never run.
            let unreachable = fx.bcx.create_block();
            fx.bcx.switch_to_block(unreachable);
            fx.bcx.seal_block(unreachable);
            fx.bcx.set_cold(unreachable);
            (fx.bcx.iconst(ptr, layout.size.bytes() as i64), fx.bcx.iconst(ptr, layout.align.bytes() as i64))
        }
        _ => fx.tcx.dcx().fatal(format!("size_and_align_of for {ty} is not supported")),
    }
}

fn unsized_info<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, source: Ty<'tcx>, target: Ty<'tcx>, old_info: Option<Value>) -> Value {
    let (source, target) = fx.tcx.struct_lockstep_tails_for_codegen(source, target, fx.typing_env());
    match (&source.kind(), &target.kind()) {
        (&ty::Array(_, len), &ty::Slice(_)) => {
            fx.bcx.iconst(fx.ptr_ty(), len.try_to_target_usize(fx.tcx).expect("monomorphic const") as i64)
        }
        (&ty::Dynamic(data_a, _), &ty::Dynamic(data_b, _)) => {
            let old_info = old_info.expect("missing old info for trait upcasting");
            let b_principal = data_b.principal_def_id();
            if data_a.principal_def_id() == b_principal || b_principal.is_none() {
                return old_info;
            }
            match fx.tcx.supertrait_vtable_slot((source, target)) {
                Some(idx) => vtable_entry(fx, old_info, idx),
                None => old_info,
            }
        }
        (_, ty::Dynamic(data, ..)) => {
            let trait_ref = data.principal().map(|p| fx.tcx.instantiate_bound_regions_with_erased(p));
            crate::constant::vtable_addr(fx, source, trait_ref)
        }
        _ => bug(format_args!("unsized_info: invalid unsizing {source:?} -> {target:?}")),
    }
}

fn unsize_ptr<'tcx>(
    fx: &mut FunctionCx<'_, '_, 'tcx>,
    src: Value,
    src_layout: TyAndLayout<'tcx>,
    dst_layout: TyAndLayout<'tcx>,
    old_info: Option<Value>,
) -> (Value, Value) {
    match (&src_layout.ty.kind(), &dst_layout.ty.kind()) {
        (&ty::Ref(_, a, _), &ty::Ref(_, b, _))
        | (&ty::Ref(_, a, _), &ty::RawPtr(b, _))
        | (&ty::RawPtr(a, _), &ty::RawPtr(b, _)) => (src, unsized_info(fx, *a, *b, old_info)),
        (&ty::Adt(def_a, _), &ty::Adt(def_b, _)) => {
            assert_eq!(def_a, def_b);
            if src_layout == dst_layout {
                return (src, old_info.unwrap());
            }
            let mut result = None;
            for i in 0..src_layout.fields.count() {
                let src_f = src_layout.field(fx, i);
                if src_f.is_1zst() {
                    continue;
                }
                let dst_f = dst_layout.field(fx, i);
                result = Some(unsize_ptr(fx, src, src_f, dst_f, old_info));
            }
            result.unwrap()
        }
        _ => bug(format_args!("unsize_ptr: bad types")),
    }
}

pub(crate) fn coerce_unsized_into<'tcx>(fx: &mut FunctionCx<'_, '_, 'tcx>, src: CValue<'tcx>, dst: CPlace<'tcx>) {
    let src_ty = src.layout().ty;
    let dst_ty = dst.layout().ty;
    match (&src_ty.kind(), &dst_ty.kind()) {
        (ty::Pat(a, _), ty::Pat(b, _)) => {
            let src = src.transmute_layout(fx.layout_of(*a));
            let dst = dst.place_transmute_type(fx, *b);
            coerce_unsized_into(fx, src, dst)
        }
        (&ty::Ref(..), &ty::Ref(..)) | (&ty::Ref(..), &ty::RawPtr(..)) | (&ty::RawPtr(..), &ty::RawPtr(..)) => {
            let (base, info) = if fx.layout_of(src.layout().ty.builtin_deref(true).unwrap()).is_unsized() {
                let (old_base, old_info) = src.load_scalar_pair(fx);
                unsize_ptr(fx, old_base, src.layout(), dst.layout(), Some(old_info))
            } else {
                let base = src.load_scalar(fx);
                unsize_ptr(fx, base, src.layout(), dst.layout(), None)
            };
            dst.write_cvalue(fx, CValue::by_val_pair(base, info, dst.layout()));
        }
        (&ty::Adt(def_a, _), &ty::Adt(def_b, _)) => {
            assert_eq!(def_a, def_b);
            for i in 0..def_a.variant(rustc_abi::FIRST_VARIANT).fields.len() {
                let src_f = src.value_field(fx, FieldIdx::new(i));
                let dst_f = dst.place_field(fx, FieldIdx::new(i));
                if dst_f.layout().is_zst() {
                    continue;
                }
                if src_f.layout().ty == dst_f.layout().ty {
                    dst_f.write_cvalue(fx, src_f);
                } else {
                    coerce_unsized_into(fx, src_f, dst_f);
                }
            }
        }
        _ => bug(format_args!("coerce_unsized_into: invalid coercion {src_ty:?} -> {dst_ty:?}")),
    }
}

#[allow(dead_code)]
pub(crate) fn spanned_args<'a, 'tcx>(args: &'a [Spanned<Operand<'tcx>>]) -> impl Iterator<Item = &'a Operand<'tcx>> {
    args.iter().map(|a| &a.node)
}

#[allow(dead_code)]
pub(crate) fn is_virtual(instance: Instance<'_>) -> bool {
    matches!(instance.def, InstanceKind::Virtual(..))
}


/// Inline assembly. Supported: templates with no instructions (only
/// comments/whitespace, e.g. `asm!("/*{0}*/", inout(reg) x)` used as an
/// optimization barrier) and a few no-operand hints/barriers. The asm does
/// nothing, so `inout` operands keep their input value.
fn codegen_inline_asm<'tcx>(
    fx: &mut FunctionCx<'_, '_, 'tcx>,
    span: Span,
    template: &[rustc_ast::InlineAsmTemplatePiece],
    operands: &[InlineAsmOperand<'tcx>],
    options: rustc_ast::InlineAsmOptions,
    targets: &[BasicBlock],
) {
    use rustc_ast::InlineAsmTemplatePiece;
    // aarch64: straight-line templates are assembled instruction by instruction.
    if fx.tcx.sess.target.arch == rustc_target::spec::Arch::AArch64
        && !options.contains(rustc_ast::InlineAsmOptions::MAY_UNWIND)
        && crate::asm::try_codegen_aarch64(fx, template, operands)
    {
        leave_inline_asm(fx, operands, options, targets, None);
        return;
    }
    let mut text = String::new();
    for piece in template {
        match piece {
            InlineAsmTemplatePiece::String(s) => text.push_str(s),
            InlineAsmTemplatePiece::Placeholder { .. } => text.push_str("{}"),
        }
    }
    // Strip comments and whitespace.
    let mut code = String::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("/*") {
            rest = r.find("*/").map_or("", |e| &r[e + 2..]);
        } else if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |e| &rest[e..]);
        } else {
            let c = rest.chars().next().unwrap();
            if !c.is_whitespace() && c != ';' {
                code.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    let code = code.to_ascii_lowercase();
    // `brk #imm` that does not return (std's `__fastfail` on Windows on ARM
    // is `brk 0xF003`): use the trap instruction directly only without
    // operands. Exception handlers can observe input registers, so pass
    // operand-bearing templates through the assembler wrapper.
    if targets.is_empty()
        && operands.is_empty()
        && fx.tcx.sess.target.arch == rustc_target::spec::Arch::AArch64
        && let Some(imm) = code.strip_prefix("brk")
    {
        let imm = imm.trim_start_matches('#');
        let value = match imm.strip_prefix("0x") {
            Some(h) => u16::from_str_radix(h, 16).ok(),
            None => imm.parse::<u16>().ok(),
        };
        if let Some(v) = value.filter(|&v| v >= forge_ir::TRAP_BRK_IMM) {
            fx.bcx.trap(v);
            return;
        }
    }
    // Hosted dispatch must not select instructions that Forge cannot compile.
    // The exact bare-metal target instead consumes CPUID to configure the CPU
    // itself (e.g. CR4.FSGSBASE and OSXSAVE). That query must be architectural.
    let raw_cpuid = matches!(&fx.tcx.sess.opts.target_triple,
        rustc_target::spec::TargetTuple::TargetTuple(triple) if triple == "x86_64-unknown-none")
        && fx.tcx.sess.target.llvm_target == "x86_64-unknown-none-elf";
    let canonical_cpuid = || {
        if code != "mov{},rbxcpuidxchg{},rbx" {
            return false;
        }
        let mut placeholders = template.iter().filter_map(|piece| match piece {
            InlineAsmTemplatePiece::Placeholder { operand_idx, modifier, .. } => Some((*operand_idx, *modifier)),
            _ => None,
        });
        matches!((placeholders.next(), placeholders.next(), placeholders.next()),
            (Some((lhs, Some('r'))), Some((rhs, Some('r'))), None) if lhs == rhs)
    };
    if fx.tcx.sess.target.arch == rustc_target::spec::Arch::X86_64
        && code.contains("cpuid")
        && (!raw_cpuid || canonical_cpuid())
        && crate::simd::codegen_cpuid(fx, operands, raw_cpuid)
    {
        leave_inline_asm(fx, operands, options, targets, None);
        return;
    }
    // Inline `asm!("xgetbv", ...)`: native `xgetbv` (`RawCall` kind 1),
    // unmasked so callers see the true OS-enabled XCR0 state.
    if fx.tcx.sess.target.arch == rustc_target::spec::Arch::X86_64
        && code == "xgetbv"
        && crate::simd::codegen_xgetbv(fx, operands)
    {
        leave_inline_asm(fx, operands, options, targets, None);
        return;
    }
    // Hosted CPUID forms retain the existing mask-bypass policy. On the
    // bare-metal target, other templates get ordinary asm lowering or its
    // explicit unsupported-asm diagnostic, never fabricated feature bits.
    let no_features = !raw_cpuid && code.contains("cpuid");
    let hint = matches!(code.as_str(), "nop" | "pause" | "mfence" | "lfence" | "sfence");
    match code.as_str() {
        "" => {}
        // x86 hints and fences are the exact instruction when the assembler is at hand.
        _ if hint && crate::asm::codegen_x86(fx, template, operands, options, span, false).is_some() => {
            leave_inline_asm(fx, operands, options, targets, None);
            return;
        }
        "nop" | "yield" | "pause" => {}
        "isb" | "isbsy" | "dmbish" | "dmbsy" | "dsbish" | "dsbsy" | "mfence" | "lfence" | "sfence" => {
            fx.bcx.fence(forge_ir::AtomicOrdering::SeqCst)
        }
        _ if no_features => {}
        // Other supported templates: in place on x86-64, else a wrapper for the system assembler.
        _ => {
            let emitted = crate::asm::codegen_x86(fx, template, operands, options, span, true)
                .or_else(|| crate::asm::codegen_out_of_line(fx, template, operands, options));
            let Some(emitted) = emitted else {
                fx.tcx.dcx().span_fatal(
                    span,
                    format!("inline assembly is not supported by rustc_codegen_forge yet (template: `{}`)", text.trim()),
                )
            };
            leave_inline_asm(fx, operands, options, targets, emitted.selector);
            return;
        }
    }
    for op in operands {
        match op {
            InlineAsmOperand::InOut { in_value, out_place: Some(place), .. } if no_features => {
                codegen_operand(fx, in_value);
                let p = codegen_place(fx, *place);
                let zero = fx.bcx.iconst(forge_ir::Type::I32, 0);
                p.write_cvalue(fx, crate::place::CValue::by_val(zero, p.layout()));
            }
            InlineAsmOperand::Out { place: Some(place), .. } if no_features => {
                let p = codegen_place(fx, *place);
                let zero = fx.bcx.iconst(forge_ir::Type::I32, 0);
                p.write_cvalue(fx, crate::place::CValue::by_val(zero, p.layout()));
            }
            InlineAsmOperand::InOut { in_value, out_place: Some(place), .. } => {
                let v = codegen_operand(fx, in_value);
                let p = codegen_place(fx, *place);
                p.write_cvalue(fx, v);
            }
            InlineAsmOperand::In { value, .. } => {
                codegen_operand(fx, value);
            }
            // A template without an instruction jumps to no label.
            InlineAsmOperand::Out { place: None, .. }
            | InlineAsmOperand::InOut { out_place: None, .. }
            | InlineAsmOperand::Const { .. }
            | InlineAsmOperand::SymFn { .. }
            | InlineAsmOperand::SymStatic { .. }
            | InlineAsmOperand::Label { .. } => {}
            InlineAsmOperand::Out { place: Some(_), .. } => fx.tcx.dcx().span_fatal(
                span,
                "inline assembly with outputs and no instruction is not supported by rustc_codegen_forge yet",
            ),
        }
    }
    leave_inline_asm(fx, operands, options, targets, None);
}

/// Ends the block of an `asm!`: where its code jumped to when it has `label`
/// operands and `selector` says which one (`asm::Emitted`), else its
/// destination. Falling through a `noreturn` block is undefined: a trap.
fn leave_inline_asm<'tcx>(
    fx: &mut FunctionCx<'_, '_, 'tcx>,
    operands: &[InlineAsmOperand<'tcx>],
    options: rustc_ast::InlineAsmOptions,
    targets: &[BasicBlock],
    selector: Option<Value>,
) {
    // With `noreturn` every target is a label's.
    let destination = if options.contains(rustc_ast::InlineAsmOptions::NORETURN) { None } else { targets.first() };
    let labels: Vec<(u64, Block)> = operands
        .iter()
        .filter_map(|op| match op {
            InlineAsmOperand::Label { target_index } => Some(fx.get_block(targets[*target_index])),
            _ => None,
        })
        .zip(1..)
        .map(|(block, k)| (k, block))
        .collect();
    match (selector, destination) {
        (Some(selector), Some(&t)) if !labels.is_empty() => {
            let fallthrough = fx.get_block(t);
            fx.bcx.switch(selector, &labels, fallthrough);
        }
        (Some(selector), None) if !labels.is_empty() => {
            let fallthrough = fx.bcx.create_block();
            fx.bcx.switch(selector, &labels, fallthrough);
            fx.bcx.switch_to_block(fallthrough);
            fx.bcx.seal_block(fallthrough);
            fx.bcx.set_cold(fallthrough);
            fx.bcx.trap(1);
        }
        (_, Some(&t)) => {
            let b = fx.get_block(t);
            fx.bcx.jump(b, &[]);
        }
        (_, None) => fx.bcx.trap(1),
    }
}

/// Validate fully typed bodies before any Forge representation is chosen.
/// The diagnostic caller reports only a receipt; the isolated object-emission
/// caller requires this same proof before selecting scalar transport lowering.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_scalar_quad_transport<'tcx>(tcx: TyCtxt<'tcx>) -> (usize, usize, usize) {
    use rustc_abi::{CanonAbi, ExternAbi};
    use rustc_middle::mono::MonoItem;
    use rustc_target::callconv::PassMode;

    let refuse = |reason: &str| -> ! {
        tcx.dcx().fatal(format!("Forge scalar f128 audit refused: {reason}"))
    };
    if tcx.sess.opts.target_triple != rustc_target::spec::TargetTuple::from_tuple("x86_64-unknown-none")
        || tcx.sess.target.llvm_target != "x86_64-unknown-none-elf"
    {
        refuse("target must be pinned x86_64-unknown-none");
    }
    let quad = |t: Ty<'tcx>| matches!(t.kind(), ty::Float(ty::FloatTy::F128));
    let wide = |t: Ty<'tcx>| quad(t) || t == tcx.types.u128;
    let supported_ty = |t: Ty<'tcx>| wide(t) || t == tcx.types.u64;
    let plain_128 = |layout: TyAndLayout<'tcx>| {
        layout.size.bytes() == 16 && matches!(layout.backend_repr, BackendRepr::Scalar(_))
    };
    let check_sig = |instance: Instance<'tcx>| {
        if !matches!(instance.def, InstanceKind::Item(_)) || !instance.args.is_empty() {
            refuse("generic function, intrinsic, or shim");
        }
        let abi = FullyMonomorphizedLayoutCx(tcx).fn_abi_of_instance(instance, ty::List::empty());
        if abi.c_variadic || !matches!(abi.conv, CanonAbi::C | CanonAbi::Rust) {
            refuse("non-direct calling convention");
        }
        for slot in std::iter::once(&abi.ret).chain(abi.args.iter()) {
            if !supported_ty(slot.layout.ty)
                || !matches!(slot.mode, PassMode::Direct(_))
                || !matches!(slot.layout.backend_repr, BackendRepr::Scalar(_))
                || (wide(slot.layout.ty) && !plain_128(slot.layout))
            {
                refuse("non-direct scalar ABI slot (expected f128, u128, or u64)");
            }
        }
        let quad_slots = std::iter::once(&abi.ret).chain(abi.args.iter()).filter(|a| quad(a.layout.ty)).count();
        if std::iter::once(&abi.ret).chain(abi.args.iter()).any(|a| wide(a.layout.ty)) {
            let source_abi = tcx.fn_sig(instance.def_id()).skip_binder().skip_binder().abi();
            match (abi.conv, source_abi) {
                (CanonAbi::C, ExternAbi::C { unwind: false }) => {}
                (CanonAbi::Rust, ExternAbi::Rust) if !tcx.sess.panic_strategy().unwinds() => {}
                _ => refuse("f128 transport requires extern C or direct Rust with panic=abort"),
            }
        }
        quad_slots
    };
    let mut bodies = 0;
    let mut quad_slots = 0;
    let mut calls = 0;
    let cgus = tcx.collect_and_partition_mono_items(()).codegen_units;
    let mut inspected = FxHashSet::default();
    for cgu in cgus {
        for (item, _) in cgu.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(instance) = item else { refuse("static or assembly item") };
            if !inspected.insert(instance) { continue; }
            if tcx.codegen_instance_attrs(instance.def).flags.contains(CodegenFnAttrFlags::NAKED) {
                refuse("naked function");
            }
            bodies += 1;
            quad_slots += check_sig(instance);
            let mir = tcx.instance_mir(instance.def);
            if mir.local_decls.iter().any(|decl| !supported_ty(decl.ty)) {
                refuse("non-scalar MIR local");
            }
            let direct_local = |op: &Operand<'_>| {
                matches!(op, Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty())
            };
            for block in mir.basic_blocks.iter() {
                for statement in &block.statements {
                    match &statement.kind {
                        StatementKind::Nop | StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => {}
                        StatementKind::Assign(pair) => match &**pair {
                            (place, Rvalue::Use(op, _)) if place.projection.is_empty() && direct_local(op) => {}
                            (place, Rvalue::Cast(CastKind::Transmute, op, to))
                                if place.projection.is_empty() && direct_local(op) =>
                            {
                                let from = op.ty(mir, tcx);
                                let valid_pair = (quad(from) && *to == tcx.types.u128)
                                    || (from == tcx.types.u128 && quad(*to));
                                let cx = FullyMonomorphizedLayoutCx(tcx);
                                if !valid_pair || mir.local_decls[place.local].ty != *to
                                    || !plain_128(cx.spanned_layout_of(from, statement.source_info.span))
                                    || !plain_128(cx.spanned_layout_of(*to, statement.source_info.span))
                                {
                                    refuse("unsupported MIR transmute (only exact local scalar f128/u128 bit transport)");
                                }
                            }
                            _ => refuse("unsupported MIR assignment (no numeric cast, arithmetic, or memory)"),
                        },
                        _ => refuse("unsupported MIR statement"),
                    }
                }
                match &block.terminator().kind {
                    TerminatorKind::Return | TerminatorKind::Goto { .. } => {}
                    TerminatorKind::Call { func, args, destination, target: Some(_), .. }
                        if destination.projection.is_empty() && args.iter().all(|arg| direct_local(&arg.node)) =>
                    {
                        let ty::FnDef(def, generics) = *func.ty(mir, tcx).kind() else {
                            refuse("indirect call");
                        };
                        let callee = Instance::expect_resolve(
                            tcx, ty::TypingEnv::fully_monomorphized(), def, generics.no_bound_vars().unwrap_or_else(|| refuse("bound direct call")), block.terminator().source_info.span,
                        );
                        quad_slots += check_sig(callee);
                        calls += 1;
                    }
                    _ => refuse("unsupported MIR terminator"),
                }
            }
        }
    }
    if quad_slots == 0 { refuse("no typed direct f128 slots"); }
    (bodies, quad_slots, calls)
}

/// Read-only receipt for cross-referencing the pinned LLVM native relocation
/// inventory. Do not use this receipt to install CGUs or authorize emission.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn inventory_pinned_quad_add<'tcx>(tcx: TyCtxt<'tcx>) -> ! {
    use rustc_hir::def_id::LOCAL_CRATE;
    use rustc_middle::mono::MonoItem;
    use rustc_session::config::Input;
    let refuse = |s: &str| -> ! { tcx.dcx().fatal(format!("quad add inventory refused: {s}")) };
    let sess = tcx.sess;
    let width = std::env::var_os("FORGE_AUDIT_PINNED_QUAD_WIDTH_INSTANCE");
    let width = match width.as_deref().and_then(|value| value.to_str()) {
        Some("__floatditf") => Some("__floatditf"),
        Some("__floatunditf") => Some("__floatunditf"),
        Some("__extenddftf2") => Some("__extenddftf2"),
        Some("__extendsftf2") => Some("__extendsftf2"),
        Some("__extendhftf2") => Some("__extendhftf2"),
        Some("__trunctfhf2") => Some("__trunctfhf2"),
        Some("__trunctfsf2") => Some("__trunctfsf2"),
        _ if width.is_some() => refuse("unsupported quad width diagnostic root"),
        _ => None,
    };
    let narrow = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_NARROW_INSTANCE");
    if width.is_some() && narrow { refuse("cannot combine width and narrow root selection"); }
    let expected = sess.opts.sysroot.path().join(
        "lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/lib.rs",
    );
    if !tcx.is_compiler_builtins(LOCAL_CRATE)
        || tcx.crate_name(LOCAL_CRATE).as_str() != "compiler_builtins"
        || sess.opts.target_triple != rustc_target::spec::TargetTuple::from_tuple("x86_64-unknown-none")
        || sess.target.llvm_target != "x86_64-unknown-none-elf"
        || !matches!(sess.relocation_model(), rustc_target::spec::RelocModel::Static)
        || !matches!(&sess.io.input, Input::File(path)
            if std::fs::canonicalize(path).ok().zip(expected.canonicalize().ok()).is_some_and(|(a,b)| a == b))
    {
        refuse("expected exact pinned freestanding compiler_builtins source entry");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SIGN") {
        let emit = crate::pinned_quad_sign_object();
        if (!emit && crate::scratch_quad_transport())
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_WIDE_SHIFT_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SUB_CLOSURE")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POWI_CLOSURE")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_SUB_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_DIV_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_POWI_OBJECT")
        {
            refuse("sign inventory requires isolated read-only scope");
        }
        pinned_quad_scalar_closure(tcx, &["fabsf128", "copysignf128"], emit);
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_MINMAX") {
        let emit = crate::pinned_quad_minmax_object();
        if (!emit && crate::scratch_quad_transport())
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_WIDE_SHIFT_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SUB_CLOSURE")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POWI_CLOSURE")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_SUB_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_DIV_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_POWI_OBJECT")
        {
            refuse("min/max inventory requires isolated read-only scope");
        }
        pinned_quad_scalar_closure(tcx, &["fminf128", "fmaxf128"], emit);
    }
    // These exact captures are read-only until their separate native data
    // ownership manifests are independently reviewed.
    for (flag, root) in [
        ("FORGE_AUDIT_PINNED_QUAD_CEIL_STATUS", "ceilf128"),
        ("FORGE_AUDIT_PINNED_QUAD_FLOOR_STATUS", "floorf128"),
    ] {
        if crate::env_flag(flag) {
            let emit = crate::pinned_quad_ceil_floor_object() == Some(root);
            if crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
                || crate::pinned_wide_shift_object()
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_POWI_OBJECT")
                || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POWI_CLOSURE")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_WIDTH_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_FIX_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_FIXTI_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_FLOATTI_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_SI_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT")
                || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_ADD_CLOSURE")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_MUL_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_CMP_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NARROW_OBJECT")
                || (!emit && (crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_CEIL_OBJECT")
                    || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_FLOOR_OBJECT")))
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRUNC_STATUS_OBJECT")
                || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SUB_CLOSURE")
                || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_SUB_OBJECT")
                || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_DIV_OBJECT")
            {
                refuse("ceil/floor status inventory requires isolated read-only scope");
            }
            pinned_quad_scalar_closure(tcx, &[root], emit);
        }
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_TRUNC_STATUS") {
        pinned_quad_scalar_closure(tcx, &["truncf128"], crate::pinned_quad_trunc_status_object());
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FLOATTI_INSTANCE") {
        pinned_quad_scalar_closure(tcx, &crate::PINNED_QUAD_FLOATTI_ROOTS, crate::pinned_quad_floatti_object());
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SI_INSTANCE") {
        pinned_quad_scalar_closure(tcx, &crate::PINNED_QUAD_SI_ROOTS, crate::pinned_quad_si_object());
    }
    if std::env::var_os("FORGE_AUDIT_PINNED_QUAD_FIXTI_INSTANCE").is_some() {
        pinned_quad_scalar_closure(tcx, &crate::PINNED_QUAD_FIXTI_ROOTS, crate::pinned_quad_fixti_object());
    }
    if std::env::var_os("FORGE_AUDIT_PINNED_QUAD_FIX_INSTANCE").is_some() {
        pinned_quad_scalar_closure(tcx, &crate::PINNED_QUAD_FIX_ROOTS, crate::pinned_quad_fix_object());
    }
    if let Some(width) = width {
        pinned_quad_scalar_closure(tcx, &[width], crate::pinned_quad_width_object());
    }
    if narrow {
        pinned_quad_scalar_closure(tcx, &["__trunctfdf2"], crate::pinned_quad_narrow_object());
    }
    if std::env::var_os("FORGE_AUDIT_PINNED_QUAD_CMP_INSTANCE").is_some() {
        pinned_quad_scalar_closure(tcx, &crate::PINNED_QUAD_CMP_ROOTS, crate::pinned_quad_cmp_object());
    }
    if std::env::var_os("FORGE_AUDIT_PINNED_QUAD_MUL_INSTANCE").is_some() {
        pinned_quad_scalar_closure(tcx, &["__multf3"], crate::pinned_quad_mul_object());
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_ADD_CLOSURE") || crate::pinned_quad_add_object()
        || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SUB_CLOSURE")
        || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE")
        || crate::pinned_wide_shift_object() || crate::pinned_quad_div_object()
        || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POWI_CLOSURE") || crate::pinned_quad_powi_object()
    {
        pinned_quad_scalar_closure(tcx, &["__addtf3"], crate::pinned_quad_add_object());
    }
    if crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT") {
        pinned_quad_normalize_probe(tcx);
    }
    let wanted: std::collections::BTreeSet<_> = include_str!("quad_add_reference_symbols.txt").lines().collect();
    let mut receipts = std::collections::BTreeSet::new();
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let typing_env = ty::TypingEnv::fully_monomorphized();
    // Identity independent of object spelling and partitioning. The public
    // symbol is retained only as a diagnostic cross-reference.
    let identity = |ins: Instance<'tcx>| {
        let args = tcx.normalize_erasing_regions(typing_env, ty::Unnormalized::new_wip(ins.args));
        format!("{:?}:{:?}:{args:?}", tcx.def_path_hash(ins.def_id()), std::mem::discriminant(&ins.def))
    };
    let shape = |ins: Instance<'tcx>| {
        let abi = cx.fn_abi_of_instance(ins, ty::List::empty());
        let inputs = abi.args.iter().map(|a| format!("{:?}/{:?}", a.layout.ty, a.mode))
            .collect::<Vec<_>>().join(";");
        format!("{:?}	{inputs}	{:?}/{:?}", abi.conv, abi.ret.layout.ty, abi.ret.mode)
    };
    for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
        for (item, _) in cgu.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(instance) = item else { continue };
            let symbol = crate::instance_symbol_name(tcx, instance);
            if !wanted.contains(symbol) { continue; }
            let abi = cx.fn_abi_of_instance(instance, ty::List::empty());
            let did = instance.def_id();
            let params = abi.args.iter().map(|a| format!("{:?}/{:?}", a.layout.ty, a.mode))
                .collect::<Vec<_>>().join(";");
            receipts.insert(format!("QAI_FN\t{symbol}\t{}\t{:?}\t{:?}\t{params}\t{:?}/{:?}",
                tcx.def_path_str(did), instance.args, abi.conv, abi.ret.layout.ty, abi.ret.mode));
            let caller = identity(instance);
            receipts.insert(format!("QAI_ID	{caller}	{symbol}	{}", tcx.def_path_str(did)));
            let body = tcx.instance_mir(instance.def);
            for bb in body.basic_blocks.iter() {
                let operand = match &bb.terminator().kind {
                    TerminatorKind::Call { func, .. } | TerminatorKind::TailCall { func, .. } => func,
                    _ => continue,
                };
                let callee_ty = instance.instantiate_mir_and_normalize_erasing_regions(
                    tcx, typing_env, ty::EarlyBinder::bind(tcx, operand.ty(body, tcx)),
                );
                let witness = if let ty::FnDef(def, args) = *callee_ty.kind() {
                    let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound call target"));
                    match Instance::try_resolve(tcx, typing_env, def, args) {
                        Ok(Some(callee)) => {
                            let symbol = crate::instance_symbol_name(tcx, callee);
                            receipts.insert(format!(
                                "QAI_RESOLVED	{caller}	{}	{symbol}	{}	{}",
                                identity(callee), tcx.def_path_str(callee.def_id()), shape(callee),
                            ));
                            symbol.to_owned()
                        }
                        _ => format!("UNRESOLVED:{callee_ty:?}"),
                    }
                } else {
                    format!("INDIRECT:{callee_ty:?}")
                };
                receipts.insert(format!("QAI_EDGE\t{symbol}\t{witness}"));
            }
        }
    }
    for row in receipts { eprintln!("{row}"); }
    tcx.dcx().fatal("quad add inventory: diagnostic only, no artifact emitted")
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
const PINNED_QUAD_NORMALIZE: (u64, u64) = (1822944698280730987, 9013045866712686718);

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn quad_instance_hash<'tcx>(tcx: TyCtxt<'tcx>, instance: Instance<'tcx>) -> (u64, u64) {
    let h = tcx.def_path_hash(instance.def_id());
    (h.stable_crate_id().as_u64(), h.local_hash().as_u64())
}

// Emit only the actual pinned Rust normalize instance plus the three exact
// local integer operations it resolves. This is not an __addtf3 provider.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn pinned_quad_normalize_probe<'tcx>(tcx: TyCtxt<'tcx>) -> ! {
    use rustc_abi::CanonAbi;
    use rustc_middle::mono::MonoItem;
    use rustc_target::callconv::PassMode;
    use std::io::Write;

    const OPS: [(u64, u64); 3] = [
        (487512371845802820, 17899843629365198545), // u128::leading_zeros
        (487512371845802820, 18281391047822416097), // u32::wrapping_sub
        (487512371845802820, 3411202643312610827),  // i32::wrapping_sub
    ];
    let refuse = |s: &str| -> ! { tcx.dcx().fatal(format!("quad normalize probe refused: {s}")) };
    let sess = tcx.sess;
    if sess.panic_strategy().unwinds()
        || tcx.dep_graph.is_fully_enabled()
        || !matches!(crate::driver::lto_role(tcx), crate::lto::Role::None)
        || !tcx.native_libraries(rustc_hir::def_id::LOCAL_CRATE).is_empty()
        || crate::scratch_quad_transport()
    {
        refuse("expected bare non-unwinding codegen without LTO, incremental state, native libraries or quad transport");
    }
    let ordinary = |instance: Instance<'tcx>| {
        matches!(instance.def, InstanceKind::Item(_)) && instance.args.is_empty()
    };
    let mut normalized = None;
    for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
        for (item, _) in cgu.items_in_deterministic_order(tcx) {
            if let MonoItem::Fn(instance) = item && quad_instance_hash(tcx, instance) == PINNED_QUAD_NORMALIZE {
                if !ordinary(instance) || normalized.is_some_and(|old| old != instance) {
                    refuse("normalize no longer has one concrete ordinary instance");
                }
                normalized = Some(instance);
            }
        }
    }
    let normalized = normalized.unwrap_or_else(|| refuse("missing exact normalize instance"));
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let abi = cx.fn_abi_of_instance(normalized, ty::List::empty());
    if abi.conv != CanonAbi::Rust || abi.c_variadic || abi.args.len() != 1
        || abi.args[0].layout.ty != tcx.types.u128 || !matches!(abi.args[0].mode, PassMode::Direct(_))
        || !matches!(abi.ret.layout.ty.kind(), ty::Tuple(ts)
            if ts.len() == 2 && ts[0] == tcx.types.i32 && ts[1] == tcx.types.u128)
        || !matches!(abi.ret.mode, PassMode::Indirect { .. }) || abi.ret.layout.align.bytes() != 16
    {
        refuse("normalize no longer matches the reviewed x86 hidden-return ABI");
    }
    let env = ty::TypingEnv::fully_monomorphized();
    let body = tcx.instance_mir(normalized.def);
    let mut operations = [None; 3];
    for block in body.basic_blocks.iter() {
        let func = match &block.terminator().kind {
            TerminatorKind::Call { func, .. } => func,
            TerminatorKind::TailCall { .. } | TerminatorKind::InlineAsm { .. } => refuse("unexpected tail call or assembly"),
            _ => continue,
        };
        let callee = normalized.instantiate_mir_and_normalize_erasing_regions(
            tcx, env, ty::EarlyBinder::bind(tcx, func.ty(body, tcx)),
        );
        let ty::FnDef(def, args) = *callee.kind() else { refuse("unexpected indirect call") };
        let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound call target"));
        let instance = Instance::try_resolve(tcx, env, def, args).ok().flatten()
            .unwrap_or_else(|| refuse("unresolved call target"));
        let pos = OPS.iter().position(|h| *h == quad_instance_hash(tcx, instance))
            .unwrap_or_else(|| refuse("unexpected normalize callee identity"));
        if !ordinary(instance) || operations[pos].replace(instance).is_some() {
            refuse("callee no longer has exactly one ordinary call site");
        }
        let expected = match pos {
            0 => (tcx.types.u128, tcx.types.u32, 1),
            1 => (tcx.types.u32, tcx.types.u32, 2),
            2 => (tcx.types.i32, tcx.types.i32, 2),
            _ => unreachable!(),
        };
        let abi = cx.fn_abi_of_instance(instance, ty::List::empty());
        if abi.conv != CanonAbi::Rust || abi.c_variadic || abi.args.len() != expected.2
            || abi.args.iter().any(|a| a.layout.ty != expected.0 || !matches!(a.mode, PassMode::Direct(_)))
            || abi.ret.layout.ty != expected.1 || !matches!(abi.ret.mode, PassMode::Direct(_))
        {
            refuse("integer callee ABI changed");
        }
    }
    let [Some(clz), Some(usub), Some(isub)] = operations else { refuse("missing normalize callee") };
    let out = sess.io.output_dir.as_ref().unwrap_or_else(|| refuse("explicit scratch output directory required"))
        .join("forge-quad-normalize-probe.o");
    let bytes = crate::driver::emit_pinned_quad_probe(tcx, &[normalized, clz, usub, isub], 1)
        .unwrap_or_else(|e| refuse(&e.to_string()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&out)
        .unwrap_or_else(|e| refuse(&format!("scratch output not created: {e}")));
    file.write_all(&bytes).unwrap_or_else(|e| refuse(&format!("scratch output write failed: {e}")));
    tcx.dcx().fatal("quad normalize probe emitted an isolated object; no rlib, link or provider");
}

// Expand from the actual C root through resolved typed direct calls. Aliased
// mangled spellings are presentation only; selection and review are by Instance.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn pinned_quad_scalar_closure<'tcx>(tcx: TyCtxt<'tcx>, root_symbols: &[&str], emit: bool) -> ! {
    let _ = pinned_quad_scalar_closure_inner(tcx, root_symbols, emit, false);
    unreachable!("isolated scalar closure does not return")
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn stage_quad_cmp_instances<'tcx>(tcx: TyCtxt<'tcx>) -> Vec<Instance<'tcx>> {
    pinned_quad_scalar_closure_inner(tcx, &crate::PINNED_QUAD_CMP_ROOTS, false, true)
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn pinned_quad_scalar_closure_inner<'tcx>(
    tcx: TyCtxt<'tcx>, root_symbols: &[&str], emit: bool, stage_cmp: bool,
) -> Vec<Instance<'tcx>> {

    use rustc_abi::CanonAbi;
    use rustc_hir::def_id::LOCAL_CRATE;
    use rustc_middle::mono::MonoItem;
    use rustc_target::callconv::PassMode;

    let cmp = root_symbols == crate::PINNED_QUAD_CMP_ROOTS;
    let fixti = root_symbols == crate::PINNED_QUAD_FIXTI_ROOTS;
    let floatti = root_symbols == crate::PINNED_QUAD_FLOATTI_ROOTS;
    let si = root_symbols == crate::PINNED_QUAD_SI_ROOTS;

    let fix = fixti || root_symbols == crate::PINNED_QUAD_FIX_ROOTS;
    let root_symbol = root_symbols[0];
    let minmax = root_symbols == ["fminf128", "fmaxf128"];
    let sign = root_symbols == ["fabsf128", "copysignf128"];
    let width = match root_symbol {
        "__extenddftf2" | "__extendsftf2" | "__trunctfsf2" | "__floatditf" | "__floatunditf" | "__extendhftf2" | "__trunctfhf2" => Some(root_symbol),
        _ => None,
    };
    let narrow = root_symbol == "__trunctfdf2" || width.is_some();
    let status_name = match root_symbol {
        "truncf128" => Some("trunc_status"),
        "ceilf128" => Some("ceil_status"),
        "floorf128" => Some("floor_status"),
        _ => None,
    };
    let trunc_status = status_name.is_some();
    let refuse = |s: &str| -> ! { tcx.dcx().fatal(format!("{root_symbol} closure refused: {s}")) };
    let sess = tcx.sess;
    let multiply = root_symbol == "__multf3";
    let powi_emit = crate::pinned_quad_powi_object();
    let powi_inventory = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POWI_CLOSURE");
    let powi = powi_emit || powi_inventory;
    let subtract = crate::pinned_quad_sub_object() || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_SUB_CLOSURE");
    let divide_emit = crate::pinned_quad_div_object();
    let divide = divide_emit || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE");
    let wide_shift = crate::pinned_wide_shift_object();
    if ((root_symbols != ["__addtf3"]) && (powi || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_POWI_OBJECT")))
        || ((multiply || cmp || narrow)
        && (divide || wide_shift || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_DIV_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_WIDE_SHIFT_OBJECT")))
        || ((multiply || cmp || narrow) && (subtract || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_SUB_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_ADD_CLOSURE")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")))
        || (fix && (subtract || divide || wide_shift || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")))
        || ((fixti || !fix) && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_FIX_OBJECT"))
        || (!fixti && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_FIXTI_OBJECT"))
        || (!multiply && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_MUL_OBJECT"))
        || (!cmp && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_CMP_OBJECT"))
        || ((root_symbol != "__trunctfdf2") && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NARROW_OBJECT"))
        || (width.is_none() && crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_WIDTH_OBJECT"))
    {
        refuse("select exactly one pinned quad scalar experiment");
    }
    if powi {
        if divide || subtract || wide_shift || crate::pinned_quad_add_object()
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
            || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_ADD_CLOSURE") || (powi_emit && powi_inventory)
        {
            refuse("select the isolated power mode without another wire mode");
        }
        let source = sess.opts.sysroot.path().join(
            "lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float/pow.rs",
        );
        let bytes = std::fs::read(source).unwrap_or_else(|_| refuse("missing pinned integer-power source"));
        if blake3::hash(&bytes).to_hex().as_str() != "4f68865ac11838ab77ea3f112a11539ecbc618a744ab9b5f55276504b898c2e5" {
            refuse("changed pinned integer-power source");
        }
    }
    if wide_shift && (divide || subtract || crate::scratch_quad_transport()
        || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT"))
    {
        refuse("wide shift requires standalone integer-only mode");
    }
    if wide_shift {
        let source = sess.opts.sysroot.path().join(
            "lib/rustlib/src/rust/library/compiler-builtins/libm/src/math/support/big.rs",
        );
        let data = std::fs::read(source).unwrap_or_else(|_| refuse("missing pinned wide shift source"));
        if blake3::hash(&data).to_hex().as_str() != "9803eacacd8cbfea11403a94d9b72f836a9b92ba74f820bd0ac1cc69f3f3f220" {
            refuse("changed pinned wide shift source");
        }
    }
    if divide && (subtract || crate::pinned_quad_add_object()
        || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
        || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_NORMALIZE_OBJECT")
        || (divide_emit && crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE")))
    {
        refuse("select the isolated division mode without another wire mode");
    }
    if divide_emit {
        let tree = sess.opts.sysroot.path().join("lib/rustlib/src/rust/library/compiler-builtins");
        for (relative, digest) in [
            ("compiler-builtins/src/float/div.rs", "70a5e69ade451ed41265b7147bbe8353933e3971a2463e6b409a1e3311a11226"),
            ("libm/src/math/support/big.rs", "9803eacacd8cbfea11403a94d9b72f836a9b92ba74f820bd0ac1cc69f3f3f220"),
        ] {
            let bytes = std::fs::read(tree.join(relative)).unwrap_or_else(|_| refuse("missing pinned division source"));
            if blake3::hash(&bytes).to_hex().as_str() != digest { refuse("changed pinned division source"); }
        }
    }
    if subtract {
        if crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT")
            || crate::env_flag("FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT")
        {
            refuse("select the isolated subtraction closure without another wire mode");
        }
        let dir = sess.opts.sysroot.path().join(
            "lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/float",
        );
        for (file, digest) in [
            ("sub.rs", "def057681e00ac0c120c1cfed36b11a840f8193a4e6cf748140ddd3c7cef2d2e"),
            ("add.rs", "b34c206ef5e431b73a1b6fd916ec76629771bb0dcf40e723670bef1724fc8dcd"),
        ] {
            let data = std::fs::read(dir.join(file)).unwrap_or_else(|_| refuse("missing pinned arithmetic source"));
            if blake3::hash(&data).to_hex().as_str() != digest {
                refuse("changed pinned arithmetic source");
            }
        }
    }
    if sess.panic_strategy().unwinds() || tcx.dep_graph.is_fully_enabled()
        || !matches!(crate::driver::lto_role(tcx), crate::lto::Role::None)
        || !tcx.native_libraries(LOCAL_CRATE).is_empty()
    {
        refuse("expected codegen without unwind, LTO, incremental state or native libraries");
    }
    let root_symbols: &[&str] = if powi { &["__powitf2"] }
        else if divide { &["__divtf3"] }
        else if subtract { &["__addtf3", "__subtf3"] } else { root_symbols };
    let mut chosen = vec![None; root_symbols.len()];
    let mut powi_helpers = [None; 2];
    for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
        for (item, _) in cgu.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(instance) = item else { continue };
            let symbol = crate::instance_symbol_name(tcx, instance);
            if powi && matches!(symbol, "__multf3" | "__divtf3") {
                let i = usize::from(symbol == "__divtf3");
                if !instance.def_id().is_local() || !matches!(instance.def, InstanceKind::Item(_))
                    || !instance.args.is_empty()
                    || powi_helpers[i].replace(instance).is_some_and(|old| old != instance)
                {
                    refuse("expected exactly one ordinary local source instance for each powi helper");
                }
                continue;
            }
            let slot = if wide_shift {
                if quad_instance_hash(tcx, instance) != (1822944698280730987, 12108566505596146610) { continue; }
                0
            } else {
                let Some(slot) = root_symbols.iter().position(|root| *root == symbol) else { continue; };
                slot
            };
            if !instance.def_id().is_local() || !matches!(instance.def, InstanceKind::Item(_))
                || !instance.args.is_empty() || chosen[slot].is_some_and(|old| old != instance)
            {
                refuse("expected exactly one ordinary local C root");
            }
            chosen[slot] = Some(instance);
        }
    }
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let quad = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>| {
        matches!(a.layout.ty.kind(), ty::Float(ty::FloatTy::F128)) && matches!(a.mode, PassMode::Direct(_))
            && a.layout.size.bytes() == 16
    };
    if powi {
        for helper in powi_helpers {
            let instance = helper.unwrap_or_else(|| refuse("missing source instance for powi helper"));
            let abi = cx.fn_abi_of_instance(instance, ty::List::empty());
            if abi.conv != CanonAbi::C || abi.can_unwind || abi.c_variadic || abi.args.len() != 2
                || !abi.args.iter().all(quad) || !quad(&abi.ret) {
                refuse("powi helpers must retain their verified direct two-quad C ABI");
            }
        }
    }
    let mut nodes = Vec::with_capacity(chosen.len());
    for (slot, root) in chosen.into_iter().enumerate() {
        let root = root.unwrap_or_else(|| refuse("missing pinned C root"));
        let abi = cx.fn_abi_of_instance(root, ty::List::empty());
        if wide_shift {
            use rustc_abi::{BackendRepr, Primitive, Scalar};
            let is_u128 = |scalar: Scalar| matches!(scalar.primitive(), Primitive::Int(rustc_abi::Integer::I128, false));
            let [pair, shift] = &abi.args[..] else { refuse("wide shift requires exactly two arguments") };
            if abi.conv != CanonAbi::Rust || abi.c_variadic || abi.can_unwind
                || pair.layout.ty != abi.ret.layout.ty || !matches!(pair.mode, PassMode::Pair(..))
                || !matches!(pair.layout.backend_repr, BackendRepr::ScalarPair { a, b, .. } if is_u128(a) && is_u128(b))
                || pair.layout.size.bytes() != 32 || pair.layout.align.bytes() != 16
                || shift.layout.ty != tcx.types.u32 || !matches!(shift.mode, PassMode::Direct(_))
                || !matches!(abi.ret.mode, PassMode::Indirect { .. })
                || abi.ret.layout.size.bytes() != 32 || abi.ret.layout.align.bytes() != 16
            {
                refuse("wide shift no longer has the exact integer Pair/indirect ABI");
            }
            nodes.push(root);
            continue;
        }
        let float = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>, ty: ty::FloatTy, size| {
            matches!(a.layout.ty.kind(), ty::Float(t) if *t == ty)
                && matches!(a.mode, PassMode::Direct(_)) && a.layout.size.bytes() == size
        };
        use ty::FloatTy::{F16, F32, F64, F128};
        let (count, arg_ty, arg_size, ret_ty, ret_size) = match root_symbol {
            "__floatditf" | "__floatunditf" => (1, F128, 16, F128, 16),
            "__extenddftf2" => (1, F64, 8, F128, 16),
            "__extendsftf2" => (1, F32, 4, F128, 16),
            "__extendhftf2" => (1, F16, 2, F128, 16),
            "__trunctfhf2" => (1, F128, 16, F16, 2),
            "__trunctfsf2" => (1, F128, 16, F32, 4),
            "truncf128" | "ceilf128" | "floorf128" => (1, F128, 16, F128, 16),
            "__trunctfdf2" => (1, F128, 16, F64, 8),
            "fabsf128" if sign => (slot + 1, F128, 16, F128, 16),
            _ => (2, F128, 16, F128, 16),
        };
        let integer_arg = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>| {
            let exact_type = match root_symbol {
                "__floatditf" => matches!(a.layout.ty.kind(), ty::Int(ty::IntTy::I64)),
                "__floatunditf" => matches!(a.layout.ty.kind(), ty::Uint(ty::UintTy::U64)),
                _ => false,
            };
            exact_type && matches!(a.mode, PassMode::Direct(_))
                && a.layout.size.bytes() == 8 && a.layout.align.bytes() == 8
        };
        let w32 = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>| {
            a.layout.ty == (if slot % 2 == 0 { tcx.types.i32 } else { tcx.types.u32 })
                && a.layout.size.bytes() == 4 && matches!(a.mode, PassMode::Direct(_))
        };
        let expected_return = if si && slot < 2 { w32(&abi.ret) } else if fixti {

            abi.ret.layout.ty == if slot == 0 { tcx.types.i128 } else { tcx.types.u128 }
                && abi.ret.layout.size.bytes() == 16 && matches!(abi.ret.mode, PassMode::Direct(_))
        } else if fix {
            abi.ret.layout.ty == if slot == 0 { tcx.types.i64 } else { tcx.types.u64 }
                && abi.ret.layout.size.bytes() == 8 && matches!(abi.ret.mode, PassMode::Direct(_))
        } else if cmp {
            abi.ret.layout.ty == tcx.types.isize && abi.ret.layout.size.bytes() == 8
                && matches!(abi.ret.mode, PassMode::Direct(_))
        } else { float(&abi.ret, ret_ty, ret_size) };
        if abi.conv != CanonAbi::C || abi.c_variadic || abi.can_unwind
            || if powi {
                abi.args.len() != 2 || !quad(&abi.args[0]) || abi.args[1].layout.ty != tcx.types.i32
                    || abi.args[1].layout.size.bytes() != 4 || !matches!(abi.args[1].mode, PassMode::Direct(_))
                    || !quad(&abi.ret)
            } else if si {
                !matches!(&*abi.args, [a] if if slot < 2 { quad(a) } else { w32(a) }) || !expected_return
            } else if floatti {
                !matches!(&*abi.args, [a] if a.layout.ty == (if slot == 0 { tcx.types.i128 } else { tcx.types.u128 })
                    && a.layout.size.bytes() == 16 && matches!(a.mode, PassMode::Direct(_))) || !expected_return
            } else if matches!(root_symbol, "__floatditf" | "__floatunditf") {
                abi.args.len() != 1 || !integer_arg(&abi.args[0]) || !expected_return
            } else {
                abi.args.len() != if fix { 1 } else { count }
                    || !abi.args.iter().all(|a| float(a, arg_ty, arg_size)) || !expected_return
            }
        {
            refuse("root no longer has the pinned non-unwinding scalar C quad contract");
        }
        nodes.push(root);
    }
    let env = ty::TypingEnv::fully_monomorphized();
    let identity = |ins: Instance<'tcx>| {
        let (krate, item) = quad_instance_hash(tcx, ins);
        let args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(ins.args));
        format!("{krate}:{item}:{:?}:{args:?}", std::mem::discriminant(&ins.def))
    };
    let shape = |ins: Instance<'tcx>| {
        let abi = cx.fn_abi_of_instance(ins, ty::List::empty());
        let slot = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>| {
            format!("{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes())
        };
        format!("{:?}/{}/{}	{}	{}", abi.conv, abi.c_variadic, abi.can_unwind,
            abi.args.iter().map(slot).collect::<Vec<_>>().join(";"), slot(&abi.ret))
    };
    // The pinned signed wrapper passes one concrete function item to
    // `signed`. The rustc-generated Fn shim for that item is statically
    // resolved; a function-pointer receiver or another shim remains refused.
    const SIGNED_CONV: &str = "_RNvNtNtNtCs2aF6zGDbjex_17compiler_builtins5float4conv12int_to_float16u64_to_f128_bits";
    const WIDE_RECEIVER: &str =
        "_RNvNtNtNtCs2aF6zGDbjex_17compiler_builtins5float4conv12int_to_float17u128_to_f128_bits";
    const SI_RECEIVER: &str =
        "_RNvNtNtNtCs2aF6zGDbjex_17compiler_builtins5float4conv12int_to_float16u32_to_f128_bits";
    let receiver = if floatti { Some(WIDE_RECEIVER) } else if si { Some(SI_RECEIVER) } else if width == Some("__floatditf") { Some(SIGNED_CONV) } else { None };
    let is_pinned_conv_fn_item_shim = |ins| receiver.is_some_and(|name| pinned_quad_fn_item_shim(tcx, ins, name));
    let mut seen: FxHashSet<_> = nodes.iter().copied().collect();
    let mut manifest = std::collections::BTreeSet::new();
    let mut dump = Vec::new();
    let mut data = std::collections::BTreeSet::new();
    let mut checked_trunc = None;
    let mut i = 0;
    while i < nodes.len() {
        if nodes.len() > if narrow || divide { 256 } else if multiply || si { 96 } else { 64 } { refuse("unreviewed closure expansion"); }
        let node = nodes[i];
        i += 1;
        let id = identity(node);
        manifest.insert(format!("N	{id}	{}", shape(node)));
        dump.push(format!("{id}	{}	{}", tcx.def_path_str(node.def_id()), crate::instance_symbol_name(tcx, node)));
        if !matches!(node.def, InstanceKind::Item(_)) && !is_pinned_conv_fn_item_shim(node) {
            refuse("non-item scheduled for native emission");
        }
        let body = tcx.instance_mir(node.def);
        if status_name.is_some_and(|name| tcx.item_name(node.def_id()).as_str() == name) {
            let abi = cx.fn_abi_of_instance(node, ty::List::empty());
            let layout = abi.ret.layout;
            let ty::Adt(adt, args) = *layout.ty.kind() else { refuse("expected a concrete FpResult ADT") };
            if checked_trunc.is_some() || abi.conv != CanonAbi::Rust || abi.c_variadic || abi.can_unwind
                || abi.args.len() != 1 || !abi.args.iter().all(quad)
                || !matches!(abi.ret.mode, PassMode::Indirect { .. })
                || tcx.item_name(adt.did()).as_str() != "FpResult" || !adt.is_struct()
                || layout.size.bytes() != 32 || layout.align.bytes() != 16
                || adt.non_enum_variant().fields.len() != 2
                || layout.fields.offset(0).bytes() != 0 || layout.fields.offset(1).bytes() != 16
                || layout.field(&cx, 0).ty != tcx.types.f128
                || layout.field(&cx, 1).size.bytes() != 1 || layout.field(&cx, 1).align.bytes() != 1
                || args.type_at(0) != tcx.types.f128
            {
                refuse("trunc_status concrete FpResult ABI or field layout changed");
            }
            checked_trunc = Some(node);
            eprintln!("QTS_LAYOUT	{id}	{}	{}	val@0/f128	status@16/1", layout.size.bytes(), layout.align.bytes());
        }
        if narrow || trunc_status || minmax || sign {
            inventory_quad_narrow_constants(tcx, node, body, &id, &mut data).unwrap_or_else(|e| refuse(&e));
        }
        for (idx, block) in body.basic_blocks.iter_enumerated() {
            if powi || minmax || sign {
                for (stmt_index, stmt) in block.statements.iter().enumerate() {
                    if let StatementKind::Assign(assign) = &stmt.kind
                        && let Rvalue::BinaryOp(op, operands) = &assign.1
                    {
                        let operand_ty = node.instantiate_mir_and_normalize_erasing_regions(
                            tcx, env, ty::EarlyBinder::bind(tcx, operands.0.ty(body, tcx)),
                        );
                        if matches!(operand_ty.kind(), ty::Float(ty::FloatTy::F128)) {
                            manifest.insert(format!("F\t{id}\t{}\t{stmt_index}\t{op:?}", idx.index()));
                        }
                    }
                }
            }
            let operand = match &block.terminator().kind {
                TerminatorKind::Call { func, .. } => func,
                TerminatorKind::Drop { place, .. } if fix || floatti || si => {
                    let place_ty = node.instantiate_mir_and_normalize_erasing_regions(
                        tcx, env, ty::EarlyBinder::bind(tcx, place.ty(&body.local_decls, tcx).ty),
                    );
                    if !(receiver.is_some_and(|name| pinned_quad_fn_item(tcx, place_ty, name))
                        || ((fix || si) && matches!(place_ty.kind(), ty::Closure(..))))
                        || !place.projection.is_empty()
                        || !matches!(Instance::resolve_drop_glue(tcx, place_ty).def,
                            InstanceKind::Shim(ty::ShimKind::DropGlue(_, None)))
                    {
                        refuse(&format!("unreviewed conversion drop in {} bb{}: {place_ty:?}",
                            tcx.def_path_str(node.def_id()), idx.index()));
                    }
                    manifest.insert(format!("D\t{id}\t{}\t{place_ty:?}", idx.index()));
                    continue;
                }
                TerminatorKind::Drop { place, target, .. } if width == Some("__floatditf") => {
                    let ty = node.instantiate_mir_and_normalize_erasing_regions(
                        tcx, env, ty::EarlyBinder::bind(tcx, place.ty(body, tcx).ty),
                    );
                    if !place.projection.is_empty() || !pinned_quad_fn_item(tcx, ty, SIGNED_CONV)
                        || !matches!(Instance::resolve_drop_glue(tcx, ty).def,
                        InstanceKind::Shim(ty::ShimKind::DropGlue(_, None)))
                    {
                        refuse(&format!("unreviewed drop of {ty:?} in {}", tcx.def_path_str(node.def_id())));
                    }
                    manifest.insert(format!("D\t{id}\t{}\t{}\t{ty:?}", idx.index(), target.index()));
                    continue;
                }
                TerminatorKind::TailCall { .. } | TerminatorKind::InlineAsm { .. } | TerminatorKind::Drop { .. } =>
                    refuse(&format!("unreviewed terminator in {} bb{}: {:?}",
                        tcx.def_path_str(node.def_id()), idx.index(), block.terminator().kind)),
                _ => continue,
            };
            let sig = node.instantiate_mir_and_normalize_erasing_regions(
                tcx, env, ty::EarlyBinder::bind(tcx, operand.ty(body, tcx)),
            );
            let ty::FnDef(def, args) = *sig.kind() else { refuse("indirect call") };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound direct call"));
            let dest = Instance::try_resolve(tcx, env, def, args).ok().flatten()
                .unwrap_or_else(|| refuse("unresolved direct call"));
            let dest_id = identity(dest);
            if (narrow || trunc_status || minmax || sign) && dest.def.requires_caller_location(tcx) {
                let delivery = if node.def.requires_caller_location(tcx) {
                    "forward existing location".to_string()
                } else {
                    tcx.sess.source_map().span_to_diagnostic_string(block.terminator().source_info.span)
                };
                data.insert(format!("CallerLocation\t{id}\t{}\t{dest_id}\t{delivery}", idx.index()));
            }
            if (narrow || trunc_status || minmax || sign) && matches!(dest.def, InstanceKind::Item(_)) {
                // Match the existing compiler-builtins locality check used by
                // actual call lowering. Reporting a boundary does not prove
                // it is unreachable or that the target trap is emitted.
                let upstream = rustc_codegen_ssa::base::is_call_from_compiler_builtins_to_upstream_monomorphization(tcx, dest);
                let boundary = if upstream { Some("X") } else if !tcx.is_mir_available(dest.def_id()) { Some("B") } else { None };
                if let Some(boundary) = boundary {
                    manifest.insert(format!("{boundary}\t{id}\t{}\t{dest_id}\t{}\t{}",
                        idx.index(), tcx.def_path_str(dest.def_id()), shape(dest)));
                    continue;
                }
            }
            match dest.def {
                // The ordinary compiler-builtins backend already terminates this
                // unavailable, non-returning upstream panic locally. It is not a
                // native call or an emitted definition.
                InstanceKind::Item(_) if (fix || si)
                    && tcx.def_path_str(dest.def_id()) == "core::num::imp::int_log10::panic_for_nonpositive_argument"
                    && dest.args.is_empty()
                    && cx.fn_abi_of_instance(dest, ty::List::empty()).ret.layout.ty.is_never()
                    && rustc_codegen_ssa::base::is_call_from_compiler_builtins_to_upstream_monomorphization(tcx, dest) => {
                    manifest.insert(format!("T\t{id}\t{}\t{dest_id}\t{}", idx.index(), shape(dest)));
                }
                // The compiler's own builtins locality policy distinguishes
                // skipped upstream monomorphizations from imported bodies.
                // Inventory the resolved ABI, but never query unavailable MIR
                // or silently admit this boundary to a future native link.
                InstanceKind::Item(_) if (divide || wide_shift || powi)
                    && rustc_codegen_ssa::base::is_call_from_compiler_builtins_to_upstream_monomorphization(tcx, dest) => {
                    manifest.insert(format!("X\t{id}\t{}\t{dest_id}\t{}\t{}",
                        idx.index(), tcx.def_path_str(dest.def_id()), shape(dest)));
                }
                InstanceKind::Item(_) if !tcx.is_foreign_item(dest.def_id())
                    && tcx.is_mir_available(dest.def_id())
                    && (dest.def_id().is_local() || tcx.crate_name(dest.def_id().krate).as_str() == "core") => {
                    if seen.insert(dest) { nodes.push(dest); }
                    manifest.insert(format!("E	{id}	{}	{dest_id}", idx.index()));
                }
                _ if is_pinned_conv_fn_item_shim(dest) => {
                    if seen.insert(dest) { nodes.push(dest); }
                    manifest.insert(format!("E\t{id}\t{}\t{dest_id}", idx.index()));
                }
                InstanceKind::Intrinsic(_) => {
                    manifest.insert(format!("I	{id}	{}	{dest_id}	{}", idx.index(), tcx.item_name(dest.def_id())));
                }
                _ if matches!(width, Some("__floatditf" | "__floatunditf")) => refuse(&format!(
                    "unreviewed signed/unsigned integer widening call {} block {} -> {}: {:?}; ABI {}",
                    tcx.def_path_str(node.def_id()), idx.index(), tcx.def_path_str(dest.def_id()), dest.def, shape(dest),
                )),
                _ => refuse(&format!("foreign target or unreviewed instance kind in {} bb{}: {}; {:?}",
                    tcx.def_path_str(node.def_id()), idx.index(), tcx.def_path_str(dest.def_id()), dest.def)),
            }
        }
    }
    if stage_cmp {
        if !cmp || emit || !manifest.iter().map(String::as_str)
            .eq(include_str!("quad_cmp_typed_closure.txt").lines())
        {
            refuse("staged comparator differs from the exact typed FnAbi/call-edge manifest");
        }
        return nodes;
    }
    if sign {
        if manifest.iter().any(|row| row.starts_with("F\t")) {
            refuse("unexpected primitive floating operation in sign closure");
        }
        if emit {
            use std::io::Write;
            let tree = sess.opts.sysroot.path().join("lib/rustlib/src/rust/library");
            for (name, digest) in [
                ("compiler-builtins/libm/src/math/fabs.rs", "a8fb277d95a05d8421eb0011339e91acca9c9408615cc55bceb4995a45f80e07"),
                ("compiler-builtins/libm/src/math/copysign.rs", "178f8a239b5792008a2728f5b3b075bcda0002a7fdb5613a5fc4b55e51dbc7f8"),
                ("compiler-builtins/libm/src/math/generic/fabs.rs", "5fcb57c84f13659c68a94d0ac59eaf527c1e2eab65ebbbea644e23dd26bebaeb"),
                ("compiler-builtins/libm/src/math/generic/copysign.rs", "cd4951f25d27af4f2a034921c959635d6e04029d30f415e8626406cfa0605032"),
                ("compiler-builtins/libm/src/math/support/float_traits.rs", "c0b39d9ebeb2fbe65b211eb3f344cf63fd36b57649e40eae57ec9e43a293378e"),
                ("core/src/num/f128.rs", "85cd3581b266021b8d497aa9681707c74144af4b4b8b4e06446996ef12adfdb5"),
            ] {
                let source = std::fs::read(tree.join(name)).unwrap_or_else(|_| refuse("missing pinned sign source"));
                if blake3::hash(&source).to_hex().as_str() != digest { refuse("changed pinned sign source"); }
            }
            if !manifest.iter().map(String::as_str).eq(include_str!("quad_sign_typed.txt").lines())
                || !data.iter().map(String::as_str).eq(include_str!("quad_sign_ctfe.txt").lines())
            { refuse("typed sign closure or constants differ from exact review"); }
            let bytes = crate::driver::emit_pinned_quad_probe(tcx, &nodes, 2)
                .unwrap_or_else(|e| refuse(&e.to_string()));
            let out = sess.io.output_dir.as_ref().unwrap_or_else(|| refuse("explicit scratch output required"))
                .join("forge-quad-sign-probe.o");
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(out)
                .unwrap_or_else(|e| refuse(&format!("scratch output not created: {e}")));
            file.write_all(&bytes).unwrap_or_else(|e| refuse(&format!("scratch output write failed: {e}")));
            tcx.dcx().fatal("quad sign emitted an isolated object; no archive or guest link");
        }
        for row in &dump { eprintln!("QSG_ITEM\t{row}"); }
        for row in &manifest { eprintln!("QSG_ROW\t{row}"); }
        for row in &data { eprintln!("QSG_DATA\t{row}"); }
        tcx.dcx().fatal("quad sign inventory only; no artifact emitted");
    }
    if minmax {
        if emit {
            use std::io::Write;
            let tree = sess.opts.sysroot.path().join("lib/rustlib/src/rust/library");
            for (name, digest) in [
                ("compiler-builtins/libm/src/math/fmin_fmax.rs", "f1a475b9691a76f9ea8654d69d971a60f3cb807cdedb14f834db53ebde4d8199"),
                ("compiler-builtins/libm/src/math/generic/fmin.rs", "1162ed5ae261e00dcac9bdb9a15d891135e262153bfe7f608022f04a931b861e"),
                ("compiler-builtins/libm/src/math/generic/fmax.rs", "437fb1ff7ecf9732d01f310733dbc334d257bd1ce0e58e4bbd2e643ec5ac4377"),
                ("compiler-builtins/libm/src/math/support/float_traits.rs", "c0b39d9ebeb2fbe65b211eb3f344cf63fd36b57649e40eae57ec9e43a293378e"),
                ("core/src/num/f128.rs", "85cd3581b266021b8d497aa9681707c74144af4b4b8b4e06446996ef12adfdb5"),
                ("core/src/cmp.rs", "83904c2ba33241f373aa8c191f7e9c8f17240a5f849ec7d679a5493ecb009d49"),
                ("core/src/ops/arith.rs", "b80434e9b740dac2e10adadebaa7b39b882dc79a42a8b8b4c5b26932c4f43aa0"),
            ] {
                let bytes = std::fs::read(tree.join(name)).unwrap_or_else(|_| refuse("missing pinned min/max source"));
                if blake3::hash(&bytes).to_hex().as_str() != digest { refuse("changed pinned min/max source"); }
            }
            if !manifest.iter().map(String::as_str).eq(include_str!("quad_minmax_typed.txt").lines())
                || !data.iter().map(String::as_str).eq(include_str!("quad_minmax_ctfe.txt").lines())
            { refuse("typed min/max closure or constants differ from exact review"); }
            let bytes = crate::driver::emit_pinned_quad_probe(tcx, &nodes, 2)
                .unwrap_or_else(|e| refuse(&e.to_string()));
            let out = sess.io.output_dir.as_ref().unwrap_or_else(|| refuse("explicit scratch output required"))
                .join("forge-quad-minmax-probe.o");
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(out)
                .unwrap_or_else(|e| refuse(&format!("scratch output not created: {e}")));
            file.write_all(&bytes).unwrap_or_else(|e| refuse(&format!("scratch output write failed: {e}")));
            tcx.dcx().fatal("quad min/max emitted an isolated object; no archive or guest link");
        }
        for row in &dump { eprintln!("QMM_ITEM\t{row}"); }
        for row in &manifest { eprintln!("QMM_ROW\t{row}"); }
        for row in &data { eprintln!("QMM_DATA\t{row}"); }
        tcx.dcx().fatal("quad min/max inventory only; no artifact emitted");
    }
    if trunc_status {
        let status = checked_trunc.unwrap_or_else(|| refuse("missing exact typed trunc_status instance"));
        if emit {
            use std::io::Write;
            let tree = sess.opts.sysroot.path().join("lib/rustlib/src/rust/library/compiler-builtins/libm/src/math");
            let (hash, mut sources, typed, ctfe, object) = match root_symbol {
                "ceilf128" => (
                    683524138755185802,
                    [
                        ("ceil.rs", "4ac76b9127d42fc97a3a93ce4b1bc64f78aadd31e0781e622873ed057648e5b4"),
                        ("generic/ceil.rs", "432444d1d38a1875a5b1e1b50d10fdfdb6750b3bd1ec4cc769acb414eb9d19aa"),
                    ],
                    include_str!("quad_ceil_status_typed.txt"), include_str!("quad_ceil_status_ctfe.txt"),
                    "forge-quad-ceil-status-probe.o",
                ),
                "floorf128" => (
                    5241780792256337040,
                    [
                        ("floor.rs", "99f4314417541932fba2887797fa5d8a6e82138723df45cffba511f5e2d4ace4"),
                        ("generic/floor.rs", "53c58f8273006232d4784570a8d91363b86002a8a39b00b501e56b96b2a9c79d"),
                    ],
                    include_str!("quad_floor_status_typed.txt"), include_str!("quad_floor_status_ctfe.txt"),
                    "forge-quad-floor-status-probe.o",
                ),
                "truncf128" => (
                    12325587896976349799,
                    [
                        ("trunc.rs", "4c9598e1e1caa0567ef3482aaaf6d0d6c197768ab52198c70ad22ec633571e87"),
                        ("generic/trunc.rs", "61f74ea313f454ce7e4dd03f233993b54738203f117c2680fa044bdd5ef82e27"),
                    ],
                    include_str!("quad_trunc_status_typed.txt"), include_str!("quad_trunc_status_ctfe.txt"),
                    "forge-quad-trunc-status-probe.o",
                ),
                _ => unreachable!(),
            };
            if root_symbol != "truncf128" {
                let core_f128 = sess.opts.sysroot.path().join("lib/rustlib/src/rust/library/core/src/num/f128.rs");
                let bytes = std::fs::read(core_f128).unwrap_or_else(|_| refuse("missing pinned source of sign caller location"));
                if blake3::hash(&bytes).to_hex().as_str() != "85cd3581b266021b8d497aa9681707c74144af4b4b8b4e06446996ef12adfdb5" {
                    refuse("changed pinned source of sign caller location");
                }
            }
            sources.sort_unstable();
            for (name, digest) in sources.into_iter().chain([
                ("support/env.rs", "e0e763d9466c0afb63f57893218ed103c0289ff25045bce694dcdb47ff431182"),
            ]) {
                let bytes = std::fs::read(tree.join(name)).unwrap_or_else(|_| refuse("missing pinned rounding status source"));
                if blake3::hash(&bytes).to_hex().as_str() != digest { refuse("changed pinned rounding status source"); }
            }
            if quad_instance_hash(tcx, status) != (1822944698280730987, hash)
                || !manifest.iter().map(String::as_str).eq(typed.lines())
                || !data.iter().map(String::as_str).eq(ctfe.lines())
            {
                refuse("typed trunc status closure or constants differ from exact review");
            }
            let index = nodes.iter().position(|&n| n == status).expect("recorded status node");
            nodes.swap(1, index);
            let bytes = crate::driver::emit_pinned_quad_probe(tcx, &nodes, 2)
                .unwrap_or_else(|e| refuse(&e.to_string()));
            let out = sess.io.output_dir.as_ref().unwrap_or_else(|| refuse("explicit scratch output required"))
                .join(object);
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(out)
                .unwrap_or_else(|e| refuse(&format!("scratch output not created: {e}")));
            file.write_all(&bytes).unwrap_or_else(|e| refuse(&format!("scratch output write failed: {e}")));
            let op = status_name.unwrap().strip_suffix("_status").unwrap();
            tcx.dcx().fatal(format!("quad {op} status emitted an isolated object; no archive or guest link"));
        }
        for row in &dump { eprintln!("QTS_ITEM	{row}"); }
        for row in &manifest { eprintln!("QTS_ROW	{row}"); }
        for row in &data { eprintln!("QTS_DATA	{row}"); }
        tcx.dcx().fatal(format!("quad {} status inventory only; no artifact emitted", match root_symbol {
            "ceilf128" => "ceil", "floorf128" => "floor", _ => "trunc",
        }));
    }
    if (emit || wide_shift || divide_emit || powi_emit) && !narrow {
        let (manifest_text, object) = if wide_shift {
            (include_str!("wide_shift_typed_closure.txt"), "forge-wide-shift-probe.o")
        } else if divide_emit {
            (include_str!("quad_div_typed_closure.txt"), "forge-quad-div-probe.o")
        } else if powi_emit {
            (include_str!("quad_powi_typed_closure.txt"), "forge-quad-powi-probe.o")
        } else if si {
            (include_str!("quad_si_typed_closure.txt"), "forge-quad-si-probe.o")
        } else if floatti {
            (include_str!("quad_floatti_typed_closure.txt"), "forge-quad-floatti-probe.o")
        } else if fixti {
            (include_str!("quad_fixti_typed_closure.txt"), "forge-quad-fixti-probe.o")
        } else if fix {
            (include_str!("quad_fix_typed_closure.txt"), "forge-quad-fix-probe.o")
        } else if cmp {
            (include_str!("quad_cmp_typed_closure.txt"), "forge-quad-cmp-probe.o")
        } else if multiply {
            (include_str!("quad_mul_typed_closure.txt"), "forge-quad-mul-probe.o")
        } else if subtract {
            (include_str!("quad_add_typed_closure.txt"), "forge-quad-sub-probe.o")
        } else {
            (include_str!("quad_add_typed_closure.txt"), "forge-quad-add-probe.o")
        };
        let mut expected: std::collections::BTreeSet<_> = manifest_text.lines().collect();
        if subtract { expected.extend(include_str!("quad_sub_typed_delta.txt").lines()); }
        let current: std::collections::BTreeSet<_> = manifest.iter().map(String::as_str).collect();
        if current != expected {
            for row in current.difference(&expected) { eprintln!("QAC_NEW\t{row}"); }
            for row in expected.difference(&current) { eprintln!("QAC_MISSING\t{row}"); }
            refuse("typed closure differs from exact reviewed manifest");
        }
        let bytes = crate::driver::emit_pinned_quad_probe(tcx, &nodes, root_symbols.len())
            .unwrap_or_else(|e| refuse(&e.to_string()));
        let out = sess.io.output_dir.as_ref().unwrap_or_else(|| refuse("explicit scratch output directory required"))
            .join(object);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&out)
            .unwrap_or_else(|e| refuse(&format!("scratch output not created: {e}")));
        use std::io::Write;
        file.write_all(&bytes).unwrap_or_else(|e| refuse(&format!("scratch output write failed: {e}")));
        if wide_shift {
            tcx.dcx().fatal("wide shift emitted an isolated integer-only scratch object; no archive or guest link");
        }
        if divide_emit {
            tcx.dcx().fatal("quad div closure emitted an isolated scratch object; no archive or guest link");
        }
        let label = if powi_emit { "quad powi" } else if si { "quad si" } else if floatti { "quad floatti" } else if fixti { "quad fixti" } else if fix { "quad fix" } else if cmp { "quad cmp" } else if multiply { "quad mul" } else { "quad add" };
        if subtract {
            tcx.dcx().fatal("quad sub closure emitted an isolated two-root scratch object; no archive or guest link");
        }
        tcx.dcx().fatal(format!("{label} closure emitted an isolated scratch object; no archive or guest link"));
    }
    if narrow && (crate::pinned_quad_narrow_object() || crate::pinned_quad_width_object()) {
        let (graph_digest, data_digest) = match (width, crate::pinned_quad_narrow_object(), crate::pinned_quad_width_object()) {
            (None, true, false) => (
                "9f990ad4db4d39196dda4edd669cbfa2d4c72f8df8ffca0bcd6c4a978b5e85e4",
                "ccdedebf2238f657316265afc7417ceb90fe3416fdc1fda3baf5a634220c812c",
            ),
            (Some("__floatditf"), false, true) => ("23e9e97c734e0029068380d293851888577b087b6f1021d5db3a0e02e4b9b8fe", "20e0fbc3d1af2ca8b4b561a163ee5bc2b41215168cc22aadf1fe689b213a48a6"),
            (Some("__floatunditf"), false, true) => ("f20fdf8ebc5d278e1ba94159b7210ea04c48bd4d1660390ac7f3ecfc080b484b", "5ec5e7217d5c0205021ac8b1aa457964479830f4fe8f9665ea4744f425940bc4"),
            (Some("__extenddftf2"), false, true) => ("808a67f4dc1f38c3d89208c657f7e8c65303622dbb5687ea53441fe2abfe78a5", "b492ea28c725458ec070dc7f9c776430564759d5e67b6d58eb9c7004372acd9c"),
            (Some("__extendsftf2"), false, true) => ("cd98591bceeaa75f645ca5b0c89d64db76906f38015c9280dbc89f3139b0338d", "57997ded214736e3fd6060f324fd7bbe4a6524541cf21503970d62e0f7a1136a"),
            (Some("__trunctfsf2"), false, true) => ("d24390428a65cd6468549e644abf9d8b9f39011b651799864050fc02b76f744a", "f485a2e1a2f3386cc99b01aa60fe2471d5b4ede711ed6ab22f90168afcab75b0"),
            (Some("__extendhftf2"), false, true) => ("ce63471e38e50d008497dce4900cdb44107fd46d912c74aaf8cc7f350e8da2b2", "6c87f34ff79154b9d2b2475b2c7ef828f5056e480fe62c7123418a02a7dce50a"),
            (Some("__trunctfhf2"), false, true) => ("038cda07c90a0d76eb9e145bed78015e5058e9318726fa5435a99647d62a2e49", "b659beb5ad36e1eba593d9afac7c709e547bfdc06b5bfb6130fd29357f492a74"),
            _ => refuse("no sealed native manifest for selected width root"),
        };
        // Each normalized record (unprefixed TSV) plus one newline, ordered
        // by the exact pinned diagnostic. Hash commits to complete typed graph
        // and data without embedding the 230 human-readable rows.
        let digest = |rows: &std::collections::BTreeSet<String>| {
            let mut h = blake3::Hasher::new();
            for row in rows { h.update(row.as_bytes()); h.update(b"\n"); }
            h.finalize().to_hex()
        };
        if digest(&manifest).as_str() != graph_digest || digest(&data).as_str() != data_digest
        {
            refuse("typed narrow graph or data differs from reviewed manifest");
        }
        let bytes = crate::driver::emit_pinned_quad_probe(tcx, &nodes, 1)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        let out = sess.io.output_dir.as_ref().unwrap_or_else(|| refuse("explicit scratch output directory required"))
            .join(if width.is_some() { "forge-quad-width-probe.o" } else { "forge-quad-narrow-probe.o" });
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&out)
            .unwrap_or_else(|e| refuse(&format!("scratch output not created: {e}")));
        use std::io::Write;
        file.write_all(&bytes).unwrap_or_else(|e| refuse(&format!("scratch output write failed: {e}")));
        tcx.dcx().fatal(if width.is_some() {
            "quad width closure emitted an isolated scratch object; no archive or guest link"
        } else {
            "quad narrow closure emitted an isolated scratch object; no archive or guest link"
        });
    }
    if narrow {
        for row in &dump { eprintln!("QNC_ITEM\t{row}"); }
        for row in &manifest { eprintln!("QNC_ROW\t{row}"); }
        for row in &data { eprintln!("QNC_DATA\t{row}"); }
        tcx.dcx().fatal("quad narrowing inventory only; no artifact emitted");
    }
    for row in &dump { eprintln!("QAC_ITEM	{row}"); }
    for row in &manifest { eprintln!("QAC_ROW	{row}"); }
    let label = if powi { "quad powi" } else if si { "quad si" } else if floatti { "quad floatti" } else if fixti { "quad fixti" } else if fix { "quad fix" } else if cmp { "quad cmp" } else if root_symbol == "__addtf3" { "quad add" } else { "quad mul" };
    tcx.dcx().fatal(format!("{label} closure inventory only; no artifact emitted"));
}

/// Match only the local, nongeneric concrete function item sealed for this root.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn pinned_quad_fn_item<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, expected_symbol: &str) -> bool {
    let ty::FnDef(def, args) = *ty.kind() else { return false; };
    let Some(args) = args.no_bound_vars() else { return false; };
    def.is_local() && args.is_empty()
        && crate::instance_symbol_name(tcx, Instance::new_raw(def, args)) == expected_symbol
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn pinned_quad_fn_item_shim<'tcx>(
    tcx: TyCtxt<'tcx>, ins: Instance<'tcx>, expected_symbol: &str,
) -> bool {
    let InstanceKind::Shim(ty::ShimKind::FnPtr(method, receiver)) = ins.def else { return false; };
    tcx.item_name(method).as_str() == "call"
        && tcx.fn_trait_kind_from_def_id(tcx.parent(method)) == Some(ty::ClosureKind::Fn)
        && pinned_quad_fn_item(tcx, receiver, expected_symbol)
}

/// Request-by-request CTFE data readout for executable MIR operands. This
/// reports typed references and raw values; LLVM-created caller-location
/// argument lowering and final object relocation review remain separate.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn inventory_quad_narrow_constants<'tcx>(
    tcx: TyCtxt<'tcx>,
    node: Instance<'tcx>,
    body: &mir::Body<'tcx>,
    owner: &str,
    rows: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    use mir::interpret::{AllocId, GlobalAlloc, Scalar};
    use mir::visit::Visitor;
    use mir::{ConstOperand, ConstValue, Location};

    struct Readout<'a, 'tcx> {
        tcx: TyCtxt<'tcx>,
        node: Instance<'tcx>,
        owner: &'a str,
        rows: &'a mut std::collections::BTreeSet<String>,
        errors: Vec<String>,
    }
    fn memory<'tcx>(tcx: TyCtxt<'tcx>, id: AllocId, depth: u32) -> Result<String, String> {
        if depth > 5 { return Err("nested allocation exceeds readout bound".to_string()); }
        Ok(match tcx.global_alloc(id) {
            GlobalAlloc::Memory(mem) => {
                let alloc = mem.inner();
                if alloc.len() > 1024 { return Err("allocation exceeds readout bound".to_string()); }
                let bytes = alloc.inspect_with_uninit_and_ptr_outside_interpreter(0..alloc.len());
                let init = alloc.init_mask().range_as_init_chunks(
                    mir::interpret::alloc_range(rustc_abi::Size::ZERO, alloc.size())
                ).map(|chunk| match chunk {
                    mir::interpret::InitChunk::Init(r) => format!("I:{}:{}", r.start.bytes(), r.end.bytes()),
                    mir::interpret::InitChunk::Uninit(r) => format!("U:{}:{}", r.start.bytes(), r.end.bytes()),
                }).collect::<Vec<_>>().join(",");
                let mut relocs = Vec::new();
                for &(offset, prov) in alloc.provenance().ptrs().iter() {
                    relocs.push(format!("{}:{}", offset.bytes(), memory(tcx, prov.alloc_id(), depth + 1)?));
                }
                format!("Memory/{}/{}/{:?}/{init}/{bytes:02x?}/{}", alloc.size().bytes(),
                    alloc.align.bytes(), alloc.mutability, relocs.join(";"))
            }
            GlobalAlloc::Function { instance } => {
                let (krate, item) = quad_instance_hash(tcx, instance);
                format!("Function/{krate}/{item}/{:?}", instance.args)
            }
            GlobalAlloc::Static(def) => format!("Static/{:?}", tcx.def_path_hash(def)),
            GlobalAlloc::VTable(..) | GlobalAlloc::TypeId { .. } => return Err("non-data allocation in readout".to_string()),
        })
    }
    impl<'tcx> Visitor<'tcx> for Readout<'_, 'tcx> {
        fn visit_const_operand(&mut self, op: &ConstOperand<'tcx>, loc: Location) {
            let env = ty::TypingEnv::fully_monomorphized();
            let c = self.node.instantiate_mir_and_normalize_erasing_regions(
                self.tcx, env, ty::EarlyBinder::bind(self.tcx, op.const_),
            );
            // Direct calls are already captured by the typed edge inventory.
            if matches!(c.ty().kind(), ty::FnDef(..)) { return; }
            let flavor = match c.eval(self.tcx, env, op.span) {
                Ok(ConstValue::Scalar(Scalar::Int(raw))) => Ok(format!("Bits/{:x}/{}", raw.to_bits(raw.size()), raw.size().bytes())),
                Ok(ConstValue::Scalar(Scalar::Ptr(ptr, _))) => {
                    let (p, offset) = ptr.prov_and_relative_offset();
                    memory(self.tcx, p.alloc_id(), 0).map(|v| format!("Ptr/{}/{v}", offset.bytes()))
                }
                Ok(ConstValue::ZeroSized) => return,
                Ok(ConstValue::Slice { alloc_id, meta }) => {
                    memory(self.tcx, alloc_id, 0).map(|v| format!("Slice/{meta}/{v}"))
                }
                Ok(ConstValue::Indirect { alloc_id, offset }) => {
                    memory(self.tcx, alloc_id, 0).map(|v| format!("Indirect/{}/{v}", offset.bytes()))
                }
                Err(_) => Err("constant evaluation failed".to_string()),
            };
            match flavor {
                Ok(v) => { self.rows.insert(format!("{}\t{}:{}\t{:?}\t{v}",
                    self.owner, loc.block.index(), loc.statement_index, c.ty())); }
                Err(e) => self.errors.push(e),
            }
        }
    }
    let mut out = Readout { tcx, node, owner, rows, errors: Vec::new() };
    for (idx, block) in body.basic_blocks.iter_enumerated() {
        out.visit_basic_block_data(idx, block);
    }
    if out.errors.is_empty() { Ok(()) } else { Err(out.errors.join("; ")) }
}

/// Diagnostic-only observation of the three original division entrypoints.
/// Deliberately stops before IR preparation, native emission, or admission.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) const DIV_BIT_SITES: [usize; 13] = [11, 12, 38, 42, 47, 49, 52, 57, 58, 62, 155, 165, 208];

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn audit_pinned_quad_div_owners<'tcx>(tcx: TyCtxt<'tcx>) -> ! {
    let _ = original_div_routes(tcx, false);
    unreachable!("standalone Div audit is terminal");
}

/// Select only the three original owners, after the existing source, typed
/// call and bit-route checks, for the no-output whole-archive diagnostic.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
pub(crate) fn original_div_routes<'tcx>(
    tcx: TyCtxt<'tcx>, whole_frontier: bool,
) -> [Instance<'tcx>; 3] {
    use rustc_abi::CanonAbi;
    use rustc_attr_ir::Linkage as RustLinkage;
    use rustc_middle::mono::MonoItem;
    use rustc_target::callconv::{ArgAbi, PassMode};

    const IDS: [u64; 3] = [2978375878768944623, 1240360084284758336, 12569793887556023740];
    const CRATE_ID: u64 = 1822944698280730987;
    let refuse = |reason: &str| -> ! { tcx.dcx().fatal(format!("QDI_REFUSED: {reason}")) };
    if tcx.sess.panic_strategy().unwinds() {
        refuse("expected panic abort");
    }
    let tree = tcx.sess.opts.sysroot.path().join("lib/rustlib/src/rust/library/compiler-builtins");
    for (path, digest) in [
        ("compiler-builtins/src/float/div.rs", "70a5e69ade451ed41265b7147bbe8353933e3971a2463e6b409a1e3311a11226"),
        ("libm/src/math/support/big.rs", "9803eacacd8cbfea11403a94d9b72f836a9b92ba74f820bd0ac1cc69f3f3f220"),
    ] {
        let data = std::fs::read(tree.join(path)).unwrap_or_else(|_| refuse("missing division source"));
        if blake3::hash(&data).to_hex().as_str() != digest {
            refuse("changed division source");
        }
    }

    let cx = FullyMonomorphizedLayoutCx(tcx);
    let mut picked = [None; 3];
    let codegen_units = tcx.collect_and_partition_mono_items(()).codegen_units;
    if codegen_units.len() != 16 {
        refuse("expected 16 original CGUs");
    }
    for cgu in codegen_units {
        for (item, data) in cgu.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(instance) = item else { continue };
            let (krate, item) = quad_instance_hash(tcx, instance);
            if krate != CRATE_ID { continue; }
            let Some(i) = IDS.iter().position(|&id| id == item) else { continue };
            if i == 2 && (instance.args.len() != 1 || instance.args.type_at(0) != tcx.types.f128) {
                continue;
            }
            if !instance.def_id().is_local()
                || !matches!(instance.def, InstanceKind::Item(_))
                || (i != 2 && !instance.args.is_empty())
                || picked[i].replace(instance).is_some()
            {
                refuse("non-local, malformed, or duplicate exact Div owner");
            }
            let abi = cx.fn_abi_of_instance(instance, ty::List::empty());
            let quad = |arg: &ArgAbi<'tcx, Ty<'tcx>>| {
                arg.layout.ty == tcx.types.f128
                    && arg.layout.size.bytes() == 16
                    && arg.layout.align.bytes() == 16
                    && matches!(arg.mode, PassMode::Direct(_))
            };
            let conv = if i == 2 { CanonAbi::Rust } else { CanonAbi::C };
            if abi.conv != conv || abi.c_variadic || abi.can_unwind
                || abi.args.len() != 2 || !abi.args.iter().all(quad) || !quad(&abi.ret)
            {
                refuse("changed Div callable FnAbi");
            }
            let symbol = crate::instance_symbol_name(tcx, instance);
            if (i == 0 && (symbol != "__divtf3" || data.linkage != RustLinkage::WeakAny))
                || (i == 2 && (cgu.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.14"
                    || data.linkage != RustLinkage::Internal))
            {
                refuse("changed Div public symbol, linkage, or worker owner");
            }
            eprintln!(
                "QDI_OWNER\t{i}\t{item}\t{}\t{:?}\t{:?}\t{symbol}\t{}\t{:?}\t{:?}\t{:?}\t{:?}",
                cgu.name(), data.linkage, data.visibility, tcx.def_path_str(instance.def_id()),
                instance.args, abi.conv, abi.args.iter().map(|arg| &arg.mode).collect::<Vec<_>>(),
                abi.ret.mode,
            );
        }
    }
    let [Some(root), Some(wrapper), Some(worker)] = picked else { refuse("incomplete Div owners") };
    let env = ty::TypingEnv::fully_monomorphized();
    for (source, expected) in [(root, wrapper), (wrapper, worker)] {
        let body = tcx.instance_mir(source.def);
        let mut calls = 0;
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            let operand = match &block.terminator().kind {
                TerminatorKind::Call { func, .. } | TerminatorKind::TailCall { func, .. } => func,
                _ => continue,
            };
            let callee_ty = source.instantiate_mir_and_normalize_erasing_regions(
                tcx, env, ty::EarlyBinder::bind(tcx, operand.ty(body, tcx)),
            );
            let ty::FnDef(def, args) = *callee_ty.kind() else { refuse("indirect Div root/wrapper call") };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound Div call"));
            let callee = Instance::try_resolve(tcx, env, def, args)
                .ok().flatten().unwrap_or_else(|| refuse("unresolved Div root/wrapper call"));
            if callee != expected || bb.index() != 0 {
                refuse("changed Div root/wrapper outgoing call");
            }
            calls += 1;
            eprintln!("QDI_EDGE\t{:?}\t{}\t{:?}",
                quad_instance_hash(tcx, source), bb.index(), quad_instance_hash(tcx, callee));
        }
        if calls != 1 { refuse("expected exactly one call per Div root/wrapper"); }
    }

    if whole_frontier || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_SHARED") {
        const NORMALIZE: u64 = 9013045866712686718;
        const WIDEN: u64 = 2957655858914811364;
        const NEXT: u64 = 15718106778624177603;
        const SHIFT: u64 = 12108566505596146610;
        let manifest = include_str!("quad_div_typed_closure.txt");
        let slot = |a: &ArgAbi<'tcx, Ty<'tcx>>| {
            format!("{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes())
        };
        let resolve = |source: Instance<'tcx>, site: usize, id: u64| {
            let body = tcx.instance_mir(source.def);
            let (_, block) = body.basic_blocks.iter_enumerated().find(|(bb, _)| bb.index() == site)
                .unwrap_or_else(|| refuse("missing shared Div call block"));
            let TerminatorKind::Call { func, .. } = &block.terminator().kind else {
                refuse("shared Div block is not an ordinary call")
            };
            let target = source.instantiate_mir_and_normalize_erasing_regions(
                tcx, env, ty::EarlyBinder::bind(tcx, func.ty(body, tcx)),
            );
            let ty::FnDef(def, args) = *target.kind() else { refuse("indirect shared Div call") };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound shared Div call"));
            let callee = Instance::try_resolve(tcx, env, def, args).ok().flatten()
                .unwrap_or_else(|| refuse("unresolved shared Div call"));
            if quad_instance_hash(tcx, callee) != (CRATE_ID, id)
                || !matches!(callee.def, InstanceKind::Item(_))
                || if id == NEXT { callee.args.len() != 1 || callee.args.type_at(0) != tcx.types.u128 }
                   else { !callee.args.is_empty() }
            { refuse("changed shared Div typed callee"); }
            let abi = cx.fn_abi_of_instance(callee, ty::List::empty());
            let norm_args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(callee.args));
            let line = format!("N\t{CRATE_ID}:{id}:{:?}:{norm_args:?}\t{:?}/{}/{}\t{}\t{}",
                std::mem::discriminant(&callee.def), abi.conv, abi.c_variadic, abi.can_unwind,
                abi.args.iter().map(slot).collect::<Vec<_>>().join(";"), slot(&abi.ret));
            if !manifest.lines().any(|prior| prior == line) { refuse("changed shared Div FnAbi/layout"); }
            eprintln!("QDI_SHARED_EDGE\t{}\t{site}\t{id}", quad_instance_hash(tcx, source).1);
            eprintln!("QDI_SHARED_ABI\t{line}");
            callee
        };
        let normalize = resolve(worker, 65, NORMALIZE);
        if normalize != resolve(worker, 70, NORMALIZE) { refuse("split normalize Instance"); }
        let widen = resolve(worker, 136, WIDEN);
        let next = resolve(worker, 128, NEXT);
        if widen != resolve(next, 0, WIDEN) || widen != resolve(next, 3, WIDEN) {
            refuse("split widen Instance");
        }
        let shift = resolve(next, 5, SHIFT);
        for callee in [normalize, widen, next, shift] {
            let id = quad_instance_hash(tcx, callee).1;
            let mut owners = 0;
            for cgu in codegen_units {
                for (item, data) in cgu.items_in_deterministic_order(tcx) {
                    if item != MonoItem::Fn(callee) { continue }
                    owners += 1;
                    eprintln!("QDI_SHARED_OWNER\t{id}\t{}\t{:?}\t{:?}\t{}", cgu.name(),
                        data.linkage, data.visibility, crate::instance_symbol_name(tcx, callee));
                }
            }
            // No owner found does not prove that any call was inlined.
            eprintln!("QDI_SHARED_OWNER_COUNT\t{id}\t{owners}");
        }
        if whole_frontier || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_BITS") {
            let callee_at = |source: Instance<'tcx>, site: usize| {
                let body = tcx.instance_mir(source.def);
                let (_, block) = body.basic_blocks.iter_enumerated().find(|(bb, _)| bb.index() == site)
                    .unwrap_or_else(|| refuse("missing Div bit call block"));
                let TerminatorKind::Call { func, args, destination, target: Some(_), .. } =
                    &block.terminator().kind else { refuse("unexpected Div bit call form") };
                if !destination.projection.is_empty()
                    || !matches!(&**args, [a] if matches!(a.node, Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty()))
                { refuse("non-local Div bit transfer"); }
                let ty = source.instantiate_mir_and_normalize_erasing_regions(
                    tcx, env, ty::EarlyBinder::bind(tcx, func.ty(body, tcx)),
                );
                let ty::FnDef(def, args) = *ty.kind() else { refuse("indirect Div bit call") };
                Instance::try_resolve(tcx, env, def, args.no_bound_vars().unwrap_or_else(|| refuse("bound Div bit call")))
                    .ok().flatten().unwrap_or_else(|| refuse("unresolved Div bit call"))
            };
            for (sites, wrapper_id, core_id, from, to) in [
                (&DIV_BIT_SITES[..2], 16999325499369699601, 18445420168947002041, tcx.types.f128, tcx.types.u128),
                (&DIV_BIT_SITES[2..], 17590633265264641392, 18169631924350735896, tcx.types.u128, tcx.types.f128),
            ] {
                let wrapper = callee_at(worker, sites[0]);
                let core = callee_at(wrapper, 0);
                if quad_instance_hash(tcx, wrapper) != (CRATE_ID, wrapper_id)
                    || quad_instance_hash(tcx, core) != (487512371845802820, core_id)
                    || [wrapper, core].iter().any(|i| !i.args.is_empty() || !matches!(i.def, InstanceKind::Item(_)))
                { refuse("wrong Div bit wrapper or primitive"); }
                let w = tcx.instance_mir(wrapper.def);
                let c = tcx.instance_mir(core.def);
                let is_local = |p: &Place<'tcx>, local| p.local.index() == local && p.projection.is_empty();
                let returns = |block: &BasicBlockData<'tcx>| matches!(block.terminator().kind, TerminatorKind::Return);
                let w_blocks: Vec<_> = w.basic_blocks.iter().collect();
                let c_blocks: Vec<_> = c.basic_blocks.iter().collect();
                let [entry, end] = w_blocks.as_slice() else { refuse("changed Div bit wrapper blocks") };
                let [prim] = c_blocks.as_slice() else { refuse("changed Div bit primitive blocks") };
                if w.arg_count != 1 || c.arg_count != 1 || w.local_decls.len() != 2 || c.local_decls.len() != 2
                    || [&w.local_decls, &c.local_decls].iter().any(|decls| {
                        decls[RETURN_PLACE].ty != to || decls[Local::from_usize(1)].ty != from
                    })
                    || !entry.statements.is_empty() || !end.statements.is_empty() || !returns(end) || !returns(prim)
                    || !matches!(&entry.terminator().kind, TerminatorKind::Call {
                        args, destination, target: Some(target), unwind: UnwindAction::Unreachable, ..
                    } if target.index() == 1 && is_local(destination, 0)
                        && matches!(&**args, [a] if matches!(&a.node, Operand::Copy(p) if is_local(p, 1))))
                    || !matches!(prim.statements.as_slice(), [stmt] if matches!(&stmt.kind,
                        StatementKind::Assign(a) if matches!(&**a, (dest, Rvalue::Cast(CastKind::Transmute, Operand::Copy(src), cast_to))
                            if is_local(dest, 0) && is_local(src, 1) && *cast_to == to)))
                { refuse("Div bit route is not an exact straight-line transmute"); }
                for instance in [wrapper, core] {
                    let abi = cx.fn_abi_of_instance(instance, ty::List::empty());
                    let direct = |a: &ArgAbi<'tcx, Ty<'tcx>>, ty| {
                        a.layout.ty == ty && a.layout.size.bytes() == 16 && a.layout.align.bytes() == 16
                            && matches!(a.mode, PassMode::Direct(_))
                    };
                    if abi.conv != CanonAbi::Rust || abi.c_variadic || abi.can_unwind
                        || !matches!(&*abi.args, [arg] if direct(arg, from)) || !direct(&abi.ret, to)
                    { refuse("changed Div bit transfer FnAbi"); }
                    let body = tcx.instance_mir(instance.def);
                    for (bb, block) in body.basic_blocks.iter_enumerated() {
                        eprintln!("QDI_BIT_MIR\t{}\t{}\t{:?}\t{:?}", quad_instance_hash(tcx, instance).1,
                            bb.index(), block.statements.iter().map(|s| &s.kind).collect::<Vec<_>>(), block.terminator().kind);
                    }
                }
                for &site in sites {
                    if callee_at(worker, site) != wrapper { refuse("changed Div bit call target"); }
                    eprintln!("QDI_BIT_EDGE\t{site}\t{wrapper_id}\t{core_id}");
                }
            }

            for instance in [root, wrapper, worker] {
                let abi = cx.fn_abi_of_instance(instance, ty::List::empty());
                let stock = crate::abi::sig_from_fn_abi(tcx, abi);
                let wire = crate::abi::sig_from_fn_abi(tcx, &crate::abi::pinned_div_wire_abi(tcx, abi));
                if !stock.params.iter().map(|a| a.ty).eq([Type::V128; 2])
                    || !stock.returns.iter().map(|a| a.ty).eq([Type::V128])
                    || !wire.params.iter().map(|a| a.ty).eq([Type::I64; 4])
                    || !wire.returns.iter().map(|a| a.ty).eq([Type::I64; 2])
                    || stock.call_conv != wire.call_conv
                { refuse("unexpected Div wire/stock signature"); }
                eprintln!("QDI_WIRE	{}	4xI64 -> 2xI64", quad_instance_hash(tcx, instance).1);
            }
            let mut seen = FxHashSet::default();
            let mut direct = FxHashSet::default();
            let census_primitive = whole_frontier || crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_PROVIDERS");
            let mut primitive = None;
            let mut primitive_inbound = 0;
            for cgu in codegen_units {
                for (item, _) in cgu.items_in_deterministic_order(tcx) {
                    let MonoItem::Fn(source) = item else { continue };
                    if !seen.insert(source) { continue; }
                    let body = tcx.instance_mir(source.def);
                    for (bb, block) in body.basic_blocks.iter_enumerated() {
                        for (stmt_index, statement) in block.statements.iter().enumerate() {
                            if let StatementKind::Assign(assign) = &statement.kind
                                && let Rvalue::BinaryOp(BinOp::Div, operands) = &assign.1
                            {
                                let normalize = |op: &Operand<'tcx>| source.instantiate_mir_and_normalize_erasing_regions(
                                    tcx, env, ty::EarlyBinder::bind(tcx, op.ty(body, tcx))
                                );
                                if normalize(&operands.0) == tcx.types.f128 && normalize(&operands.1) == tcx.types.f128 {
                                    if primitive.replace((source, bb.index(), stmt_index)).is_some() {
                                        refuse("multiple original f128 division primitive statements");
                                    }
                                    if census_primitive {
                                        eprintln!("QDI_PRIMITIVE_OWNER\t{}\t{}", cgu.name(), crate::instance_symbol_name(tcx, source));
                                    }
                                    eprintln!("QDI_PRIMITIVE_INBOUND	{}	{}	{}	{}",
                                        quad_instance_hash(tcx, source).1, tcx.def_path_str(source.def_id()),
                                        bb.index(), stmt_index);
                                }
                            }
                        }
                        let operand = match &block.terminator().kind {
                            TerminatorKind::Call { func, .. } | TerminatorKind::TailCall { func, .. } => func,
                            _ => continue,
                        };
                        let ty = source.instantiate_mir_and_normalize_erasing_regions(
                            tcx, env, ty::EarlyBinder::bind(tcx, operand.ty(body, tcx)),
                        );
                        let ty::FnDef(def, args) = *ty.kind() else { continue };
                        if census_primitive && tcx.item_name(def).as_str() == "div"
                            && let Some(args) = args.no_bound_vars()
                            && let Ok(Some(target)) = Instance::try_resolve(tcx, env, def, args)
                            && quad_instance_hash(tcx, target) == (487512371845802820, 13207065961367959220)
                        {
                            primitive_inbound += 1;
                            eprintln!("QDI_PRIMITIVE_CALLER\t{}\t{}\t{}\t{}",
                                cgu.name(), tcx.def_path_str(source.def_id()), quad_instance_hash(tcx, source).1,
                                bb.index());
                        }
                        if ![root, wrapper, worker].iter().any(|t| t.def_id() == def) { continue; }
                        let target = Instance::try_resolve(tcx, env, def, args.no_bound_vars()
                            .unwrap_or_else(|| refuse("bound direct inbound Div call")))
                            .ok().flatten().unwrap_or_else(|| refuse("unresolved direct inbound Div call"));
                        if ![root, wrapper, worker].contains(&target) { continue; }
                        if !matches!((source, target), pair if pair == (root, wrapper) || pair == (wrapper, worker))
                            || bb.index() != 0 || !direct.insert((source, target))
                        { refuse("unreviewed direct inbound Div caller"); }
                        eprintln!("QDI_DIRECT_INBOUND\t{}\t{}\t{}",
                            tcx.def_path_str(source.def_id()), bb.index(), quad_instance_hash(tcx, target).1);
                    }
                }
            }
            if direct.len() != 2 { refuse("incomplete Div direct call census"); }
            if census_primitive {
                if primitive.is_none() { refuse("expected one original f128 primitive"); }
                eprintln!("QDI_PRIMITIVE_CALLER_COUNT\t{primitive_inbound}");
            }
            if whole_frontier {
                // The stock primitive is the sole unadapted cross-CGU route.
                // Its actual MIR must still meet the standalone proof below.
                let Some((leaf, 0, 0)) = primitive else { refuse("changed primitive statement identity"); };
                if quad_instance_hash(tcx, leaf) != (487512371845802820, 13207065961367959220)
                    || !leaf.args.is_empty() || primitive_inbound != 5
                { refuse("unexpected original primitive instance or inbound census"); }
                crate::driver::audit_original_div_primitive(tcx, leaf, root)
                    .unwrap_or_else(|e| refuse(&e.to_string()));
                crate::driver::audit_original_div_ir(tcx, [root, wrapper, worker], [normalize, widen, next, shift])
                    .unwrap_or_else(|e| refuse(&e.to_string()));
                return [root, wrapper, worker];
            }
            if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_IR") {
                crate::driver::audit_original_div_ir(tcx, [root, wrapper, worker], [normalize, widen, next, shift])
                    .unwrap_or_else(|e| refuse(&e.to_string()));
                if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_CLOSED") {
                    crate::driver::audit_original_div_closure(tcx, [root, wrapper, worker], next)
                        .unwrap_or_else(|e| refuse(&e.to_string()));
                    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_PRIMITIVE") {
                        let Some((primitive, 0, 0)) = primitive else { refuse("changed primitive statement identity"); };
                        if quad_instance_hash(tcx, primitive) != (487512371845802820, 13207065961367959220)
                            || !primitive.args.is_empty() || primitive_inbound != 5
                        { refuse("unexpected original primitive instance or inbound census"); }
                        let body = tcx.instance_mir(primitive.def);
                        let direct = |p: &Place<'tcx>, n| p.projection.is_empty() && p.local.index() == n;
                        let operand = |op: &Operand<'tcx>, n| matches!(op, Operand::Copy(p) | Operand::Move(p) if direct(p, n));
                        if body.arg_count != 2 || body.basic_blocks.len() != 1
                            || body.local_decls.len() != 3
                            || body.local_decls.iter().any(|d| d.ty != tcx.types.f128)
                            || !matches!(body.basic_blocks[START_BLOCK].terminator().kind, TerminatorKind::Return)
                            || !matches!(body.basic_blocks[START_BLOCK].statements.as_slice(), [stmt]
                                if matches!(&stmt.kind, StatementKind::Assign(pair)
                                    if direct(&pair.0, 0) && matches!(&pair.1, Rvalue::BinaryOp(BinOp::Div, ops)
                                        if operand(&ops.0, 1) && operand(&ops.1, 2))))
                        { refuse("changed original primitive MIR body"); }
                        crate::driver::audit_original_div_primitive(tcx, primitive, root)
                            .unwrap_or_else(|e| refuse(&e.to_string()));
                        if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_OWNERS") {
                            audit_original_fmod_owners(tcx, primitive);
                        }
                        if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_OWNERS") {
                            audit_original_complex_owners(tcx, primitive);
                        }
                        if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_OWNERS") {
                            audit_original_rint_owners(tcx, primitive);
                        }
                        if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POW_ORIGINAL") {
                            audit_original_powi_owners(tcx, primitive);
                            tcx.dcx().fatal("QPI_END: original Pow typed graph; no archive");
                        }
                        tcx.dcx().fatal("QDI_PRIMITIVE_END: original .12 primitive uses native integer lanes; no archive");
                    }
                    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_TEST_OBJECTS") {
                        tcx.dcx().fatal("QDI_NUMERIC_OBJECTS_END: private witness objects only; no linked provider or archive");
                    }
                    tcx.dcx().fatal("QDI_CLOSURE_END: selected native symbols have unique ELF providers; no link or archive");
                }
                if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_DIV_NATIVE") {
                    tcx.dcx().fatal("QDI_NATIVE_END: two selected units compiled in memory; no published objects or archive");
                }
                tcx.dcx().fatal("QDI_IR_END: three original owners lowered in selected IR only; no object or archive");
            }
            tcx.dcx().fatal("QDI_BITS_END: 13 exact typed bit edges and Div inbound census; no lowering or artifact");
        }
        tcx.dcx().fatal("QDI_SHARED_END: 7 exact typed edges, 4 owner inventories; no lowering or artifact");
    }
    tcx.dcx().fatal("QDI_END: 3 original Div owners, 2 exact typed edges; no lowering or artifact");
}

// Exact original-CGU Pow input census. Do not change caller code or publish
// objects; both shared primitive routes must later retain their exact owners.
// Diagnostic only: freeze the actual original-CGU routes before selecting
// any new native ABI or provider. The already-verified Div body is a leaf.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn audit_original_rint_owners<'tcx>(tcx: TyCtxt<'tcx>, div: Instance<'tcx>) -> ! {
    use rustc_abi::CanonAbi;
    use rustc_middle::mono::MonoItem;
    use rustc_target::callconv::PassMode;
    use std::collections::{BTreeMap, BTreeSet};

    let refuse = |msg: &str| -> ! { tcx.dcx().fatal(format!("original rint census: {msg}")) };
    let env = ty::TypingEnv::fully_monomorphized();
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let id = |i: Instance<'tcx>| {
        let (krate, item) = quad_instance_hash(tcx, i);
        let args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(i.args));
        format!("{krate}:{item}:{:?}:{args:?}", std::mem::discriminant(&i.def))
    };
    let mut owner_rows = FxHashMap::<_, BTreeSet<_>>::default();
    let mut work = Vec::new();
    let mut status = None;
    let mut roots = BTreeSet::new();
    for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
        for (mono, attrs) in unit.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(i) = mono else { continue };
            let symbol = crate::instance_symbol_name(tcx, i);
            if matches!(symbol, "rintf128" | "roundevenf128") {
                if format!("{:?}/{:?}", attrs.linkage, attrs.visibility) != "WeakAny/Default"
                    || !roots.insert(symbol)
                {
                    refuse("expected one original weak export per root");
                }
                work.push(i);
            }
            if quad_instance_hash(tcx, i) == (1822944698280730987, 15494859977412619701)
                && i.args.len() == 1 && i.args.type_at(0) == tcx.types.f128
            {
                if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.07"
                    || status.replace(i).is_some()
                {
                    refuse("expected one original rint_status from .07");
                }
            }
            owner_rows.entry(i).or_default().insert(format!(
                "{}\t{:?}\t{:?}\t{symbol}", unit.name(), attrs.linkage, attrs.visibility
            ));
        }
    }
    let Some(status) = status else { refuse("missing exact original rint_status") };
    if roots.len() != 2 { refuse("missing weak rint/roundeven root"); }
    let abi = cx.fn_abi_of_instance(status, ty::List::empty());
    let layout = abi.ret.layout;
    let ty::Adt(adt, args) = *layout.ty.kind() else { refuse("expected concrete FpResult") };
    if abi.conv != CanonAbi::Rust || abi.c_variadic || abi.can_unwind
        || !matches!(&*abi.args, [arg] if arg.layout.ty == tcx.types.f128
            && arg.layout.size.bytes() == 16 && arg.layout.align.bytes() == 16
            && matches!(arg.mode, PassMode::Direct(_)))
        || !matches!(abi.ret.mode, PassMode::Indirect { .. })
        || tcx.item_name(adt.did()).as_str() != "FpResult" || !adt.is_struct()
        || args.type_at(0) != tcx.types.f128 || adt.non_enum_variant().fields.len() != 2
        || layout.size.bytes() != 32 || layout.align.bytes() != 16
        || layout.fields.offset(0).bytes() != 0 || layout.fields.offset(1).bytes() != 16
        || layout.field(&cx, 0).ty != tcx.types.f128
        || layout.field(&cx, 1).size.bytes() != 1 || layout.field(&cx, 1).align.bytes() != 1
    {
        refuse("changed rint_status aggregate ABI");
    }

    let mut rows = BTreeSet::new();
    let mut seen = FxHashSet::default();
    let mut nodes = BTreeMap::new();
    let mut div_sites = 0;
    while let Some(i) = work.pop() {
        if !seen.insert(i) { continue; }
        if seen.len() > 48 { refuse("unexpected rint closure expansion"); }
        let key = id(i);
        if nodes.insert(key.clone(), i).is_some() { refuse("duplicate typed identity"); }
        let abi = cx.fn_abi_of_instance(i, ty::List::empty());
        let slot = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>|
            format!("{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes());
        rows.insert(format!("N\t{key}\t{:?}\t{:?}/{}/{}\t{}\t{}\t{}",
            i.args, abi.conv, abi.c_variadic, abi.can_unwind,
            abi.args.iter().map(slot).collect::<Vec<_>>().join(";"), slot(&abi.ret), tcx.def_path_str(i.def_id())));
        if let Some(owners) = owner_rows.get(&i) {
            for owner in owners { rows.insert(format!("O\t{key}\t{owner}")); }
        } else {
            rows.insert(format!("O\t{key}\tNO_ORIGINAL_ITEM"));
        }
        if i == div { continue; }
        let body = tcx.instance_mir(i.def);
        let norm = |t| i.instantiate_mir_and_normalize_erasing_regions(tcx, env, ty::EarlyBinder::bind(tcx, t));
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            for (idx, stmt) in block.statements.iter().enumerate() {
                if let StatementKind::Assign(pair) = &stmt.kind
                    && let Rvalue::BinaryOp(op, operands) = &pair.1
                    && norm(operands.0.ty(body, tcx)) == tcx.types.f128
                {
                    rows.insert(format!("F\t{key}\t{}\t{idx}\t{op:?}", bb.index()));
                }
            }
            let func = match &block.terminator().kind {
                TerminatorKind::Call { func, .. } => func,
                TerminatorKind::TailCall { .. } | TerminatorKind::InlineAsm { .. } => refuse("unreviewed rint tail call or assembly"),
                _ => continue,
            };
            let ty::FnDef(def, args) = *norm(func.ty(body, tcx)).kind() else { refuse("unresolved direct call") };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound call arguments"));
            let target = Instance::try_resolve(tcx, env, def, args).ok().flatten()
                .unwrap_or_else(|| refuse("missing exact callee"));
            if target == div {
                if i != status || bb != START_BLOCK { refuse("changed inbound rint Div site"); }
                div_sites += 1;
            }
            rows.insert(format!("E\t{key}\t{}\t{}", bb.index(), id(target)));
            work.push(target);
        }
    }
    if !seen.contains(&status) || div_sites != 1 { refuse("weak roots did not reach exact status and Div"); }
    let layout_row = format!("QRI_LAYOUT\t{}\t32\t16\tval@0/f128\tstatus@16/1", id(status));
    eprintln!("{layout_row}");
    for row in &rows { eprintln!("QRI_ROW\t{row}"); }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_STAGE") {
        // The receipt fixes the original owner, monomorph, ABI and direct
        // MIR edges before any of them may use the diagnostic carrier.
        let mut ledger = blake3::Hasher::new();
        ledger.update(layout_row.as_bytes());
        ledger.update(b"\n");
        for row in &rows {
            ledger.update(b"QRI_ROW\t");
            ledger.update(row.as_bytes());
            ledger.update(b"\n");
        }
        if ledger.finalize().to_hex().as_str() != "26f07bc6dab3a5f341ac08c1b5e02a7bf8146ef04abed98794f2b3cb3fc8b664" {
            refuse("changed pinned rounding graph");
        }
        use forge_ir::Linkage as FL;
        let select = |item| seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, item))
            .unwrap_or_else(|| refuse("missing original rounding arithmetic leaf"));
        let tracked = [select(13232184085885024236), select(1277883460860769509)];
        let eq = select(12164383975485113450);
        let mut stage = seen.clone();
        for leaf in [div, eq, tracked[0], tracked[1]] { stage.remove(&leaf); }
        if stage.len() != 18 || rows.len() != 75 { refuse("changed rounding cohort"); }
        let mut groups = BTreeMap::<u8, Vec<(Instance<'tcx>, FL)>>::new();
        for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
            for (mono, attrs) in unit.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(i) = mono else { continue };
                if !stage.contains(&i) { continue; }
                let group = unit.name().as_str().strip_prefix("compiler_builtins.194c668b7234616b-cgu.")
                    .and_then(|n| n.parse::<u8>().ok()).unwrap_or_else(|| refuse("changed rounding CGU"));
                use rustc_attr_ir::Linkage as RL;
                use rustc_middle::mono::Visibility as V;
                let link = match (attrs.linkage, attrs.visibility) {
                    (RL::WeakAny, V::Default) => FL::Weak,
                    (RL::Internal, _) => FL::Local,
                    (RL::External, V::Hidden | V::Default) => FL::Hidden,
                    _ => refuse("unexpected rounding ownership"),
                };
                groups.entry(group).or_default().push((i, link));
            }
        }
        if groups.iter().map(|(g, members)| (*g, members.len())).ne(
            [(0, 6), (1, 2), (6, 1), (7, 2), (8, 1), (11, 1), (13, 4), (14, 1)])
        { refuse("changed native rounding owner cohorts"); }
        crate::driver::audit_original_rint_stage(tcx, &stage, div, tracked, groups)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        tcx.dcx().fatal("QRI_STAGE_END: selected original rounding compiled; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_EQ") {
        use rustc_attr_ir::Linkage;
        use rustc_middle::mono::Visibility;
        let caller = seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, 12164383975485113450))
            .unwrap_or_else(|| refuse("missing original core PartialEq"));
        let mut caller_count = 0;
        let mut root = None;
        for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
            for (mono, attrs) in unit.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(i) = mono else { continue };
                if i == caller {
                    if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.03"
                        || attrs.linkage != Linkage::External || attrs.visibility != Visibility::Hidden
                    { refuse("changed original PartialEq owner"); }
                    caller_count += 1;
                }
                if crate::instance_symbol_name(tcx, i) == "__eqtf2" {
                    if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.04"
                        || attrs.linkage != Linkage::WeakAny || attrs.visibility != Visibility::Default
                        || !i.args.is_empty() || root.replace(i).is_some()
                    { refuse("changed original weak equality root"); }
                }
            }
        }
        let Some(root) = root else { refuse("missing original weak equality root"); };
        if caller_count != 1 || !caller.args.is_empty() { refuse("expected one concrete Rust equality owner"); }
        let body = tcx.instance_mir(caller.def);
        let first = &body.basic_blocks[START_BLOCK];
        let local = |p: &Place<'tcx>, n| p.projection.is_empty() && p.local.index() == n;
        let operand = |o: &Operand<'tcx>, n| matches!(o, Operand::Copy(p) | Operand::Move(p) if local(p, n));
        let load = |s: &Statement<'tcx>, from, to| matches!(&s.kind, StatementKind::Assign(a)
            if local(&a.0, to) && matches!(&a.1, Rvalue::Use(Operand::Copy(p), _)
                if p.local.index() == from && p.projection.len() == 1
                    && matches!(p.projection.into_iter().next(), Some(PlaceElem::Deref))));
        if body.arg_count != 2 || body.basic_blocks.len() != 1 || body.local_decls.len() != 5
            || body.local_decls[Local::from_usize(3)].ty != tcx.types.f128
            || body.local_decls[Local::from_usize(4)].ty != tcx.types.f128
            || !matches!(first.terminator().kind, TerminatorKind::Return)
            || !matches!(first.statements.as_slice(), [a, b, eq] if load(a, 1, 3) && load(b, 2, 4)
                && matches!(&eq.kind, StatementKind::Assign(s) if local(&s.0, 0)
                    && matches!(&s.1, Rvalue::BinaryOp(BinOp::Eq, ops) if operand(&ops.0, 3) && operand(&ops.1, 4))))
        {
            refuse(&format!("changed original pointer equality MIR: {:?}", first.statements.iter().map(|s| &s.kind).collect::<Vec<_>>()));
        }
        crate::driver::audit_original_rint_eq(tcx, caller, root).unwrap_or_else(|e| refuse(&e.to_string()));
        tcx.dcx().fatal("QRI_EQ_END: selected original PartialEq; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_RINT_ARITH") {
        let select = |item, root_item, root_symbol, root_cgu, op| {
            use rustc_attr_ir::Linkage as RLink;
            use rustc_middle::mono::Visibility as RVis;
            let caller = seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, item))
                .unwrap_or_else(|| refuse("missing original arithmetic caller"));
            if !caller.args.is_empty() { refuse("arithmetic still has generic arguments"); }
            let mut caller_count = 0;
            let mut root = None;
            for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
                for (m, attrs) in unit.items_in_deterministic_order(tcx) {
                    let MonoItem::Fn(i) = m else { continue; };
                    if i == caller {
                        if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.12"
                            || attrs.linkage != RLink::External || attrs.visibility != RVis::Hidden
                        { refuse("changed original arithmetic caller owner"); }
                        caller_count += 1;
                    }
                    if crate::instance_symbol_name(tcx, i) == root_symbol {
                        if unit.name().as_str() != root_cgu || attrs.linkage != RLink::WeakAny
                            || attrs.visibility != RVis::Default || !i.args.is_empty()
                            || quad_instance_hash(tcx, i) != (1822944698280730987, root_item)
                            || root.replace(i).is_some()
                        { refuse(&format!("changed original {root_symbol} owner: {}", unit.name())); }
                    }
                }
            }
            let Some(root) = root else { refuse("missing original scalar root") };
            if caller_count != 1 { refuse("arithmetic caller must have one owner"); }
            let body = tcx.instance_mir(caller.def);
            let direct = |p: &Place<'tcx>, n| p.projection.is_empty() && p.local.index() == n;
            let arg = |v: &Operand<'tcx>, n| matches!(v, Operand::Copy(p) | Operand::Move(p) if direct(p, n));
            let first = &body.basic_blocks[START_BLOCK];
            if body.arg_count != 2 || body.basic_blocks.len() != 1
                || body.local_decls.len() != 3 || body.local_decls.iter().any(|d| d.ty != tcx.types.f128)
                || !matches!(first.terminator().kind, TerminatorKind::Return)
                || !matches!(first.statements.as_slice(), [s] if matches!(&s.kind, StatementKind::Assign(a)
                    if direct(&a.0, 0) && matches!(&a.1, Rvalue::BinaryOp(found, ops)
                        if *found == op && arg(&ops.0, 1) && arg(&ops.1, 2))))
            { refuse("changed tracked scalar arithmetic body"); }
            (caller, root)
        };
        crate::driver::audit_original_rint_arithmetic(tcx, [
            select(13232184085885024236, 6541088553864742237, "__addtf3",
                "compiler_builtins.194c668b7234616b-cgu.09", BinOp::Add),
            select(1277883460860769509, 13544508157667220985, "__subtf3",
                "compiler_builtins.194c668b7234616b-cgu.01", BinOp::Sub),
        ]).unwrap_or_else(|e| refuse(&e.to_string()));
        tcx.dcx().fatal("QRI_ARITH_END: selected original tracked Add and Sub; no archive");
    }
    tcx.dcx().fatal("QRI_END: original rint typed graph only; no new object or archive");
}

#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn audit_original_powi_owners<'tcx>(tcx: TyCtxt<'tcx>, div: Instance<'tcx>) {
    use rustc_middle::mono::MonoItem;
    use std::collections::{BTreeMap, BTreeSet};
    let refuse = |s: &str| -> ! { tcx.dcx().fatal(format!("original Pow census: {s}")) };
    let env = ty::TypingEnv::fully_monomorphized();
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let identity = |i: Instance<'tcx>| {
        let (krate, item) = quad_instance_hash(tcx, i);
        let args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(i.args));
        format!("{krate}:{item}:{:?}:{args:?}", std::mem::discriminant(&i.def))
    };
    let manifest = include_str!("quad_powi_typed_closure.txt");
    let keys: BTreeSet<_> = manifest.lines().filter_map(|row| row.strip_prefix("N\t").and_then(|tail| tail.split_once('\t')).map(|x| x.0)).collect();
    let incoming = tcx.collect_and_partition_mono_items(()).codegen_units;
    let mut owners = BTreeMap::<_, BTreeSet<_>>::new();
    let mut roots = Vec::new();
    for unit in incoming {
        for (item, link) in unit.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(i) = item else { continue; };
            let id = identity(i);
            if !keys.contains(id.as_str()) { continue; }
            let symbol = crate::instance_symbol_name(tcx, i);
            if symbol == "__powitf2" { roots.push(i); }
            owners.entry(id).or_default().insert(format!("{}\t{:?}\t{:?}\t{symbol}", unit.name(), link.linkage, link.visibility));
        }
    }
    let mut roots = roots.into_iter();
    let Some(root) = roots.next() else { refuse("missing original power root") };
    if roots.next().is_some() { refuse("duplicate original power root"); }
    let mut rows = BTreeSet::new();
    let mut seen = FxHashSet::default();
    let mut work = vec![root];
    while let Some(i) = work.pop() {
        if !seen.insert(i) { continue; }
        let id = identity(i);
        if !keys.contains(id.as_str()) { refuse("unreviewed original Pow instance"); }
        if quad_instance_hash(tcx, i) == (487512371845802820, 13207065961367959220) && i != div {
            refuse("Pow does not call the verified original Div primitive");
        }
        let abi = cx.fn_abi_of_instance(i, ty::List::empty());
        let slot = |a: &rustc_target::callconv::ArgAbi<'tcx, Ty<'tcx>>| {
            format!("{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes())
        };
        rows.insert(format!("N\t{id}\t{:?}/{}/{}\t{}\t{}", abi.conv, abi.c_variadic, abi.can_unwind,
            abi.args.iter().map(slot).collect::<Vec<_>>().join(";"), slot(&abi.ret)));
        let body = tcx.instance_mir(i.def);
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            let norm = |t| i.instantiate_mir_and_normalize_erasing_regions(tcx, env, ty::EarlyBinder::bind(tcx, t));
            for (idx, stmt) in block.statements.iter().enumerate() {
                if let StatementKind::Assign(pair) = &stmt.kind
                    && let Rvalue::BinaryOp(op, operands) = &pair.1
                    && norm(operands.0.ty(body, tcx)) == tcx.types.f128
                {
                    rows.insert(format!("F\t{id}\t{}\t{idx}\t{op:?}", bb.index()));
                }
            }
            let func = match &block.terminator().kind {
                TerminatorKind::Call { func, .. } => func,
                TerminatorKind::TailCall { .. } | TerminatorKind::InlineAsm { .. } => refuse("unreviewed Pow tail call or assembly"),
                _ => continue,
            };
            let ty::FnDef(def, args) = *norm(func.ty(body, tcx)).kind() else { refuse("unresolved Pow direct call") };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound Pow call"));
            let target = Instance::try_resolve(tcx, env, def, args).ok().flatten()
                .unwrap_or_else(|| refuse("missing exact Pow callee"));
            rows.insert(format!("E\t{id}\t{}\t{}", bb.index(), identity(target)));
            work.push(target);
        }
    }
    if seen.len() != 8 || !rows.iter().map(String::as_str).eq(manifest.lines()) {
        refuse("original Pow typed graph differs from the reviewed manifest");
    }
    for key in keys {
        if let Some(found) = owners.get(key) {
            for owner in found { eprintln!("QPI_OWNER\t{key}\t{owner}"); }
        } else {
            eprintln!("QPI_NO_ORIGINAL_ITEM\t{key}");
        }
    }
    eprintln!("QPI_COUNTS\t8\t9\t2");
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_MULASSIGN_ORIGINAL") {
        let caller = seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, 7874044970876521936))
            .unwrap_or_else(|| refuse("missing exact core MulAssign"));
        let mut caller_owner = 0;
        let mut mul_root = None;
        for unit in incoming {
            for (item, attrs) in unit.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(i) = item else { continue };
                if i == caller {
                    caller_owner += 1;
                    if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.12"
                        || format!("{:?}/{:?}", attrs.linkage, attrs.visibility) != "External/Hidden"
                    { refuse("changed original MulAssign owner"); }
                }
                if crate::instance_symbol_name(tcx, i) == "__multf3" {
                    if unit.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.12"
                        || format!("{:?}/{:?}", attrs.linkage, attrs.visibility) != "WeakAny/Default"
                        || mul_root.replace(i).is_some()
                    { refuse("changed original weak scalar Mul owner"); }
                    eprintln!("QPI_MUL_ROOT_OWNER\t{}\t{:?}", unit.name(), quad_instance_hash(tcx, i));
                }
            }
        }
        let Some(mul_root) = mul_root else { refuse("missing original scalar Mul root"); };
        if caller_owner != 1 || quad_instance_hash(tcx, mul_root) != (1822944698280730987, 274921645849867640) {
            refuse("missing exact original Mul/MulAssign identity");
        }
        let body = tcx.instance_mir(caller.def);
        if body.basic_blocks.len() != 1 || body.arg_count != 2
            || !matches!(body.basic_blocks[START_BLOCK].terminator().kind, TerminatorKind::Return) {
            refuse("changed original MulAssign control flow");
        }
        let at_place = |p: &Place<'tcx>| {
            let mut components = p.projection.into_iter();
            p.local.index() == 1 && matches!(components.next(), Some(PlaceElem::Deref)) && components.next().is_none()
        };
        let arg = |op: &Operand<'tcx>| matches!(op, Operand::Copy(p) if p.local.index() == 2 && p.projection.is_empty());
        let [store, unit] = body.basic_blocks[START_BLOCK].statements.as_slice()
            else { refuse("expected store and unit return in MulAssign"); };
        if !matches!(&store.kind, StatementKind::Assign(pair) if at_place(&pair.0)
            && matches!(&pair.1, Rvalue::BinaryOp(BinOp::Mul, ops)
                if matches!(&ops.0, Operand::Copy(p) if at_place(p)) && arg(&ops.1)))
            || !matches!(&unit.kind, StatementKind::Assign(pair)
                if pair.0.local == RETURN_PLACE && pair.0.projection.is_empty()
                && matches!(&pair.1, Rvalue::Use(op @ Operand::Constant(_), _) if op.ty(body, tcx) == tcx.types.unit))
        { refuse("changed original MulAssign in-place write or unit return"); }
        eprintln!("QPI_MULASSIGN_MIR\t{:?}", body.basic_blocks[START_BLOCK].statements.iter()
            .map(|s| &s.kind).collect::<Vec<_>>());
        crate::driver::audit_original_mul_assign(tcx, caller, mul_root).unwrap_or_else(|e| refuse(&e.to_string()));
        if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_POW_STAGE") {
            let get = |id| seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (1822944698280730987, id))
                .unwrap_or_else(|| refuse("missing exact original Pow role"));
            let core = |id| seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, id))
                .unwrap_or_else(|| refuse("missing exact original Pow integer helper"));
            crate::driver::audit_original_pow_stage(tcx, [root, get(3193990663339673977), get(17224833958289670274)],
                div, caller, mul_root, [get(9297343990630623925), core(18224026742918036917), core(18281391047822416097)])
                .unwrap_or_else(|e| refuse(&e.to_string()));
            tcx.dcx().fatal("QPI_STAGE_END: original native Pow routed to both primitives; no archive");
        }
        tcx.dcx().fatal("QPI_MULASSIGN_END: selected original MulAssign native relocation; no archive");
    }

}

// Read-only inventory of the exact fmod caller and integer remainder paths.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn audit_original_fmod_owners<'tcx>(tcx: TyCtxt<'tcx>, div: Instance<'tcx>) -> ! {
    use rustc_middle::mono::MonoItem;
    use std::collections::{BTreeSet, BTreeMap};
    use std::fmt::Write as _;

    let refuse = |msg: &str| -> ! { tcx.dcx().fatal(format!("original fmod census: {msg}")) };
    let env = ty::TypingEnv::fully_monomorphized();
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let identity = |i: Instance<'tcx>| {
        let (krate, item) = quad_instance_hash(tcx, i);
        let args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(i.args));
        format!("{krate}:{item}:{:?}:{args:?}", std::mem::discriminant(&i.def))
    };
    let mut owners = FxHashMap::<_, Vec<_>>::default();
    let mut public = None;
    let mut generic = None;
    let mut int_roots = BTreeMap::new();
    for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
        for (item, attrs) in cgu.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(i) = item else { continue };
            let name = crate::instance_symbol_name(tcx, i);
            if matches!(name, "__udivti3" | "__umodti3")
                && (attrs.linkage != rustc_attr_ir::Linkage::WeakAny
                    || attrs.visibility != rustc_middle::mono::Visibility::Default
                    || int_roots.insert(name, i).is_some())
            { refuse("ambiguous original integer provider"); }
            if name == "fmodf128" && (attrs.linkage != rustc_attr_ir::Linkage::WeakAny
                || public.replace(i).is_some())
            { refuse("expected one original weak fmodf128 export"); }
            if quad_instance_hash(tcx, i) == (1822944698280730987, 11182447896290296811)
                && i.args.len() == 1 && i.args.type_at(0) == tcx.types.f128
                && (!cgu.name().as_str().ends_with("-cgu.05") || generic.replace(i).is_some())
            { refuse("expected one original .05 generic fmod<f128>"); }
            owners.entry(i).or_default().push(format!("{}\t{:?}\t{:?}\t{name}",
                cgu.name(), attrs.linkage, attrs.visibility));
        }
    }
    let Some(public) = public else { refuse("missing weak public root"); };
    let Some(generic) = generic else { refuse("missing exact generic root"); };
    let int_only = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_INT");
    if int_roots.len() != 2 { refuse("missing original u128 division or remainder provider"); }
    let mut work: Vec<_> = if int_only { int_roots.into_values().collect() } else { vec![public] };
    let mut seen = FxHashSet::default();
    let mut rows = BTreeSet::new();
    let mut identities = BTreeMap::new();
    let mut div_edges = 0;
    while let Some(i) = work.pop() {
        if !seen.insert(i) { continue; }
        if seen.len() > 256 { refuse("unexpected original fmod expansion"); }
        let key = identity(i);
        if identities.insert(key.clone(), i).is_some() { refuse("non-unique typed owner identity"); }
        let abi = cx.fn_abi_of_instance(i, ty::List::empty());
        let mut abi_text = format!("{:?}/{}/{}", abi.conv, abi.c_variadic, abi.can_unwind);
        for a in std::iter::once(&abi.ret).chain(&abi.args) {
            write!(abi_text, "\t{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes()).unwrap();
        }
        rows.insert(format!("N\t{key}\t{}\t{abi_text}", tcx.def_path_str(i.def_id())));
        let Some(original) = owners.get(&i) else {
            rows.insert(format!("O\t{key}\tNO_ORIGINAL_ITEM"));
            continue;
        };
        for owner in original { rows.insert(format!("O\t{key}\t{owner}")); }
        if i == div { continue; }
        let body = tcx.instance_mir(i.def);
        let norm = |t| i.instantiate_mir_and_normalize_erasing_regions(tcx, env, ty::EarlyBinder::bind(tcx, t));
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            for (idx, stmt) in block.statements.iter().enumerate() {
                if let StatementKind::Assign(pair) = &stmt.kind
                    && let Rvalue::BinaryOp(op, operands) = &pair.1
                    && norm(operands.0.ty(body, tcx)) == tcx.types.f128
                {
                    rows.insert(format!("F\t{key}\t{}\t{idx}\t{op:?}", bb.index()));
                }
            }
            let func = match &block.terminator().kind {
                TerminatorKind::Call { func, .. } => func,
                TerminatorKind::InlineAsm { template, operands, options, targets, unwind, .. } if int_only => {
                    rows.insert(format!("A\t{key}\t{}\t{template:?}\t{operands:?}\t{options:?}\t{targets:?}\t{unwind:?}", bb.index()));
                    continue;
                }
                TerminatorKind::TailCall { .. } | TerminatorKind::InlineAsm { .. } => refuse("unreviewed fmod tail call or assembly"),
                _ => continue,
            };
            let ty::FnDef(def, args) = *norm(func.ty(body, tcx)).kind() else { refuse("unresolved direct call"); };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound call arguments"));
            let target = Instance::try_resolve(tcx, env, def, args).ok().flatten()
                .unwrap_or_else(|| refuse("missing exact callee"));
            if target == div {
                if i != generic || bb.index() != 16 { refuse("changed fmod Div site"); }
                div_edges += 1;
            }
            rows.insert(format!("E\t{key}\t{}\t{}", bb.index(), identity(target)));
            work.push(target);
        }
    }
    if !int_only && (!seen.contains(&generic) || div_edges != 1) { refuse("missing exact fmod route to Div"); }
    if int_only && (seen.contains(&generic) || div_edges != 0) { refuse("unexpected quad dependency in integer closure"); }
    let mut ledger = blake3::Hasher::new();
    for row in rows {
        ledger.update(b"QFM_ROW\t");
        ledger.update(row.as_bytes());
        ledger.update(b"\n");
        eprintln!("QFM_ROW\t{row}");
    }
    let digest = ledger.finalize().to_hex();
    if !int_only && digest.as_str() != "9e0607fff6b7ef6d542850a9ec78eac3caea654ce0a171e96231ca61a1f8e6da" { refuse("changed original fmod graph"); }
    if int_only {
        if digest.as_str() != "9087f419e1f2e8ac7e015dabfe3fa48b6c492881db87c5fbef6540bbc81af746" {
            refuse("changed integer provider graph or inline assembly");
        }
        eprintln!("QFM_INT_LEDGER\t{digest}");
        if !crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_INT_OBJECTS") {
            tcx.dcx().fatal("QFM_INT_END: original integer provider census, including inline assembly; no lowering");
        }
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_STAGE") || int_only {
        use forge_ir::Linkage as FL;
        use rustc_attr_ir::Linkage as RL;
        use rustc_middle::mono::Visibility as V;
        let mul = seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, 3764428897626141790));
        if !int_only && mul.is_none() { refuse("missing tracked f128 Mul"); }
        let mut stage = seen;
        if let Some(mul) = mul { stage.remove(&mul); }
        stage.remove(&div);
        stage.retain(|i| owners.contains_key(i));
        let mut groups = BTreeMap::<u8, Vec<(Instance<'tcx>, FL)>>::new();
        let reuse_div = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_REUSE_DIV");
        let shared: BTreeSet<_> = include_str!("quad_fmod_shared_div.txt").lines().collect();
        let mut reused = BTreeSet::new();
        for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
            for (item, attrs) in cgu.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(i) = item else { continue };
                if !stage.contains(&i) { continue; }
                let group = cgu.name().as_str().strip_prefix("compiler_builtins.194c668b7234616b-cgu.")
                    .and_then(|n| n.parse::<u8>().ok()).unwrap_or_else(|| refuse("changed fmod CGU owner"));
                let linkage = match (attrs.linkage, attrs.visibility) {
                    (RL::WeakAny, V::Default) => FL::Weak,
                    (RL::Internal, _) => FL::Local,
                    (RL::External, V::Hidden | V::Default) => FL::Hidden,
                    _ => refuse("unexpected fmod linkage"),
                };
                if reuse_div {
                    let name = crate::instance_symbol_name(tcx, i);
                    let row = format!("{group:02}\t{name}");
                    if shared.contains(row.as_str()) {
                        if linkage != FL::Hidden || crate::abi::has_direct_fmod_quad(tcx, cx.fn_abi_of_instance(i, ty::List::empty()))
                            || !reused.insert(row)
                        { refuse("unexpected shared Div provider or ABI"); }
                        continue;
                    }
                }
                groups.entry(group).or_default().push((i, linkage));
            }
        }
        if reuse_div {
            if reused.len() != 26 || reused.iter().map(String::as_str).ne(shared) { refuse("changed shared Div owners"); }
            for row in reused { eprintln!("QFM_SHARED_DIV\t{row}"); }
        }
        crate::driver::audit_original_fmod_stage(tcx, stage, div, mul, groups, int_only)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        if int_only { tcx.dcx().fatal("QFM_INT_OBJECTS_END: selected original integer objects only; no archive"); }
        tcx.dcx().fatal("QFM_STAGE_END: original fmod subsets compiled in memory; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_FMOD_MUL") {
        use rustc_attr_ir::Linkage as RL;
        use rustc_middle::mono::Visibility as V;
        let mul = seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, 3764428897626141790))
            .unwrap_or_else(|| refuse("missing tracked f128 Mul"));
        let mut root = None;
        for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
            for (item, attrs) in cgu.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(i) = item else { continue };
                if crate::instance_symbol_name(tcx, i) == "__multf3"
                    && (!cgu.name().as_str().ends_with("-cgu.12")
                        || attrs.linkage != RL::WeakAny || attrs.visibility != V::Default
                        || quad_instance_hash(tcx, i) != (1822944698280730987, 274921645849867640)
                        || !i.args.is_empty() || root.replace(i).is_some())
                { refuse("changed exact weak f128 Mul provider"); }
            }
        }
        let root = root.unwrap_or_else(|| refuse("missing exact weak f128 Mul provider"));
        let body = tcx.instance_mir(mul.def);
        let direct = |p: &Place<'tcx>, n| p.projection.is_empty() && p.local.index() == n;
        let operand = |op: &Operand<'tcx>, n| matches!(op, Operand::Copy(p) | Operand::Move(p) if direct(p, n));
        if body.arg_count != 2 || body.basic_blocks.len() != 1 || body.local_decls.len() != 3
            || body.local_decls.iter().any(|d| d.ty != tcx.types.f128)
            || !matches!(body.basic_blocks[START_BLOCK].terminator().kind, TerminatorKind::Return)
            || !matches!(body.basic_blocks[START_BLOCK].statements.as_slice(), [stmt]
                if matches!(&stmt.kind, StatementKind::Assign(pair)
                    if direct(&pair.0, 0) && matches!(&pair.1, Rvalue::BinaryOp(BinOp::Mul, ops)
                        if operand(&ops.0, 1) && operand(&ops.1, 2))))
        { refuse("changed tracked Mul MIR"); }
        crate::driver::audit_original_tracked_quad(tcx, &[(mul, root, BinOp::Mul, "__multf3", "mul-12.o")],
            "QFM_MUL_NATIVE", Some("fmod-mul-witness")).unwrap_or_else(|e| refuse(&e.to_string()));
    }
    tcx.dcx().fatal("QFM_END: original fmod census and selected witness only; no fmod object or archive");
}

// Read-only census for the original complex division aggregate boundary.
#[cfg(all(target_os = "linux", forge_pinned_nov09, feature = "backend"))]
fn audit_original_complex_owners<'tcx>(tcx: TyCtxt<'tcx>, div: Instance<'tcx>) -> ! {
    use rustc_middle::mono::MonoItem;
    use std::collections::{BTreeSet, BTreeMap};
    use std::fmt::Write as _;

    let refuse = |msg: &str| -> ! { tcx.dcx().fatal(format!("original complex division census: {msg}")) };
    let env = ty::TypingEnv::fully_monomorphized();
    let cx = FullyMonomorphizedLayoutCx(tcx);
    let identity = |i: Instance<'tcx>| {
        let (krate, item) = quad_instance_hash(tcx, i);
        let args = tcx.normalize_erasing_regions(env, ty::Unnormalized::new_wip(i.args));
        format!("{krate}:{item}:{:?}:{args:?}", std::mem::discriminant(&i.def))
    };
    let mut owners = FxHashMap::<_, Vec<_>>::default();
    let mut public = None;
    let mut generic = None;
    for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
        for (item, attrs) in cgu.items_in_deterministic_order(tcx) {
            let MonoItem::Fn(i) = item else { continue };
            let name = crate::instance_symbol_name(tcx, i);
            if name == "__rust_divtc3" && (attrs.linkage != rustc_attr_ir::Linkage::WeakAny
                || public.replace(i).is_some())
            { refuse("expected one original weak __rust_divtc3 export"); }
            if quad_instance_hash(tcx, i) == (1822944698280730987, 11378569037821927640)
                && i.args.len() == 1 && i.args.type_at(0) == tcx.types.f128
                && (!cgu.name().as_str().ends_with("-cgu.06") || generic.replace(i).is_some())
            { refuse("expected one original .06 generic complex_div<f128>"); }
            owners.entry(i).or_default().push(format!("{}\t{:?}\t{:?}\t{name}",
                cgu.name(), attrs.linkage, attrs.visibility));
        }
    }
    let Some(public) = public else { refuse("missing weak public root"); };
    let Some(generic) = generic else { refuse("missing exact generic root"); };
    let mut ledger = blake3::Hasher::new();
    let constructor = owners.keys().copied().find(|&i| {
        quad_instance_hash(tcx, i) == (487512371845802820, 11276200627553064783)
            && i.args.len() == 1 && i.args.type_at(0) == tcx.types.f128
    }).unwrap_or_else(|| refuse("missing exact Complex constructor"));
    for (label, root, argc) in [("public", public, 4), ("generic", generic, 4), ("constructor", constructor, 2)] {
        use rustc_target::callconv::PassMode;
        let abi = cx.fn_abi_of_instance(root, ty::List::empty());
        let layout = abi.ret.layout;
        let ty::Adt(adt, args) = *layout.ty.kind() else { refuse("expected concrete Complex return"); };
        if abi.conv != rustc_abi::CanonAbi::Rust || abi.c_variadic || abi.can_unwind
            || abi.args.len() != argc || !abi.args.iter().all(|a| a.layout.ty == tcx.types.f128
                && a.layout.size.bytes() == 16 && a.layout.align.bytes() == 16 && matches!(a.mode, PassMode::Direct(_)))
            || !matches!(abi.ret.mode, PassMode::Indirect { .. }) || !adt.is_struct() || args.type_at(0) != tcx.types.f128
            || tcx.item_name(adt.did()).as_str() != "Complex" || adt.non_enum_variant().fields.len() != 2
            || !adt.non_enum_variant().fields.iter().map(|field| field.name.as_str()).eq(["re", "im"])
            || layout.size.bytes() != 32 || layout.align.bytes() != 16
            || !(0..2).all(|i| layout.fields.offset(i).bytes() == (16 * i) as u64 && layout.field(&cx, i).ty == tcx.types.f128)
        { refuse("changed original Complex<f128> argument or aggregate ABI"); }
        if label != "constructor" {
            let record = format!("QCD_SRET\t{label}\t{}\t32\t16\tre@0/f128\tim@16/f128", identity(root));
            ledger.update(record.as_bytes());
            ledger.update(b"\n");
            eprintln!("{record}");
        }
    }
    let mut work = vec![public];
    let mut seen = FxHashSet::default();
    let mut rows = BTreeSet::new();
    let mut identities = BTreeMap::new();
    let mut div_sites = BTreeSet::new();
    while let Some(i) = work.pop() {
        if !seen.insert(i) { continue; }
        if seen.len() > 512 { refuse("unexpected original complex division expansion"); }
        let key = identity(i);
        if identities.insert(key.clone(), i).is_some() { refuse("non-unique typed owner identity"); }
        let abi = cx.fn_abi_of_instance(i, ty::List::empty());
        let mut abi_text = format!("{:?}/{}/{}", abi.conv, abi.c_variadic, abi.can_unwind);
        for a in std::iter::once(&abi.ret).chain(&abi.args) {
            write!(abi_text, "\t{:?}/{:?}/{}/{}", a.layout.ty, a.mode, a.layout.size.bytes(), a.layout.align.bytes()).unwrap();
        }
        rows.insert(format!("N\t{key}\t{}\t{abi_text}", tcx.def_path_str(i.def_id())));
        let Some(original) = owners.get(&i) else {
            rows.insert(format!("O\t{key}\tNO_ORIGINAL_ITEM"));
            continue;
        };
        for owner in original { rows.insert(format!("O\t{key}\t{owner}")); }
        if i == div { continue; }
        let body = tcx.instance_mir(i.def);
        let norm = |t| i.instantiate_mir_and_normalize_erasing_regions(tcx, env, ty::EarlyBinder::bind(tcx, t));
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            for (idx, stmt) in block.statements.iter().enumerate() {
                if let StatementKind::Assign(pair) = &stmt.kind
                    && let Rvalue::BinaryOp(op, operands) = &pair.1
                    && norm(operands.0.ty(body, tcx)) == tcx.types.f128
                {
                    rows.insert(format!("F\t{key}\t{}\t{idx}\t{op:?}", bb.index()));
                }
            }
            let func = match &block.terminator().kind {
                TerminatorKind::Call { func, .. } => func,
                TerminatorKind::TailCall { .. } | TerminatorKind::InlineAsm { .. } => refuse("unreviewed complex tail call or assembly"),
                _ => continue,
            };
            let ty::FnDef(def, args) = *norm(func.ty(body, tcx)).kind() else { refuse("unresolved direct call"); };
            let args = args.no_bound_vars().unwrap_or_else(|| refuse("bound call arguments"));
            let target = Instance::try_resolve(tcx, env, def, args).ok().flatten()
                .unwrap_or_else(|| refuse("missing exact callee"));
            if target == div {
                if i != generic || !matches!(bb.index(), 19 | 25) || !div_sites.insert(bb.index()) {
                    refuse("changed original complex Div site");
                }
            }
            rows.insert(format!("E\t{key}\t{}\t{}", bb.index(), identity(target)));
            work.push(target);
        }
    }
    if !seen.contains(&generic) || !div_sites.iter().copied().eq([19, 25]) {
        refuse("missing exact complex division routes to Div");
    }
    for row in rows {
        ledger.update(b"QCD_ROW\t"); ledger.update(row.as_bytes()); ledger.update(b"\n");
        eprintln!("QCD_ROW\t{row}");
    }
    if ledger.finalize().to_hex().as_str() != "c8a02acfbc5e1d13c62861723f7d358725e66777b05a0af7aa118756181ef942"
    { refuse("changed exact complex owner ledger"); }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_SIGN") {
        let items = [
            ((1822944698280730987, 103867632788568271), "External", "Hidden", Linkage::Hidden),
            ((1822944698280730987, 5905455496482300099), "External", "Hidden", Linkage::Hidden),
            ((487512371845802820, 16386832012849589947), "Internal", "Default", Linkage::Local),
            ((487512371845802820, 7378564925246439803), "Internal", "Default", Linkage::Local),
        ].map(|(hash, rust_linkage, visibility, linkage)| {
            let mut matches = seen.iter().copied().filter(|&i| quad_instance_hash(tcx, i) == hash);
            let root = matches.next().unwrap_or_else(|| refuse("missing original sign owner"));
            let name = crate::instance_symbol_name(tcx, root);
            let row = format!("compiler_builtins.194c668b7234616b-cgu.00\t{rust_linkage}\t{visibility}\t{name}");
            if matches.next().is_some() || !root.args.is_empty() || !owners.get(&root).is_some_and(|rows| rows.as_slice() == [row]) {
                refuse("changed original sign owner");
            }
            (root, linkage)
        });
        crate::driver::audit_complex_sign(tcx, items).unwrap_or_else(|e| refuse(&e.to_string()));
        tcx.dcx().fatal("QCD_SIGN_END: private original sign witness only; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB") {
        let exact = |hash, group, rust_linkage, visibility, args: &[Ty<'tcx>], erased_lifetime: bool| {
            let mut matches = seen.iter().copied().filter(|&i| quad_instance_hash(tcx, i) == hash
                && if erased_lifetime {
                    i.args.len() == 1 && matches!(i.args[0].kind(), ty::GenericArgKind::Lifetime(_))
                } else {
                    i.args.len() == args.len()
                        && args.iter().enumerate().all(|(j, &t)| i.args[j].as_type() == Some(t))
                });
            let item = matches.next().unwrap_or_else(|| refuse("missing original ilogb owner"));
            let name = crate::instance_symbol_name(tcx, item);
            let row = format!("compiler_builtins.194c668b7234616b-cgu.{group}\t{rust_linkage}\t{visibility}\t{name}");
            if matches.next().is_some()
                || !owners.get(&item).is_some_and(|rows| {
                    rows.as_slice() == std::slice::from_ref(&row)
                        || (hash == (487512371845802820, 13708080974298269668)
                            && group == "02" && rows.len() == 2 && rows.contains(&row)
                            && rows.contains(&row.replacen("cgu.02", "cgu.01", 1)))
                })
            { refuse(&format!("changed ilogb owner: {row}")); }
            item
        };
        let libm = |id, group, args: &[Ty<'tcx>]| exact((1822944698280730987, id), group, "External", "Hidden", args, false);
        let core_local = |id, group, args: &[Ty<'tcx>]| exact((487512371845802820, id), group, "Internal", "Default", args, false);
        let groups = [
            (12, [
                (libm(16968266889656240268, "12", &[tcx.types.f128]), Linkage::Hidden),
                (core_local(7202065680389426667, "12", &[tcx.types.f64]), Linkage::Local),
                (core_local(17359807457141687319, "12", &[tcx.types.f64]), Linkage::Local),
            ]),
            (0, [
                (libm(16999325499369699601, "00", &[]), Linkage::Hidden),
                (libm(11046709609127494777, "00", &[tcx.types.f128]), Linkage::Hidden),
                (exact((487512371845802820, 18445420168947002041), "00", "External", "Hidden", &[], false), Linkage::Hidden),
            ]),
        ];
        let native = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_ILOGB_OBJECTS");
        let mut providers = Vec::new();
        let cgu = |group| match group {
            2 => "02", 3 => "03", 5 => "05", 7 => "07", 11 => "11", 14 => "14",
            _ => refuse("unexpected ilogb provider group"),
        };
        if native {
            let hidden = |id, group, args: &[Ty<'tcx>]| exact((487512371845802820, id), group, "External", "Hidden", args, false);
            for (group, id) in [
                (3, 9596265461923456725), (3, 9645556352099815352), (5, 6238859211219509896),
                (11, 8125317446659642735), (11, 11392991731217861410),
                (14, 10806930333002791949), (14, 11889346128703183260),
                (14, 10164697932619394696), (14, 12317277108416977915), (14, 2321795865188689419),
            ] {
                providers.push((group, hidden(id, cgu(group), &[]), Linkage::Hidden));
            }
            for (group, id) in [
                (2, 1326075935214418745), (2, 13708080974298269668), (5, 16175098008761838691),
                (7, 2329740823096113163), (11, 8462347632075224903), (11, 307610323364425887),
            ] {
                providers.push((group, core_local(id, cgu(group), &[]), Linkage::Local));
            }
            let unit = tcx.types.unit;
            providers.extend([
                (1, libm(16966195933744972982, "01", &[tcx.types.u32, tcx.types.u128]), Linkage::Hidden),
                (1, libm(12201230169226862221, "01", &[]), Linkage::Hidden),
                (2, hidden(5124113910302118769, "02", &[unit]), Linkage::Hidden),
                (2, core_local(8057684522280017279, "02", &[unit]), Linkage::Local),
                (2, core_local(11014201092291931442, "02", &[unit, unit]), Linkage::Local),
                (7, exact((487512371845802820, 10750760488196118222), "07", "External", "Hidden", &[], true), Linkage::Hidden),
            ]);
        }
        crate::driver::audit_complex_ilogb_stage(tcx, groups, native.then_some(providers))
            .unwrap_or_else(|e| refuse(&e.to_string()));
        if native { tcx.dcx().fatal("QCD_ILOGB_OBJECTS_END: private original exponent witnesses only; no archive"); }
        tcx.dcx().fatal("QCD_ILOGB_END: original ilogb compiled in memory; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_FINITE") {
        let exact = |hash, group, rust_linkage, visibility, generic: bool| {
            let mut matches = seen.iter().copied().filter(|&i| quad_instance_hash(tcx, i) == hash
                && if generic { i.args.len() == 1 && i.args.type_at(0) == tcx.types.f128 } else { i.args.is_empty() });
            let item = matches.next().unwrap_or_else(|| refuse("missing finite/max owner"));
            let name = crate::instance_symbol_name(tcx, item);
            let row = format!("compiler_builtins.194c668b7234616b-cgu.{group}\t{rust_linkage}\t{visibility}\t{name}");
            if matches.next().is_some()
                || !owners.get(&item).is_some_and(|rows| rows.as_slice() == std::slice::from_ref(&row))
            { refuse(&format!("changed finite/max owner: {row}")); }
            item
        };
        let hidden = |id, generic| exact((1822944698280730987, id), "00", "External", "Hidden", generic);
        let local = |id| exact((487512371845802820, id), "00", "Internal", "Default", false);
        let weak = |name, group| {
            let mut found = owners.iter().filter_map(|(&i, rows)|
                (crate::instance_symbol_name(tcx, i) == name).then_some((i, rows)));
            let (item, rows) = found.next().unwrap_or_else(|| refuse("missing finite/max comparison provider"));
            let row = format!("compiler_builtins.194c668b7234616b-cgu.{group}\tWeakAny\tDefault\t{name}");
            if found.next().is_some() || !item.args.is_empty() || rows.as_slice() != [row] {
                refuse("changed finite/max comparison provider");
            }
            item
        };
        let lt = local(5827455342702129899);
        let nan = local(12008989746701287641);
        let mul = exact((487512371845802820, 3764428897626141790), "12", "External", "Hidden", false);
        let abs = hidden(103867632788568271, false);
        let items = [
            (hidden(15448661375758580420, true), Linkage::Hidden),
            (hidden(2737368899388052745, true), Linkage::Hidden),
            (hidden(9103003992500631827, false), Linkage::Hidden),
            (hidden(16503911257891525226, true), Linkage::Hidden),
            (lt, Linkage::Local),
            (nan, Linkage::Local),
        ];
        let routes = [(lt, weak("__lttf2", "12"), BinOp::Lt), (nan, weak("__netf2", "15"), BinOp::Ne)];
        crate::driver::audit_complex_finite(tcx, items, routes, abs, mul)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        tcx.dcx().fatal("QCD_FINITE_END: private original finite/max witness only; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE") {
        let exact = |hash, group, args: Option<[Ty<'tcx>; 2]>| {
            let mut matches = seen.iter().copied().filter(|&i| quad_instance_hash(tcx, i) == hash
                && args.is_none_or(|types| i.args.len() == types.len()
                    && types.into_iter().enumerate().all(|(j, t)| i.args.type_at(j) == t)));
            let root = matches.next().unwrap_or_else(|| refuse("missing scaling owner"));
            let name = crate::instance_symbol_name(tcx, root);
            let expected = format!("compiler_builtins.194c668b7234616b-cgu.{group}\tExternal\tHidden\t{name}");
            if matches.next().is_some() || !owners.get(&root).is_some_and(|rows| rows.as_slice() == [expected]) {
                refuse(&format!("changed scaling owner {hash:?} .{group} {args:?}"));
            }
            root
        };
        let scale = exact((1822944698280730987, 3863588873522121138), "09", None);
        let assign = exact((487512371845802820, 7874044970876521936), "12", None);
        let mul = exact((487512371845802820, 3764428897626141790), "12", None);
        let parts = exact((1822944698280730987, 1251058491200387584), "00", None);
        let providers = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_SCALE_OBJECTS").then(|| [
            (0, parts),
            (0, exact((1822944698280730987, 17590633265264641392), "00", None)),
            (0, exact((487512371845802820, 18169631924350735896), "00", None)),
            (1, exact((1822944698280730987, 16966195933744972982), "01", Some([tcx.types.u128, tcx.types.u32]))),
            (1, exact((1822944698280730987, 619638542258826904), "01", None)),
            (3, exact((487512371845802820, 18376136668546734296), "03", None)),
            (14, exact((487512371845802820, 15978961745695964364), "14", None)),
            (14, exact((487512371845802820, 632973982115571027), "14", None)),
            (14, exact((487512371845802820, 12317277108416977915), "14", None)),
        ]);
        crate::driver::audit_complex_scale(tcx, scale, assign, mul, parts, providers)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        if providers.is_some() {
            tcx.dcx().fatal("QCD_SCALE_OBJECTS_END: private scaling witnesses only; no archive");
        }
        tcx.dcx().fatal("QCD_SCALE_END: original scale root compiled in memory; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP") {
        let routes = [
            (12008989746701287641, BinOp::Ne, "__netf2", "15", 1, true, "is-nan.o"),
            (17561410720250438643, BinOp::Eq, "__eqtf2", "04", 2, true, "is-infinite.o"),
            (5870851451869206294, BinOp::Ne, "__netf2", "15", 1, false, "ne.o"),
            (5827455342702129899, BinOp::Lt, "__lttf2", "12", 1, false, "lt.o"),
        ];
        // Membership, ABI, linkage and scalar operation sites are covered by the
        // sealed census above. Each comparator has one original weak
        // provider, not an inferred compiler helper or LLVM import.
        let routes = routes.map(|(id, op, provider, group, edges, scalar, file)| {
            let mut callers = seen.iter().copied().filter(|&i|
                quad_instance_hash(tcx, i) == (487512371845802820, id));
            let caller = callers.next().unwrap_or_else(|| refuse("missing complex comparison leaf"));
            if callers.next().is_some() || !caller.args.is_empty() || !owners.get(&caller).is_some_and(|v| v.len() == 1) {
                refuse("changed complex comparison leaf ownership");
            }
            let mut providers = owners.iter().filter_map(|(&i, v)|
                (crate::instance_symbol_name(tcx, i) == provider).then_some((i, v)));
            let (root, v) = providers.next().unwrap_or_else(|| refuse("missing original weak comparator"));
            if providers.next().is_some() || !root.args.is_empty() || !matches!(v.as_slice(), [row] if
                row == &format!("compiler_builtins.194c668b7234616b-cgu.{group}\tWeakAny\tDefault\t{provider}"))
            { refuse(&format!("changed original weak comparator {provider} owner: {v:?}")); }
            (caller, root, op, edges, scalar, file)
        });
        let trait_leaf = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_CMP_TRAIT").then(|| {
            let candidate = |key, linkage, visibility| {
                let mut roots = seen.iter().copied().filter(|&i| quad_instance_hash(tcx, i) == key);
                let item = roots.next().unwrap_or_else(|| refuse("missing original infinity owner"));
                let name = crate::instance_symbol_name(tcx, item);
                let row = format!("compiler_builtins.194c668b7234616b-cgu.00\t{linkage}\t{visibility}\t{name}");
                if roots.next().is_some() || !item.args.is_empty()
                    || !owners.get(&item).is_some_and(|v| v.as_slice() == [row])
                { refuse("changed original infinity owner"); }
                item
            };
            let outer = candidate((1822944698280730987, 8600511502823749068), "External", "Hidden");
            let inner = candidate((487512371845802820, 17561410720250438643), "Internal", "Default");
            if inner != routes[1].0 { refuse("changed original infinity helper"); }
            outer
        });
        crate::driver::audit_complex_comparisons(tcx, routes, trait_leaf)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        tcx.dcx().fatal("QCD_CMP_END: exact comparison witnesses only; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE") {
        use forge_ir::Linkage as FL;
        use rustc_attr_ir::Linkage as RL;
        use rustc_middle::mono::Visibility as V;
        let tracked = [13232184085885024236, 1277883460860769509, 3764428897626141790].map(|id|
            seen.iter().copied().find(|&i| quad_instance_hash(tcx, i) == (487512371845802820, id))
                .unwrap_or_else(|| refuse("missing original tracked arithmetic import")));
        let mut types = seen;
        for i in tracked.into_iter().chain([div]) { types.remove(&i); }
        let mut items = Vec::new();
        for cgu in tcx.collect_and_partition_mono_items(()).codegen_units {
            if cgu.name().as_str() != "compiler_builtins.194c668b7234616b-cgu.06" { continue; }
            for (item, attrs) in cgu.items_in_deterministic_order(tcx) {
                let MonoItem::Fn(i) = item else { continue; };
                if !types.contains(&i) { continue; }
                let linkage = match (attrs.linkage, attrs.visibility) {
                    (RL::WeakAny, V::Default) if i == public => FL::Weak,
                    (RL::Internal, V::Default) => FL::Local,
                    _ => refuse("changed complex boundary linkage"),
                };
                items.push((i, linkage));
            }
        }
        if items.len() != 4 { refuse("changed complex boundary owners"); }
        let witness = crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_STAGE_OBJECT");
        crate::driver::audit_complex_boundary(tcx, public, generic, div, tracked, types, &items, witness)
            .unwrap_or_else(|e| refuse(&e.to_string()));
        if witness { tcx.dcx().fatal("QCD_STAGE_OBJECT_END: private original complex division witness only; no archive"); }
        tcx.dcx().fatal("QCD_STAGE_END: original complex division boundary in memory only; no archive");
    }
    if crate::env_flag("FORGE_AUDIT_PINNED_QUAD_COMPLEX_CONSTRUCTOR") {
        if !seen.contains(&constructor) || !owners.get(&constructor).is_some_and(|v| {
            let name = crate::instance_symbol_name(tcx, constructor);
            matches!(v.as_slice(), [s] if s == &format!("compiler_builtins.194c668b7234616b-cgu.08\tExternal\tHidden\t{name}"))
        }) { refuse("unexpected original constructor source owner"); }
        let body = tcx.instance_mir(constructor.def);
        let block = &body.basic_blocks[START_BLOCK];
        let local = |p: &Place<'tcx>, id| p.projection.is_empty() && p.local.index() == id;
        let operand = |o: &Operand<'tcx>, n| matches!(o, Operand::Copy(p) | Operand::Move(p) if local(p, n));
        if body.arg_count != 2 || body.basic_blocks.len() != 1
            || !matches!(block.terminator().kind, TerminatorKind::Return)
            || !matches!(block.statements.as_slice(), [stmt] if matches!(&stmt.kind,
                StatementKind::Assign(pair) if local(&pair.0, 0)
                    && matches!(&pair.1, Rvalue::Aggregate(kind, fields)
                        if matches!(&**kind, rustc_middle::mir::AggregateKind::Adt(_, variant, _, _, None) if variant.index() == 0)
                        && fields.len() == 2 && fields.iter().zip([1, 2]).all(|(f,n)| operand(f,n)))))
        { refuse(&format!("changed Complex constructor MIR: {:?}", block.statements)); }
        crate::driver::audit_complex_constructor(tcx, constructor).unwrap_or_else(|e| refuse(&e.to_string()));
    }
    tcx.dcx().fatal("QCD_END: original complex division owners and aggregate ABI; no complex object or archive");
}
