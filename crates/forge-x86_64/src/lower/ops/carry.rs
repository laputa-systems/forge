//! Multiword addition and subtraction through the carry flag.
//!
//! One limb of `a + b + carry` is two overflow operations in the IR:
//!
//! ```text
//! s, c1 = uadd_overflow a, b
//! k = uext carry                    add carry, -1     (CF = carry)
//! r, c2 = uadd_overflow s, k   =>   adc r, a, b
//! out = bor c1, c2                  setb out
//! ```
//! Blocks are lowered from the last instruction to the first, so a limb is
//! lowered before the one that produces its carry. It always reloads CF from
//! the carry's register. When the producer is lowered and nothing between
//! the two writes the flags, [`Lower::link_carry`] deletes the reload, and
//! the `setb` with it when the carry has no other use.

use super::*;

/// How far apart, in IR instructions, the parts of a limb may be.
const WINDOW: usize = 64;

/// `r, out = op(a, b, carry)`, where `first` and `ext` are the limb's other
/// overflow operation and the extension of its carry.
struct Limb {
    a: Value,
    b: Value,
    carry: Value,
    first: Inst,
    ext: Inst,
}

impl Lower<'_> {
    /// Lowers an overflow operation that is not read as a condition.
    pub(super) fn lower_overflow(&mut self, inst: Inst, op: OverflowOp, args: [Value; 2]) {
        let f = self.f;
        let flag = f.result(inst, 1);
        let join = self.deferred_join(inst);
        if (join.is_some() || self.c.uses[flag.index()] == 0)
            && let Some(limb) = self.limb(inst)
            && self.c.uses[f.result(limb.first, 1).index()] == 0
        {
            self.fuse(limb.first);
            self.fuse(limb.ext);
            self.c.uses[flag.index()] = 0;
            let r = f.result(inst, 0);
            let rd = if self.c.uses[r.index()] > 0 { self.vreg(r) } else { self.new_int() };
            self.emit_with_carry(op, limb.carry, limb.a, Some(limb.b), rd, join.is_some());
            if let Some(join) = join {
                self.define_carry(f.first_result(join), Cc::B);
            }
            return;
        }
        assert!(join.is_none(), "a carry-out was moved to an operation that is not a limb");
        let cc = self.emit_overflow(inst, op, args[0], args[1]);
        if self.c.uses[flag.index()] > 0 {
            self.define_carry(flag, cc);
        }
    }

    /// Defines `flag` from the condition `cc` of the instruction just
    /// emitted, unless its only reader takes the carry from the flags.
    fn define_carry(&mut self, flag: Value, cc: Cc) {
        if cc == Cc::B && self.link_carry(flag) {
            self.c.uses[flag.index()] -= 1;
        }
        if self.c.uses[flag.index()] > 0 {
            let rd = self.vreg(flag);
            self.emit(MInst::Setcc { cc, rd });
        }
    }

    /// Deletes the reload of CF from `flag` that follows the instruction
    /// being emitted, if CF still holds `flag` there.
    fn link_carry(&mut self, flag: Value) -> bool {
        let reg = self.vreg(flag);
        for k in (1..self.c.rev.len()).rev() {
            match self.c.rev[k] {
                MInst::AluImm { op: AluOp::Add, sz: Sz::B, flags: true, rn, imm: -1, .. } if rn == reg => {
                    debug_assert!(self.c.rev[k - 1].reads_flags());
                    self.c.rev.remove(k);
                    if !self.c.rev_locs.is_empty() {
                        self.c.rev_locs.remove(k);
                    }
                    return true;
                }
                mi if !mi.keeps_flags() => return false,
                _ => {}
            }
        }
        false
    }

    /// `rd = a + b + carry` or `a - b - carry` (`b` absent: zero). CF is the
    /// carry or borrow out.
    pub(super) fn emit_with_carry(&mut self, op: OverflowOp, carry: Value, a: Value, b: Option<Value>, rd: Reg, flags: bool) {
        let add = op == OverflowOp::Uadd;
        let sz = op_sz(self.ty(a));
        let (mut a, mut b) = (a, b);
        if add
            && let Some(y) = b
            && self.iconst(a).is_some()
        {
            (a, b) = (y, Some(a));
        }
        let rn = self.reg(a);
        let rhs = match b {
            None => Ok(0),
            Some(y) => match self.imm(y) {
                Some(imm) => {
                    self.consume(y);
                    Ok(imm)
                }
                None => Err(self.reg(y)),
            },
        };
        let carry = self.reg(carry);
        let scratch = self.new_int();
        self.emit(MInst::AluImm { op: AluOp::Add, sz: Sz::B, flags: true, rd: scratch, rn: carry, imm: -1 });
        let op = if add { AluOp::Adc } else { AluOp::Sbb };
        self.emit(match rhs {
            Ok(imm) => MInst::AluImm { op, sz, flags, rd, rn, imm },
            Err(rm) => MInst::Alu { op, sz, flags, rd, rn, rm },
        });
    }

    /// `v = uext c`, read only by `user`, where `c` is 0 or 1.
    pub(super) fn carry_operand(&self, v: Value, user: Inst) -> Option<(Inst, Value)> {
        let ext = self.fusable(v, user)?;
        let InstData::Unary { op: UnaryOp::Uext, arg, .. } = *self.f.inst(ext) else { return None };
        let carry = self.f.resolve(arg);
        (self.ty(carry) == Type::I8 && self.iconst(carry).is_none() && self.is_flag(carry, &mut SmallVec::new())).then_some((ext, carry))
    }

    /// The carry-out of an addition or subtraction in this block, whose
    /// flags may still be live where it is read.
    pub(super) fn is_block_carry(&self, v: Value) -> bool {
        let overflow = |v| match self.f.value_def(v) {
            ValueDef::Result(i, 1) => {
                self.c.inst_block[i.index()] == self.cur_block && matches!(self.f.inst(i), InstData::Overflow { op: OverflowOp::Uadd | OverflowOp::Usub, .. })
            }
            _ => false,
        };
        overflow(v)
            || matches!(self.f.value_inst_data(self.f.resolve(v)), Some(&InstData::Binary { op: BinaryOp::Bor | BinaryOp::Bxor, args: [x, y] }) if overflow(x) && overflow(y))
    }

    /// True if `v` is 0 or 1. A value met again through a loop does not add
    /// anything to what the other inputs of the loop's parameter can be.
    fn is_flag(&self, v: Value, seen: &mut SmallVec<[Value; 16]>) -> bool {
        let f = self.f;
        let v = f.resolve(v);
        if seen.contains(&v) {
            return true;
        }
        if seen.len() == 16 {
            return false;
        }
        seen.push(v);
        match f.value_def(v) {
            ValueDef::Result(i, n) => match *f.inst(i) {
                InstData::Icmp { .. } | InstData::Fcmp { .. } => true,
                InstData::Overflow { .. } => n == 1,
                InstData::Iconst { imm, .. } => matches!(imm, 0 | 1),
                InstData::Load { flags, .. } => flags.contains(MemFlags::BOOL),
                InstData::Binary { op: BinaryOp::Band | BinaryOp::Bor | BinaryOp::Bxor, args } | InstData::Select { args, .. } => {
                    args.iter().all(|&x| self.is_flag(x, seen))
                }
                _ => false,
            },
            ValueDef::Param(block, k) => {
                if Some(block) == f.entry_block() || f.blocks.len() > 256 {
                    return false;
                }
                let mut ok = true;
                for b in 0..f.blocks.len() as u32 {
                    let Some(t) = f.terminator(Block(b)) else { continue };
                    f.for_each_dest(t, |dest| {
                        if dest.block == block {
                            ok = ok && f.list(dest.args).get(k as usize).is_some_and(|&x| self.is_flag(x, seen));
                        }
                    });
                }
                ok
            }
            ValueDef::Alias(_) => false,
        }
    }

    /// Matches a limb by its second overflow operation, which adds the carry
    /// to the sum of the limbs or the other limb to `a + carry`.
    fn limb(&self, second: Inst) -> Option<Limb> {
        let f = self.f;
        let InstData::Overflow { op: op @ (OverflowOp::Uadd | OverflowOp::Usub), args } = *f.inst(second) else { return None };
        if self.ty(args[0]).bits() < 32 || self.ty(args[0]).bits() > 64 {
            return None;
        }
        let orders = |[x, y]: [Value; 2]| if op == OverflowOp::Uadd { [Some((x, y)), Some((y, x))] } else { [Some((x, y)), None] };
        for (sum, other) in orders(args).into_iter().flatten() {
            let ValueDef::Result(first, 0) = f.value_def(sum) else { continue };
            let InstData::Overflow { op: first_op, args: inner } = *f.inst(first) else { continue };
            if first_op != op
                || self.c.uses[f.resolve(sum).index()] != 1
                || self.c.inst_block[first.index()] != self.c.inst_block[second.index()]
                || self.c.fused[first.index()]
                || self.c.hoist_to[first.index()] != NONE
            {
                continue;
            }
            if let Some((ext, carry)) = self.carry_operand(other, second) {
                return Some(Limb { a: inner[0], b: inner[1], carry, first, ext });
            }
            for (a, k) in orders(inner).into_iter().flatten() {
                if let Some((ext, carry)) = self.carry_operand(k, first) {
                    return Some(Limb { a, b: other, carry, first, ext });
                }
            }
        }
        None
    }

    /// `inst` joins the two carries of a limb, at most one of which is set.
    /// Leaves its definition to the limb, which comes earlier in the block.
    pub(super) fn defer_join(&mut self, inst: Inst, a: Value, b: Value) -> bool {
        let f = self.f;
        for (c1, c2) in [(a, b), (b, a)] {
            let (ValueDef::Result(first, 1), ValueDef::Result(second, 1)) = (f.value_def(c1), f.value_def(c2)) else { return false };
            let c1 = f.resolve(c1);
            if self.c.uses[c1.index()] == 1
                && self.c.uses[f.resolve(c2).index()] == 1
                && self.c.inst_block[inst.index()] == self.cur_block
                && self.c.inst_block[second.index()] == self.cur_block
                && !self.c.fused[second.index()]
                && self.c.hoist_to[second.index()] == NONE
                && self.limb(second).is_some_and(|l| l.first == first)
                && f.block_insts(Block(self.cur_block))[..=self.cur_pos].iter().rev().take(WINDOW).any(|&i| i == second)
            {
                self.c.fused[inst.index()] = true;
                self.c.uses[c1.index()] = 0;
                return true;
            }
        }
        false
    }

    /// The join of carries that [`Self::defer_join`] left to `second`.
    fn deferred_join(&self, second: Inst) -> Option<Inst> {
        let f = self.f;
        let c2 = f.result(second, 1);
        if self.c.uses[c2.index()] != 1 {
            return None;
        }
        let later = &f.block_insts(Block(self.cur_block))[self.cur_pos + 1..];
        later.iter().copied().take(WINDOW).find(|&i| {
            let InstData::Binary { op: BinaryOp::Bor | BinaryOp::Bxor, args: [x, y] } = *f.inst(i) else { return false };
            let (x, y) = (f.resolve(x), f.resolve(y));
            self.c.fused[i.index()] && self.c.uses[f.first_result(i).index()] > 0 && (x == c2 && self.c.uses[y.index()] == 0 || y == c2 && self.c.uses[x.index()] == 0)
        })
    }

    /// An operand `s + uext c` (`s - uext c`) of `inst`, where `c` is the
    /// carry of the operation that computed `s`. Such a sum does not wrap:
    /// `s` is at most MAX - 1 when an addition carried and at least 1 when
    /// a subtraction borrowed. So `inst` can take `c` as its carry-in with
    /// the same result and carry-out.
    pub(super) fn end_around_carry(&self, inst: Inst, op: OverflowOp, args: [Value; 2]) -> Option<(Inst, Inst, [Value; 3])> {
        let f = self.f;
        let (inner, orders) = match op {
            OverflowOp::Uadd => (BinaryOp::Iadd, &[(0, 1), (1, 0)][..]),
            OverflowOp::Usub => (BinaryOp::Isub, &[(0, 1)][..]),
            _ => return None,
        };
        if self.ty(args[0]).bits() < 32 {
            return None;
        }
        for &(i, j) in orders {
            let Some(sum) = self.fusable(args[i], inst) else { continue };
            let InstData::Binary { op: o, args: parts } = *f.inst(sum) else { continue };
            if o != inner {
                continue;
            }
            for &(p, q) in orders {
                if let Some((ext, carry)) = self.carry_operand(parts[q], sum)
                    && let (ValueDef::Result(d, 1), ValueDef::Result(e, 0)) = (f.value_def(carry), f.value_def(parts[p]))
                    && d == e
                    && matches!(*f.inst(d), InstData::Overflow { op: o, .. } if o == op)
                {
                    return Some((sum, ext, [parts[p], args[j], carry]));
                }
            }
        }
        None
    }
}
