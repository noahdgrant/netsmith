//! Offers and lines (07b 4.1–4.3; design 3.5): whether each offer is used, each line's
//! candidate pins less those joined directly, and its constant `.pin` narrowing.
//!
//! - **Used** (07b 4.2.1): a line of the offer is on a net with another pin (a join or a chain
//!   reached it), or a declaration takes from it (a taker's lines are the offer's too). The
//!   offering part's own joins never reach a line: lines leave out `own` members (open
//!   question 1), and the checker refuses a line joined to its own part's pin.
//! - **Candidates** (07b 4.1.3, 4.2.3): the pins of the offer's pool, or of its line in the
//!   offer's block, less every pin the board joins directly (one on a net with another pin).
//!   A taker's lines are matched to the block by their path from the taker.
//! - **Narrowings** (07b 4.2.2): each `.pin &=` that holds, to a pin or a set of pins, sets
//!   `narrowed`; two of one line keep what both leave.
//! - **Two lines left on one pin** is row 7 of design 1.2, at the later narrowing. An empty
//!   candidate set, and more lines than pins, are the pin assignment's.
//!
//! Joining a `Pin` pool offer directly (`.reg.control ~ .u.gpio`, open question 15) uses it
//! as a declaration would: each join or chain that names it takes one instance, the first
//! the offer's own node and each later one a line `nets::build` adds to the offer.
//!
//! This file belongs to EP5.

use std::collections::BTreeMap;

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ir::{OfferPlacement, Program, RelOp, Step, Stmt, TExprKind};
use netsmith_semantics::source::At;

use crate::elab::{Cx, Oracle, Placed};
use crate::messages;
use crate::model::{Board, IOffer, InstKind, LineId, OfferId, PinId, SlotId, Slotted};
use crate::nets;
use crate::places::{self, Resolved};

/// Two lines whose narrowings leave them one same pin (07b 4.2.2; row 7 of design 1.2).
pub const TWO_LINES: &str = "07b-two-lines";

/// Fills `cx.board.offers` and the lines' candidates and narrowings, and reports two lines
/// left on one pin.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    for o in 0..cx.board.offers.len() {
        cx.board.offers[o].used = used(cx.program, &cx.board, OfferId::new(o));
    }
    for l in 0..cx.board.lines.len() {
        cx.board.lines[l].candidates = candidates(cx.program, &cx.board, LineId::new(l));
    }
    let order = narrowings(cx, stmts, oracle);
    two_lines(cx, &order);
}

/// Whether the offer `offer` is used (07b 4.2.1): a line of it is joined to something, or
/// a declaration takes from it. It reads the nets.
pub(crate) fn used(program: &Program, board: &Board, offer: OfferId) -> bool {
    let o = &board.offers[offer.index()];
    o.lines.iter().any(|&l| {
        let node = board.lines[l.index()].node;
        board.net(board.pin(node).net).pins.len() > 1 || line_path(program, board, o, node).0
    })
}

/// The physical pins the line `line` may go on: its offer's pool, or its pins in the offer's
/// block, less those the board joins directly (07b 4.2.3). It reads the nets.
pub(crate) fn candidates(program: &Program, board: &Board, line: LineId) -> Vec<PinId> {
    let l = &board.lines[line.index()];
    let o = &board.offers[l.offer.index()];
    let part = board.inst(o.part);
    let d = program.def(part.def);
    let Some(offer) = d.offers.iter().find(|x| x.member == o.member) else {
        return Vec::new();
    };
    let members = match &offer.placement {
        OfferPlacement::Pool(p) => d.pools[p.index()].pins.clone(),
        OfferPlacement::Lines(list) => {
            let (_, path) = line_path(program, board, o, l.node);
            list.iter()
                .find(|(place, _)| names(program, &place.steps) == path)
                .map(|(_, pins)| pins.clone())
                .unwrap_or_default()
        }
    };
    members
        .iter()
        .filter_map(|m| match part.members.get(m.index()) {
            Some(Slotted::Pin(p)) => Some(*p),
            _ => None,
        })
        .filter(|&p| board.net(board.pin(p).net).pins.len() == 1)
        .collect()
}

/// Whether the line node `node` of the offer `o` is a taker's, and its members' names from
/// the offered instance (or the taker) down: `["sclk"]`, and none for a `Pin` offer.
fn line_path(program: &Program, board: &Board, o: &IOffer, node: PinId) -> (bool, Vec<String>) {
    let pin = board.pin(node);
    if (pin.owner, pin.member) == (o.part, o.member) {
        return (false, Vec::new());
    }
    let owner = board.inst(pin.owner);
    let decl = program.member(owner.def, pin.member);
    if decl.takes.is_some() {
        return (true, Vec::new());
    }
    let mut path = vec![decl.name.clone()];
    let mut cur = pin.owner;
    loop {
        let inst = board.inst(cur);
        if inst.kind == InstKind::Taker {
            path.reverse();
            return (true, path);
        }
        let Some((parent, m)) = inst.parent else {
            path.reverse();
            return (true, path);
        };
        if (parent, m) == (o.part, o.member) {
            path.reverse();
            return (false, path);
        }
        path.push(program.member(board.inst(parent).def, m).name.clone());
        cur = parent;
    }
}

/// The members' names a place's steps go through, its indexes left out (a group offer's line
/// is written from its element).
fn names(program: &Program, steps: &[Step]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|s| match s {
            Step::Member(d, m) => Some(program.member(*d, *m).name.clone()),
            _ => None,
        })
        .collect()
}

/// Sets each line's `narrowed` from the `.pin &=` that hold, and gives the lines in the order
/// their first narrowing is written.
fn narrowings(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) -> Vec<LineId> {
    let mut order = Vec::new();
    // Each line by its `.pin` slot (the first, as a search from the start finds).
    let mut line_of: BTreeMap<SlotId, usize> = BTreeMap::new();
    for (k, l) in cx.board.lines.iter().enumerate() {
        line_of.entry(l.pin_slot).or_insert(k);
    }
    for s in stmts {
        let Stmt::Relation(r) = s.stmt else { continue };
        if r.op != RelOp::Narrow || !nets::active(cx, s) {
            continue;
        }
        let TExprKind::Place(left) = &r.left.kind else {
            continue;
        };
        let Resolved::Slot(slot) = places::resolve(cx, oracle, &s.env, left) else {
            continue;
        };
        let Some(&line) = line_of.get(&slot) else {
            continue;
        };
        let items: Vec<_> = match &r.right.kind {
            TExprKind::Place(p) => vec![p],
            TExprKind::Set(items) => items
                .iter()
                .filter_map(|e| match &e.kind {
                    TExprKind::Place(p) => Some(p),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut pins = Vec::new();
        for p in items {
            if let Resolved::Pin(pin) = places::resolve(cx, oracle, &s.env, p)
                && !pins.contains(&pin)
            {
                pins.push(pin);
            }
        }
        if pins.is_empty() {
            continue;
        }
        let l = &mut cx.board.lines[line];
        l.narrowed = Some(match l.narrowed.take() {
            None => {
                order.push(LineId::new(line));
                (pins, r.at)
            }
            Some((had, at)) => (had.into_iter().filter(|p| pins.contains(p)).collect(), at),
        });
    }
    order
}

/// Row 7: two lines whose narrowings leave each one pin, the same.
fn two_lines(cx: &mut Cx<'_>, order: &[LineId]) {
    let mut on: BTreeMap<PinId, Vec<(LineId, At)>> = BTreeMap::new();
    for &l in order {
        if let Some((pins, at)) = &cx.board.lines[l.index()].narrowed
            && let [pin] = pins[..]
        {
            on.entry(pin).or_default().push((l, *at));
        }
    }
    let mut found = Vec::new();
    for (pin, lines) in &on {
        let Some(&(first, first_at)) = lines.first() else {
            continue;
        };
        for &(other, at) in &lines[1..] {
            found.push((*pin, first, first_at, other, at));
        }
    }
    for (pin, first, first_at, other, at) in found {
        let board = &cx.board;
        let part = board.offers[board.lines[first.index()].offer.index()].part;
        let to = messages::inst_path(board, part);
        let rel = |p: PinId| messages::relative(&messages::pin_path(cx.program, board, p), &to);
        let message = format!(
            "{} carries `{}` {} and `{}` {}; a pin carries one line",
            rel(pin),
            rel(board.lines[first.index()].node),
            messages::line(cx.sources, first_at, first_at),
            rel(board.lines[other.index()].node),
            messages::line(cx.sources, first_at, at),
        );
        let d = Diagnostic::error(TWO_LINES, at, message)
            .with_related(first_at, "the first line put on it");
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
}
