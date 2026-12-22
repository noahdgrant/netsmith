//! A part's pins (design 1.3, `PartPin`; 3): the rows of the pin table for its package, in
//! table order, each with its datasheet name, its pads, its kind and the function of the line
//! on it. A pin its package lacks is left out. `power_flow` is the graph's (`graph.rs`). This
//! file belongs to W1.
//!
//! The table is the one whose packages hold the part's settled `.package`; else the one table
//! that names no package; else, for a part whose package is not settled, its only table. Each
//! row's place (`.vin.pos`) is walked from the part's instance to its pin node, so a row finds
//! its pin whichever table elaboration took the pin's facts from (07 4.1.3).

use netsmith_core::{PartPin, PinKind};
use netsmith_elaborate::messages::pin_path;
use netsmith_elaborate::model::{InstId, InstKind, LineId, PinId, Slotted};
use netsmith_semantics::Program;
use netsmith_semantics::ir::{Base, PinTable, Place, Step, TExprKind, Value};

use crate::Cx;
use crate::model::{Expanded, RowPin};
use crate::parts::{settled_text, snake};

/// The pins of the copy `part`, as the design lists them, and the same pins for the table.
/// Counts each pin in `Work::pins`.
pub(crate) fn pins(cx: &mut Cx<'_>, part: &Expanded) -> (Vec<PartPin>, Vec<RowPin>) {
    let program = cx.program();
    let board = cx.board();
    let inst = board.inst(part.inst);
    let package = settled_text(cx, part.inst, "package");
    let Some(table) = table_of(&program.def(inst.def).pins, package.as_deref()) else {
        return (Vec::new(), Vec::new());
    };
    let own = inst.path.dotted();
    let below = |pin: PinId| {
        let path = pin_path(program, board, pin);
        path.strip_prefix(own.as_str())
            .and_then(|p| p.strip_prefix('.'))
            .map(str::to_string)
            .unwrap_or(path)
    };
    let mut out = Vec::new();
    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(pin) = walk(cx, part.inst, &row.pin) else {
            continue;
        };
        let name = below(pin);
        let function = cx
            .resolved
            .pins
            .iter()
            .find(|&(_, &p)| p == pin)
            .map(|(&line, _)| function_of(cx, line));
        out.push(PartPin {
            name: name.clone(),
            datasheet: row.name.clone(),
            kind: kind_of(cx, pin, row.facts.kind),
            pads: row.pads.clone(),
            function,
            power_flow: None,
        });
        rows.push(RowPin {
            pin,
            index: part.index.clone(),
            name,
            pads: row.pads.clone(),
        });
    }
    cx.work.pins += out.len() as u64;
    (out, rows)
}

/// The path of the line `line` inside its offer (open question 11): the offer's member, and
/// the line's place in the instance it offers (`uart0.tx`); the member alone for an offer of a
/// pin (`gpio`).
fn function_of(cx: &Cx<'_>, line: LineId) -> String {
    let program = cx.program();
    let board = cx.board();
    let l = &board.lines[line.index()];
    let offer = &board.offers[l.offer.index()];
    let name = program
        .member(board.inst(offer.part).def, offer.member)
        .name
        .clone();
    // The instance the offer offers (or the member that takes it), when the line is one of its
    // pins; none when the offered instance is the pin itself.
    let node = board.pin(l.node);
    let mut owner = node.owner;
    loop {
        let i = board.inst(owner);
        if matches!(i.kind, InstKind::Offer | InstKind::Taker) {
            let path = pin_path(program, board, l.node);
            let own = i.path.dotted();
            return match path
                .strip_prefix(own.as_str())
                .and_then(|p| p.strip_prefix('.'))
            {
                Some(rest) => format!("{name}.{rest}"),
                None => name,
            };
        }
        match i.parent {
            Some((parent, _)) => owner = parent,
            None => return name,
        }
    }
}

/// The pin table for `package` (design 3): the table that lists it, else the one table with no
/// package; for a package not settled, the only table when there is one.
fn table_of<'p>(tables: &'p [PinTable], package: Option<&str>) -> Option<&'p PinTable> {
    if let Some(p) = package
        && let Some(t) = tables.iter().find(|t| t.packages.iter().any(|q| q == p))
    {
        return Some(t);
    }
    if let Some(t) = tables.iter().find(|t| t.packages.is_empty()) {
        return Some(t);
    }
    match (package, tables) {
        (None, [only]) => Some(only),
        _ => None,
    }
}

/// The pin node a pin row's place names, walked from the part `part`: through its members,
/// interfaces and the explicit members of groups. `None` for a place it does not reach (a pin
/// the instance does not have, `Slotted::NotGiven`).
fn walk(cx: &Cx<'_>, part: InstId, place: &Place) -> Option<PinId> {
    if place.base != Base::Block {
        return None;
    }
    let program = cx.program();
    let board = cx.board();
    let mut cur = part;
    let mut at: Option<&Slotted> = None;
    for step in &place.steps {
        let next = match step {
            Step::Member(def, m) => {
                if let Some(Slotted::Inst(i)) = at {
                    cur = *i;
                } else if at.is_some() {
                    return None;
                }
                let inst = board.inst(cur);
                let m = member_of(program, inst.def, *def, *m);
                inst.members.get(m.index())?
            }
            Step::Index(e) => {
                let Some(Slotted::Group(g)) = at else {
                    return None;
                };
                let TExprKind::Const(Value::Range(r)) = &e.kind else {
                    return None;
                };
                let k = r.lo.filter(|lo| Some(*lo) == r.hi && *lo >= 0.0)? as usize;
                g.explicit.get(k)?
            }
            Step::Field(..) => return None,
        };
        at = Some(next);
    }
    match at {
        Some(Slotted::Pin(p)) => Some(*p),
        _ => None,
    }
}

/// The member of `inst_def` that the place's `def.m` names: the same member when the place is
/// written in that definition, else the one it inherits it as.
fn member_of(
    program: &Program,
    inst_def: netsmith_semantics::ids::DefId,
    def: netsmith_semantics::ids::DefId,
    m: netsmith_semantics::ids::MemberId,
) -> netsmith_semantics::ids::MemberId {
    if def == inst_def {
        return m;
    }
    program
        .def(inst_def)
        .inherited
        .get(&(def, m))
        .copied()
        .unwrap_or(m)
}

/// A pin's kind: its `.kind` settled (an interface may narrow it by role, 12 2.2), else the
/// kind its row declares, else passive.
fn kind_of(cx: &Cx<'_>, pin: PinId, row: Option<netsmith_semantics::ir::PinKind>) -> PinKind {
    let program = cx.program();
    let slot = cx.board().pin(pin).kind;
    let settled = cx
        .resolved
        .settled(program, slot)
        .variant()
        .and_then(|(e, v)| pin_kind(&program.enum_(e).variants[v.index()].name));
    settled
        .or_else(|| row.and_then(|k| pin_kind(&format!("{k:?}"))))
        .unwrap_or(PinKind::Passive)
}

/// The design's pin kind for a variant of the built-in `PinKind` (`TriState`).
fn pin_kind(variant: &str) -> Option<PinKind> {
    const ALL: [PinKind; 8] = [
        PinKind::Power,
        PinKind::Input,
        PinKind::Output,
        PinKind::Bidirectional,
        PinKind::Passive,
        PinKind::NoConnect,
        PinKind::TriState,
        PinKind::OpenDrain,
    ];
    let word = snake(variant);
    ALL.into_iter().find(|k| k.word() == word)
}
