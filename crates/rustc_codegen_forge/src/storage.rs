//! Sharing one stack slot between MIR locals whose storage never overlaps.
//!
//! Forge has no lifetime markers in its IR, so the slot coloring in
//! `forge-codegen` must keep a slot whose address escapes live from its
//! first use to the end of the function. Large locals whose address goes
//! to a call (most of them, in practice) then never share, and a function
//! with many such locals in disjoint scopes gets a much larger frame than
//! with LLVM, which colors them with `llvm.lifetime.start/end`.
//!
//! The MIR still has the same information: `StorageLive(l)` and
//! `StorageDead(l)`. Using a local outside its storage is undefined
//! behavior, so two locals whose storage can never be live at the same
//! time can use the same memory. This module computes, with a forward
//! "maybe storage live" dataflow, which large locals can be live together,
//! and gives each group of locals that never are one slot.
//!
//! Only locals with a `StorageLive` statement take part. Locals without
//! one (arguments, the return place, and others that MIR keeps live for
//! the whole body) keep their own slot.

use rustc_index::IndexVec;
use rustc_middle::mir::visit::{MutatingUseContext, NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::mir::{self, Local, Location, Place, PlaceElem, StatementKind};

/// The locals whose address is likely to reach a call: those borrowed,
/// those dropped, and those passed to or returned from a call (a large
/// value goes by reference). The slot coloring of `forge-codegen` then usually sees the
/// address escape. A local that is only moved and copied within the body
/// usually does not escape, and sharing its slot with one that does would
/// make it escape too.
pub(crate) fn address_exposed(body: &mir::Body<'_>) -> IndexVec<Local, bool> {
    struct Borrows(IndexVec<Local, bool>);
    impl Borrows {
        fn mark(&mut self, place: Place<'_>) {
            if !place.projection.iter().any(|elem| matches!(elem, PlaceElem::Deref)) {
                self.0[place.local] = true;
            }
        }
    }
    impl<'tcx> Visitor<'tcx> for Borrows {
        fn visit_terminator(&mut self, terminator: &mir::Terminator<'tcx>, location: Location) {
            match &terminator.kind {
                mir::TerminatorKind::Call { args, destination, .. } => {
                    for arg in args.iter() {
                        if let Some(place) = arg.node.place() {
                            self.mark(place);
                        }
                    }
                    self.mark(*destination);
                }
                // `drop_in_place` takes the address.
                mir::TerminatorKind::Drop { place, .. } => self.mark(*place),
                _ => {}
            }
            self.super_terminator(terminator, location);
        }

        fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, _location: Location) {
            let borrow = matches!(
                context,
                PlaceContext::NonMutatingUse(
                    NonMutatingUseContext::SharedBorrow | NonMutatingUseContext::FakeBorrow | NonMutatingUseContext::RawBorrow
                ) | PlaceContext::MutatingUse(MutatingUseContext::Borrow | MutatingUseContext::RawBorrow)
            );
            // A borrow through a `Deref` borrows other memory.
            if borrow {
                self.mark(*place);
            }
        }
    }
    let mut v = Borrows(IndexVec::from_elem(false, &body.local_decls));
    v.visit_body(body);
    v.0
}

/// A storage event of a candidate, in program order within its block.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Live(usize),
    Dead(usize),
}

/// The control flow graph of a body, reduced to the storage events of the
/// candidates. Block 0 is the entry block.
pub(crate) struct Cfg {
    pub events: Vec<Vec<Event>>,
    pub succs: Vec<Vec<usize>>,
}

/// Do not build a matrix larger than this many words (1 MiB of bits).
const MAX_WORDS: usize = 1 << 17;

/// Words in a bit set of `n` candidates.
fn words(n: usize) -> usize {
    n.div_ceil(64)
}

fn set(bits: &mut [u64], i: usize) {
    bits[i / 64] |= 1 << (i % 64);
}

fn clear(bits: &mut [u64], i: usize) {
    bits[i / 64] &= !(1 << (i % 64));
}

fn ones(bits: &[u64]) -> impl Iterator<Item = usize> + '_ {
    bits.iter().enumerate().flat_map(|(w, &word)| {
        let mut word = word;
        std::iter::from_fn(move || {
            if word == 0 {
                return None;
            }
            let bit = word.trailing_zeros() as usize;
            word &= word - 1;
            Some(w * 64 + bit)
        })
    })
}

/// The interference rows of `n` candidates: bit `d` of row `c` is set when
/// `c` and `d` may hold storage at the same time. `None` when the body is
/// too large to analyze.
///
/// Two candidates both live at a point on some path were both made live
/// before it, and the later `StorageLive` of the two found the other
/// maybe-live. So recording interference at `StorageLive` only is enough,
/// and avoids the false overlaps that a merge of maybe-live sets at a join
/// would add.
pub(crate) fn interference(cfg: &Cfg, n: usize) -> Option<Vec<Vec<u64>>> {
    let w = words(n);
    let nblocks = cfg.events.len();
    if n == 0 || nblocks == 0 || n.saturating_mul(w) > MAX_WORDS || nblocks.saturating_mul(w) > MAX_WORDS {
        return None;
    }
    // Forward "maybe storage live": gen at StorageLive, kill at StorageDead.
    // No candidate is live on entry to the body.
    let transfer = |b: usize, state: &mut [u64]| {
        for &ev in &cfg.events[b] {
            match ev {
                Event::Live(c) => set(state, c),
                Event::Dead(c) => clear(state, c),
            }
        }
    };
    let mut entry = vec![vec![0u64; w]; nblocks];
    // Every block runs its transfer at least once, so that the storage it
    // makes live reaches its successors even when nothing flows into it.
    let mut queued = vec![true; nblocks];
    let mut work: Vec<usize> = (0..nblocks).rev().collect();
    let mut state = vec![0u64; w];
    while let Some(b) = work.pop() {
        queued[b] = false;
        state.copy_from_slice(&entry[b]);
        transfer(b, &mut state);
        for &s in &cfg.succs[b] {
            let mut changed = false;
            for (e, &x) in entry[s].iter_mut().zip(&state) {
                let new = *e | x;
                changed |= new != *e;
                *e = new;
            }
            if changed && !queued[s] {
                queued[s] = true;
                work.push(s);
            }
        }
    }
    let mut rows = vec![vec![0u64; w]; n];
    for b in 0..nblocks {
        state.copy_from_slice(&entry[b]);
        for &ev in &cfg.events[b] {
            match ev {
                Event::Live(c) => {
                    for d in ones(&state).collect::<Vec<_>>() {
                        if d != c {
                            set(&mut rows[c], d);
                            set(&mut rows[d], c);
                        }
                    }
                    set(&mut state, c);
                }
                Event::Dead(c) => clear(&mut state, c),
            }
        }
    }
    Some(rows)
}

/// A slot shared by one or more candidates.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shared {
    pub size: u64,
    pub align: u64,
}

/// Greedy coloring, largest candidates first, so that small locals fill
/// the slots of large ones. Returns each candidate's slot and the slots.
pub(crate) fn color(rows: &[Vec<u64>], layouts: &[(u64, u64)]) -> (Vec<usize>, Vec<Shared>) {
    let n = layouts.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&c| (std::cmp::Reverse(layouts[c].0), std::cmp::Reverse(layouts[c].1), c));
    let mut of = vec![usize::MAX; n];
    let mut members: Vec<Vec<u64>> = Vec::new();
    let mut slots: Vec<Shared> = Vec::new();
    for c in order {
        let (size, align) = layouts[c];
        let free = members.iter().position(|m| m.iter().zip(&rows[c]).all(|(a, b)| a & b == 0));
        let slot = free.unwrap_or_else(|| {
            members.push(vec![0; words(n)]);
            slots.push(Shared { size: 0, align: 1 });
            slots.len() - 1
        });
        set(&mut members[slot], c);
        slots[slot].size = slots[slot].size.max(size);
        slots[slot].align = slots[slot].align.max(align);
        of[c] = slot;
    }
    (of, slots)
}

/// The slot sharing of a body's locals.
pub(crate) struct SlotSharing {
    /// The shared slot of each candidate local.
    pub slot_of: IndexVec<Local, Option<usize>>,
    pub slots: Vec<Shared>,
}

/// Groups the locals that `layout_of` accepts (it gives their size and
/// alignment) into shared slots. Locals without `StorageLive` never take
/// part.
pub(crate) fn share(body: &mir::Body<'_>, mut layout_of: impl FnMut(Local) -> Option<(u64, u64)>) -> Option<SlotSharing> {
    let mut has_live: IndexVec<Local, bool> = IndexVec::from_elem(false, &body.local_decls);
    for data in body.basic_blocks.iter() {
        for stmt in &data.statements {
            if let StatementKind::StorageLive(l) = stmt.kind {
                has_live[l] = true;
            }
        }
    }
    let mut index: IndexVec<Local, Option<usize>> = IndexVec::from_elem(None, &body.local_decls);
    let mut layouts = Vec::new();
    for local in body.vars_and_temps_iter() {
        if !has_live[local] {
            continue;
        }
        if let Some(layout) = layout_of(local) {
            index[local] = Some(layouts.len());
            layouts.push(layout);
        }
    }
    // One candidate has nothing to share with.
    if layouts.len() < 2 {
        return None;
    }
    let mut cfg = Cfg { events: Vec::with_capacity(body.basic_blocks.len()), succs: Vec::with_capacity(body.basic_blocks.len()) };
    for data in body.basic_blocks.iter() {
        let events = data
            .statements
            .iter()
            .filter_map(|stmt| match stmt.kind {
                StatementKind::StorageLive(l) => index[l].map(Event::Live),
                StatementKind::StorageDead(l) => index[l].map(Event::Dead),
                _ => None,
            })
            .collect();
        cfg.events.push(events);
        cfg.succs.push(data.terminator().successors().map(|s| s.index()).collect());
    }
    let rows = interference(&cfg, layouts.len())?;
    let (of, slots) = color(&rows, &layouts);
    // Nothing to gain when no two candidates share.
    if slots.len() == layouts.len() {
        return None;
    }
    let slot_of = index.iter().map(|i| i.map(|i| of[i])).collect();
    Some(SlotSharing { slot_of, slots })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(blocks: &[(&[Event], &[usize])]) -> Cfg {
        Cfg {
            events: blocks.iter().map(|(e, _)| e.to_vec()).collect(),
            succs: blocks.iter().map(|(_, s)| s.to_vec()).collect(),
        }
    }

    fn interferes(rows: &[Vec<u64>], a: usize, b: usize) -> bool {
        rows[a][b / 64] >> (b % 64) & 1 == 1
    }

    use Event::{Dead, Live};

    #[test]
    fn locals_of_disjoint_scopes_share_one_slot() {
        // { let a; f(&a) } { let b; f(&b) }
        let g = cfg(&[(&[Live(0), Dead(0), Live(1), Dead(1)], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(!interferes(&rows, 0, 1));
        let (of, slots) = color(&rows, &[(4096, 8), (1024, 16)]);
        assert_eq!(of, [0, 0]);
        assert_eq!(slots, [Shared { size: 4096, align: 16 }]);
    }

    #[test]
    fn nested_locals_keep_their_own_slots() {
        let g = cfg(&[(&[Live(0), Live(1), Dead(1), Dead(0)], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(interferes(&rows, 0, 1) && interferes(&rows, 1, 0));
        let (of, slots) = color(&rows, &[(64, 8), (64, 8)]);
        assert_ne!(of[0], of[1]);
        assert_eq!(slots.len(), 2);
    }

    #[test]
    fn storage_that_reaches_a_branch_overlaps_the_branch() {
        // bb0: live a; goto bb1 or bb2. bb1: dead a. bb2: live b (a is still live here).
        let g = cfg(&[(&[Live(0)], &[1, 2]), (&[Dead(0)], &[3]), (&[Live(1), Dead(1), Dead(0)], &[3]), (&[], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(interferes(&rows, 0, 1));
    }

    #[test]
    fn storage_live_around_a_loop_back_edge_overlaps_the_loop_head() {
        // bb0: live b; goto bb1. bb1: live a; dead b; goto bb1 or bb2. bb2: dead a.
        // `b` is still live when `a` becomes live on the first iteration.
        let g = cfg(&[(&[Live(1)], &[1]), (&[Live(0), Dead(1)], &[1, 2]), (&[Dead(0)], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(interferes(&rows, 0, 1));
        // bb0: goto bb1. bb1: live a; dead a; goto bb1 or bb2. bb2: live b; dead b.
        let g = cfg(&[(&[], &[1]), (&[Live(0), Dead(0)], &[1, 2]), (&[Live(1), Dead(1)], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(!interferes(&rows, 0, 1));
    }

    #[test]
    fn storage_made_live_after_an_empty_block_reaches_later_blocks() {
        // bb0: goto bb1. bb1: live a; goto bb2. bb2: live b.
        let g = cfg(&[(&[], &[1]), (&[Live(0)], &[2]), (&[Live(1)], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(interferes(&rows, 0, 1));
    }

    #[test]
    fn storage_missing_a_dead_on_one_path_stays_live_after_the_join() {
        // bb0: live a; goto bb1 or bb2. bb1: dead a; goto bb3. bb2: goto bb3. bb3: live b.
        let g = cfg(&[(&[Live(0)], &[1, 2]), (&[Dead(0)], &[3]), (&[], &[3]), (&[Live(1)], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(interferes(&rows, 0, 1));
    }

    #[test]
    fn a_join_of_two_paths_does_not_make_their_locals_overlap() {
        // bb0: goto bb1 or bb2. bb1: live a; goto bb3. bb2: live b; goto bb3. bb3: return.
        // Maybe-live at bb3 holds both, but no point holds both on one path.
        let g = cfg(&[(&[], &[1, 2]), (&[Live(0)], &[3]), (&[Live(1)], &[3]), (&[], &[])]);
        let rows = interference(&g, 2).unwrap();
        assert!(!interferes(&rows, 0, 1));
    }

    #[test]
    fn small_locals_fill_the_slot_of_a_large_one() {
        // a (large) and b, c (small, overlapping each other) in disjoint scopes from a.
        let g = cfg(&[(&[Live(0), Dead(0), Live(1), Live(2), Dead(2), Dead(1)], &[])]);
        let rows = interference(&g, 3).unwrap();
        let (of, slots) = color(&rows, &[(4096, 8), (128, 8), (256, 16)]);
        assert_eq!(of[0], of[2]);
        assert_ne!(of[1], of[2]);
        assert_eq!(slots, [Shared { size: 4096, align: 16 }, Shared { size: 128, align: 8 }]);
    }

    #[test]
    fn too_many_candidates_are_not_analyzed() {
        let n = 4000;
        let g = cfg(&[(&[], &[])]);
        assert!(interference(&g, n).is_none());
    }
}
