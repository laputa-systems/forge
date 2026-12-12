//! Scalar operations for the freestanding x86-64 soft-float ABI.
//! Add/sub/mul/div call the target's compiler-builtins; no hosted math or FPU.
use crate::{Error, ir::{BinaryOp, Function, InstData, Linkage, Module, ModuleDecls, Signature, Type, UnaryOp}};

const HELPERS: &[&str] = &[
    "__addsf3", "__adddf3", "__subsf3", "__subdf3",
    "__mulsf3", "__muldf3", "__divsf3", "__divdf3",
];

fn arithmetic_helper(op: BinaryOp, ty: Type) -> Option<&'static str> {
    Some(match (op, ty) {
        (BinaryOp::Fadd, Type::F32) => "__addsf3",
        (BinaryOp::Fadd, Type::F64) => "__adddf3",
        (BinaryOp::Fsub, Type::F32) => "__subsf3",
        (BinaryOp::Fsub, Type::F64) => "__subdf3",
        (BinaryOp::Fmul, Type::F32) => "__mulsf3",
        (BinaryOp::Fmul, Type::F64) => "__muldf3",
        (BinaryOp::Fdiv, Type::F32) => "__divsf3",
        (BinaryOp::Fdiv, Type::F64) => "__divdf3",
        _ => return None,
    })
}

fn carrier(ty: Type) -> Result<Type, Error> {
    Ok(match ty {
        Type::F32 => Type::I32,
        Type::F64 => Type::I64,
        ty if ty.is_float() => return Err(Error(format!("unsupported freestanding soft-float type {ty}"))),
        ty => ty,
    })
}

fn signature(sig: &mut Signature) -> Result<(), Error> {
    for p in sig.params.iter_mut().chain(&mut sig.returns) {
        p.ty = carrier(p.ty)?;
    }
    Ok(())
}

pub(crate) fn legalize(module: &mut Module, compiler_builtins: bool) -> Result<(), Error> {
    // Every compiler-builtins CGU is guarded, including a CGU that merely
    // calls a helper defined in another CGU. Also guard raw IR modules that
    // define one of these symbols but have no rustc crate metadata.
    let building_helpers = compiler_builtins || module.decls.funcs.iter()
        .any(|d| d.linkage.is_definition() && HELPERS.contains(&d.name.as_str()));
    for d in &mut module.decls.funcs {
        signature(&mut d.sig)?;
    }
    for f in module.bodies.iter_mut().flatten() {
        body(f, &mut module.decls, building_helpers)?;
    }
    module.bodies.resize_with(module.decls.funcs.len(), || None);
    Ok(())
}

fn body(f: &mut Function, decls: &mut ModuleDecls, building_helpers: bool) -> Result<(), Error> {
    if f.values.iter().any(|v| v.ty.is_float()) {
        for b in f.layout.clone() {
            let old = std::mem::take(&mut f.blocks[b.index()].insts);
            let mut new = Vec::with_capacity(old.len());
            for i in old {
                let data = *f.inst(i);
                // Do not lose the original types before classifying operations.
                let fp = f.inst_args(i).into_iter().chain(f.inst_results(i))
                    .any(|v| f.value_type(v).is_float());
                if fp {
                    let rewrite = match data {
                        InstData::Fconst { ty, bits } => Some(InstData::Iconst {
                            ty: carrier(ty)?, imm: bits as i64,
                        }),
                        InstData::Load { ty, flags, addr, offset } => Some(InstData::Load {
                            ty: carrier(ty)?, flags, addr, offset,
                        }),
                        InstData::Unary { op: UnaryOp::Fabs | UnaryOp::Fneg | UnaryOp::Bitcast, ty, arg } => {
                            let in_ty = f.value_type(arg);
                            let ty = carrier(ty)?;
                            if !ty.is_int() || carrier(in_ty)? != ty {
                                return Err(Error(format!("{}: unsupported freestanding soft-float bitcast", f.name)));
                            }
                            let (op, imm) = match data {
                                InstData::Unary { op: UnaryOp::Fabs, .. } =>
                                    (BinaryOp::Band, if ty == Type::I32 { i32::MAX.into() } else { i64::MAX }),
                                InstData::Unary { op: UnaryOp::Fneg, .. } =>
                                    (BinaryOp::Bxor, if ty == Type::I32 { i32::MIN.into() } else { i64::MIN }),
                                // Integer OR with zero is a copy. Retain the SSA result identity.
                                _ => (BinaryOp::Bor, 0),
                            };
                            let c = f.make_inst(InstData::Iconst { ty, imm }, &[ty]);
                            f.copy_loc(i, c);
                            new.push(c);
                            Some(InstData::Binary { op, args: [arg, f.first_result(c)] })
                        }
                        InstData::Binary { op, args } => {
                            let ty = f.value_type(args[0]);
                            let name = arithmetic_helper(op, ty).ok_or_else(|| Error(format!(
                                "{}: unsupported freestanding soft-float operation {}", f.name, op.name()
                            )))?;
                            if building_helpers {
                                return Err(Error(format!(
                                    "{}: recursive freestanding soft-float lowering to {name} is forbidden while building compiler-builtins; implement the helper with integer operations",
                                    f.name
                                )));
                            }
                            let bits = carrier(ty)?;
                            let sig = Signature::new(&[bits, bits], &[bits]);
                            if decls.data_by_name(name).is_some() {
                                return Err(Error(format!(
                                    "{}: data symbol conflicts with freestanding soft-float helper {name}", f.name
                                )));
                            }
                            if let Some(id) = decls.func_by_name(name) {
                                let d = decls.func(id);
                                if d.linkage != Linkage::Import || d.sig != sig {
                                    return Err(Error(format!(
                                        "{}: incompatible declaration for freestanding soft-float helper {name}", f.name
                                    )));
                                }
                            }
                            let callee = decls.declare_func(name, sig, Linkage::Import);
                            decls.funcs[callee.index()].nounwind = true;
                            Some(InstData::Call { callee, args: f.make_list(&args) })
                        }
                        InstData::Store { .. } | InstData::Select { .. } | InstData::Call { .. }
                        | InstData::CallIndirect { .. } | InstData::Return { .. } | InstData::Jump { .. }
                        | InstData::Brif { .. } | InstData::Switch { .. } | InstData::Invoke { .. } => None,
                        _ => return Err(Error(format!(
                            "{}: unsupported freestanding soft-float operation {}", f.name, data.opcode_name()
                        ))),
                    };
                    if let Some(rewrite) = rewrite {
                        *f.inst_mut(i) = rewrite;
                    }
                }
                new.push(i);
            }
            f.blocks[b.index()].insts = new;
        }
        for v in &mut f.values {
            v.ty = carrier(v.ty)?;
        }
    }
    signature(&mut f.sig)?;
    for sig in &mut f.sigs {
        signature(sig)?;
    }
    Ok(())
}
