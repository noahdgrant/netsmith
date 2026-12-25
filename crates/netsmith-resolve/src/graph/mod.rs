//! The quantity graph (04 4.1–4.5; 07 4.2.7; design 2.1): aliases make slots one quantity,
//! each quantity takes one definition, and the other definitions, narrowings and defaults
//! become requirements and agreements; then every expression is a node over atoms.
//!
//! This file belongs to P2, as do its files.

pub(crate) mod alias;
pub(crate) mod causal;
pub(crate) mod nodes;

pub(crate) use nodes::dc_of;

use netsmith_elaborate::Elaborated;
use netsmith_elaborate::model::Board;
use netsmith_elaborate::model::system::System;
use netsmith_semantics::Diagnostic;

use crate::model::{Graph, Pins};
use crate::{Cx, Project, Work};

/// The quantity graph of `board` (a system's, with its links), with its lines on `pins`.
pub(crate) fn build(cx: &mut Cx<'_>, board: &Board, system: Option<&System>, pins: &Pins) -> Graph {
    let aliases = alias::union(cx.program(), board, system, pins);
    let causal = causal::define(cx, board, system, pins, &aliases);
    let mut graph = nodes::build(cx, board, pins, &aliases, &causal);
    graph.add_differences();
    graph
}

/// The quantity graph of an elaborated board with its lines on `pins`, with what building it
/// reported and counted: for the tests (`internals`) and the tools that look at the solver's
/// model. A resolve builds it itself.
pub fn quantity_graph(
    project: &Project<'_>,
    elaborated: &Elaborated,
    pins: &Pins,
) -> (Graph, Vec<Diagnostic>, Work) {
    let mut cx = Cx::new(project, Work::default());
    let graph = build(&mut cx, &elaborated.board, elaborated.system.as_ref(), pins);
    (graph, cx.diagnostics, cx.work)
}

/// The words of an agreement that fails (04 4.2.2), for whoever judges the constraints (P3,
/// P9), as the graph builder words two constant definitions that share no value: ``the
/// equations of `.x` share no value: 1V (line 4) and 2V (line 5)``. `first` is the
/// quantity's value over the box, `second` what the other definition gives. A definition
/// with no line is `(the operating point)`, `(the sum of its pins)` or `(its row)`. `None`
/// for a constraint that is no agreement. Its rule is [`nodes::AGREE`].
pub(crate) fn agreement_message(
    program: &netsmith_semantics::Program,
    sources: &netsmith_semantics::Sources,
    board: &Board,
    graph: &Graph,
    constraint: &crate::model::Constraint,
    first: crate::model::Iv,
    second: crate::model::Iv,
) -> Option<String> {
    use crate::model::quantity::QDef;
    use crate::model::{AtomKind, ConstraintOf, Node};
    use netsmith_semantics::ir::Ty;
    let ConstraintOf::Agreement { quantity, rel } = constraint.origin else {
        return None;
    };
    let q = &graph.quantities[quantity.index()];
    let slot = *q
        .slots
        .iter()
        .find(|&&s| board.slot(s).pin.is_none())
        .or(q.slots.first())?;
    let ty = match &board.slot(slot).ty {
        Ty::Optional(t) => (**t).clone(),
        t => t.clone(),
    };
    let Ty::Quantity(qty) = ty else { return None };
    let at_of = |r: netsmith_elaborate::model::RelId| board.relations[r.index()].written.at;
    let first_at = match &q.def {
        QDef::Equation(r, _) => Some(at_of(*r)),
        QDef::Guarded(rels, _) => rels.first().map(|&r| at_of(r)),
        _ => None,
    };
    let second_at = rel.map(at_of);
    let head = first_at.or(second_at);
    let place =
        |at: Option<netsmith_semantics::source::At>, node: crate::model::NodeId| match (at, head) {
            (Some(at), Some(head)) => crate::messages::line(sources, head, at),
            _ => match &graph.nodes[node.index()] {
                Node::Atom(a) if matches!(graph.atoms[a.index()].kind, AtomKind::Cell { .. }) => {
                    "(its row)".to_string()
                }
                Node::Agg { .. } | Node::Neg(_) => "(the sum of its pins)".to_string(),
                _ => "(the operating point)".to_string(),
            },
        };
    let path = crate::messages::slot_path(program, board, slot);
    Some(format!(
        "the equations of `{path}` share no value: {} {} and {} {}",
        crate::messages::range(first, qty),
        place(first_at, constraint.left),
        crate::messages::range(second, qty),
        place(second_at, constraint.right),
    ))
}
