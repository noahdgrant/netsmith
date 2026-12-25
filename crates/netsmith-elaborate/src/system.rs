//! Systems (06 4.7; 10 4.3.5; 12 4.3.2): a system is elaborated as one tree, its member
//! boards instances of kind `Board` under its root, and its joins and mates as links between
//! them; no net crosses a board.
//!
//! - **One tree.** The driver runs a system as it runs a board (`elab::run`): the tree, the
//!   flow and its loop, the statements. So every id is in one numbering, and what crosses
//!   two boards is written with the ids of both: a value class, an `ends` answer, a
//!   relation. [`System::boards`] says which instances are the boards, and
//!   [`System::board_of`] which board an instance is on.
//! - **Nets** (06 4.7.2, 05 4.5.5). A join written in the system's own body (its
//!   declarations' blocks too) makes no net: `nets::build` leaves it out ([`crosses`]). The
//!   checker refuses a chain there (`06-system-chain`: a system has no parts to chain), and
//!   `chains::build` leaves out one that a program with errors still holds. Each board keeps its own nets, so two boards may each have a `GND`. A net
//!   nobody names is called after its first pin's path from its own board
//!   (`net-mcu.vdd.pos`, not `net-host.mcu.vdd.pos`), as it would be on the board alone.
//! - **Links.** Each pin pair of a system's join (`Join::pairs`, a group with a group member
//!   by member) is a [`SystemLink`]: the pins' currents balance through it, and a pin on a
//!   net with a link counts as joined for the pins left open (`pins::check`).
//! - **Values** (06 4.7.2). A system's join of two interfaces is in `Join::interfaces`, which
//!   `classes::build` reads as it reads a board's: their shared values are one class across
//!   the two boards. Nothing here adds to it, but for carried ports.
//! - **Mates** (06 4.7.3; 12 4.3.2). A join of two `Mating` interfaces (`builtins.mating`)
//!   pairs `.contacts[i]` with `.contacts[i]`, as any join of two interfaces pairs its
//!   members; its links are marked `mate`. **The ports the connectors carry** are the
//!   interfaces that are members of the two connector parts, other than their `Mating`: two
//!   of one definition whose every pin (less `own`) is on a net the mate links to the net of
//!   the other's pin of the same member are [`Carried`]. They are joined as if the system had
//!   joined them: their shared values are merged into one class (`classes::join`), and
//!   `ends` follows them.
//! - **`ends`** (10 4.3.5). `questions.rs` reads every join's `Join::interfaces` as the edges
//!   of its graph, the system's too, so an end on another board is found through a system's
//!   join with no change there. The one extension is [`edges`]: the carried pairs, as edges
//!   written in the system's body, which `questions::interface_joins` appends.
//! - **`connected`** (10 4.3.2) is false across boards: their pins are on two nets, and a
//!   line's candidates are its own part's pins, so no `LineOn` crosses either.
//! - **`board(T)`** reads the board the asker is on, the nearest `Board` instance above it.
//!
//! Rules: 05's strict join for two groups whose counts differ, for a system's join
//! (`nets::NO_PARTNER`).
//!
//! This file belongs to EP7.

use std::collections::BTreeSet;

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ir::{DefKind, Stmt};
use netsmith_semantics::source::At;

use crate::classes;
use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::model::system::{Carried, System, SystemLink};
use crate::model::{Board, InstId, InstKind, NetId, NetName, PinId, Slotted};
use crate::nets;
use crate::places::{self, Resolved};

/// Whether the unit is a system.
pub(crate) fn is_system(cx: &Cx<'_>) -> bool {
    cx.program.def(cx.unit).kind == DefKind::System
}

/// Whether a statement is written in the system's own body, or in one of its declarations'
/// blocks: a join or a chain there crosses boards and makes no net (06 4.7.2).
pub(crate) fn crosses(cx: &Cx<'_>, s: &Placed<'_>) -> bool {
    s.def == cx.unit && s.env.owner() == InstId::BOARD && is_system(cx)
}

/// The carried pairs of `cx.system`, as `(a, b)` edges of `ends`'s graph written in the
/// system's body (`InstId::BOARD`); none for a board.
pub(crate) fn edges(cx: &Cx<'_>) -> Vec<(InstId, InstId)> {
    cx.system
        .iter()
        .flat_map(|s| &s.carried)
        .map(|c| (c.left, c.right))
        .collect()
}

/// The board the instance `inst` is on: the nearest `Board` instance at or above it (the
/// root, for a board elaborated alone).
pub(crate) fn board_root(board: &Board, inst: InstId) -> InstId {
    let mut cur = inst;
    loop {
        let i = board.inst(cur);
        if i.kind == InstKind::Board && i.parent.is_some() {
            return cur;
        }
        match i.parent {
            Some((p, _)) => cur = p,
            None => return cur,
        }
    }
}

/// Fills `cx.system` for a system, once its nets are built: its boards, the links of its
/// joins and mates, the ports its mated connectors carry (whose shared values become one
/// class), and the derived net names from each net's own board. Does nothing for a board.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    if !is_system(cx) {
        return;
    }
    let boards = boards(&cx.board);
    let mut links = Vec::new();
    let mut mates = Vec::new();
    for s in stmts {
        let Stmt::Join(j) = s.stmt else { continue };
        if !crosses(cx, s) || !nets::active(cx, s) {
            continue;
        }
        let left = places::resolve(cx, oracle, &s.env, &j.left);
        let right = places::resolve(cx, oracle, &s.env, &j.right);
        let mate = match (&left, &right) {
            (Resolved::Inst(a), Resolved::Inst(b)) if is_mating(cx, *a) && is_mating(cx, *b) => {
                mates.push((*a, *b, j.at));
                true
            }
            _ => false,
        };
        for (l, r) in &j.pairs {
            let a = places::resolve(cx, oracle, &s.env, l);
            let b = places::resolve(cx, oracle, &s.env, r);
            let (mut pairs, mut short, mut ties) = (Vec::new(), Vec::new(), Vec::new());
            nets::pair(
                cx.program, &cx.board, &a, &b, &mut pairs, &mut short, &mut ties,
            );
            nets::tie(&mut cx.board, &ties);
            for (left, right) in pairs {
                links.push(SystemLink {
                    left,
                    right,
                    mate,
                    at: j.at,
                });
            }
            for m in short {
                let d = Diagnostic::error(nets::NO_PARTNER, j.at, m);
                if !cx.diagnostics.contains(&d) {
                    cx.report(d);
                }
            }
        }
    }
    let linked: BTreeSet<(NetId, NetId)> = links
        .iter()
        .filter(|l| l.mate)
        .flat_map(|l| {
            let (a, b) = (cx.board.pin(l.left).net, cx.board.pin(l.right).net);
            [(a, b), (b, a)]
        })
        .collect();
    let mut carried = Vec::new();
    for (a, b, at) in mates {
        carry(cx, a, b, at, &linked, &mut carried);
    }
    let pairs: Vec<(InstId, InstId)> = carried.iter().map(|c| (c.left, c.right)).collect();
    classes::join(cx.program, &mut cx.board, &pairs);
    let system = System {
        boards,
        links,
        carried,
    };
    rename(cx, &system);
    cx.system = Some(system);
}

/// The system's member boards, in the order of declaration.
fn boards(board: &Board) -> Vec<InstId> {
    let mut out = Vec::new();
    for s in &board.inst(InstId::BOARD).members {
        let mut one = |s: &Slotted| {
            if let Slotted::Inst(i) = s
                && board.inst(*i).kind == InstKind::Board
            {
                out.push(*i);
            }
        };
        match s {
            Slotted::Group(g) => groups::elements(g).iter().for_each(|(e, _)| one(e)),
            s => one(s),
        }
    }
    out
}

fn is_mating(cx: &Cx<'_>, inst: InstId) -> bool {
    cx.program.builtins.mating == Some(cx.board.inst(inst).def)
}

/// The ports two mated connectors carry (06 4.7.3): each pair of interface members of the
/// two parts, of one definition, whose pins the mate pairs.
fn carry(
    cx: &Cx<'_>,
    a: InstId,
    b: InstId,
    at: At,
    linked: &BTreeSet<(NetId, NetId)>,
    out: &mut Vec<Carried>,
) {
    let board = &cx.board;
    let (Some((pa, _)), Some((pb, _))) = (board.inst(a).parent, board.inst(b).parent) else {
        return;
    };
    let ports = |part: InstId, mating: InstId| -> Vec<InstId> {
        board
            .inst(part)
            .members
            .iter()
            .filter_map(|s| match s {
                Slotted::Inst(i) if *i != mating && board.inst(*i).kind == InstKind::Interface => {
                    Some(*i)
                }
                _ => None,
            })
            .collect()
    };
    for x in ports(pa, a) {
        for y in ports(pb, b) {
            if board.inst(x).def != board.inst(y).def {
                continue;
            }
            let (px, py) = (pins(cx, x), pins(cx, y));
            let matched = !px.is_empty()
                && px.len() == py.len()
                && px
                    .iter()
                    .zip(&py)
                    .all(|(&p, &q)| linked.contains(&(board.pin(p).net, board.pin(q).net)));
            if matched {
                out.push(Carried {
                    left: x,
                    right: y,
                    at,
                });
            }
        }
    }
}

/// The pins of an interface instance, at every depth, less `own` members and all in them,
/// in the order of its members.
fn pins(cx: &Cx<'_>, inst: InstId) -> Vec<PinId> {
    let mut out = Vec::new();
    let i = cx.board.inst(inst);
    for (m, member) in cx.program.def(i.def).members.iter().enumerate() {
        if member.own {
            continue;
        }
        let mut one = |s: &Slotted| match s {
            Slotted::Pin(p) => out.push(*p),
            Slotted::Inst(j) if cx.board.inst(*j).kind == InstKind::Interface => {
                out.extend(pins(cx, *j));
            }
            _ => {}
        };
        match &i.members[m] {
            Slotted::Group(g) => groups::elements(g).iter().for_each(|(e, _)| one(e)),
            s => one(s),
        }
    }
    out
}

/// Each derived net name from the path on its own board: `net-mcu.vdd.pos` for the host's
/// `.host.mcu.vdd.pos` (05 4.5.4).
fn rename(cx: &mut Cx<'_>, system: &System) {
    for n in 0..cx.board.nets.len() {
        let net = &cx.board.nets[n];
        let NetName::Derived(text) = &net.name else {
            continue;
        };
        // The board of the pin the name is written from: any of the net's pins whose board's
        // path the name starts with.
        let rest = net.pins.iter().find_map(|&p| {
            let k = system.board_of(&cx.board, cx.board.pin(p).owner)?;
            let prefix = format!("net-{}.", cx.board.inst(system.boards[k]).path);
            text.strip_prefix(&prefix).map(str::to_string)
        });
        if let Some(rest) = rest {
            cx.board.nets[n].name = NetName::Derived(format!("net-{rest}"));
        }
    }
}
