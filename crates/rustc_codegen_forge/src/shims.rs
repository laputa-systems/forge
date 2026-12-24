//! Synthesized functions: the C `main` entry wrapper and the allocator shim.

use forge_ir::builder::FunctionBuilder;
use forge_ir::{Function, Linkage, Signature, Symbol as IrSym, Type};
use rustc_ast::expand::allocator::{
    AllocatorMethod, AllocatorTy, NO_ALLOC_SHIM_IS_UNSTABLE, SpecialAllocatorMethod, default_fn_name, global_fn_name,
};
use rustc_attr_ir::lang_items::LangItem;
use rustc_middle::ty::{self, Instance};
use rustc_session::config::EntryFnType;
use rustc_span::DUMMY_SP;
use rustc_symbol_mangling::mangle_internal_symbol;

use crate::base::ModuleCx;

pub(crate) fn maybe_create_entry_wrapper(mcx: &mut ModuleCx<'_>, is_primary_cgu: bool) {
    let tcx = mcx.tcx;
    let Some((main_def_id, EntryFnType::Main { sigpipe })) = tcx.entry_fn(()) else { return };
    if main_def_id.is_local() {
        let instance = Instance::mono(tcx, main_def_id);
        let name = crate::instance_symbol_name(tcx, instance);
        match mcx.module.decls.func_by_name(name) {
            Some(id) if mcx.module.decls.func(id).linkage.is_definition() => {}
            _ => return,
        }
    } else if !is_primary_cgu {
        return;
    }

    let main_ret_ty = tcx.fn_sig(main_def_id).no_bound_vars().unwrap().output();
    let main_ret_ty = tcx.normalize_erasing_regions(
        ty::TypingEnv::fully_monomorphized(),
        ty::Unnormalized::new_wip(main_ret_ty.no_bound_vars().unwrap()),
    );

    let ptr = Type::I64;
    let needs_argc_argv = tcx.sess.target.options.main_needs_argc_argv;
    let cmain_sig = if needs_argc_argv {
        Signature::new(&[Type::I32, ptr], &[Type::I32])
    } else {
        Signature::new(&[], &[Type::I32])
    };
    let entry_name = tcx.sess.target.options.entry_name.as_ref();
    if mcx.module.decls.func_by_name(entry_name).is_some()
        || mcx.module.decls.data_by_name(entry_name).is_some()
    {
        let mut diag = tcx.dcx().struct_span_fatal(
            tcx.def_span(main_def_id),
            format!("entry symbol `{entry_name}` declared multiple times"),
        );
        diag.help(
            "did you use `#[no_mangle]` on `fn main`? Use `#![no_main]` to suppress the usual Rust-generated entry point",
        );
        diag.emit();
    }
    let cmain_id = mcx.module.declare_func(entry_name, cmain_sig.clone(), Linkage::Export);

    let main_instance = Instance::mono(tcx, main_def_id);
    let main_id = mcx.get_func(main_instance);

    let start_def_id = tcx.require_lang_item(LangItem::Start, DUMMY_SP);
    let start_instance = Instance::expect_resolve(
        tcx,
        ty::TypingEnv::fully_monomorphized(),
        start_def_id,
        tcx.mk_args(&[main_ret_ty.into()]),
        DUMMY_SP,
    );
    let start_id = mcx.get_func(start_instance);
    let start_rets: Vec<Type> = mcx.module.decls.func(start_id).sig.returns.iter().map(|r| r.ty).collect();

    let mut func = Function::new(entry_name, cmain_sig);
    let mut ssa = std::mem::take(&mut mcx.ssa);
    {
        let mut b = FunctionBuilder::new(&mut func, &mut ssa);
        let block = b.create_block();
        let (argc, argv) = if needs_argc_argv {
            let argc = b.append_block_param(block, Type::I32);
            let argv = b.append_block_param(block, ptr);
            b.switch_to_block(block);
            b.seal_block(block);
            (b.int_cast(argc, ptr, true), argv)
        } else {
            b.switch_to_block(block);
            b.seal_block(block);
            (b.iconst(ptr, 0), b.iconst(ptr, 0))
        };
        let sigpipe = b.iconst(Type::I8, sigpipe as i64);
        let main_addr = b.symbol_addr(IrSym::Func(main_id), 0);
        let call = b.call(start_id, &[main_addr, argc, argv, sigpipe], &start_rets);
        let r = b.func.first_result(call);
        let r = b.int_cast(r, Type::I32, true);
        b.ret(&[r]);
        b.finalize();
    }
    mcx.ssa = ssa;
    mcx.module.define_func(cmain_id, func);
}

pub(crate) fn codegen_allocator(mcx: &mut ModuleCx<'_>, methods: &[AllocatorMethod]) {
    let tcx = mcx.tcx;
    let ptr = Type::I64;
    for method in methods {
        let mut params = Vec::new();
        for input in method.inputs.iter() {
            match input.ty {
                AllocatorTy::Layout => {
                    params.push(ptr);
                    params.push(ptr);
                }
                AllocatorTy::Ptr | AllocatorTy::Usize => params.push(ptr),
                AllocatorTy::Never | AllocatorTy::ResultPtr | AllocatorTy::Unit => panic!("invalid allocator arg"),
            }
        }
        let returns: Vec<Type> = match method.output {
            AllocatorTy::ResultPtr => vec![ptr],
            AllocatorTy::Never | AllocatorTy::Unit => vec![],
            _ => panic!("invalid allocator output"),
        };
        let sig = Signature::new(&params, &returns);
        let wrapper = mangle_internal_symbol(tcx, &global_fn_name(method.name));
        let callee = mangle_internal_symbol(tcx, &default_fn_name(method.name));
        // std's `System` is the C allocator for alignments up to 16: the
        // shim tests the alignment itself and jumps to `malloc`, `free` or
        // `realloc`, instead of to `__rdl_*`, which does the same after
        // one more jump (every allocation of the libraries comes here).
<<<<<<< HEAD
        let fast = if crate::driver::system_malloc_fast_path(tcx) { method.special } else { None };
        match fast {
            Some(SpecialAllocatorMethod::Alloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "malloc", Some(1), &[0]),
            Some(SpecialAllocatorMethod::Dealloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "free", None, &[0]),
            Some(SpecialAllocatorMethod::Realloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "realloc", Some(2), &[0, 3]),
            _ => create_wrapper_function(mcx, sig, &wrapper, &callee),
||||||| 81cc71ec
        if let Some(special) = method.special && crate::driver::windows_heap_shim(tcx) {
            create_windows_heap_wrapper(mcx, sig, &wrapper, &callee, special);
            continue;
        }
        let fast = if crate::driver::system_malloc_fast_path(tcx) { method.special } else { None };
        match fast {
            Some(SpecialAllocatorMethod::Alloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "malloc", Some(1), &[0]),
            Some(SpecialAllocatorMethod::Dealloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "free", None, &[0]),
            Some(SpecialAllocatorMethod::Realloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "realloc", Some(2), &[0, 3]),
            _ => create_wrapper_function(mcx, sig, &wrapper, &callee),
=======
        if let Some(special) = method.special && crate::driver::windows_heap_shim(tcx) {
            create_windows_heap_wrapper(mcx, sig, &wrapper, &callee, special);
        } else {
            let fast = if crate::driver::system_malloc_fast_path(tcx) { method.special } else { None };
            match fast {
                Some(SpecialAllocatorMethod::Alloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "malloc", Some(1), &[0]),
                Some(SpecialAllocatorMethod::Dealloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "free", None, &[0]),
                Some(SpecialAllocatorMethod::Realloc) => create_fast_wrapper(mcx, sig, &wrapper, &callee, "realloc", Some(2), &[0, 3]),
                _ => create_wrapper_function(mcx, sig, &wrapper, &callee),
            }
        }
        // What `alloc` declares: the allocator does not unwind; the handler
        // of allocation errors does not return, but may panic. These are the
        // definitions, which settle it when modules are merged.
        for name in [&wrapper, &callee] {
            let id = mcx.module.decls.func_by_name(name).expect("declared by the wrapper");
            let decl = &mut mcx.module.decls.funcs[id.index()];
            decl.nounwind = method.special.is_some();
            decl.noreturn = matches!(method.output, AllocatorTy::Never) && !mcx.unwind;
>>>>>>> upstream/main
        }
    }
    // Marker symbol checked by liballoc.
    let id = mcx.module.declare_func(&mangle_internal_symbol(tcx, NO_ALLOC_SHIM_IS_UNSTABLE), Signature::default(), Linkage::Export);
<<<<<<< HEAD
    let mut func = Function::new(mcx.module.decls.func(id).name.clone(), Signature::default());
||||||| 81cc71ec
    let mut func = Function::new_with_ptr(mcx.module.decls.func(id).name.clone(), Signature::default(), mcx.module.decls.ptr_32);
=======
    mcx.module.decls.funcs[id.index()].nounwind = true;
    let mut func = Function::new_with_ptr(mcx.module.decls.func(id).name.clone(), Signature::default(), mcx.module.decls.ptr_32);
>>>>>>> upstream/main
    let mut ssa = std::mem::take(&mut mcx.ssa);
    {
        let mut b = FunctionBuilder::new(&mut func, &mut ssa);
        let block = b.create_block();
        b.switch_to_block(block);
        b.seal_block(block);
        b.ret(&[]);
        b.finalize();
    }
    mcx.ssa = ssa;
    mcx.module.define_func(id, func);
}

/// `wrapper(args)`: `fast(args[fast_args])` when the argument `align` (if
/// any) is at most 16, `slow(args)` otherwise.
fn create_fast_wrapper(
    mcx: &mut ModuleCx<'_>,
    sig: Signature,
    wrapper: &str,
    slow: &str,
    fast: &str,
    align: Option<usize>,
    fast_args: &[usize],
) {
    let rets: Vec<Type> = sig.returns.iter().map(|r| r.ty).collect();
    let fast_params: Vec<Type> = fast_args.iter().map(|&k| sig.params[k].ty).collect();
    let wrapper_id = mcx.module.declare_func(wrapper, sig.clone(), Linkage::Export);
    let slow_id = mcx.module.declare_func(slow, sig.clone(), Linkage::Import);
    let fast_id = mcx.module.declare_func(fast, Signature::new(&fast_params, &rets), Linkage::Import);
    for id in [slow_id, fast_id] {
        mcx.module.decls.funcs[id.index()].nounwind = true;
    }
    let mut func = Function::new(wrapper, sig.clone());
    let mut ssa = std::mem::take(&mut mcx.ssa);
    {
        let mut b = FunctionBuilder::new(&mut func, &mut ssa);
        let block = b.create_block();
        let args: Vec<_> = sig.params.iter().map(|p| b.append_block_param(block, p.ty)).collect();
        b.switch_to_block(block);
        b.seal_block(block);
        let fargs: Vec<_> = fast_args.iter().map(|&k| args[k]).collect();
        if let Some(a) = align {
            let (fb, sb) = (b.create_block(), b.create_block());
            let small = b.icmp_imm(forge_ir::IntCC::Ule, args[a], 16);
            b.brif(small, fb, &[], sb, &[]);
            b.switch_to_block(sb);
            b.seal_block(sb);
            let call = b.call(slow_id, &args, &rets);
            let results: Vec<_> = b.func.inst_results(call).collect();
            b.ret(&results);
            b.switch_to_block(fb);
            b.seal_block(fb);
        }
        let call = b.call(fast_id, &fargs, &rets);
        let results: Vec<_> = b.func.inst_results(call).collect();
        b.ret(&results);
        b.finalize();
    }
    mcx.ssa = ssa;
    mcx.module.define_func(wrapper_id, func);
}

fn create_wrapper_function(mcx: &mut ModuleCx<'_>, sig: Signature, wrapper: &str, callee: &str) {
    let wrapper_id = mcx.module.declare_func(wrapper, sig.clone(), Linkage::Export);
    let callee_id = mcx.module.declare_func(callee, sig.clone(), Linkage::Import);
    let rets: Vec<Type> = sig.returns.iter().map(|r| r.ty).collect();
    let mut func = Function::new(wrapper, sig.clone());
    let mut ssa = std::mem::take(&mut mcx.ssa);
    {
        let mut b = FunctionBuilder::new(&mut func, &mut ssa);
        let block = b.create_block();
        let args: Vec<_> = sig.params.iter().map(|p| b.append_block_param(block, p.ty)).collect();
        b.switch_to_block(block);
        b.seal_block(block);
        let call = b.call(callee_id, &args, &rets);
        let results: Vec<_> = b.func.inst_results(call).collect();
        b.ret(&results);
        b.finalize();
    }
    mcx.ssa = ssa;
    mcx.module.define_func(wrapper_id, func);
}

/// Emits a forwarding wrapper function for an externally implementable item
/// (EII) symbol alias targeting `aliasee_id`.
///
/// Generating a forwarding function (matching `rustc_codegen_llvm`'s
/// `add_function_aliases`) keeps weak default aliases in their own symbol and
/// section/atom so linkers on both ELF and Mach-O can coalesce or override
/// them independently of the implementing function.
pub(crate) fn codegen_fn_alias(
    mcx: &mut ModuleCx<'_>,
    alias_id: forge_ir::FuncId,
    aliasee_id: forge_ir::FuncId,
) {
    let sig = mcx.module.decls.func(alias_id).sig.clone();
    let alias_name = mcx.module.decls.func(alias_id).name.clone();
    let rets: Vec<Type> = sig.returns.iter().map(|r| r.ty).collect();
    let mut func = Function::new(alias_name, sig.clone());
    let mut ssa = std::mem::take(&mut mcx.ssa);
    {
        let mut b = FunctionBuilder::new(&mut func, &mut ssa);
        let block = b.create_block();
        let args: Vec<_> = sig.params.iter().map(|p| b.append_block_param(block, p.ty)).collect();
        b.switch_to_block(block);
        b.seal_block(block);
        let call = b.call(aliasee_id, &args, &rets);
        let results: Vec<_> = b.func.inst_results(call).collect();
        b.ret(&results);
        b.finalize();
    }
    mcx.ssa = ssa;
    mcx.module.define_func(alias_id, func);
}
