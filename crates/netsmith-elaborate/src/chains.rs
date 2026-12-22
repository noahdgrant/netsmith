//! Chains (05 4.4; design 3.2): each link's terminals, unioned in order, and the
//! [`IChain`](crate::model::IChain) that `chain_start` and `upstream` read.
//!
//! - A `Link::Pin` is a node: it joins the node before it.
//! - A `Link::Part` is entered by its first DC terminal and left by its second (07 4.2.2),
//!   through `Def::dc_terminals`, which a provider maps from its generic. A terminal that is
//!   a rail enters or leaves by its first pin, `pos`; a `source(rail: ...)`, whose one
//!   terminal is a rail, by its `pos` and its `neg`.
//! - A `Link::Group` or a `Link::Inline` is every explicit member and the tail, each in
//!   parallel between the same two nodes (05 4.4.3).
//! - A link that does not resolve (a part of an open generic whose DC statement is its
//!   provider's) breaks the chain there: what comes after it starts again.
//!
//! This file belongs to EP2.

use netsmith_semantics::ir::{Link, Stmt};

use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::model::{Board, ChainLink, IChain, InstId, PinId, Slotted};
use crate::nets;
use crate::places::{self, Env, Resolved};
use crate::uf::UnionFind;

/// Unions every chain's consecutive terminals into `uf`, and fills `cx.board.chains`.
pub(crate) fn build(
    cx: &mut Cx<'_>,
    stmts: &[Placed<'_>],
    oracle: &dyn Oracle,
    taken: &nets::Taken,
    uf: &mut UnionFind,
) {
    for (i, s) in stmts.iter().enumerate() {
        let Stmt::Chain(c) = s.stmt else { continue };
        // A system's chain makes no net (06 4.7.2); the checker refuses one
        // (`06-system-chain`), so this skips only a program that checked with errors.
        if !nets::active(cx, s) || crate::system::crosses(cx, s) {
            continue;
        }
        let mut links = Vec::new();
        // The node the next link joins: after a group, every member's second terminal.
        let mut prev: Vec<PinId> = Vec::new();
        for link in &c.links {
            let r = match link {
                Link::Pin(p) => taken.of(i, places::resolve(cx, oracle, &s.env, p)),
                Link::Part(p) | Link::Group(p) => places::resolve(cx, oracle, &s.env, p),
                Link::Inline(m) => {
                    let scope = cx.board.inst(s.env.scope());
                    match places::map_member(cx.program, scope.def, s.def, *m) {
                        Some(mm) => Resolved::of(s.env.scope(), mm, scope.member(mm)),
                        None => Resolved::Unresolved,
                    }
                }
            };
            match r {
                Resolved::Pin(pin) => {
                    for &q in &prev {
                        uf.union(q, pin);
                    }
                    prev = vec![pin];
                    links.push(ChainLink::Node(pin));
                }
                Resolved::Inst(inst) | Resolved::Element(inst, _) => {
                    match terminals(cx, oracle, inst) {
                        Some((enter, leave)) => {
                            for &q in &prev {
                                uf.union(q, enter);
                            }
                            prev = vec![leave];
                            links.push(ChainLink::Part { inst, enter, leave });
                        }
                        None => prev.clear(),
                    }
                }
                Resolved::Group(g) => {
                    let mut members = Vec::new();
                    let mut leaves = Vec::new();
                    for (m, _) in groups::elements(&g) {
                        let Slotted::Inst(inst) = m else { continue };
                        let Some((enter, leave)) = terminals(cx, oracle, inst) else {
                            continue;
                        };
                        for &q in &prev {
                            uf.union(q, enter);
                        }
                        if let Some(&first) = leaves.first() {
                            uf.union(first, leave);
                        }
                        leaves.push(leave);
                        members.push(inst);
                    }
                    prev = leaves;
                    links.push(ChainLink::Parallel(members));
                }
                _ => prev.clear(),
            }
        }
        cx.board.chains.push(IChain {
            links,
            at: c.at,
            scope: s.env.owner(),
        });
    }
}

/// The pins a chain enters and leaves the part `inst` by: its DC statement's first two
/// terminals, or a source's rail's `pos` and `neg`.
fn terminals(cx: &Cx<'_>, oracle: &dyn Oracle, inst: InstId) -> Option<(PinId, PinId)> {
    let program = cx.program;
    let board = &cx.board;
    let dc = program.def(board.inst(inst).def).dc_terminals.as_ref()?;
    let env = Env::at(inst);
    let found: Vec<Resolved> = dc
        .terminals
        .iter()
        .map(|p| places::lookup(program, board, oracle, &env, p))
        .collect();
    match found.as_slice() {
        [a, b, ..] => Some((first_pin(board, a)?, first_pin(board, b)?)),
        [Resolved::Inst(rail)] => {
            let pins = pins_of(board, *rail);
            Some((*pins.first()?, *pins.get(1)?))
        }
        _ => None,
    }
}

/// A terminal's pin: the pin itself, or a rail's first pin.
fn first_pin(board: &Board, r: &Resolved) -> Option<PinId> {
    match r {
        Resolved::Pin(p) => Some(*p),
        Resolved::Inst(i) | Resolved::Element(i, _) => pins_of(board, *i).first().copied(),
        _ => None,
    }
}

/// The pins an instance declares itself, in the order of declaration.
fn pins_of(board: &Board, inst: InstId) -> Vec<PinId> {
    board
        .inst(inst)
        .members
        .iter()
        .filter_map(|s| match s {
            Slotted::Pin(p) => Some(*p),
            _ => None,
        })
        .collect()
}
