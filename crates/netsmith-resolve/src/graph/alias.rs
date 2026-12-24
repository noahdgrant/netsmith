//! Aliases (design 2.1, step 1): an `==` whose right side is a bare slot or a
//! `voltage(a, b)` makes its two sides one quantity, and marks its left side worked out; but
//! the left side of `x == voltage(pos, neg)` on a held pair is not worked out (07 4.2.7, gap
//! 11).
//!
//! - **The start** is the elaborator's value classes: the slots joins hold equal (05 4.2.2)
//!   are one value already. An alias unions classes, and a `voltage(a, b)` pair with them.
//! - **A held pair** is the `rail` operand of a `source` or the `output` operand of a linear
//!   or switching regulator, by its two nets: the language's DC operands, never a std member
//!   (gap 11). A pair of a rail the board declares itself, with both nets at its boundary,
//!   that no element holds and no equation works out, is held from outside (open question 5,
//!   as recommended: 04 3's `Panel`).
//! - **One orientation per pair of nets.** `voltage(a, b)` and `voltage(b, a)` are one
//!   quantity of opposite signs, which a union cannot say, so only one orientation is an
//!   alias ([`orientations`]): the one an interface's member names (a rail's
//!   `.voltage == voltage(.pos, .neg)`), else the first written. An `==` with the other is an
//!   equation like any other, which the judge reads as the negative (a diode wired with its
//!   cathode on a rail's `neg`).
//! - **A placed line** is its physical pin: the line's `.current` is the pin's.
//! - An `==` in an arm the solver decides (`guard`), or of a case, is no alias.
//!
//! This file belongs to P2.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::{
    Board, ClassId, DcId, IExpr, InstKind, NetId, Operand, PinSource, RelId, SlotId,
};
use netsmith_semantics::Program;
use netsmith_semantics::ir::{DcElement, RelOp};

use crate::model::Pins;
use crate::model::quantity::HeldBy;

/// The slots each alias makes one, the worked-out marks and the held pairs.
#[derive(Debug, Clone, Default)]
pub(crate) struct Aliases {
    /// Each class's group, by `ClassId`: an index into `groups`, which is the quantity's id.
    pub of_class: Vec<usize>,
    /// The groups, in the order of their first class (then of their first pair).
    pub groups: Vec<AliasGroup>,
    /// The group of each `voltage(a, b)` an alias names.
    pub of_voltage: BTreeMap<(NetId, NetId), usize>,
    /// The slots an alias's left side names, and their classes, but not those of an alias to
    /// a held pair.
    pub worked_slots: BTreeSet<SlotId>,
    pub worked_classes: BTreeSet<ClassId>,
    /// The relations that are aliases.
    pub rels: BTreeSet<RelId>,
    /// The held pairs and what holds each.
    pub held: BTreeMap<(NetId, NetId), HeldBy>,
}

/// The classes and the voltage pairs one quantity is.
#[derive(Debug, Clone, Default)]
pub(crate) struct AliasGroup {
    pub classes: Vec<ClassId>,
    pub voltages: Vec<(NetId, NetId)>,
}

/// A union-find of fixed size, with the least index as each set's root (so the result does
/// not depend on the order of the unions).
struct Uf(Vec<usize>);

impl Uf {
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut c = x;
        while self.0[c] != r {
            let next = self.0[c];
            self.0[c] = r;
            c = next;
        }
        r
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            let (lo, hi) = (a.min(b), a.max(b));
            self.0[hi] = lo;
        }
    }
}

/// The pairs an element holds: a `source`'s `rail`, a regulator's `output`.
pub(crate) fn element_held(board: &Board) -> BTreeMap<(NetId, NetId), DcId> {
    let mut out = BTreeMap::new();
    for (i, dc) in board.dc.iter().enumerate() {
        let operand = match dc.element {
            DcElement::Source => "rail",
            DcElement::LinearRegulator | DcElement::SwitchingRegulator => "output",
            _ => continue,
        };
        if let Some(Operand::Rail { pos, neg }) = dc.operands.get(operand) {
            let pair = (board.pin(*pos).net, board.pin(*neg).net);
            out.entry(pair).or_insert(DcId::new(i));
        }
    }
    out
}

/// The `x == voltage(a, b)` relations that may be aliases (no guard, no case), in order.
fn voltage_equations(board: &Board) -> impl Iterator<Item = (RelId, SlotId, (NetId, NetId))> {
    board.relations.iter().enumerate().filter_map(|(i, r)| {
        if r.op != RelOp::Equate || r.guard.is_some() || r.case.is_some() {
            return None;
        }
        match (&r.left, &r.right) {
            (IExpr::Slot(s), IExpr::Voltage(a, b)) if a != b => Some((RelId::new(i), *s, (*a, *b))),
            _ => None,
        }
    })
}

/// The one orientation of each pair of nets that `voltage` names in an alias: the first
/// that an interface's member is equated with, else the first written. The netlist reads a
/// held pair's value by the same choice.
pub(crate) fn orientations(board: &Board) -> BTreeSet<(NetId, NetId)> {
    let mut chosen: BTreeMap<(NetId, NetId), ((NetId, NetId), bool)> = BTreeMap::new();
    for (_, slot, (a, b)) in voltage_equations(board) {
        let bundle = board.inst(board.slot(slot).owner).kind == InstKind::Interface;
        let key = (a.min(b), a.max(b));
        match chosen.get(&key) {
            Some((_, true)) => {}
            Some((_, false)) if !bundle => {}
            _ => {
                chosen.insert(key, ((a, b), bundle));
            }
        }
    }
    chosen.into_values().map(|(pair, _)| pair).collect()
}

/// The aliases of `board`'s relations, with its lines on `pins`.
pub(crate) fn union(_program: &Program, board: &Board, pins: &Pins) -> Aliases {
    let n = board.classes.len();
    let class_of = |s: SlotId| board.slot(s).class.index();

    // The voltage pairs aliases name, and the aliases.
    let mut pairs: BTreeMap<(NetId, NetId), usize> = BTreeMap::new();
    let mut slot_aliases: Vec<(RelId, SlotId, SlotId)> = Vec::new();
    let mut voltage_aliases: Vec<(RelId, SlotId, (NetId, NetId))> = Vec::new();
    for (i, r) in board.relations.iter().enumerate() {
        if r.op != RelOp::Equate || r.guard.is_some() || r.case.is_some() {
            continue;
        }
        if let (IExpr::Slot(left), IExpr::Slot(right)) = (&r.left, &r.right) {
            slot_aliases.push((RelId::new(i), *left, *right));
        }
    }
    let oriented = orientations(board);
    for (rel, left, pair) in voltage_equations(board) {
        if oriented.contains(&pair) {
            let next = pairs.len();
            pairs.entry(pair).or_insert(next);
            voltage_aliases.push((rel, left, pair));
        }
    }
    // Pairs get their indexes after the classes, in the pairs' order.
    let pair_index: BTreeMap<(NetId, NetId), usize> = pairs
        .keys()
        .enumerate()
        .map(|(k, pair)| (*pair, n + k))
        .collect();
    let mut uf = Uf((0..n + pair_index.len()).collect());
    let mut rels = BTreeSet::new();
    for &(rel, left, right) in &slot_aliases {
        uf.union(class_of(left), class_of(right));
        rels.insert(rel);
    }
    for &(rel, left, pair) in &voltage_aliases {
        uf.union(class_of(left), pair_index[&pair]);
        rels.insert(rel);
    }
    // A placed line is its pin: one current.
    for (line, pin) in pins {
        let node = board.lines[line.index()].node;
        if matches!(board.pin(node).source, PinSource::Line(_)) {
            uf.union(
                class_of(board.pin(node).current),
                class_of(board.pin(*pin).current),
            );
        }
    }

    // The groups, numbered in the order of their least member.
    let mut group_of_root: BTreeMap<usize, usize> = BTreeMap::new();
    let mut groups: Vec<AliasGroup> = Vec::new();
    let mut of_class = Vec::with_capacity(n);
    for c in 0..n {
        let root = uf.find(c);
        let g = *group_of_root.entry(root).or_insert_with(|| {
            groups.push(AliasGroup::default());
            groups.len() - 1
        });
        groups[g].classes.push(ClassId::new(c));
        of_class.push(g);
    }
    let mut of_voltage = BTreeMap::new();
    for (pair, &k) in &pair_index {
        let root = uf.find(k);
        let g = *group_of_root.entry(root).or_insert_with(|| {
            groups.push(AliasGroup::default());
            groups.len() - 1
        });
        groups[g].voltages.push(*pair);
        of_voltage.insert(*pair, g);
    }

    // The held pairs: by an element, or from outside (open question 5).
    let mut held: BTreeMap<(NetId, NetId), HeldBy> = element_held(board)
        .into_iter()
        .map(|(pair, dc)| (pair, HeldBy::Element(dc)))
        .collect();
    let equated: BTreeSet<usize> = board
        .relations
        .iter()
        .enumerate()
        .filter(|(i, r)| {
            r.op == RelOp::Equate && r.case.is_none() && !rels.contains(&RelId::new(*i))
        })
        .filter_map(|(_, r)| match r.left {
            IExpr::Slot(s) => Some(of_class[class_of(s)]),
            _ => None,
        })
        .collect();
    let by_element: BTreeSet<usize> = held
        .keys()
        .filter_map(|p| of_voltage.get(p))
        .copied()
        .collect();
    for (pair, &g) in &of_voltage {
        let group = &groups[g];
        let by_element = by_element.contains(&g);
        let boundary = board.net(pair.0).boundary && board.net(pair.1).boundary;
        if boundary && !by_element && !equated.contains(&g) && !group.classes.is_empty() {
            held.insert(*pair, HeldBy::Outside);
        }
    }

    // The worked-out marks: every alias's left side, but not one to a held pair.
    let mut worked_slots = BTreeSet::new();
    // `.x == .y` of two slots a join already holds equal says nothing.
    for &(_, left, right) in &slot_aliases {
        if class_of(left) != class_of(right) {
            worked_slots.insert(left);
        }
    }
    for &(_, left, pair) in &voltage_aliases {
        if !held.contains_key(&pair) {
            worked_slots.insert(left);
        }
    }
    let worked_classes = worked_slots.iter().map(|&s| board.slot(s).class).collect();
    Aliases {
        of_class,
        groups,
        of_voltage,
        worked_slots,
        worked_classes,
        rels,
        held,
    }
}
