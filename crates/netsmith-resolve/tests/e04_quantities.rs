//! P2: quantities (04 4.1–4.5; 07 4.2.7; design 2.1). Aliases make slots one quantity, each
//! quantity takes one definition and the others are agreements, narrowings and defaults of a
//! defined quantity are requirements, circles are found, and every value is a node over
//! atoms, shared where equal.
//!
//! Messages of this package that await the owner's review (no rules-table row):
//! - `04-agree` (04 4.2.2): ``the equations of `.x` share no value: 1V (line 5) and 2V (line
//!   6)``, for two definitions whose values are constants; one that reads a range is judged
//!   as a constraint (`ConstraintOf::Agreement`) with the rest.
//! - `04-circle` (04 4.5.3): ``these equations wait on each other: `.a` (line 5) and `.b`
//!   (line 6); state one of them with &=``; and for a circle whose rounds find no value
//!   inside its narrowings, ``these equations share no value inside their narrowings: `.a`
//!   (line 4) and `.b` (line 5)``.
//! - `04-contradiction`, the elaborator's words, for two stated narrowings of one quantity
//!   that an alias to a held pair joins and that do not overlap.

use netsmith_elaborate::model::{Board, SlotId};
use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::messages::slot_path;
use netsmith_resolve::model::quantity::HeldBy;
use netsmith_resolve::model::{
    AtomKind, ConstraintOf, DcQ, Graph, Node, Pins, QDef, QId, Quantity,
};
use netsmith_resolve::internals::quantity_graph;
use netsmith_semantics::{Checked, Diagnostic};

use crate::common::{BOARDS, check_fixtures, def, elaborate_board, project, with};

/// This package's rule codes.
const RULES: &[&str] = &["04-agree", "04-circle", "04-contradiction"];

fn graph_of(checked: &Checked, done: &Elaborated) -> (Graph, Vec<Diagnostic>) {
    let (graph, diagnostics, _) = quantity_graph(&project(checked), done, &Pins::new());
    (graph, diagnostics)
}

/// Elaborates the board `name` of the inline module `fx::t`, which must check clean.
fn inline(src: &str, name: &str) -> (Checked, Elaborated) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", name), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    (checked, done)
}

fn slot(checked: &Checked, board: &Board, path: &str) -> SlotId {
    (0..board.slots.len())
        .map(SlotId::new)
        .find(|&s| slot_path(&checked.program, board, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"))
}

fn q(graph: &Graph, s: SlotId) -> (QId, &Quantity) {
    let id = graph.of_slot[s.index()];
    (id, &graph.quantities[id.index()])
}

fn mine(diagnostics: &[Diagnostic]) -> Vec<(String, &'static str)> {
    diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

#[test]
fn the_bucks_output_is_one_quantity_defined_by_the_dividers_equation() {
    let (checked, done) = elaborate_board("src::boards::buck", "BuckSupply");
    let (graph, diagnostics) = graph_of(&checked, &done);
    assert_eq!(mine(&diagnostics), vec![]);
    let board = &done.board;
    let at = |p: &str| slot(&checked, board, p);
    let (vout, quantity) = q(&graph, at(".reg.vout.voltage"));
    for other in [".out.voltage", ".reg.divider.vout", ".reg.ic.sw.voltage"] {
        assert_eq!(q(&graph, at(other)).0, vout, "{other}");
    }
    // `voltage(sw.pos, sw.neg)`, the pair the switching regulator holds, is the same one.
    let sw = board.pin(board.dc.iter().find_map(|d| match d.operands.get("output") {
        Some(netsmith_elaborate::model::Operand::Rail { pos, .. }) => Some(*pos),
        _ => None,
    }).expect("the regulator's output"));
    let held = graph
        .held
        .iter()
        .find(|h| h.pos == sw.net)
        .expect("the switch node is held");
    assert!(matches!(held.by, HeldBy::Element(_)));
    assert_eq!(held.quantity, Some(vout));
    assert_eq!(graph.voltages[&(held.pos, held.neg)], vout);

    // Defined by `.vout == .vref * (1 + .rtop.resistance / .rbottom.resistance)`.
    let QDef::Equation(rel, node) = quantity.def else {
        panic!("not an equation: {:?}", quantity.def);
    };
    assert!(board.relations[rel.index()].written.text.contains(".vref * (1 +"));
    assert_eq!(quantity.value, node);
    // It reads the divider's two cells and the IC's `.vref`.
    let cells = quantity
        .atoms
        .iter()
        .filter(|a| matches!(graph.atoms[a.index()].kind, AtomKind::Cell { .. }))
        .count();
    assert_eq!(cells, 2, "{:?}", quantity.atoms);
    let (_, vref) = q(&graph, at(".reg.ic.vref"));
    assert!(matches!(vref.def, QDef::Atom(_)));
    assert!(quantity.atoms.contains(&vref.atoms[0]));

    // The board's `&= 3.3V +/- 3%` is a requirement on it (04 4.1.3).
    assert_eq!(quantity.requirements.len(), 1);
    let req = &quantity.requirements[0];
    assert_eq!(slot_path(&checked.program, board, req.slot), ".reg.vout.voltage");
    assert!(graph.constraints.iter().any(|c| c.origin == ConstraintOf::Requirement(req.clone())));

    // The free output node, which DC drives through the inductor, is checked against it.
    let agreement = graph
        .constraints
        .iter()
        .find(|c| c.origin == ConstraintOf::Agreement { quantity: vout, rel: None })
        .expect("an agreement with the operating point");
    assert_eq!(agreement.left, quantity.value);
    assert!(matches!(
        graph.nodes[agreement.right.index()],
        Node::Dc(DcQ::Voltage(..))
    ));
}

#[test]
fn a_rail_the_board_holds_from_outside_stays_its_stated_range() {
    let (checked, done) = elaborate_board("src::boards::buck", "BuckSupply");
    let (graph, _) = graph_of(&checked, &done);
    let board = &done.board;
    let input = slot(&checked, board, ".input.voltage");
    let (id, quantity) = q(&graph, input);
    // `.voltage == voltage(.pos, .neg)` does not work it out: the pair is held (open question
    // 5), so `&= 12V +/- 10%` is its value, an atom, and no requirement.
    assert!(!quantity.worked_out.contains(&input));
    let QDef::Atom(atom) = quantity.def else {
        panic!("not an atom: {:?}", quantity.def);
    };
    assert_eq!(graph.atoms[atom.index()].kind, AtomKind::Stated(board.slot(input).class));
    assert!(quantity.requirements.is_empty());
    let held: Vec<_> = graph.held.iter().filter(|h| h.quantity == Some(id)).collect();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].by, HeldBy::Outside);
    // The regulator's input and the IC's are the same quantity, by joins.
    assert_eq!(q(&graph, slot(&checked, board, ".reg.ic.vin.voltage")).0, id);
}

#[test]
fn a_narrowing_of_a_member_an_alias_works_out_is_a_requirement() {
    let src = "\
board T {
    .a: Voltage
    .out: Voltage
    .a &= 3V..3.6V
    .out == .a
    .out &= 3.3V +/- 5%
}
";
    let (checked, done) = inline(src, "T");
    let (graph, diagnostics) = graph_of(&checked, &done);
    assert_eq!(mine(&diagnostics), vec![]);
    let board = &done.board;
    let (a, out) = (slot(&checked, board, ".a"), slot(&checked, board, ".out"));
    let (id, quantity) = q(&graph, out);
    assert_eq!(q(&graph, a).0, id);
    assert_eq!(quantity.worked_out, vec![out]);
    // `.a`'s narrowing is the value, `.out`'s a requirement on it.
    assert!(matches!(quantity.def, QDef::Atom(_)));
    assert_eq!(quantity.requirements.len(), 1);
    assert_eq!(quantity.requirements[0].slot, out);
    let req = graph
        .constraints
        .iter()
        .find(|c| matches!(c.origin, ConstraintOf::Requirement(_)))
        .expect("the requirement");
    assert_eq!(req.left, quantity.value);
    assert_eq!(req.op, netsmith_semantics::ir::RelOp::Narrow);
}

#[test]
fn a_lamps_default_current_is_a_requirement_on_the_current_dc_works_out() {
    let (checked, done) = elaborate_board("fx::boards::panel", "Panel");
    let (graph, diagnostics) = graph_of(&checked, &done);
    assert_eq!(mine(&diagnostics), vec![]);
    let board = &done.board;
    for (lamp, op) in [
        ("dim", netsmith_semantics::ir::RelOp::Default),
        ("bright", netsmith_semantics::ir::RelOp::Narrow),
    ] {
        let current = slot(&checked, board, &format!(".{lamp}.current"));
        let (id, quantity) = q(&graph, current);
        // `.led.current == .current` makes them one; the LED's diode works it out.
        assert_eq!(q(&graph, slot(&checked, board, &format!(".{lamp}.led.current"))).0, id);
        assert!(matches!(quantity.def, QDef::Dc(DcQ::Current(_))), "{:?}", quantity.def);
        // `.current ?= 2mA..3mA` on `.dim`, the board's `&= 6mA..9mA` on `.bright`, which
        // replaced the default.
        let ops: Vec<_> = quantity
            .requirements
            .iter()
            .map(|r| board.relations[r.rel.index()].op)
            .collect();
        assert_eq!(ops, vec![op], "{lamp}");
    }
}

#[test]
fn a_circle_with_no_narrowing_is_named() {
    let src = "\
board T {
    .a: Voltage
    .b: Voltage
    .x: Voltage
    .a == .b * 2
    .b == .a / 2
    .x == .a + 1V
}
";
    let (checked, done) = inline(src, "T");
    let (graph, diagnostics) = graph_of(&checked, &done);
    assert_eq!(
        mine(&diagnostics),
        vec![(
            "these equations wait on each other: `.a` (line 5) and `.b` (line 6); state one of \
             them with &="
                .to_string(),
            "04-circle"
        )]
    );
    let board = &done.board;
    let (a, b) = (slot(&checked, board, ".a"), slot(&checked, board, ".b"));
    assert_eq!(graph.circles, vec![vec![q(&graph, a).0, q(&graph, b).0]]);
    for s in [a, b] {
        assert!(matches!(graph.nodes[q(&graph, s).1.value.index()], Node::Unknown(_)));
    }
    // What reads the circle waits for it, and says which member.
    let (_, x) = q(&graph, slot(&checked, board, ".x"));
    let QDef::Equation(_, node) = x.def else {
        panic!("{:?}", x.def)
    };
    let Node::Bin(_, read, _) = graph.nodes[node.index()] else {
        panic!("{:?}", graph.nodes[node.index()])
    };
    assert_eq!(graph.nodes[read.index()], Node::Unknown(vec![a]));
}

#[test]
fn a_circle_with_a_narrowing_starts_from_it() {
    let src = "\
board T {
    .a: Voltage
    .b: Voltage
    .a == .b * 2
    .b == .a / 2
    .a &= 1V..2V
}
";
    let (checked, done) = inline(src, "T");
    let (graph, diagnostics) = graph_of(&checked, &done);
    assert_eq!(mine(&diagnostics), vec![]);
    let board = &done.board;
    let (_, a) = q(&graph, slot(&checked, board, ".a"));
    let (_, b) = q(&graph, slot(&checked, board, ".b"));
    assert_eq!(graph.circles.len(), 1);
    let Node::Clip(start) = graph.nodes[a.value.index()] else {
        panic!("{:?}", graph.nodes[a.value.index()]);
    };
    assert!(start.lo >= 1.0 && start.hi <= 2.0, "{start:?}");
    // A round of `.b == .a / 2` narrows `.b` from every value to about 0.5V..1V.
    let Node::Clip(b_range) = graph.nodes[b.value.index()] else {
        panic!("{:?}", graph.nodes[b.value.index()]);
    };
    assert!(
        (b_range.lo - 0.5).abs() < 1e-9 && (b_range.hi - 1.0).abs() < 1e-9,
        "{b_range:?}"
    );
    // Each member keeps its equation, and its narrowing is a requirement.
    assert!(matches!(a.def, QDef::Equation(..)) && matches!(b.def, QDef::Equation(..)));
    assert_eq!(a.requirements.len(), 1);
}

#[test]
fn two_equations_that_share_no_value_are_an_error() {
    let src = "\
board T {
    .x: Voltage
    .y: Voltage
    .x == 1V
    .x == 2V
    .y == 1V
    .y == 0.5V..1.5V
}
";
    let (checked, done) = inline(src, "T");
    let (graph, diagnostics) = graph_of(&checked, &done);
    assert_eq!(
        mine(&diagnostics),
        vec![(
            "the equations of `.x` share no value: 1V (line 4) and 2V (line 5)".to_string(),
            "04-agree"
        )]
    );
    // `.y`'s two do share one: an agreement for the judge, which holds.
    let (y, _) = q(&graph, slot(&checked, &done.board, ".y"));
    let agreements: Vec<_> = graph
        .constraints
        .iter()
        .filter(|c| matches!(c.origin, ConstraintOf::Agreement { .. }))
        .collect();
    assert_eq!(agreements.len(), 1);
    assert!(matches!(
        agreements[0].origin,
        ConstraintOf::Agreement { quantity, rel: Some(_) } if quantity == y
    ));
}

#[test]
fn equal_nodes_are_one_node() {
    let (checked, done) = elaborate_board("src::boards::buck", "BuckSupply");
    let (graph, _) = graph_of(&checked, &done);
    let mut seen = std::collections::BTreeSet::new();
    for (i, n) in graph.nodes.iter().enumerate() {
        if matches!(n, Node::Clip(_)) {
            continue;
        }
        assert!(seen.insert(format!("{n:?}")), "node {i} is made twice: {n:?}");
    }
    // The ripple reads `.vin.voltage` three times: one atom, one node.
    let board = &done.board;
    let (_, ripple) = q(&graph, slot(&checked, board, ".reg.ripple"));
    let (_, vin) = q(&graph, slot(&checked, board, ".reg.vin.voltage"));
    let QDef::Atom(atom) = vin.def else {
        panic!("{:?}", vin.def)
    };
    assert!(ripple.atoms.contains(&atom));
    let reads = graph.nodes.iter().filter(|n| **n == Node::Atom(atom)).count();
    assert_eq!(reads, 1);
    // Every operand is an earlier node.
    for (i, n) in graph.nodes.iter().enumerate() {
        let operands = format!("{n:?}");
        let _ = operands;
        assert!(earlier(n).iter().all(|o| o.index() < i), "node {i}: {n:?}");
    }
}

/// The operands of a node.
fn earlier(n: &Node) -> Vec<netsmith_resolve::model::NodeId> {
    match n {
        Node::Neg(a) | Node::Not(a) | Node::Given(a) | Node::TimeAt(_, a) => vec![*a],
        Node::Bin(_, a, b) | Node::Tolerance(a, b) | Node::Else(a, b) | Node::CurveRead(a, b) => {
            vec![*a, *b]
        }
        Node::Range(a, b) => a.iter().chain(b.iter()).copied().collect(),
        Node::Math(_, args) => args.clone(),
        Node::If(c, a, b) => vec![*c, *a, *b],
        Node::Agg { terms, tail, .. } => terms
            .iter()
            .copied()
            .chain(tail.iter().map(|(_, t)| *t))
            .collect(),
        _ => Vec::new(),
    }
}

#[test]
fn every_check_and_every_relation_that_defines_nothing_is_a_constraint() {
    let (checked, done) = elaborate_board("src::boards::buck", "BuckSupply");
    let (graph, _) = graph_of(&checked, &done);
    let board = &done.board;
    let checks = graph
        .constraints
        .iter()
        .filter(|c| matches!(c.origin, ConstraintOf::Check(_)))
        .count();
    assert_eq!(checks, board.checks.len());
    let bounds = board
        .relations
        .iter()
        .filter(|r| {
            r.case.is_none()
                && matches!(
                    r.op,
                    netsmith_semantics::ir::RelOp::AtMost | netsmith_semantics::ir::RelOp::AtLeast
                )
        })
        .count();
    let relations = graph
        .constraints
        .iter()
        .filter(|c| matches!(c.origin, ConstraintOf::Relation(_)))
        .count();
    assert_eq!(relations, bounds);
}

#[test]
fn the_graph_is_the_same_each_time_and_its_work_is_counted() {
    let (checked, done) = elaborate_board("src::boards::buck", "BuckSupply");
    let p = project(&checked);
    let (a, _, work) = quantity_graph(&p, &done, &Pins::new());
    let (b, _, again) = quantity_graph(&p, &done, &Pins::new());
    assert_eq!(a, b);
    assert_eq!(work, again);
    assert!(work.work > 0);
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for (module, name) in BOARDS {
        let done = elaborate(&checked, def(&checked, module, name), &Choices::none());
        let (graph, diagnostics) = graph_of(&checked, &done);
        assert_eq!(mine(&diagnostics), vec![], "{module}::{name}");
        assert_eq!(graph.circles, Vec::<Vec<QId>>::new(), "{module}::{name}");
        assert_eq!(graph.of_slot.len(), done.board.slots.len());
    }
}

#[test]
fn a_circle_whose_only_solution_is_outside_its_narrowing_is_an_error() {
    // `.a = .b + 1V` and `.b = .a / 2` hold only at `.a = 2V`, and `.a` is narrowed to 0V..1V.
    let src = "\
board T {
    .a: Voltage
    .b: Voltage
    .a == .b + 1V
    .b == .a / 2
    .a &= 0V..1V
}
";
    let (checked, done) = inline(src, "T");
    let (_, diagnostics) = graph_of(&checked, &done);
    assert_eq!(
        mine(&diagnostics),
        vec![(
            "these equations share no value inside their narrowings: `.a` (line 4) and `.b` \
             (line 5)"
                .to_string(),
            "04-circle"
        )]
    );
}
