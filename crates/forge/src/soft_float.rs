//! Bit-preserving operations for the freestanding x86-64 soft-float ABI.
//! This is not general software floating point: arithmetic is rejected.
use crate::{Error, ir::{BinaryOp, FloatCC, Function, Inst, InstData, IntCC, Module, Signature, Type, UnaryOp, Value}};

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
                        InstData::Fcmp { cc, args } => Some(fcmp(f, &mut new, i, cc, args)?),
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

/// Return ordered/unordered comparison as integer IR, preserving the old i8 SSA
/// result in the caller. Non-NaN IEEE encodings are ordered by a sign-relative
/// XOR key after canonicalizing zero, without float arithmetic or helpers.
fn fcmp(f: &mut Function, new: &mut Vec<Inst>, loc: Inst, cc: FloatCC, args: [Value; 2]) -> Result<InstData, Error> {
    let [a, b] = args;
    let input = f.value_type(a);
    if f.value_type(b) != input {
        return Err(Error(format!("{}: mismatched freestanding soft-float comparison operands", f.name)));
    }
    let (ty, sign, mask, inf) = match input {
        Type::F32 => (Type::I32, i32::MIN.into(), i32::MAX.into(), 0x7f80_0000),
        Type::F64 => (Type::I64, i64::MIN, i64::MAX, 0x7ff0_0000_0000_0000),
        _ => return Err(Error(format!("{}: unsupported freestanding soft-float comparison type {input}", f.name))),
    };
    let mut emit = |data, ty| {
        let i = f.make_inst(data, &[ty]);
        f.copy_loc(loc, i);
        new.push(i);
        f.first_result(i)
    };
    let imm = |imm, ty| InstData::Iconst { ty, imm };
    let bin = |op, a, b| InstData::Binary { op, args: [a, b] };
    let cmp = |cc, a, b| InstData::Icmp { cc, args: [a, b] };
    let select = |cond, a, b| InstData::Select { cond, args: [a, b] };
    let mask = emit(imm(mask, ty), ty);
    let inf = emit(imm(inf, ty), ty);
    let amag = emit(bin(BinaryOp::Band, a, mask), ty);
    let bmag = emit(bin(BinaryOp::Band, b, mask), ty);
    let anan = emit(cmp(IntCC::Ugt, amag, inf), Type::I8);
    let bnan = emit(cmp(IntCC::Ugt, bmag, inf), Type::I8);
    if cc == FloatCC::Uno {
        return Ok(bin(BinaryOp::Bor, anan, bnan));
    }
    let unordered = emit(bin(BinaryOp::Bor, anan, bnan), Type::I8);
    let one = emit(imm(1, Type::I8), Type::I8);
    if cc == FloatCC::Ord {
        return Ok(bin(BinaryOp::Bxor, unordered, one));
    }
    let ordered = emit(bin(BinaryOp::Bxor, unordered, one), Type::I8);
    let zero = emit(imm(0, ty), ty);
    let azero = emit(cmp(IntCC::Eq, amag, zero), Type::I8);
    let bzero = emit(cmp(IntCC::Eq, bmag, zero), Type::I8);
    let acanon = emit(select(azero, zero, a), ty);
    let bcanon = emit(select(bzero, zero, b), ty);
    let relation = match cc {
        FloatCC::Eq | FloatCC::Ne => emit(cmp(IntCC::Eq, acanon, bcanon), Type::I8),
        FloatCC::Lt | FloatCC::Le | FloatCC::Gt | FloatCC::Ge => {
            let sign = emit(imm(sign, ty), ty);
            let ones = emit(imm(-1, ty), ty);
            let mut key = |v| {
                let neg = emit(cmp(IntCC::Slt, v, zero), Type::I8);
                let flip = emit(select(neg, ones, sign), ty);
                emit(bin(BinaryOp::Bxor, v, flip), ty)
            };
            let (ak, bk) = (key(acanon), key(bcanon));
            let intcc = match cc {
                FloatCC::Lt => IntCC::Ult,
                FloatCC::Le => IntCC::Ule,
                FloatCC::Gt => IntCC::Ugt,
                FloatCC::Ge => IntCC::Uge,
                _ => unreachable!(),
            };
            emit(cmp(intcc, ak, bk), Type::I8)
        }
        FloatCC::Ord | FloatCC::Uno => unreachable!(),
    };
    // Forge's Ne is unordered-or-not-equal, the exact complement of Eq.
    if cc == FloatCC::Ne {
        let eq = emit(bin(BinaryOp::Band, ordered, relation), Type::I8);
        Ok(bin(BinaryOp::Bxor, eq, one))
    } else {
        Ok(bin(BinaryOp::Band, ordered, relation))
    }
}

