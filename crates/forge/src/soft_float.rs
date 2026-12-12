//! Bit-preserving operations for the freestanding x86-64 soft-float ABI.
//! This is not general software floating point: arithmetic is rejected.
use crate::{Error, ir::{BinaryOp, Function, InstData, Module, Signature, Type, UnaryOp}};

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

pub(crate) fn legalize(module: &mut Module) -> Result<(), Error> {
    for f in module.bodies.iter_mut().flatten() {
        body(f)?;
    }
    for d in &mut module.decls.funcs {
        signature(&mut d.sig)?;
    }
    Ok(())
}

fn body(f: &mut Function) -> Result<(), Error> {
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
