//! Scalar operations for the freestanding x86-64 soft-float ABI.
//! Arithmetic and selected casts call the target's compiler-builtins; no hosted math or FPU.
use crate::{Error, ir::{BinaryOp, FloatCC, Function, Inst, InstData, IntCC, Linkage, Module, ModuleDecls, Signature, Type, UnaryOp, Value}};

pub(crate) const HELPERS: &[&str] = &[
    "__addsf3", "__adddf3", "__addhf3", "__subsf3", "__subdf3", "__subhf3",
    "__mulsf3", "__muldf3", "__mulhf3", "__divsf3", "__divdf3",
    "__floatsisf", "__floatsidf", "__floatdisf", "__floatdidf",
    "__floatunsisf", "__floatunsidf", "__floatundisf", "__floatundidf",
    "__extendsfdf2", "__truncdfsf2",
    "__extendhfsf2", "__truncsfhf2",
];

fn arithmetic_helper(op: BinaryOp, ty: Type) -> Option<&'static str> {
    Some(match (op, ty) {
        (BinaryOp::Fadd, Type::F16) => "__addhf3",
        (BinaryOp::Fadd, Type::F32) => "__addsf3",
        (BinaryOp::Fadd, Type::F64) => "__adddf3",
        (BinaryOp::Fsub, Type::F16) => "__subhf3",
        (BinaryOp::Fsub, Type::F32) => "__subsf3",
        (BinaryOp::Fsub, Type::F64) => "__subdf3",
        // Binary16 products are exact in binary32 before final rounding. The
        // pinned binary16 integer helper also preserves valid IEEE NaN results.
        (BinaryOp::Fmul, Type::F16) => "__mulhf3",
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
        (UnaryOp::FPromote, Type::F16, Type::F32) => "__extendhfsf2",
        (UnaryOp::FDemote, Type::F32, Type::F16) => "__truncsfhf2",
        (UnaryOp::FPromote, Type::F32, Type::F64) => "__extendsfdf2",
        (UnaryOp::FDemote, Type::F64, Type::F32) => "__truncdfsf2",
        _ => return None,
    };
    Some((name, promoted))
}

/// The helper this operation would need if scalar legalization admits it.
pub(crate) fn proposed_helper(f: &Function, inst: InstData) -> Option<&'static str> {
    match inst {
        InstData::Binary { op, args } => arithmetic_helper(op, f.value_type(args[0])),
        InstData::Unary { op, ty, arg } => cast_helper(op, f.value_type(arg), ty).map(|(name, _)| name),
        _ => None,
    }
}

pub(crate) fn proposed_helper_signature(f: &Function, inst: InstData) -> Result<Signature, Error> {
    let shape = match inst {
        InstData::Binary { op, args } => {
            let src = f.value_type(args[0]);
            arithmetic_helper(op, src).map(|_| (vec![src, src], src))
        }
        InstData::Unary { op, ty, arg } =>
            cast_helper(op, f.value_type(arg), ty).map(|(_, promoted)| (vec![promoted], ty)),
        _ => None,
    };
    let (params, ret) = shape.ok_or_else(|| Error(format!("{}: unrecognized prospective helper", f.name)))?;
    let params = params.into_iter().map(carrier).collect::<Result<Vec<_>, _>>()?;
    Ok(Signature::new(&params, &[carrier(ret)?]))
}

pub(crate) fn carrier_signature(sig: &Signature) -> Result<Signature, Error> {
    let mut converted = sig.clone();
    signature(&mut converted)?;
    Ok(converted)
}

fn call_helper(
    f: &mut Function,
    decls: &mut ModuleDecls,
    building_helpers: bool,
    approved: Option<Option<crate::ir::FuncId>>,
    name: &str,
    sig: Signature,
    args: &[Value],
) -> Result<InstData, Error> {
    if building_helpers && approved.is_none() {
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
    if let Some(Some(callee)) = approved {
        let d = decls.func(callee);
        if d.name != name || !d.linkage.is_definition() || d.sig != sig || !d.nounwind {
            return Err(Error(format!(
                "{}: incompatible same-CGU ABI or unwind contract for {name}", f.name
            )));
        }
        return Ok(InstData::Call { callee, args: f.make_list(args) });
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
        Type::F16 => Type::I16,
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

/// Express LLVM's pinned half divide wire as typed scalar operations before any
/// helper proof or call insertion. For finite nonzero halves m*2^k the quotient
/// is normal in binary32. In its [1,2) binade, unequal half rounding midpoints
/// are at least 1/(2047*2048) away (including the subnormal boundaries), more
/// than half a binary32 ulp. Exact midpoints are binary32 representable.
pub(crate) fn normalize_half_division(module: &mut Module) {
    for f in module.bodies.iter_mut().flatten() {
        let is_half_div = |f: &Function, i: Inst| matches!(*f.inst(i),
            InstData::Binary { op: BinaryOp::Fdiv, args }
                if args.iter().all(|&v| f.value_type(v) == Type::F16)
                    && f.inst_results(i).next().is_some_and(|v| f.value_type(v) == Type::F16));
        for block in f.layout.clone() {
            if !f.blocks[block.index()].insts.iter().any(|&i| is_half_div(f, i)) {
                continue;
            }
            let old = std::mem::take(&mut f.blocks[block.index()].insts);
            let mut new = Vec::with_capacity(old.len());
            for i in old {
                if is_half_div(f, i) {
                    let InstData::Binary { args, .. } = *f.inst(i) else { unreachable!() };
                    let wide = args.map(|arg| {
                        let promote = f.make_inst(InstData::Unary {
                            op: UnaryOp::FPromote, ty: Type::F32, arg,
                        }, &[Type::F32]);
                        f.copy_loc(i, promote);
                        new.push(promote);
                        f.first_result(promote)
                    });
                    let div = f.make_inst(InstData::Binary {
                        op: BinaryOp::Fdiv, args: wide,
                    }, &[Type::F32]);
                    f.copy_loc(i, div);
                    new.push(div);
                    *f.inst_mut(i) = InstData::Unary {
                        op: UnaryOp::FDemote, ty: Type::F16, arg: f.first_result(div),
                    };
                }
                new.push(i);
            }
            f.blocks[block.index()].insts = new;
        }
    }
}

pub(crate) fn legalize(module: &mut Module, compiler_builtins: bool) -> Result<(), Error> {
    normalize_half_division(module);
    legalize_with_proof(module, compiler_builtins, None)
}

pub(crate) fn legalize_audited(module: &mut Module, proof: &super::builtin_graph::CguProof<'_>) -> Result<(), Error> {
    legalize_with_proof(module, true, Some(proof))
}

fn legalize_with_proof(
    module: &mut Module,
    compiler_builtins: bool,
    proof: Option<&super::builtin_graph::CguProof<'_>>,
) -> Result<(), Error> {
    // Every compiler-builtins CGU is guarded, including a CGU that merely
    // calls a helper defined in another CGU. Also guard raw IR modules that
    // define one of these symbols but have no rustc crate metadata.
    let building_helpers = compiler_builtins || module.decls.funcs.iter()
        .any(|d| d.linkage.is_definition() && HELPERS.contains(&d.name.as_str()));
    for d in &mut module.decls.funcs {
        signature(&mut d.sig)?;
    }
    for (id, f) in module.bodies.iter_mut().enumerate() {
        if let Some(f) = f {
            body(f, &mut module.decls, building_helpers, proof.map(|p| (p, crate::ir::FuncId::new(id))))?;
        }
    }
    module.bodies.resize_with(module.decls.funcs.len(), || None);
    Ok(())
}

fn body(
    f: &mut Function,
    decls: &mut ModuleDecls,
    building_helpers: bool,
    proof: Option<(&super::builtin_graph::CguProof<'_>, crate::ir::FuncId)>,
) -> Result<(), Error> {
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
                            let sign = match ty {
                                Type::I16 => i16::MIN.into(),
                                Type::I32 => i32::MIN.into(),
                                Type::I64 => i64::MIN,
                                _ => return Err(Error(format!("{}: unsupported freestanding soft-float sign carrier {ty}", f.name))),
                            };
                            let (op, imm) = match data {
                                InstData::Unary { op: UnaryOp::Fabs, .. } =>
                                    (BinaryOp::Band, sign.wrapping_neg().wrapping_sub(1)),
                                InstData::Unary { op: UnaryOp::Fneg, .. } =>
                                    (BinaryOp::Bxor, sign),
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
                            let approved = proof.map(|(p, id)| p.binding(id, i, name)).transpose()?;
                            Some(call_helper(f, decls, building_helpers, approved, name, sig, &args)?)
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
                            let approved = proof.map(|(p, id)| p.binding(id, i, name)).transpose()?;
                            Some(call_helper(f, decls, building_helpers, approved, name, sig, &[arg])?)
                        }
                        InstData::Unary { op: UnaryOp::Nearest, arg, .. } =>
                            Some(round_nearest(f, &mut new, i, arg)?),
                        InstData::Unary { op: op @ (UnaryOp::FToSSat | UnaryOp::FToUSat), ty, arg } =>
                            Some(saturating_cast(f, &mut new, i, op == UnaryOp::FToSSat, ty, arg)?),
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
        Type::F16 => (Type::I16, i16::MIN.into(), i16::MAX.into(), 0x7c00),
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
        Type::F16 if op == BinaryOp::Fcopysign => (Type::I16, i16::MIN.into(), i16::MAX.into(), 0x7c00, 1 << 9),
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


/// IEEE scalar round-to-integral, ties to even. Preserve signs (including
/// zero) and the pinned soft-float roundeven helper's NaN payload behavior.
fn round_nearest(f: &mut Function, new: &mut Vec<Inst>, loc: Inst, arg: Value) -> Result<InstData, Error> {
    let (ty, fraction, bias, sign) = match f.value_type(arg) {
        Type::F32 => (Type::I32, 23, 127, i64::from(i32::MIN)),
        Type::F64 => (Type::I64, 52, 1023, i64::MIN),
        ty => return Err(Error(format!("{}: unsupported freestanding soft-float nearest type {ty}", f.name))),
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
    let zero = emit(imm(0), ty);
    let one = emit(imm(1), ty);
    let sign_bit = emit(imm(sign), ty);
    let mag_mask = emit(imm(sign.wrapping_neg().wrapping_sub(1)), ty);
    let mag = emit(bin(BinaryOp::Band, arg, mag_mask), ty);
    let sign = emit(bin(BinaryOp::Band, arg, sign_bit), ty);

    let as_one = emit(imm(bias << fraction), ty);
    let as_half = emit(imm((bias - 1) << fraction), ty);
    let integral_limit = emit(imm((bias + fraction) << fraction), ty);
    let below_one = emit(cmp(IntCC::Ult, mag, as_one), Type::I8);
    let above_half = emit(cmp(IntCC::Ugt, mag, as_half), Type::I8);
    let already_integral = emit(cmp(IntCC::Uge, mag, integral_limit), Type::I8);
    let small = emit(sel(above_half, as_one, zero), ty);

    // Middle path has exponent 0..fraction-1. Clamp its encoding before
    // subtraction, so shifts stay in 1..=fraction even on unused paths.
    let mid_lo = emit(sel(below_one, as_one, mag), ty);
    let mid = emit(sel(already_integral, as_one, mid_lo), ty);
    let fraction = emit(imm(fraction), ty);
    let exp = emit(bin(BinaryOp::Ushr, mid, fraction), ty);
    let exp_limit = emit(bin(BinaryOp::Ushr, integral_limit, fraction), ty);
    let shift = emit(bin(BinaryOp::Isub, exp_limit, exp), ty);
    let unit = emit(bin(BinaryOp::Ishl, one, shift), ty);
    let half_unit = emit(bin(BinaryOp::Ushr, unit, one), ty);
    let mask = emit(bin(BinaryOp::Isub, unit, one), ty);
    let remainder = emit(bin(BinaryOp::Band, mid, mask), ty);
    let kept = emit(bin(BinaryOp::Isub, mid, remainder), ty);
    let parity = emit(bin(BinaryOp::Band, kept, unit), ty);
    // At exponent zero the parity is the implicit leading bit, not the
    // fraction bit at this position (which overlaps the encoded exponent).
    let unit_is_implicit = emit(cmp(IntCC::Eq, shift, fraction), Type::I8);
    let explicit_odd = emit(cmp(IntCC::Ne, parity, zero), Type::I8);
    let odd = emit(bin(BinaryOp::Bor, unit_is_implicit, explicit_odd), Type::I8);
    let more = emit(cmp(IntCC::Ugt, remainder, half_unit), Type::I8);
    let tie = emit(cmp(IntCC::Eq, remainder, half_unit), Type::I8);
    let odd_tie = emit(bin(BinaryOp::Band, tie, odd), Type::I8);
    let upward = emit(bin(BinaryOp::Bor, more, odd_tie), Type::I8);
    let incr = emit(sel(upward, unit, zero), ty);
    let rounded = emit(bin(BinaryOp::Iadd, kept, incr), ty);
    let bounded = emit(sel(below_one, small, rounded), ty);
    let final_mag = emit(sel(already_integral, mag, bounded), ty);
    Ok(bin(BinaryOp::Bor, sign, final_mag))
}

/// Rust's saturating float-to-int cast on scalar IEEE carriers. All shifts
/// operate on u64 bits and receive an in-range shift on *both* selected paths.
fn saturating_cast(
    f: &mut Function,
    new: &mut Vec<Inst>,
    loc: Inst,
    signed: bool,
    dst: Type,
    arg: Value,
) -> Result<InstData, Error> {
    let src = f.value_type(arg);
    let (fraction, bias, infinity, sign_mask) = match src {
        Type::F32 => (23, 127, 0x7f80_0000, 0x8000_0000),
        Type::F64 => (52, 1023, 0x7ff0_0000_0000_0000, i64::MIN),
        _ => return Err(Error(format!("{}: unsupported freestanding saturating soft-float cast from {src} to {dst}", f.name))),
    };
    let bits = match dst {
        Type::I32 => 32,
        Type::I64 => 64,
        _ => return Err(Error(format!("{}: unsupported freestanding saturating soft-float cast from {src} to {dst}", f.name))),
    };
    let limit = bits - u32::from(signed);
    let mut emit = |data, ty| {
        let i = f.make_inst(data, &[ty]);
        f.copy_loc(loc, i);
        new.push(i);
        f.first_result(i)
    };
    let imm = |imm| InstData::Iconst { ty: Type::I64, imm };
    let bin = |op, a, b| InstData::Binary { op, args: [a, b] };
    let cmp = |cc, a, b| InstData::Icmp { cc, args: [a, b] };
    let select = |cond, a, b| InstData::Select { cond, args: [a, b] };
    let i64t = Type::I64;
    let flag = Type::I8;

    // f32 has a 32-bit carrier after the body-wide type rewrite; f64
    // already has 64 bits. Discard no precision before saturation.
    let raw = if src == Type::F32 {
        emit(InstData::Unary { op: UnaryOp::Uext, ty: i64t, arg }, i64t)
    } else {
        arg
    };
    let zero = emit(imm(0), i64t);
    let sign_mask = emit(imm(sign_mask), i64t);
    let sign = emit(bin(BinaryOp::Band, raw, sign_mask), i64t);
    let negative = emit(cmp(IntCC::Ne, sign, zero), flag);
    let mag = emit(bin(BinaryOp::Bxor, raw, sign), i64t);
    let infinity = emit(imm(infinity), i64t);
    let nan = emit(cmp(IntCC::Ugt, mag, infinity), flag);
    let fraction_bits = emit(imm(fraction), i64t);
    let exponent = emit(bin(BinaryOp::Ushr, mag, fraction_bits), i64t);
    let cutoff = emit(imm(bias + i64::from(limit)), i64t);
    let bias = emit(imm(bias), i64t);
    let tiny = emit(cmp(IntCC::Ult, exponent, bias), flag);
    let overflow = emit(cmp(IntCC::Uge, exponent, cutoff), flag);

    // Ordinary |x|>=1 finite inputs have e in 0..limit-1 (at most 63).
    // Clamp before shifting; a later select alone would not protect the
    // eagerly evaluated opposite shift, NaN, or out-of-range input.
    let outside = emit(bin(BinaryOp::Bor, tiny, overflow), flag);
    let power = emit(bin(BinaryOp::Isub, exponent, bias), i64t);
    let power = emit(select(outside, zero, power), i64t);
    let left = emit(cmp(IntCC::Uge, power, fraction_bits), flag);
    let left_amount = emit(bin(BinaryOp::Isub, power, fraction_bits), i64t);
    let right_amount = emit(bin(BinaryOp::Isub, fraction_bits, power), i64t);
    let left_amount = emit(select(left, left_amount, zero), i64t);
    let right_amount = emit(select(left, zero, right_amount), i64t);
    let fraction_mask = emit(imm((1i64 << fraction) - 1), i64t);
    let fraction_value = emit(bin(BinaryOp::Band, mag, fraction_mask), i64t);
    let implicit_one = emit(imm(1i64 << fraction), i64t);
    let significand = emit(bin(BinaryOp::Bor, fraction_value, implicit_one), i64t);
    let magnitude = emit(bin(BinaryOp::Ishl, significand, left_amount), i64t);
    let magnitude = emit(bin(BinaryOp::Ushr, magnitude, right_amount), i64t);

    let max = emit(imm(if limit == 64 { -1 } else { ((1u64 << limit) - 1) as i64 }), i64t);
    let (interior, endpoint, zero_result) = if signed {
        let min = emit(imm((0u64.wrapping_sub(1u64 << limit)) as i64), i64t);
        let negated = emit(bin(BinaryOp::Isub, zero, magnitude), i64t);
        let interior = emit(select(negative, negated, magnitude), i64t);
        let endpoint = emit(select(negative, min, max), i64t);
        (interior, endpoint, emit(bin(BinaryOp::Bor, nan, tiny), flag))
    } else {
        let zero_result = emit(bin(BinaryOp::Bor, nan, tiny), flag);
        (magnitude, max, emit(bin(BinaryOp::Bor, zero_result, negative), flag))
    };
    let clipped = emit(select(overflow, endpoint, interior), i64t);
    let result = emit(select(zero_result, zero, clipped), i64t);
    Ok(if dst == Type::I32 {
        InstData::Unary { op: UnaryOp::Trunc, ty: dst, arg: result }
    } else {
        bin(BinaryOp::Bor, result, zero)
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use forge_interp::{Interpreter, Val};

    #[test]
    fn freestanding_nearest_ties_even_preserves_sign_and_special_bits() {
        for (float, int, bits, frac) in [(Type::F32, Type::I32, 32u32, 23u32), (Type::F64, Type::I64, 64, 52)] {
            let snip = format!("func @round({float}) -> {float} export {{\nblock0(x: {float}):\n  r = nearest.{float} x\n  return r\n}}\n");
            let mut module = crate::ir::parse::parse_module(&snip).unwrap();
            crate::ir::verify::verify_module(&module).unwrap();
            legalize(&mut module, true).unwrap();
            crate::ir::verify::verify_module(&module).unwrap();
            assert_eq!(module.decls.funcs.len(), 1);
            let mut vm = Interpreter::new(&module);
            let sign = 1u64 << (bits - 1);
            let inf = sign - (1u64 << frac);
            let bias = (1u64 << (bits - frac - 2)) - 1;
            let half = (bias - 1) << frac;
            let one = bias << frac;
            let two = (bias + 1) << frac;
            let three = two | (1 << (frac - 1));
            let limit = (bias + u64::from(frac)) << frac;
            for (a, want) in [
                (0, 0), (1, 0), ((1 << frac) - 1, 0),
                (half - 1, 0), (half, 0), (half + 1, one), (one, one),
                (one + (1 << (frac - 1)) - 1, one), (one + (1 << (frac - 1)), two),
                (two + (1 << (frac - 2)), two), (two + (1 << (frac - 2)) + 1, three),
                (limit - 1, limit), (limit, limit), (limit + 1, limit + 1),
                (inf - 1, inf - 1), (inf, inf), (inf + 1, inf + 1), (inf + (1 << (frac - 1)), inf + (1 << (frac - 1))),
            ] {
                for sign in [0, sign] {
                    let got = vm.call("round", &[Val::new(int, u128::from(a | sign))]).unwrap();
                    assert_eq!(got, [Val::new(int, u128::from(want | sign))], "{float} bits {:#x}", a | sign);
                }
            }
        }
    }

    #[test]
    fn freestanding_saturation_preserves_ieee_cast_edges() {
        let cases32 = [
            0u32, 0x80000000, 1, 0x80000001, 0x3ff00000, 0xbff00000,
            0x4effffff, 0x4f000000, 0xcf000000, 0xcf000001,
            0x4f7fffff, 0x4f800000, 0x5effffff, 0x5f000000,
            0xdf000000, 0xdf000001, 0x5f7fffff, 0x5f800000,
            0x7f7fffff, 0x7f800000, 0xff800000, 0x7f800001, 0xffc00001,
        ];
        let cases64 = [
            0, 0x8000000000000000, 1, 0x8000000000000001,
            0x3ffe000000000000, 0xbffe000000000000,
            0x41dfffffffffffff, 0x41e0000000000000, 0xc1e0000000000000, 0xc1e0000000000001,
            0x41efffffffffffff, 0x41f0000000000000,
            0x43dfffffffffffff, 0x43e0000000000000, 0xc3e0000000000000, 0xc3e0000000000001,
            0x43efffffffffffff, 0x43f0000000000000, 0x7fefffffffffffff,
            0x7ff0000000000000, 0xfff0000000000000, 0x7ff0000000000001, 0xfff8000000000001,
        ];
        for src in [Type::F32, Type::F64] {
            for dst in [Type::I32, Type::I64] {
                for (op, signed) in [("ftos_sat", true), ("ftou_sat", false)] {
                    let ir = format!("func @cast({src}) -> {dst} export {{\nblock0(x: {src}):\n  r = {op}.{dst} x\n  return r\n}}\n");
                    let mut module = crate::ir::parse::parse_module(&ir).unwrap();
                    crate::ir::verify::verify_module(&module).unwrap();
                    legalize(&mut module, true).unwrap(); // Helper crate is safe too: no calls.
                    crate::ir::verify::verify_module(&module).unwrap();
                    assert_eq!(module.decls.funcs.len(), 1);
                    let mut vm = Interpreter::new(&module);
                    let test_inputs: Vec<_> = if src == Type::F32 {
                        cases32.into_iter().map(u64::from).collect()
                    } else {
                        cases64.to_vec()
                    };
                    for bits in test_inputs {
                        let val = if src == Type::F32 { f64::from(f32::from_bits(bits as u32)) } else { f64::from_bits(bits) };
                        let want = match (dst, signed) {
                            (Type::I32, true) => u64::from(val as i32 as u32),
                            (Type::I32, false) => u64::from(val as u32),
                            (Type::I64, true) => val as i64 as u64,
                            (Type::I64, false) => val as u64,
                            _ => unreachable!(),
                        };
                        let got = vm.call("cast", &[Val::new(carrier(src).unwrap(), u128::from(bits))]).unwrap();
                        assert_eq!(got, [Val::new(dst, u128::from(want))], "{op}.{dst} {src} 0x{bits:x}");
                    }
                }
            }
        }
    }
}
