//! AMD64 argument classification.
//!
//! System V (Linux):
//!
//! * Integer/pointer arguments in rdi, rsi, rdx, rcx, r8, r9; floats and
//!   vectors in xmm0-xmm7 (`ymm` for a `v256`, `zmm` for a `v512`); the
//!   rest on the stack in 8-byte slots (16-byte aligned 16-byte slots for
//!   `i128` and `v128`, 32 and 64 bytes aligned to their size for `v256`
//!   and `v512`). An anonymous variadic `v512` is an ABI error.
//!
//! * `ArgPurpose::StructReturn` is an ordinary first integer argument; the
//!   callee also returns the pointer in rax.
//! * `i128` takes two consecutive GPRs when two are left, otherwise a
//!   16-byte stack slot (the remaining GPR stays available).
//! * C-variadic calls pass arguments like fixed ones; `al` holds the number
//!   of vector registers used. A call may stop short of the parameters its
//!   signature lists after `...`: those take no register or stack slot.
//! * A C-variadic definition that reads its arguments spills the argument
//!   registers its named parameters leave free to a register save area,
//!   and `variadic_start` is the address of its initial `va_list`
//!   (`lower_params`).
//! * Returns: integers in rax, rdx, rcx (the order LLVM uses), then r8, r9
//!   (Forge-internal only); floats/vectors in xmm0-xmm3.
//! * Narrow (< 32-bit) integer arguments and returns with `ArgExt` are
//!   extended to 32 bits by the producer (what clang and LLVM do).

use forge_codegen::{CodegenError, PReg};
use forge_ir::{Signature, Type};
use smallvec::SmallVec;

use crate::regs::*;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ArgLoc {
    Reg(PReg),
    /// Byte offset from the stack pointer at the call.
    Stack(u32),
    /// Low half in the first register, high half in the second (i128).
    RegPair(PReg, PReg),
    /// 16-byte slot (i128 on the stack).
    StackPair(u32),
    /// The by-value object itself at this offset, with its unpadded size.
    StackValue { off: u32, size: u32 },
}

#[derive(Clone, Debug, Default)]
pub struct AbiInfo {
    pub args: SmallVec<[ArgLoc; 8]>,
    pub rets: SmallVec<[ArgLoc; 2]>,
    /// Bytes of stack arguments (rounded up to 16).
    pub stack_size: u32,
    pub stack_align: u32,
    /// Number of xmm registers used by arguments (`al` for variadic calls).
    pub num_xmm: u8,
    /// Number of System V integer registers used by arguments.
    pub num_gpr: u8,
    /// System V: bytes of stack arguments before rounding, i.e. the offset
    /// of the first anonymous stack argument of a variadic definition.
    pub stack_used: u32,
}

pub const INT_ARGS: [PReg; 6] = [RDI, RSI, RDX, RCX, R8, R9];
pub const INT_RETS: [PReg; 5] = [RAX, RDX, RCX, R8, R9];

/// System V register save area of a variadic definition: the six integer
/// argument registers, then (from this offset) `xmm0`-`xmm7`, 16 bytes each.
pub const VA_XMM_OFFSET: i32 = 48;
/// Offset of the initial `va_list` in the scratch slot of a System V
/// variadic definition, just past the 176-byte register save area.
pub const VA_LIST_OFFSET: i32 = 176;

fn align_up(v: u32, a: u32) -> u32 {
    (v + a - 1) & !(a - 1)
}

/// Classifies `sig` for a call; `extra_tys` are the types of variadic
/// arguments beyond the signature's parameters.
pub fn classify(sig: &Signature, extra_tys: &[Type]) -> Result<AbiInfo, CodegenError> {
    classify_prefix(sig, sig.params.len(), extra_tys)
}

/// The number of leading parameters of `sig` that `nargs` flattened call
/// arguments cover (an `i128` parameter takes two), and how many arguments
/// those take. A variadic call may stop short of the parameters its
/// signature lists after `...`; `None` if a fixed parameter is missing.
pub fn covered_params(sig: &Signature, nargs: usize) -> Option<(usize, usize)> {
    let fixed = sig.variadic_from.map_or(sig.params.len(), usize::from);
    let (mut nparams, mut used) = (0, 0);
    for p in &sig.params {
        let n = if p.ty == Type::I128 { 2 } else { 1 };
        if used + n > nargs {
            break;
        }
        used += n;
        nparams += 1;
    }
    (nparams >= fixed).then_some((nparams, used))
}

/// [`classify`] for the first `nparams` parameters of `sig` only, followed
/// by `extra_tys`: a variadic call passes a prefix of the parameters its
/// signature lists, and the omitted ones take no register or stack slot.
pub fn classify_prefix(sig: &Signature, nparams: usize, extra_tys: &[Type]) -> Result<AbiInfo, CodegenError> {
    let mut info = AbiInfo::default();
    let (mut ni, mut nf, mut off) = (0usize, 0u8, 0u32);
    let params = &sig.params[..nparams];
    let tys = params.iter().map(|p| p.ty).chain(extra_tys.iter().copied());
    let fixed = sig.variadic_from.map_or(usize::MAX, usize::from);
    for (i, ty) in tys.enumerate() {
        // An anonymous `__m512` goes on the System V stack, where `va_arg`
        // would have to find it 64-byte aligned. Not implemented: refuse it
        // rather than guess.
        if ty == Type::V512 && i >= fixed {
            return Err(CodegenError::Abi("a variadic 512-bit vector argument is not supported".into()));
        }
        if let Some(forge_ir::ArgPurpose::ByVal { size, align }) = params.get(i).map(|p| p.purpose) {
            if ty != Type::PTR || !align.is_power_of_two() || size == 0 {
                return Err(CodegenError::Abi("invalid byval parameter".into()));
            }
            let align = align.max(8);
            off = off.checked_next_multiple_of(align).ok_or_else(|| CodegenError::Abi("byval offset too large".into()))?;
            info.args.push(ArgLoc::StackValue { off, size });
            off = off.checked_add(size).and_then(|n| n.checked_next_multiple_of(8))
                .filter(|&n| n <= i32::MAX as u32 - 16).ok_or_else(|| CodegenError::Abi("byval arguments too large".into()))?;
            info.stack_align = info.stack_align.max(align);
            continue;
        }
        if ty == Type::I128 {
            if ni + 2 <= INT_ARGS.len() {
                info.args.push(ArgLoc::RegPair(INT_ARGS[ni], INT_ARGS[ni + 1]));
                ni += 2;
            } else {
                off = align_up(off, 16);
                info.args.push(ArgLoc::StackPair(off));
                off += 16;
            }
            continue;
        }
        if ty.uses_fp_regs() {
            if nf < 8 {
                info.args.push(ArgLoc::Reg(xmm(nf)));
                nf += 1;
                continue;
            }
        } else if ni < INT_ARGS.len() {
            info.args.push(ArgLoc::Reg(INT_ARGS[ni]));
            ni += 1;
            continue;
        }
        let size = match ty {
            Type::V512 => 64,
            Type::V256 => 32,
            Type::V128 => 16,
            _ => 8,
        };
        off = align_up(off, size);
        info.args.push(ArgLoc::Stack(off));
        off += size;
        if size > 16 {
            info.stack_align = info.stack_align.max(size);
        }
    }
    info.stack_size = align_up(off, 16);
    info.num_xmm = nf;
    info.num_gpr = ni as u8;
    info.stack_used = off;
    let (mut ri, mut rf) = (0usize, 0u8);
    for r in &sig.returns {
        if r.ty == Type::I128 {
            if ri + 2 > INT_RETS.len() {
                return Err(CodegenError::Abi("too many integer return values".into()));
            }
            info.rets.push(ArgLoc::RegPair(INT_RETS[ri], INT_RETS[ri + 1]));
            ri += 2;
        } else if r.ty.uses_fp_regs() {
            if rf >= 4 {
                return Err(CodegenError::Abi("more than 4 float return values".into()));
            }
            info.rets.push(ArgLoc::Reg(xmm(rf)));
            rf += 1;
        } else {
            if ri >= INT_RETS.len() {
                return Err(CodegenError::Abi("more than 5 integer return values".into()));
            }
            info.rets.push(ArgLoc::Reg(INT_RETS[ri]));
            ri += 1;
        }
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16_sysv_classification() {
        let mut params = vec![Type::F16; 10];
        params.push(Type::I64);
        let sig = Signature::new(&params, &[Type::F16]);

        // System V: xmm0..xmm7, then 8-byte stack slots; i64 uses rdi.
        let sysv = classify(&sig, &[]).unwrap();
        assert_eq!(sysv.num_xmm, 8);
        for i in 0..8u8 {
            assert_eq!(sysv.args[i as usize], ArgLoc::Reg(xmm(i)));
        }
        assert_eq!(sysv.args[8], ArgLoc::Stack(0));
        assert_eq!(sysv.args[9], ArgLoc::Stack(8));
        assert_eq!(sysv.args[10], ArgLoc::Reg(RDI));
        assert_eq!(sysv.rets.as_slice(), &[ArgLoc::Reg(xmm(0))]);
    }

    /// A variadic call covers a prefix of the parameters listed after
    /// `...`; a prototyped `i128` takes two flattened arguments or none.
    #[test]
    fn covered_params_stop_at_the_arguments_passed() {
        let mut sig = Signature::new(&[Type::I64, Type::I64, Type::I128, Type::F64], &[]);
        assert_eq!(covered_params(&sig, 5), Some((4, 5)));
        assert_eq!(covered_params(&sig, 7), Some((4, 5)));
        // Not variadic: every parameter is fixed.
        assert_eq!(covered_params(&sig, 4), None);
        sig.variadic_from = Some(1);
        assert_eq!(covered_params(&sig, 0), None);
        assert_eq!(covered_params(&sig, 1), Some((1, 1)));
        assert_eq!(covered_params(&sig, 2), Some((2, 2)));
        // One more argument cannot be half of the `i128`.
        assert_eq!(covered_params(&sig, 3), Some((2, 2)));
        assert_eq!(covered_params(&sig, 4), Some((3, 4)));
    }

    /// Omitted parameters take no register and no stack slot.
    #[test]
    fn classify_prefix_ignores_omitted_parameters() {
        let mut sig = Signature::new(&[Type::I64, Type::F64, Type::I128, Type::I64], &[Type::I32]);
        sig.variadic_from = Some(1);
        let short = classify_prefix(&sig, 1, &[Type::I64]).unwrap();
        let exact = classify(&Signature::new(&[Type::I64, Type::I64], &[Type::I32]), &[]).unwrap();
        assert_eq!(short.args, exact.args);
        assert_eq!((short.num_xmm, short.num_gpr, short.stack_size), (exact.num_xmm, exact.num_gpr, exact.stack_size));
        let all = classify_prefix(&sig, 4, &[]).unwrap();
        assert_eq!(all.args, classify(&sig, &[]).unwrap().args);
    }

    /// What a System V `va_start` needs: the registers the named
    /// parameters use, and where their stack arguments end.
    #[test]
    fn sysv_named_parameter_usage() {
        let abi = |params: &[Type]| classify(&Signature::new(params, &[]), &[]).unwrap();
        let none = abi(&[]);
        assert_eq!((none.num_gpr, none.num_xmm, none.stack_used), (0, 0, 0));
        let mixed = abi(&[Type::I64, Type::F64, Type::I32, Type::F32]);
        assert_eq!((mixed.num_gpr, mixed.num_xmm, mixed.stack_used), (2, 2, 0));
        // The seventh integer and the ninth float are stack arguments.
        let full = abi(&[[Type::I64; 7].as_slice(), [Type::F64; 9].as_slice()].concat());
        assert_eq!((full.num_gpr, full.num_xmm, full.stack_used), (6, 8, 16));
        // An `i128` with one register left goes to an aligned stack slot
        // and leaves that register to the next integer.
        let wide = abi(&[Type::I64, Type::I64, Type::I64, Type::I64, Type::I64, Type::I128]);
        assert_eq!((wide.num_gpr, wide.stack_used), (5, 16));
        let after = abi(&[Type::I64, Type::I64, Type::I64, Type::I64, Type::I64, Type::I64, Type::I64, Type::I128]);
        assert_eq!((after.num_gpr, after.stack_used), (6, 32));
    }
}
