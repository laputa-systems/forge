//! Scalar operations for the freestanding x86-64 soft-float ABI.
//! Arithmetic and selected casts call the target's compiler-builtins; no hosted math or FPU.
use crate::{Error, ir::{BinaryOp, FloatCC, Function, Inst, InstData, IntCC, Linkage, Module, ModuleDecls, Signature, Type, UnaryOp, Value}};

const HELPERS: &[&str] = &[
    "__addsf3", "__adddf3", "__subsf3", "__subdf3",
    "__mulsf3", "__muldf3", "__divsf3", "__divdf3",
    "__floatsisf", "__floatsidf", "__floatdisf", "__floatdidf",
    "__floatunsisf", "__floatunsidf", "__floatundisf", "__floatundidf",
    "__extendsfdf2", "__truncdfsf2",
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

fn cast_helper(op: UnaryOp, src: Type, dst: Type) -> Option<(&'static str, Type)> {
    let promoted = if matches!(src, Type::I8 | Type::I16) { Type::I32 } else { src };
    let name = match (op, promoted, dst) {
        (UnaryOp::SToF, Type::I32, Type::F32) => "__floatsisf",
        (UnaryOp::SToF, Type::I32, Type::F64) => "__floatsidf",
        (UnaryOp::SToF, Type::I64, Type::F32) => "__floatdisf",
        (UnaryOp::SToF, Type::I64, Type::F64) => "__floatdidf",
        (UnaryOp::UToF, Type::I32, Type::F32) => "__floatunsisf",
        (UnaryOp::UToF, Type::I32, Type::F64) => "__floatunsidf",
        (UnaryOp::UToF, Type::I64, Type::F32) => "__floatundisf",
        (UnaryOp::UToF, Type::I64, Type::F64) => "__floatundidf",
        (UnaryOp::FPromote, Type::F32, Type::F64) => "__extendsfdf2",
        (UnaryOp::FDemote, Type::F64, Type::F32) => "__truncdfsf2",
        _ => return None,
    };
    Some((name, promoted))
}

fn call_helper(
    f: &mut Function,
    decls: &mut ModuleDecls,
    building_helpers: bool,
    name: &str,
    sig: Signature,
    args: &[Value],
) -> Result<InstData, Error> {
    if building_helpers {
        return Err(Error(format!(
            "{}: recursive freestanding soft-float lowering to {name} is forbidden while building compiler-builtins; implement the helper with integer operations",
            f.name
        )));
    }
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
    Ok(InstData::Call { callee, args: f.make_list(args) })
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
                        InstData::Binary { op: op @ (BinaryOp::Fmin | BinaryOp::Fmax | BinaryOp::Fcopysign), args } =>
                            Some(bitwise_binary(f, &mut new, i, op, args)?),
                        InstData::Binary { op, args } => {
                            let ty = f.value_type(args[0]);
                            let name = arithmetic_helper(op, ty).ok_or_else(|| Error(format!(
                                "{}: unsupported freestanding soft-float operation {}", f.name, op.name()
                            )))?;
                            let bits = carrier(ty)?;
                            let sig = Signature::new(&[bits, bits], &[bits]);
                            Some(call_helper(f, decls, building_helpers, name, sig, &args)?)
                        }
                        InstData::Unary {
                            op: op @ (UnaryOp::SToF | UnaryOp::UToF | UnaryOp::FPromote | UnaryOp::FDemote),
                            ty: dst,
                            arg,
                        } => {
                            let src = f.value_type(arg);
                            let (name, arg_ty) = cast_helper(op, src, dst).ok_or_else(|| Error(format!(
                                "{}: unsupported freestanding soft-float cast {} from {src} to {dst}", f.name, op.name()
                            )))?;
                            // Extend signed/unsigned 8- and 16-bit inputs before constructing
                            // the int32 call boundary. Direct i128 calls emitted by the rustc
                            // frontend remain on their existing independent path.
                            let arg = if arg_ty != src {
                                let extension = if op == UnaryOp::SToF { UnaryOp::Sext } else { UnaryOp::Uext };
                                let extend = f.make_inst(InstData::Unary { op: extension, ty: arg_ty, arg }, &[arg_ty]);
                                f.copy_loc(i, extend);
                                new.push(extend);
                                f.first_result(extend)
                            } else {
                                arg
                            };
                            let sig = Signature::new(&[carrier(arg_ty)?], &[carrier(dst)?]);
                            Some(call_helper(f, decls, building_helpers, name, sig, &[arg])?)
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


/// Preserve the exact Forge min/max NaN and signed-zero contract.
fn bitwise_binary(f: &mut Function, new: &mut Vec<Inst>, loc: Inst, op: BinaryOp, args: [Value; 2]) -> Result<InstData, Error> {
    let [a, b] = args;
    let (ty, sign, mask, infinity, quiet) = match f.value_type(a) {
        Type::F32 => (Type::I32, i32::MIN.into(), i32::MAX.into(), 0x7f80_0000, 1 << 22),
        Type::F64 => (Type::I64, i64::MIN, i64::MAX, 0x7ff0_0000_0000_0000, 1 << 51),
        ty => return Err(Error(format!("{}: unsupported soft-float min/max or sign-copy type {ty}", f.name))),
    };
    let mut emit = |data, ty| {
        let i = f.make_inst(data, &[ty]);
        f.copy_loc(loc, i);
        new.push(i);
        f.first_result(i)
    };
    let imm = |imm| InstData::Iconst { ty, imm };
    let bin = |op, a, b| InstData::Binary { op, args: [a, b] };
    let cmp = |cc, a, b| InstData::Icmp { cc, args: [a, b] };
    let sel = |cond, a, b| InstData::Select { cond, args: [a, b] };
    let sign = emit(imm(sign), ty);
    let mask = emit(imm(mask), ty);
    let amag = emit(bin(BinaryOp::Band, a, mask), ty);
    if op == BinaryOp::Fcopysign {
        let bsign = emit(bin(BinaryOp::Band, b, sign), ty);
        return Ok(bin(BinaryOp::Bor, amag, bsign));
    }
    let bmag = emit(bin(BinaryOp::Band, b, mask), ty);
    let inf = emit(imm(infinity), ty);
    let anan = emit(cmp(IntCC::Ugt, amag, inf), Type::I8);
    let bnan = emit(cmp(IntCC::Ugt, bmag, inf), Type::I8);
    let zero = emit(imm(0), ty);
    let ones = emit(imm(-1), ty);
    let mut key = |v| {
        let neg = emit(cmp(IntCC::Slt, v, zero), Type::I8);
        let flip = emit(sel(neg, ones, sign), ty);
        emit(bin(BinaryOp::Bxor, v, flip), ty)
    };
    // Unlike a comparison, min/max must order -0 before +0.
    let (ak, bk) = (key(a), key(b));
    let gt = emit(cmp(IntCC::Ugt, ak, bk), Type::I8);
    let finite = if op == BinaryOp::Fmax { emit(sel(gt, a, b), ty) } else { emit(sel(gt, b, a), ty) };
    let quiet = emit(imm(quiet), ty);
    let quiet_a = emit(bin(BinaryOp::Bor, a, quiet), ty);
    let when_a_nan = emit(sel(bnan, quiet_a, b), ty);
    let when_a_number = emit(sel(bnan, a, finite), ty);
    Ok(sel(anan, when_a_nan, when_a_number))
}
