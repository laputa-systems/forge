//! `FORGE_KEPT_LOADS=<dir>`: one JSON line per load that store-to-load
//! forwarding leaves in the final code, with the reason it stays.
//!
//! The report reads the module after the last pass and decides nothing: it
//! runs [`cse`](crate::cse) on a copy of each body to see which loads the
//! pass keeps there, throws the copy away, and then walks back from every
//! load of the body along all paths to the accesses that could give its
//! value. A walk goes on past what stops the pass (a call, a store that may
//! alias), so that a call with no known value behind it is not blamed: that
//! load is the first access of its place.
//!
//! Each site of the final code is one line, however often a pass looked at
//! it before. The register allocator adds one line per function to the same
//! file (see `forge_codegen::regalloc`).

use std::collections::VecDeque;
use std::fmt::Write as _;

use forge_ir::analysis::{Cfg, DomTree, LoopInfo};
use forge_ir::time::json_str;
use forge_ir::*;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

use crate::alias::{AliasInfo, Base, Loc, loc};
use crate::util::{IncomingEdges, edge, iconst_of, incoming_edges};
use crate::{OptLevel, PassCtx};

/// Why a load stays. A load with several obstacles has the first that
/// applies in the order of the checks in `Walk::verdict`, and the others
/// in `also`.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Reason {
    Volatile,
    Atomic,
    /// The address chain is too long to analyze.
    UnknownAddress,
    /// No access that the report can name gives its value on any path, since
    /// the address was computed. What may have written it is in `also`: a
    /// call that was given the place to fill, most often.
    FirstAccess,
    /// The only earlier access is this load itself, one turn of a loop ago.
    OwnLoop,
    /// Some paths have the value, others do not.
    OnePath,
    /// Every path has the value, but a store that may alias is in between.
    Alias,
    /// Every path has the value, but a call that may write is in between.
    Call,
    /// Every path has the value, but an atomic access or fence is in between.
    Barrier,
    /// The value came with a wider access, and a store into another part of
    /// that one is in between: the pass forgets the whole of it.
    PartOverwritten,
    /// A `memcpy`, `memmove` or `memset` of a known length wrote it.
    Copied,
    /// Only some of its bytes are known.
    PartKnown,
    /// Several accesses cover it together, and the pass does not put these
    /// together here (at most three scalars, or two halves of a vector, and
    /// none where paths meet).
    SeveralStores,
    /// One access has all of it, in a type or width that the pass does not
    /// convert here (where paths meet it converts none).
    Type,
    /// Every path has the same value, but paths meet above the block of the
    /// load and one of them writes memory elsewhere: the pass drops what it
    /// knew there.
    SameValueAbove,
    /// Every path has a value, not the same, and the paths meet above the
    /// block of the load: that block needs a parameter, and the pass adds
    /// one only where the load itself is.
    MeetsAbove,
    /// The load is where paths meet, and nothing in between writes the
    /// place, but the search of the pass stops at an instruction there: a
    /// trapping division, an atomic access or lifetime marker of something
    /// else, an unwind edge, or a call or copy before the load.
    Opaque,
    /// Nothing is in the way, but the pass stops at one of its limits: how
    /// much it remembers and searches, and where paths meet, no statics and
    /// no `readonly` loads.
    Limit,
    /// The pass removes this load when it runs once more: a later pass made
    /// it redundant.
    Late,
    /// The pass removes this load when it runs once more, and makes another
    /// of the same place where paths part or meet.
    LateMoved,
    /// None of the above, or the walk of this report was cut short.
    Unknown,
}

impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Reason::Volatile => "volatile",
            Reason::Atomic => "atomic",
            Reason::UnknownAddress => "unknown_address",
            Reason::FirstAccess => "first_access",
            Reason::OwnLoop => "own_loop",
            Reason::OnePath => "one_path",
            Reason::Alias => "alias",
            Reason::Call => "call",
            Reason::Barrier => "barrier",
            Reason::PartOverwritten => "part_overwritten",
            Reason::Copied => "copied",
            Reason::PartKnown => "part_known",
            Reason::SeveralStores => "several_stores",
            Reason::Type => "type",
            Reason::SameValueAbove => "same_value_above",
            Reason::MeetsAbove => "meets_above",
            Reason::Opaque => "opaque",
            Reason::Limit => "limit",
            Reason::Late => "late",
            Reason::LateMoved => "late_moved",
            Reason::Unknown => "unknown",
        }
    }
}

/// One kept load.
pub struct Kept {
    pub block: Block,
    pub inst: Inst,
    pub reason: Reason,
    /// What else is in the way.
    pub also: SmallVec<[Reason; 4]>,
    /// The first instruction met on the way back that `reason` is about, or
    /// else one of `also`: the store, the call, the copy.
    pub by: Option<Inst>,
    /// Loops around the load.
    pub depth: u32,
}

/// What is between an access and the load, one bit each.
const BARS: [Reason; 4] = [Reason::Alias, Reason::Call, Reason::Barrier, Reason::PartOverwritten];
const BY_ALIAS: usize = 0;
const BY_CALL: usize = 1;
const BY_BARRIER: usize = 2;
const BY_PART: usize = 3;

/// The first instruction met of each kind of [`BARS`].
type Bars = [Option<Inst>; BARS.len()];

/// States of one walk, at most.
const MAX_STATES: usize = 4096;
/// Offsets one walk follows a base with into a block, at most: a pointer
/// that moves in a loop is followed for this many turns.
const MAX_OFFSETS: usize = 4;
/// Instructions one walk looks at, at most.
const MAX_STEPS: usize = 1 << 18;

/// A place on the way back from the load: the end of `block`, or `upto`
/// instructions of it.
#[derive(Clone)]
struct At {
    block: Block,
    upto: usize,
    /// Which way into the block of the load the walk took.
    way: u32,
    place: Loc,
    /// The bytes of the load that are not found yet.
    need: u64,
    /// The accesses that gave the others; four stand for more.
    parts: SmallVec<[Inst; 4]>,
    copied: Option<Inst>,
    /// Where stores passed that a wider access of the place may hold too:
    /// offset from the place and size, in order.
    near: SmallVec<[(i64, u64, Inst); 4]>,
    bars: Bars,
}

/// How a path ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    /// One access has every byte.
    Whole(Inst),
    Several,
    Copied(Inst),
    /// Some bytes, then nothing.
    Part,
    Nothing,
}

/// What it takes to make the value of the load from the accesses found.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fit {
    /// Nothing, or a bit cast.
    Exact,
    /// Shifts or lanes, which the pass uses except where paths meet.
    Converts,
    No,
}

struct End {
    way: u32,
    found: Found,
    fit: Fit,
    bars: Bars,
}

impl End {
    fn has_bar(&self, k: usize) -> bool {
        self.bars[k].is_some()
    }
}

struct Walk<'a> {
    f: &'a Function,
    cx: &'a PassCtx<'a>,
    alias: &'a AliasInfo,
    dt: &'a DomTree,
    edges: &'a IncomingEdges,
    inst_block: &'a [Block],
    load: Inst,
    ty: Type,
    /// The widest access of the function, in bytes.
    widest: i64,
    ends: Vec<End>,
    /// Accesses of memory passed, and blocks, for [`Reason::Limit`].
    accesses: usize,
    blocks: usize,
    /// The walk left the block of the load.
    left: bool,
    /// Paths meet on the way, above the block of the load.
    meet: bool,
    /// An instruction met that the search where paths meet does not pass.
    opaque: Option<Inst>,
    cut: bool,
}

/// One bit for each byte of an access of `size` bytes.
fn every_byte(size: u64) -> u64 {
    if size >= 64 { u64::MAX } else { (1 << size) - 1 }
}

fn is_call_or_copy(d: &InstData) -> bool {
    matches!(d, InstData::Call { .. } | InstData::CallIndirect { .. } | InstData::MemOp { .. })
}

impl Walk<'_> {
    fn run(&mut self, block: Block, at: usize, place: Loc) {
        let need = every_byte(place.size);
        let mut todo = VecDeque::new();
        todo.push_back(At { block, upto: at, way: 0, place, need, parts: SmallVec::new(), copied: None, near: SmallVec::new(), bars: Bars::default() });
        let mut seen = FxHashSet::default();
        let mut offsets: FxHashMap<(Block, Base), SmallVec<[i64; MAX_OFFSETS]>> = FxHashMap::default();
        let mut steps = 0;
        while let Some(mut s) = todo.pop_front() {
            if seen.len() > MAX_STATES || steps > MAX_STEPS {
                self.cut = true;
                return;
            }
            self.blocks += 1;
            let insts = &self.f.block_insts(s.block)[..s.upto];
            steps += insts.len();
            if insts.iter().rev().any(|&i| self.step(i, &mut s)) {
                continue;
            }
            let incoming = &self.edges[s.block.index()];
            if Some(s.block) == self.f.entry_block() {
                self.end(Found::Nothing, Fit::No, &s);
            }
            self.meet |= incoming.len() > 1 && s.block != block;
            let first = !std::mem::replace(&mut self.left, true);
            for (way, &(term, e)) in incoming.iter().enumerate() {
                let from = self.inst_block[term.index()];
                if !self.dt.is_reachable(from) {
                    continue;
                }
                if e != 0 && matches!(self.f.inst(term), InstData::Invoke { .. }) {
                    self.opaque.get_or_insert(term);
                }
                let mut n = At { block: from, upto: self.f.block_insts(from).len(), ..s.clone() };
                if first {
                    n.way = way as u32;
                }
                if let Base::Val(v) = s.place.base
                    && let ValueDef::Param(b, k) = self.f.value_def(v)
                    && b == s.block
                {
                    let args = self.f.list(edge(self.f, term, e as usize).args);
                    n.place = loc(self.f, args[k as usize], s.place.off, s.place.size);
                }
                let known = offsets.entry((from, n.place.base)).or_default();
                if n.place.base != Base::Unknown && !known.contains(&n.place.off) && known.len() < MAX_OFFSETS {
                    known.push(n.place.off);
                }
                if !known.contains(&n.place.off) {
                    self.end(Found::Nothing, Fit::No, &s);
                    continue;
                }
                let near: SmallVec<[(i64, u64); 4]> = n.near.iter().map(|x| (x.0, x.1)).collect();
                let bars = n.bars.map(|b| b.is_some());
                if seen.insert((from, n.way, n.place.base, n.place.off, n.need, n.parts.clone(), n.copied, near, bars)) {
                    todo.push_back(n);
                }
            }
        }
    }

    fn end(&mut self, found: Found, fit: Fit, s: &At) {
        // A path that gave some bytes and then nothing.
        let found = if found == Found::Nothing && s.need != every_byte(s.place.size) { Found::Part } else { found };
        let same = |e: &End| e.way == s.way && e.found == found && e.fit == fit && (0..BARS.len()).all(|k| e.has_bar(k) == s.bars[k].is_some());
        if !self.ends.iter().any(same) {
            self.ends.push(End { way: s.way, found, fit, bars: s.bars });
        }
    }

    /// The part of the place that is still wanted.
    fn wanted(&self, s: &At) -> Loc {
        let first = u64::from(s.need.trailing_zeros());
        let last = u64::from(64 - s.need.leading_zeros());
        Loc { base: s.place.base, off: s.place.off.wrapping_add(first as i64), size: last - first }
    }

    /// Takes the bytes of `w`, a range off the same base, out of `s`.
    fn take(&self, s: &mut At, w: &Loc) -> bool {
        let before = s.need;
        for k in 0..s.place.size.min(64) {
            let at = s.place.off.wrapping_add(k as i64);
            if (at.wrapping_sub(w.off) as u64) < w.size {
                s.need &= !(1 << k);
            }
        }
        s.need != before
    }

    /// Goes back over access `i` of `w`, a range off the same base. True:
    /// the path ends with every byte found.
    fn access(&mut self, i: Inst, w: &Loc, s: &mut At, flags: MemFlags, stores: bool) -> bool {
        let rel = w.off.wrapping_sub(s.place.off);
        if self.take(s, w) {
            if s.parts.len() < 4 {
                s.parts.push(i);
            }
            let here = Loc { base: w.base, off: rel, size: w.size };
            let over = s.near.iter().find(|&&(off, size, _)| here.overlaps(&Loc { base: w.base, off, size }));
            if let Some(&(_, _, by)) = over {
                s.bars[BY_PART].get_or_insert(by);
            }
            if stores && flags.contains(MemFlags::VOLATILE) {
                s.bars[BY_BARRIER].get_or_insert(i);
            }
            if s.need == 0 {
                // What no code writes is known behind any call.
                if s.parts.len() == 1 && flags.contains(MemFlags::READONLY) {
                    s.bars[BY_CALL] = None;
                    s.bars[BY_BARRIER] = None;
                }
                let found = match (s.copied, &s.parts[..]) {
                    (Some(c), _) => Found::Copied(c),
                    (None, [one]) => Found::Whole(*one),
                    _ => Found::Several,
                };
                self.end(found, self.fit(s, -rel), s);
                return true;
            }
        }
        let reach = self.widest - s.place.size as i64;
        if stores
            && rel < s.place.size as i64 + reach
            && rel + w.size as i64 > -reach
            && let Err(k) = s.near.binary_search_by_key(&(rel, w.size), |n| (n.0, n.1))
        {
            s.near.insert(k, (rel, w.size, i));
        }
        false
    }

    /// Whether [`crate::cse`] makes the value from the parts of `s`, the
    /// last of which starts `skip` bytes before the load.
    fn fit(&self, s: &At, skip: i64) -> Fit {
        let f = self.f;
        let ty = |&i: &Inst| f.value_type(self.value_of(i));
        let scalar = |t: Type| (t.is_int() && t.bits() <= 64) || matches!(t, Type::F32 | Type::F64);
        if let [one] = &s.parts[..] {
            let t = ty(one);
            if t == self.ty || (t.bits() == self.ty.bits() && t.is_float() != self.ty.is_float()) {
                return Fit::Exact;
            }
            let lane = t == Type::V128 && VecShape::from_lane(self.ty).is_some() && (skip as u64).is_multiple_of(s.place.size);
            if lane {
                return Fit::Converts;
            }
        }
        let halves = || {
            s.parts.len() == 2
                && s.parts.iter().all(|i| ty(i).bytes() == 8)
                && (s.parts.iter().all(|&i| crate::util::const_of(f, self.value_of(i)).is_some())
                    || (matches!(s.place.base, Base::Slot(_)) && s.parts.iter().all(|i| ty(i) == Type::I64)))
        };
        let converts = if self.ty == Type::V128 { halves() } else { scalar(self.ty) && s.parts.len() <= 3 && s.parts.iter().all(|i| scalar(ty(i))) };
        if converts { Fit::Converts } else { Fit::No }
    }

    /// Goes back over one instruction. True: the path ends.
    fn step(&mut self, i: Inst, s: &mut At) -> bool {
        let f = self.f;
        if let Base::Val(v) = s.place.base
            && f.value_inst(v) == Some(i)
        {
            self.end(Found::Nothing, Fit::No, s);
            return true;
        }
        let b = self.inst_block[i.index()];
        let wanted = self.wanted(s);
        let near = |w: &Loc, s: &At| w.base == s.place.base && w.base != Base::Unknown;
        match *f.inst(i) {
            InstData::Load { ty, flags, addr, offset } if !flags.contains(MemFlags::VOLATILE) => {
                self.accesses += 1;
                let w = loc(f, addr, i64::from(offset), u64::from(ty.bytes()));
                return near(&w, s) && self.access(i, &w, s, flags, false);
            }
            InstData::Store { flags, value, addr, offset } => {
                self.accesses += 1;
                let w = loc(f, addr, i64::from(offset), u64::from(f.value_type(value).bytes()));
                if near(&w, s) {
                    return self.access(i, &w, s, flags, true);
                }
                if self.alias.may_alias_at(b, i, &wanted, &w) {
                    s.bars[BY_ALIAS].get_or_insert(i);
                }
            }
            InstData::MemOp { args: [dst, _, len], .. } => {
                self.accesses += 1;
                let len = iconst_of(f, len).map(|(_, k)| k as u64);
                let w = loc(f, dst, 0, len.unwrap_or(u64::MAX));
                if near(&w, s) && len.is_some() {
                    if self.take(s, &w) {
                        s.copied = s.copied.or(Some(i));
                        if s.need == 0 {
                            self.end(Found::Copied(i), Fit::Exact, s);
                            return true;
                        }
                    }
                } else if self.alias.may_alias_at(b, i, &wanted, &w) {
                    s.bars[BY_ALIAS].get_or_insert(i);
                }
            }
            InstData::AtomicStore { addr, .. } | InstData::AtomicRmw { addr, .. } | InstData::AtomicCas { addr, .. } => {
                self.opaque.get_or_insert(i);
                let w = loc(f, addr, 0, u64::MAX);
                if self.alias.call_may_touch(&wanted) || self.alias.may_alias_at(b, i, &wanted, &w) {
                    s.bars[BY_BARRIER].get_or_insert(i);
                }
            }
            InstData::AtomicLoad { .. } | InstData::Fence { .. } => {
                self.opaque.get_or_insert(i);
                if self.alias.call_may_touch(&wanted) {
                    s.bars[BY_BARRIER].get_or_insert(i);
                }
            }
            InstData::Call { .. } | InstData::CallIndirect { .. } => {
                if self.alias.call_may_write(f, self.cx, i, &wanted) {
                    s.bars[BY_CALL].get_or_insert(i);
                }
            }
            InstData::Lifetime { slot, .. } => {
                self.opaque.get_or_insert(i);
                if s.place.base == Base::Slot(slot) {
                    self.end(Found::Nothing, Fit::No, s);
                    return true;
                }
            }
            ref d => {
                if !d.is_pure() && !d.is_terminator() {
                    self.opaque.get_or_insert(i);
                }
            }
        }
        false
    }

    /// The value that access `i` stores or loads.
    fn value_of(&self, i: Inst) -> Value {
        match *self.f.inst(i) {
            InstData::Store { value, .. } => self.f.resolve(value),
            _ => self.f.first_result(i),
        }
    }

    /// The bars of the paths that `of` picks, with their instructions.
    fn bars(&self, of: impl Fn(&End) -> bool) -> SmallVec<[(Reason, Option<Inst>); 6]> {
        let first = |k: usize| self.ends.iter().filter(|e| of(e)).find_map(|e| e.bars[k]);
        (0..BARS.len()).filter_map(|k| first(k).map(|i| (BARS[k], Some(i)))).collect()
    }

    /// What is in the way, the reason first.
    fn verdict(&self, block: Block, at: usize, place: &Loc) -> SmallVec<[(Reason, Option<Inst>); 6]> {
        if self.cut {
            return SmallVec::from_slice(&[(Reason::Unknown, None)]);
        }
        let is_own = |e: &End| e.found == Found::Whole(self.load);
        let others = || self.ends.iter().filter(|e| e.found != Found::Nothing && !is_own(e));
        if others().next().is_none() {
            let own = self.ends.iter().any(is_own);
            let mut all = self.bars(|e| is_own(e) || !own);
            all.insert(0, (if own { Reason::OwnLoop } else { Reason::FirstAccess }, None));
            return all;
        }
        let has = |found: Found| self.ends.iter().any(|e| e.found == found);
        let whole = || others().filter_map(|e| if let Found::Whole(i) = e.found { Some((i, e.fit, e.way)) } else { None });
        let mut all: SmallVec<[(Reason, Option<Inst>); 6]> = SmallVec::new();
        if has(Found::Nothing) && self.ends.iter().any(|e| !matches!(e.found, Found::Nothing | Found::Part)) {
            all.push((Reason::OnePath, None));
        }
        all.extend(self.bars(|e| e.found != Found::Nothing));
        if let Some(i) = others().find_map(|e| if let Found::Copied(i) = e.found { Some(i) } else { None }) {
            all.push((Reason::Copied, Some(i)));
        }
        if has(Found::Part) {
            all.push((Reason::PartKnown, None));
        }
        // Where paths meet, only the very type will do.
        let is_join = self.left && self.edges[block.index()].len() > 1;
        let misfit = |strict: bool| {
            let bad = move |fit: Fit| fit == Fit::No || (strict && fit == Fit::Converts);
            let several = others().any(|e| e.found == Found::Several && bad(e.fit)).then_some((Reason::SeveralStores, None));
            let one = whole().find(|&(_, fit, _)| bad(fit)).map(|(i, ..)| (Reason::Type, Some(i)));
            several.into_iter().chain(one)
        };
        all.extend(misfit(is_join));
        if !all.is_empty() {
            if self.meet && !is_join {
                let more: SmallVec<[_; 2]> = misfit(true).filter(|x| all.iter().all(|y| y.0 != x.0)).collect();
                all.extend(more);
            }
            return all;
        }
        // Every path has the value, and nothing writes it in between. Do two
        // values meet above the block of the load?
        let values = || whole().map(|(i, _, way)| (way, self.value_of(i)));
        let differ = values().any(|(w, v)| values().any(|(x, u)| u != v && (x == w || !is_join)));
        if self.meet && (!is_join || differ) {
            let one = !differ && misfit(true).next().is_none();
            all.push((if one { Reason::SameValueAbove } else { Reason::MeetsAbove }, None));
            all.extend(misfit(true));
            return all;
        }
        let limit = if is_join {
            let before = &self.f.block_insts(block)[..at];
            let enters = |&(t, _): &(Inst, u32)| matches!(self.f.inst(t), InstData::Invoke { .. }).then_some(t);
            let stop = self.opaque.or_else(|| before.iter().copied().find(|&i| is_call_or_copy(self.f.inst(i))));
            if let Some(i) = stop.or_else(|| self.edges[block.index()].iter().find_map(enters)) {
                all.push((Reason::Opaque, Some(i)));
                return all;
            }
            let stores = before.iter().filter(|&&i| matches!(self.f.inst(i), InstData::Store { .. })).count();
            let readonly = matches!(self.f.inst(self.load), InstData::Load { flags, .. } if flags.contains(MemFlags::READONLY));
            let fixed = matches!(place.base, Base::Sym(_) | Base::Tls(_));
            stores > 4 || readonly || fixed || at > 48 || self.blocks > 24 || self.edges[block.index()].len() > 6
        } else {
            self.accesses >= 48
        };
        all.push((if limit { Reason::Limit } else { Reason::Unknown }, None));
        all
    }
}

/// The loads of `f` that forwarding keeps, in block order.
pub fn kept_loads(f: &Function, cx: &PassCtx) -> Vec<Kept> {
    let cfg = Cfg::compute(f);
    let dt = DomTree::compute(f, &cfg);
    let loops = LoopInfo::compute(f, &cfg, &dt);
    let alias = AliasInfo::compute_with_order_cx(f, &dt.rpo, Some(cx));
    let edges = incoming_edges(f);
    let inst_block = crate::util::inst_blocks(f);
    let width = |i| match *f.inst(i) {
        InstData::Load { ty, .. } => ty.bytes(),
        InstData::Store { value, .. } => f.value_type(value).bytes(),
        _ => 0,
    };
    let widest = f.layout_insts().map(|(_, i)| i64::from(width(i))).max().unwrap_or(0);
    // What the pass makes of this very body. It may move a load to where
    // paths part instead of removing it: a new load of the same place.
    let mut copy = f.clone();
    crate::util::resolve_aliases(&mut copy);
    crate::cse::cse(&mut copy, cx);
    let mut stays = BitSet::new(f.insts.len());
    let mut moved: Vec<Loc> = Vec::new();
    for (_, i) in copy.layout_insts() {
        if i.index() < f.insts.len() {
            stays.insert(i.index());
        } else if let InstData::Load { ty, addr, offset, .. } = *copy.inst(i) {
            moved.push(loc(&copy, addr, i64::from(offset), u64::from(ty.bytes())));
        }
    }
    let mut out = Vec::new();
    for &block in f.layout.iter().filter(|&&b| dt.is_reachable(b)) {
        for (at, &inst) in f.block_insts(block).iter().enumerate() {
            let why = match *f.inst(inst) {
                InstData::AtomicLoad { .. } => SmallVec::from_slice(&[(Reason::Atomic, None)]),
                InstData::Load { flags, .. } if flags.contains(MemFlags::VOLATILE) => SmallVec::from_slice(&[(Reason::Volatile, None)]),
                InstData::Load { ty, addr, offset, .. } => {
                    let place = loc(f, addr, i64::from(offset), u64::from(ty.bytes()));
                    if place.base == Base::Unknown {
                        SmallVec::from_slice(&[(Reason::UnknownAddress, None)])
                    } else if !stays.contains(inst.index()) {
                        SmallVec::from_slice(&[(if moved.contains(&place) { Reason::LateMoved } else { Reason::Late }, None)])
                    } else {
                        let mut walk = Walk {
                            f,
                            cx,
                            alias: &alias,
                            dt: &dt,
                            edges: &edges,
                            inst_block: &inst_block,
                            load: inst,
                            ty,
                            widest,
                            ends: Vec::new(),
                            accesses: 0,
                            blocks: 0,
                            left: false,
                            meet: false,
                            opaque: None,
                            cut: false,
                        };
                        walk.run(block, at, place);
                        walk.verdict(block, at, &place)
                    }
                }
                _ => continue,
            };
            out.push(Kept {
                block,
                inst,
                reason: why[0].0,
                also: why[1..].iter().map(|x| x.0).collect(),
                by: why.iter().find_map(|x| x.1),
                depth: loops.loop_depth(block),
            });
        }
    }
    out
}

/// Adds the loads that `module`, as it goes to code generation, keeps to the
/// file of this process, if there is one.
pub fn report(module: &Module, level: OptLevel) {
    let Some(file) = forge_ir::time::kept_loads_file() else { return };
    let mut text = String::new();
    write_report(&mut text, module, level);
    forge_ir::time::append_report(file, &text);
}

fn write_report(out: &mut String, module: &Module, level: OptLevel) {
    let decls = &module.decls;
    let summaries = crate::fnattr::solve_module(&module.bodies, decls);
    let attrs = summaries.as_ref().map(|table| crate::fnattr::AttrView { table, hidden: None });
    for (k, f) in module.bodies.iter().enumerate() {
        let Some(f) = f else { continue };
        let cx = PassCtx { decls, level: crate::capped(level, f), attrs };
        let name = json_str(&decls.funcs[k].name).to_string();
        for l in &kept_loads(f, &cx) {
            write_load(out, f, decls, &name, l);
        }
    }
}

fn write_load(out: &mut String, f: &Function, decls: &ModuleDecls, name: &str, l: &Kept) {
    let (ty, addr, offset) = match *f.inst(l.inst) {
        InstData::Load { ty, addr, offset, .. } => (ty, addr, offset),
        InstData::AtomicLoad { ty, addr, .. } => (ty, addr, 0),
        _ => unreachable!("not a load"),
    };
    let place = loc(f, addr, i64::from(offset), u64::from(ty.bytes()));
    let pass = match l.reason {
        // No forwarding pass looks at these.
        Reason::Volatile | Reason::Atomic => "none",
        _ => "cse",
    };
    let _ = write!(
        out,
        "{{\"load\":{name},\"block\":\"{}\",\"value\":\"{}\",\"type\":\"{ty}\",\"size\":{},\"base\":{},\"offset\":{},\"depth\":{},\"pass\":\"{pass}\",\"reason\":\"{}\"",
        l.block,
        f.first_result(l.inst),
        ty.bytes(),
        json_str(&base_name(f, decls, place.base)),
        place.off,
        l.depth,
        l.reason.name(),
    );
    if !l.also.is_empty() {
        let also: Vec<String> = l.also.iter().map(|r| format!("\"{}\"", r.name())).collect();
        let _ = write!(out, ",\"also\":[{}]", also.join(","));
    }
    if let Some(i) = l.by {
        let _ = write!(out, ",\"by\":{}", json_str(&inst_name(f, decls, i)));
    }
    let (file, line, _) = unpack_loc(f.locs.get(l.inst.index()).copied().unwrap_or(0));
    if line != 0
        && let Some(file) = decls.debug.as_ref().and_then(|d| d.files.get(file as usize))
    {
        let _ = write!(out, ",\"at\":{}", json_str(&format!("{file}:{line}")));
    }
    out.push_str("}\n");
}

/// `v3 = load` (what computes the address), a symbol, a stack slot.
fn base_name(f: &Function, decls: &ModuleDecls, base: Base) -> String {
    match base {
        Base::Slot(s) => format!("{s}"),
        Base::Sym(s) => format!("@{}", decls.symbol_name(s)),
        Base::Tls(d) => format!("tls @{}", decls.symbol_name(Symbol::Data(d))),
        Base::Val(v) => match f.value_def(v) {
            ValueDef::Param(b, _) => format!("{v} = {}", if Some(b) == f.entry_block() { "param" } else { "block param" }),
            _ => format!("{v} = {}", f.value_inst_data(v).map_or("value", op_name)),
        },
        Base::Unknown => "?".into(),
    }
}

fn op_name(d: &InstData) -> &'static str {
    match d {
        InstData::Load { .. } => "load",
        InstData::Call { .. } | InstData::CallIndirect { .. } => "call",
        InstData::Binary { .. } => "arithmetic",
        InstData::Select { .. } => "select",
        InstData::Iconst { .. } => "constant",
        _ => "value",
    }
}

fn inst_name(f: &Function, decls: &ModuleDecls, i: Inst) -> String {
    let at = |addr, offset| {
        let (base, off) = crate::alias::decompose(f, addr, i64::from(offset));
        format!("{} {off:+}", base_name(f, decls, base))
    };
    match *f.inst(i) {
        InstData::Load { ty, addr, offset, .. } => format!("load.{ty} [{}]", at(addr, offset)),
        InstData::Store { value, addr, offset, .. } => format!("store.{} [{}]", f.value_type(value), at(addr, offset)),
        InstData::MemOp { kind, args } => format!("{} [{}]", kind.name(), at(args[0], 0)),
        InstData::Call { callee, .. } => format!("call @{}", decls.func(callee).name),
        InstData::CallIndirect { .. } => "call_indirect".into(),
        InstData::AtomicLoad { .. } | InstData::AtomicStore { .. } | InstData::AtomicRmw { .. } | InstData::AtomicCas { .. } => "atomic access".into(),
        InstData::Fence { .. } => "fence".into(),
        InstData::Lifetime { slot, .. } => format!("lifetime {slot}"),
        InstData::Invoke { .. } => "unwind edge".into(),
        _ => "trapping operation".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cse::cse;

    /// The kept loads of `@f` after `cse`, and the body.
    fn kept(body: &str) -> (Module, FuncId, Vec<Kept>) {
        let src = format!(
            "decl @other() import\ndecl @write(i64) import\n\
             func @f(i64, i64, i64, i64) -> i64 local {{\n{}\n}}\n",
            body.trim()
        );
        let mut m = forge_ir::parse::parse_module(&src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        forge_ir::verify::verify_module(&m).unwrap_or_else(|e| panic!("{e}\n{src}"));
        let id = m.decls.func_by_name("f").unwrap();
        let decls = m.decls.clone();
        let cx = PassCtx { decls: &decls, level: OptLevel::O2, attrs: None };
        let f = m.bodies[id.index()].as_mut().unwrap();
        cse(f, &cx);
        crate::util::resolve_aliases(f);
        let loads = kept_loads(f, &cx);
        let in_body = f.layout_insts().filter(|&(_, i)| matches!(f.inst(i), InstData::Load { .. } | InstData::AtomicLoad { .. })).count();
        assert_eq!(loads.len(), in_body, "one entry per load\n{f}");
        (m, id, loads)
    }

    /// `cse` keeps the last load of `body`, for `reason`, and removes it
    /// (it is no longer there, or not the last one) from `without`, the same
    /// body with nothing in the way.
    fn check(reason: Reason, body: &str, without: Option<&str>) {
        let (m, id, loads) = kept(body);
        let last = loads.last().unwrap_or_else(|| panic!("no load left\n{m}"));
        let mut lines = String::new();
        write_report(&mut lines, &m, OptLevel::O2);
        assert_eq!(last.reason, reason, "{lines}\n{m}");
        let line = lines.lines().last().unwrap();
        assert!(line.starts_with("{\"load\":\"f\","), "{line}");
        assert!(line.contains(&format!("\"reason\":\"{}\"", reason.name())), "{line}");
        assert_eq!(m.decls.funcs[id.index()].name, "f");
        if let Some(without) = without {
            let (m, _, rest) = kept(without);
            assert_eq!(rest.len() + 1, loads.len(), "the load stays with nothing in the way\n{m}");
        }
    }

    /// [`check`] with a stack slot of 8 bytes that no call can reach.
    fn check_in_slot(reason: Reason, body: &str, without: &str) {
        check(reason, &format!("  ss0 = slot 8 align 8\n{body}"), Some(&format!("  ss0 = slot 8 align 8\n{without}")));
    }

    /// A body of one block, which returns the load of `p+8` at its end.
    fn line(before: &str) -> String {
        format!("block0(p: i64, q: i64, x: i64, c: i64):\n{before}\n  r = load.i64 p+8\n  return r")
    }

    /// `a` and `b` run on the two sides of a branch, then `p+8` is loaded.
    fn diamond(a: &str, b: &str, then: &str) -> String {
        format!(
            "block0(p: i64, q: i64, x: i64, c: i64):\n  brif c, block1, block2\n\
             block1:\n{a}\n  jump block3\nblock2:\n{b}\n  jump block3\n\
             block3:\n{then}\n  r = load.i64 p+8\n  return r"
        )
    }

    #[test]
    fn volatile_and_atomic_loads() {
        check(
            Reason::Volatile,
            "block0(p: i64, q: i64, x: i64, c: i64):\n  store x, p\n  r = load.i64 volatile p\n  return r",
            Some("block0(p: i64, q: i64, x: i64, c: i64):\n  store x, p\n  r = load.i64 p\n  return r"),
        );
        check(
            Reason::Atomic,
            "block0(p: i64, q: i64, x: i64, c: i64):\n  store x, p\n  r = atomic_load.i64 acquire p\n  return r",
            None,
        );
    }

    #[test]
    fn nothing_accessed_the_place_before() {
        check(Reason::FirstAccess, &line(""), Some(&line("  store x, p+8")));
        // A call that may have written it is not what keeps it.
        check(Reason::FirstAccess, &line("  call @write(p)"), None);
        let (_, _, loads) = kept(&line("  call @write(p)"));
        assert_eq!(&loads[0].also[..], &[Reason::Call]);
        // Another place off the same base.
        check(Reason::FirstAccess, &line("  store x, p+16"), None);
    }

    #[test]
    fn an_address_that_was_just_loaded() {
        // What was behind the old pointer says nothing.
        let body = "block0(p: i64, q: i64, x: i64, c: i64):\n  a = load.i64 p\n  r = load.i64 a+8\n  return r";
        check(Reason::FirstAccess, body, None);
        let (m, _, _) = kept(body);
        let mut lines = String::new();
        write_report(&mut lines, &m, OptLevel::O2);
        assert!(lines.lines().last().unwrap().contains("= load\",\"offset\":8,"), "{lines}");
    }

    #[test]
    fn an_address_chain_too_long_to_analyze() {
        let mut chain = String::from("  a0 = nonnull.i64 p\n");
        for k in 1..70 {
            chain += &format!("  a{k} = nonnull.i64 a{}\n", k - 1);
        }
        let body = format!("block0(p: i64, q: i64, x: i64, c: i64):\n{chain}  store x, a69\n  r = load.i64 a69\n  return r");
        check(Reason::UnknownAddress, &body, None);
    }

    #[test]
    fn a_store_on_one_path() {
        check(Reason::OnePath, &diamond("  store x, p+8", "", ""), Some(&diamond("  store x, p+8", "  store c, p+8", "")));
    }

    #[test]
    fn a_store_that_may_alias() {
        check(Reason::Alias, &line("  store x, p+8\n  store c, q"), Some(&line("  store x, p+8\n  store c, p+16")));
        let (m, id, loads) = kept(&line("  store x, p+8\n  store c, q"));
        let f = m.body(id).unwrap();
        assert!(inst_name(f, &m.decls, loads[0].by.unwrap()).ends_with("= param +0]"), "names the store in between");
    }

    #[test]
    fn a_call_in_between() {
        check(Reason::Call, &line("  store x, p+8\n  call @write(p)"), Some(&line("  call @write(p)\n  store x, p+8")));
        let (m, id, loads) = kept(&line("  store x, p+8\n  call @write(p)"));
        assert_eq!(inst_name(m.body(id).unwrap(), &m.decls, loads[0].by.unwrap()), "call @write");
        // Both a store and a call: one is the reason, the other in `also`.
        let (_, _, loads) = kept(&line("  store x, p+8\n  call @write(p)\n  store c, q"));
        assert_eq!((loads[0].reason, &loads[0].also[..]), (Reason::Alias, &[Reason::Call][..]));
    }

    #[test]
    fn an_atomic_access_in_between() {
        check(Reason::Barrier, &line("  store x, p+8\n  fence seqcst"), Some(&line("  fence seqcst\n  store x, p+8")));
    }

    #[test]
    fn a_copy_wrote_it() {
        check(
            Reason::Copied,
            &line("  n = iconst.i64 64\n  memcpy p, q, n"),
            Some(&line("  n = iconst.i64 64\n  memcpy p, q, n\n  store x, p+8")),
        );
    }

    #[test]
    fn some_bytes_of_it_are_known() {
        check(Reason::PartKnown, &line("  h = trunc.i32 x\n  store h, p+8"), Some(&line("  store x, p+8")));
    }

    #[test]
    fn some_bytes_of_it_on_one_path_only() {
        // No path has the value.
        check(Reason::PartKnown, &diamond("  h = trunc.i8 x\n  store h, p+8", "", ""), None);
    }

    #[test]
    fn a_store_into_the_access_that_has_it() {
        // `cse` knew eight bytes, and forgets them all for one.
        let body = |at: u32| line(&format!("  store x, p+8\n  h = trunc.i8 c\n  store h, p+{at}")).replace("load.i64 p+8", "load.i32 p+12").replace("return r", "s = uext.i64 r\n  return s");
        check(Reason::PartOverwritten, &body(8), Some(&body(16)));
    }

    #[test]
    fn several_stores_cover_it() {
        let quarters = "  h = trunc.i16 x\n  store h, p+8\n  store h, p+10\n  store h, p+12\n  store h, p+14";
        // Two halves are put together again.
        let halves = "  h = trunc.i32 x\n  store h, p+8\n  store h, p+12";
        check(Reason::SeveralStores, &line(quarters), Some(&line(halves)));
    }

    #[test]
    fn another_type_on_the_paths() {
        check(
            Reason::Type,
            "block0(p: i64, q: i64, x: i64, c: i64):\n  brif c, block1, block2\nblock1:\n  store x, p+8\n  jump block3\n\
             block2:\n  store c, p+8\n  jump block3\nblock3:\n  t = load.i32 p+8\n  r = uext.i64 t\n  return r",
            Some(
                "block0(p: i64, q: i64, x: i64, c: i64):\n  store x, p+8\n  jump block3\nblock3:\n  t = load.i32 p+8\n  r = uext.i64 t\n  return r",
            ),
        );
    }

    #[test]
    fn the_same_load_one_turn_ago() {
        // Read in some turns of the loop only, so not before it.
        let body = |before: &str, inside: &str| {
            format!(
                "block0(p: i64, q: i64, x: i64, c: i64):\n{before}\n  z = iconst.i64 0\n  jump block1(z)\n\
                 block1(i: i64):\n  one = iconst.i64 1\n  j = iadd i, one\n  k = band i, c\n  brif k, block2, block3(i)\n\
                 block2:\n{inside}\n  a = load.i64 p+8\n  jump block3(a)\n\
                 block3(s: i64):\n  m = icmp ult s, x\n  brif m, block1(j), block4\nblock4:\n  return j"
            )
        };
        check(Reason::OwnLoop, &body("", ""), Some(&body("  store x, p+8", "")));
        let (_, _, loads) = kept(&body("", "  call @write(p)"));
        assert_eq!((loads[0].reason, &loads[0].also[..]), (Reason::OwnLoop, &[Reason::Call][..]));
    }

    #[test]
    fn values_that_meet_above_the_load() {
        let body = |at: &str| {
            format!(
                "block0(p: i64, q: i64, x: i64, c: i64):\n  brif c, block1, block2\nblock1:\n  store x, p+8\n  jump block3\n\
                 block2:\n  store c, p+8\n  jump block3\nblock3:\n{at}"
            )
        };
        check(
            Reason::MeetsAbove,
            &body("  brif x, block4, block5\nblock4:\n  r = load.i64 p+8\n  return r\nblock5:\n  return q"),
            Some(&body("  r = load.i64 p+8\n  return r")),
        );
    }

    #[test]
    fn one_value_that_is_dropped_where_paths_meet_above() {
        let body = |a: &str| {
            format!(
                "block0(p: i64, q: i64, x: i64, c: i64):\n  store x, p+8\n  brif c, block1, block3\nblock1:\n{a}\n  jump block2\nblock2:\n  jump block4\n\
                 block3:\n  jump block4\nblock4:\n  brif q, block5, block6\nblock5:\n  r = load.i64 p+8\n  return r\nblock6:\n  return q"
            )
        };
        check(Reason::SameValueAbove, &body("  store c, p+16"), Some(&body("")));
    }

    #[test]
    fn a_width_that_only_the_way_above_lacks() {
        // The pass takes the low half of an `i64`, but not across a join.
        let body = "block0(p: i64, q: i64, x: i64, c: i64):\n  brif c, block1, block2\nblock1:\n  store x, p+8\n  jump block3\n\
                    block2:\n  store c, p+8\n  jump block3\nblock3:\n  brif x, block4, block5\nblock4:\n  t = load.i32 p+8\n  r = uext.i64 t\n  return r\n\
                    block5:\n  return q";
        check(Reason::MeetsAbove, body, None);
        assert_eq!(&kept(body).2[0].also[..], &[Reason::Type]);
    }

    #[test]
    fn values_that_meet_at_the_load_do_not_meet_above() {
        // One way in passes an inner join, with the same value on both sides.
        let body = |stores: &str| {
            format!(
                "block0(p: i64, q: i64, x: i64, c: i64):\n  brif c, block1, block5\nblock1:\n  store x, p+8\n  brif q, block2, block3\n\
                 block2:\n  jump block4\nblock3:\n  jump block4\nblock4:\n  jump block6\nblock5:\n  store c, p+8\n  jump block6\n\
                 block6:\n{stores}  r = load.i64 p+8\n  return r"
            )
        };
        let five: String = (0..5).map(|k| format!("  store c, p+{}\n", 16 + 8 * k)).collect();
        check(Reason::Limit, &body(&five), Some(&body("")));
    }

    #[test]
    fn a_call_before_the_load_where_paths_meet() {
        // It writes nothing the load may read, but the search stops there.
        let body = |then: &str| {
            let store = |s: &str, v: &str| format!("  {s} = stack_addr ss0\n  store {v}, {s}");
            diamond(&store("s", "x"), &store("t", "c"), then).replace("load.i64 p+8", "stack_addr ss0\n  v = load.i64 r").replace("return r", "return v")
        };
        check_in_slot(Reason::Opaque, &body("  call @other()"), &body(""));
    }

    #[test]
    fn an_instruction_the_search_does_not_pass() {
        let body = |op: &str| {
            format!(
                "block0(p: i64, q: i64, x: i64, c: i64):\n  brif c, block1, block2\nblock1:\n  store x, p+8\n  d = {op} x, q\n  store d, p+16\n  jump block3\n\
                 block2:\n  store c, p+8\n  jump block3\nblock3:\n  r = load.i64 p+8\n  return r"
            )
        };
        check(Reason::Opaque, &body("udiv"), Some(&body("iadd")));
    }

    #[test]
    fn a_limit_of_the_pass() {
        // More known places than the pass remembers.
        let far = |n: usize| {
            let stores: String = (0..n).map(|k| format!("  store c, p+{}\n", 16 + 8 * k)).collect();
            line(&format!("  store x, p+8\n{stores}"))
        };
        check(Reason::Limit, &far(60), Some(&far(20)));
        // Neither the width nor the division is what keeps these.
        check(Reason::Limit, &far(60).replace("load.i64 p+8", "load.i32 p+8").replace("return r", "s = uext.i64 r\n  return s"), None);
        check(Reason::Limit, &far(60).replace("  store x, p+8\n", "  store x, p+8\n  d = udiv x, q\n  store d, q\n").replace("store d, q", "store d, p"), None);
        // Statics where paths meet, and five stores before the load.
        let five: String = (0..5).map(|k| format!("  store c, p+{}\n", 16 + 8 * k)).collect();
        check(Reason::Limit, &diamond("  store x, p+8", "  store c, p+8", &five), Some(&diamond("  store x, p+8", "  store c, p+8", "  store c, p+16")));
    }

    #[test]
    fn a_load_that_a_later_pass_made_redundant() {
        // What the pass would remove if it ran again: here it never ran.
        let src = format!("func @f(i64, i64, i64, i64) -> i64 local {{\n{}\n}}\n", line("  store x, p+8"));
        let m = forge_ir::parse::parse_module(&src).unwrap();
        let mut lines = String::new();
        write_report(&mut lines, &m, OptLevel::O2);
        assert!(lines.contains("\"reason\":\"late\""), "{lines}");
    }

    #[test]
    fn a_load_that_the_pass_would_move() {
        // Known on one side: the other side gets a load of its own.
        let body = diamond("  store x, p+8", "  call @write(p)", "").replacen("block0(p: i64, q: i64, x: i64, c: i64):\n", "block0(p: i64, q: i64, x: i64, c: i64):\n  a = load.i64 p+8\n", 1);
        let src = format!("decl @write(i64) import\nfunc @f(i64, i64, i64, i64) -> i64 local {{\n{body}\n}}\n");
        let m = forge_ir::parse::parse_module(&src).unwrap();
        let mut lines = String::new();
        write_report(&mut lines, &m, OptLevel::O2);
        assert!(lines.contains("\"reason\":\"late_moved\""), "{lines}");
    }

    #[test]
    fn a_pointer_that_moves_in_a_loop_ends_the_walk() {
        let body = "block0(p: i64, q: i64, x: i64, c: i64):\n  z = iconst.i64 0\n  jump block1(p, z)\n\
                    block1(a: i64, s: i64):\n  v = load.i64 a\n  t = iadd s, v\n  e = iconst.i64 8\n  b = iadd a, e\n  m = icmp ult b, q\n\
                    brif m, block1(b, t), block2\nblock2:\n  return t";
        check(Reason::FirstAccess, body, None);
    }

    #[test]
    fn names_are_json_strings() {
        assert_eq!(json_str("a\"b\\c\n").to_string(), "\"a\\\"b\\\\c\\u000a\"");
    }

    #[test]
    fn every_reason_has_its_own_name() {
        let all = [
            Reason::Volatile, Reason::Atomic, Reason::UnknownAddress, Reason::FirstAccess, Reason::OwnLoop, Reason::OnePath,
            Reason::Alias, Reason::Call, Reason::Barrier, Reason::PartOverwritten, Reason::Copied, Reason::PartKnown, Reason::SeveralStores,
            Reason::Type, Reason::SameValueAbove, Reason::MeetsAbove, Reason::Opaque, Reason::Limit, Reason::Late, Reason::LateMoved, Reason::Unknown,
        ];
        let names: FxHashSet<&str> = all.iter().map(|r| r.name()).collect();
        assert_eq!(names.len(), all.len());
    }
}
