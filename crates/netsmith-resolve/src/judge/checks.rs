//! Checks (09 4.1–4.5; 14 4.1.4–4.1.6): each `ICheck` judged in the base state and again in
//! each case, where only `voltage(...)` and the pins' currents take the case's values and a
//! check that reads an off net is not judged; with the values its condition reads, and row J1
//! (`messages::CHECK`).
//!
//! - **The condition** is judged by `judge_rel::check_truth` over the picks' box, and a
//!   guarded one (09 4.1.3) by `judge_rel::judge` where its guard may be true.
//! - **Not evaluated** (09 4.1, 4.1.2): a condition or a guard that reads a member with no
//!   value, an `optional` member that is not given outside `given(...)` and the left of
//!   `else`, a cell of an order the search left with no row, or a DC value the operating point
//!   does not give. Such a check is listed, not reported.
//! - **A check that asks `==` of one variant** of a member that may still be several (an
//!   enum nobody states is every variant, 03 rule 8) is not evaluated, and says which variants
//!   it may be (the owner's decision of 2026-12-22; the reason awaits review). Anything else
//!   that reads such a member, an `if` or a `match` on it, is judged over every variant.
//! - **A contract left open** (an open generic member): its checks are not judged, since a
//!   generic's check is judged with its provider's values (09 4.4.2).
//! - **In a case** only a check that reads the DC analysis (a `voltage(...)`, a pin's current)
//!   is judged again: any other has the base state's outcome, and is not reported twice.
//! - **The message** has its `{expr}` parts filled in over the same box (in a case, with the
//!   case's DC) and `{self}` as `Board.path`; in a case it starts `in the case backup: `.
//! - **The values** (09 4.5.3) are every member and `voltage(...)` the condition reads, each
//!   with its range, in the order it reads them; and for each offer the condition names that
//!   is used (07b 4.3), what it is joined to (row J1's "with the two joins").
//!
//! The diagnostics of the findings are made by `accept.rs`, once accepts and the warnings
//! level are applied.
//!
//! This file belongs to P9.

use netsmith_elaborate::model::{
    Board, CheckId, ICheck, IExpr, IPiece, InstId, InstKind, NetId, OfferId, PinId, SlotId,
};
use netsmith_semantics::Program;
use netsmith_semantics::ir::{Base, BinOp, QArg, RelOp, Step, TExpr, TExprKind};

use std::collections::BTreeSet;

use netsmith_elaborate::model::OrderId;

use netsmith_elaborate::model::system::System;

use super::lower::{self, CaseDc, Lower};
use super::render::Reader;
use crate::Cx;
use crate::dc::cases;
use crate::dc::netlist::Netlist;
use crate::eval::judge_rel;
use crate::graph::nodes::atoms_of;
use crate::messages;
use crate::model::{
    AtomBox, AtomKind, CaseResult, Constraint, ConstraintOf, DcOracle, Finding, Graph, Judged,
    Node, NodeId, Origin, Outcome, Pick, QDef, Verdict,
};

/// Judges `board`'s checks over the picks' box `atoms`, in the base state through `dc` and
/// in each of `cases`. With the netlist (and the system) the cases were solved over, each
/// case's values are asked over each part of the box the judging splits; without, each is its
/// range over the whole box.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    atoms: &AtomBox,
    picks: &[Pick],
    dc: &mut dyn DcOracle,
    cases: &[CaseResult],
    netlist: Option<(&Netlist, Option<&System>)>,
) -> Judged {
    let sub = lower::full_box(graph, atoms);
    // The orders the search left with no row: what reads their cells has no value.
    let unpicked: BTreeSet<OrderId> = (0..board.orders.len())
        .map(OrderId::new)
        .filter(|o| !picks.iter().any(|p| p.order == *o))
        .collect();
    let mut findings = Vec::new();
    // A generic's check is judged with its provider's values (09 4.4.2): in a contract left
    // open, it is not judged.
    let judged = |c: &Constraint| match c.origin {
        ConstraintOf::Check(id) if !in_contract(board, board.checks[id.index()].inst) => Some(id),
        _ => None,
    };
    // The base state: the graph's own constraints. std's board-wide checks are `Board`'s,
    // which every board provides (06 4.6.5): one instance, judged once.
    let mut base = Lower::new(board, graph, None);
    for c in &graph.constraints {
        let Some(id) = judged(c) else { continue };
        let check = &board.checks[id.index()];
        if let Some(f) = one(
            cx, &mut base, &unpicked, id, check, c.left, c.guard, &sub, dc, None,
        ) {
            findings.push(f);
        }
    }
    // Each case: `voltage(...)` and the pins' currents are the case's (14 4.1.4).
    for case in cases {
        let mut lower = Lower::new(board, graph, Some(&case.dc));
        let mut analysis = netlist.map(|(n, system)| {
            cases::analysis(cx.program(), board, system, graph, n, atoms, case.case).0
        });
        // A source whose `on:` the case leaves either is on and off: the case's values are
        // the hull of the two (the owner's decision of 2026-12-22).
        let mut built = crate::Work::default();
        let mut off = netlist.and_then(|(n, system)| {
            let either = cases::either_atoms(board, n, graph, atoms, Some(case.case), &mut built)?;
            let (a, w) = cases::either_off(
                cx.program(),
                board,
                system,
                graph,
                n,
                atoms,
                Some(case.case),
            )?;
            crate::dc::range::add(&mut built, w);
            Some((a, either))
        });
        crate::dc::range::add(&mut cx.work, built);
        let mut both;
        let case_oracle: Option<&mut dyn DcOracle> = match (analysis.as_mut(), off.as_mut()) {
            (Some(on), Some((off, either))) => {
                both = cases::BothStates {
                    on,
                    off,
                    either: either.as_slice(),
                };
                Some(&mut both)
            }
            (Some(on), None) => Some(on),
            (None, _) => None,
        };
        let mut case_dc = CaseDc {
            case: &case.dc,
            analysis: case_oracle,
            base: &mut *dc,
        };
        for c in &graph.constraints {
            let Some(id) = judged(c) else { continue };
            let check = &board.checks[id.index()];
            // A check that reads a net that is off is not judged in the case (14 4.1.5).
            if reads_nets(board, check)
                .iter()
                .any(|n| case.dc.off_nets.contains(n))
            {
                continue;
            }
            // A condition with no `voltage(...)` keeps the graph's nodes: its pin currents are
            // the DC analysis's already.
            let (cond, guard) = if reads_voltage(check) {
                let cond = lower.expr(&check.cond);
                let guard = check.guard.as_ref().map(|g| lower.expr(g));
                (cond, guard)
            } else {
                (c.left, c.guard)
            };
            // A check that reads nothing of the DC analysis has the base state's outcome in
            // every case: it is not reported again.
            if !reads_dc(&lower.graph, cond, guard) {
                continue;
            }
            let name = &board.cases[case.case.index()].name;
            if let Some(mut f) = one(
                cx,
                &mut lower,
                &unpicked,
                id,
                check,
                cond,
                guard,
                &sub,
                &mut case_dc,
                Some(case.case),
            ) {
                f.message = format!("in the case {name}: {}", f.message);
                findings.push(f);
            }
        }
        if let Some(a) = &analysis {
            crate::dc::range::add(&mut cx.work, a.work());
        }
        if let Some((a, _)) = &off {
            crate::dc::range::add(&mut cx.work, a.work());
        }
    }
    Judged { findings, ok: true }
}

/// Whether `inst` is an open generic member's contract, or inside one.
fn in_contract(board: &Board, inst: InstId) -> bool {
    let mut i = inst;
    loop {
        if board.inst(i).kind == InstKind::Contract {
            return true;
        }
        match board.inst(i).parent {
            Some((p, _)) => i = p,
            None => return false,
        }
    }
}

/// One check over `sub`: its finding when it fails or is not evaluated.
#[allow(clippy::too_many_arguments)]
fn one(
    cx: &mut Cx<'_>,
    lower: &mut Lower<'_>,
    unpicked: &BTreeSet<OrderId>,
    id: CheckId,
    check: &ICheck,
    cond: NodeId,
    guard: Option<NodeId>,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    case: Option<netsmith_elaborate::model::CaseId>,
) -> Option<Finding> {
    let board = lower.board();
    let verdict = verdict(cx, lower, unpicked, id, check, cond, guard, sub, dc);
    let outcome = match &verdict {
        Verdict::Holds => return None,
        Verdict::Fails | Verdict::Widened(_) => Outcome::Fails,
        Verdict::NotEvaluated(waits) => Outcome::NotEvaluated {
            waits: waits.clone(),
            why: match several_variants(cx.program(), board, &lower.graph, check, sub) {
                Some((_, why)) => why,
                None => why(
                    cx.program(),
                    board,
                    &lower.graph,
                    unpicked,
                    check,
                    waits,
                    reads_dc(&lower.graph, cond, guard),
                ),
            },
        },
    };
    let message = message(cx, lower, check, sub, dc);
    let values = values(cx, lower, check, sub, dc);
    Some(Finding {
        origin: Origin::Check(id),
        case,
        severity: check.severity,
        outcome,
        message,
        values,
        widened: match verdict {
            Verdict::Widened(w) => Some(w),
            _ => None,
        },
        at: check.at,
        inst: board.inst(check.inst).path.clone(),
    })
}

/// The verdict of a check: not evaluated when its guard or its condition reads a value that
/// is not given (09 4.1.2–4.1.3), else its condition's where its guard may be true.
#[allow(clippy::too_many_arguments)]
fn verdict(
    cx: &mut Cx<'_>,
    lower: &mut Lower<'_>,
    unpicked: &BTreeSet<OrderId>,
    id: CheckId,
    check: &ICheck,
    cond: NodeId,
    guard: Option<NodeId>,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
) -> Verdict {
    let mut absent = Vec::new();
    if let Some(g) = &check.guard {
        absent_reads(&lower.graph, g, &mut absent);
    }
    absent_reads(&lower.graph, &check.cond, &mut absent);
    if !absent.is_empty() {
        let mut waits: Vec<SlotId> = absent.into_iter().flatten().collect();
        waits.sort();
        waits.dedup();
        return Verdict::NotEvaluated(waits);
    }
    let cells = unpicked_reads(&lower.graph, unpicked, cond, guard);
    if !cells.is_empty() {
        return Verdict::NotEvaluated(cells);
    }
    if let Some((slot, _)) = several_variants(cx.program(), lower.board(), &lower.graph, check, sub)
    {
        return Verdict::NotEvaluated(vec![slot]);
    }
    match guard {
        None => judge_rel::check_truth(cx, &lower.graph, cond, sub, dc),
        Some(g) => {
            let yes = lower.yes();
            let c = Constraint {
                origin: ConstraintOf::Check(id),
                op: RelOp::Equate,
                left: cond,
                right: yes,
                guard: Some(g),
            };
            judge_rel::judge(cx, &lower.graph, &c, sub, dc)
        }
    }
}

/// When the check's condition is `a == b` and one side is a member that may be several
/// variants over `sub`: that member's slot, and why the check is not evaluated, ``.g` may be
/// Grade::Low or Grade::High` (03 rule 8; awaiting the owner's review).
fn several_variants(
    program: &Program,
    board: &Board,
    graph: &Graph,
    check: &ICheck,
    sub: &AtomBox,
) -> Option<(SlotId, String)> {
    let IExpr::Bin(BinOp::Eq, a, b) = &check.cond else {
        return None;
    };
    [a, b].into_iter().find_map(|side| {
        let IExpr::Slot(s) = **side else { return None };
        let q = &graph.quantities[graph.of_slot[s.index()].index()];
        let Node::Atom(atom) = graph.nodes[q.value.index()] else {
            return None;
        };
        let AtomKind::EitherOf(_, e) = graph.atoms[atom.index()].kind else {
            return None;
        };
        let crate::model::Dom::States(states) = sub.doms.get(atom.index())? else {
            return None;
        };
        if states.len() < 2 {
            return None;
        }
        let en = program.enum_(e);
        let names: Vec<String> = states
            .iter()
            .filter_map(|&v| en.variants.get(v as usize))
            .map(|v| format!("{}::{}", en.name, v.name))
            .collect();
        let (last, rest) = names.split_last()?;
        let path = messages::slot_path(program, board, s);
        Some((s, format!("`{path}` may be {} or {last}", rest.join(", "))))
    })
}

/// The slots of the cells of unpicked orders that `cond` and `guard` read: one slot of each
/// cell's quantity.
fn unpicked_reads(
    graph: &Graph,
    unpicked: &BTreeSet<OrderId>,
    cond: NodeId,
    guard: Option<NodeId>,
) -> Vec<SlotId> {
    if unpicked.is_empty() {
        return Vec::new();
    }
    let mut atoms = atoms_of(&graph.nodes, cond);
    if let Some(g) = guard {
        atoms.extend(atoms_of(&graph.nodes, g));
    }
    let mut out: Vec<SlotId> = graph
        .quantities
        .iter()
        .filter(|q| match q.def {
            QDef::Atom(a) => {
                atoms.contains(&a)
                    && matches!(graph.atoms[a.index()].kind,
                        AtomKind::Cell { order, .. } if unpicked.contains(&order))
            }
            _ => false,
        })
        .filter_map(|q| q.slots.first().copied())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The reads of `e` that are not given, outside `given(...)` and the left of `else` (09
/// 4.1.2): each slot, or `None` for a value not given that is no member (`board(T)` of a
/// board with no `T`).
fn absent_reads(graph: &Graph, e: &IExpr, out: &mut Vec<Option<SlotId>>) {
    match e {
        IExpr::Given(_) => {}
        IExpr::Else(_, b) | IExpr::Bin(BinOp::Else, _, b) => absent_reads(graph, b, out),
        IExpr::If(c, _, _) => absent_reads(graph, c, out),
        IExpr::Match(on, _) => absent_reads(graph, on, out),
        IExpr::Agg { terms, tail, .. } => {
            // An `Absent` term is a term left out (a `where` that is false).
            for t in terms.iter().filter(|t| !matches!(t, IExpr::Absent)) {
                absent_reads(graph, t, out);
            }
            if let Some((_, t)) = tail {
                absent_reads(graph, t, out);
            }
        }
        IExpr::Slot(s) => {
            let q = graph.of_slot[s.index()];
            let v = graph.quantities[q.index()].value;
            if matches!(graph.nodes[v.index()], Node::Absent) {
                out.push(Some(*s));
            }
        }
        IExpr::Absent => out.push(None),
        // A time that is not given (14 4.2.3).
        IExpr::UpAt(n) | IExpr::TimeAt(n, _) if crate::time::not_given(graph, *n).is_some() => {
            out.push(None)
        }
        e => {
            for c in children(e) {
                absent_reads(graph, c, out);
            }
        }
    }
}

/// The operands of an expression.
pub(crate) fn children(e: &IExpr) -> Vec<&IExpr> {
    match e {
        IExpr::Const(_)
        | IExpr::Slot(_)
        | IExpr::Count(_)
        | IExpr::Absent
        | IExpr::Pin(_)
        | IExpr::Voltage(..)
        | IExpr::UpAt(_)
        | IExpr::LineOn { .. }
        | IExpr::Pending(_)
        | IExpr::Unknown => Vec::new(),
        IExpr::Neg(a) | IExpr::Not(a) | IExpr::Given(a) | IExpr::TimeAt(_, a) => vec![a],
        IExpr::Bin(_, a, b)
        | IExpr::Tolerance(a, b)
        | IExpr::Else(a, b)
        | IExpr::CurveRead(a, b) => vec![a, b],
        IExpr::Range(a, b) => a.iter().chain(b.iter()).map(|x| &**x).collect(),
        IExpr::Math(_, args) => args.iter().collect(),
        IExpr::Curve(_, points) => points.iter().flat_map(|(x, y)| [x, y]).collect(),
        IExpr::If(c, a, b) => vec![c, a, b],
        IExpr::Match(on, arms) => std::iter::once(&**on)
            .chain(arms.iter().map(|(_, a)| a))
            .collect(),
        IExpr::Agg { terms, tail, .. } => {
            terms.iter().chain(tail.iter().map(|(_, t)| &**t)).collect()
        }
        IExpr::Template(pieces) => pieces
            .iter()
            .filter_map(|p| match p {
                IPiece::Expr(e) => Some(e),
                _ => None,
            })
            .collect(),
    }
}

/// Whether `cond` or `guard` reads a quantity of the DC analysis.
fn reads_dc(graph: &Graph, cond: NodeId, guard: Option<NodeId>) -> bool {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<NodeId> = std::iter::once(cond).chain(guard).collect();
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        match &graph.nodes[n.index()] {
            Node::Dc(_) => return true,
            other => todo.extend(crate::graph::nodes::operands(other)),
        }
    }
    false
}

/// Whether the check reads `voltage(...)`.
fn reads_voltage(check: &ICheck) -> bool {
    fn any(e: &IExpr) -> bool {
        matches!(e, IExpr::Voltage(..)) || children(e).into_iter().any(any)
    }
    any(&check.cond) || check.guard.as_ref().is_some_and(any)
}

/// The nets a check reads (14 4.1.5): those of its `voltage(...)`, `up_at` and `time_at`, and
/// of every pin whose built-in member it reads.
fn reads_nets(board: &Board, check: &ICheck) -> Vec<NetId> {
    fn walk(board: &Board, e: &IExpr, out: &mut Vec<NetId>) {
        match e {
            IExpr::Voltage(a, b) => out.extend([*a, *b]),
            IExpr::UpAt(n) | IExpr::TimeAt(n, _) => out.push(*n),
            IExpr::Slot(s) => {
                if let Some(p) = board.slot(*s).pin {
                    out.push(board.pin(p).net);
                }
            }
            _ => {}
        }
        for c in children(e) {
            walk(board, c, out);
        }
    }
    let mut out = Vec::new();
    walk(board, &check.cond, &mut out);
    if let Some(g) = &check.guard {
        walk(board, g, &mut out);
    }
    out
}

/// Why a check is not evaluated, from the slots it waits for and whether it reads the DC
/// analysis (awaiting the owner's review).
#[allow(clippy::too_many_arguments)]
fn why(
    program: &Program,
    board: &Board,
    graph: &Graph,
    unpicked: &BTreeSet<OrderId>,
    check: &ICheck,
    waits: &[SlotId],
    dc: bool,
) -> String {
    // Cells of orders with no row picked.
    let orders: Vec<OrderId> = waits
        .iter()
        .filter_map(|s| {
            let q = &graph.quantities[graph.of_slot[s.index()].index()];
            match q.def {
                QDef::Atom(a) => match graph.atoms[a.index()].kind {
                    AtomKind::Cell { order, .. } if unpicked.contains(&order) => Some(order),
                    _ => None,
                },
                _ => None,
            }
        })
        .collect();
    if !orders.is_empty() && orders.len() == waits.len() {
        let mut parts: Vec<String> = Vec::new();
        for o in orders {
            for &i in &board.orders[o.index()].insts {
                let p = format!("`{}`", messages::inst_path(board, i));
                if !parts.contains(&p) {
                    parts.push(p);
                }
            }
        }
        let verb = if parts.len() == 1 { "has" } else { "have" };
        return format!("{} {verb} no row picked", parts.join(", "));
    }
    let paths: Vec<String> = waits
        .iter()
        .map(|&s| format!("`{}`", messages::slot_path(program, board, s)))
        .collect();
    let given = waits.iter().all(|&s| {
        board.slot(s).optional
            || matches!(board.slot(s).ty, netsmith_semantics::ir::Ty::Optional(_))
    });
    match paths.len() {
        0 if !times_not_given(graph, check).is_empty() => times_not_given(graph, check).join("; "),
        0 if !past_ends(program, board, check).is_empty() => {
            past_ends(program, board, check).join("; ")
        }
        0 if dc => "the operating point gives no value it reads".to_string(),
        0 => "it reads a value that is not given".to_string(),
        1 if given => format!("{} is not given", paths[0]),
        1 => format!("{} has no value", paths[0]),
        _ => {
            let (last, rest) = paths.split_last().expect("two paths");
            let verb = if given {
                "are not given"
            } else {
                "have no value"
            };
            format!("{} and {last} {verb}", rest.join(", "))
        }
    }
}

/// Why each time the check reads is not given (14 4.2.3), in the order it reads them, each
/// once (P7's reasons, `time/`).
fn times_not_given(graph: &Graph, check: &ICheck) -> Vec<String> {
    fn walk(graph: &Graph, e: &IExpr, out: &mut Vec<String>) {
        if let IExpr::UpAt(n) | IExpr::TimeAt(n, _) = e
            && let Some(why) = crate::time::not_given(graph, *n)
            && !out.iter().any(|w| w == why)
        {
            out.push(why.to_string());
        }
        for c in children(e) {
            walk(graph, c, out);
        }
    }
    let mut out = Vec::new();
    if let Some(g) = &check.guard {
        walk(graph, g, &mut out);
    }
    walk(graph, &check.cond, &mut out);
    out
}

/// The reads of the check that may be past what is given (09 4.1, 11 4.4): a curve read past
/// its end, a `time_at` of a voltage its net may never reach, outside `given(...)` and the left
/// of `else`, in the order it reads them (awaiting the owner's review).
fn past_ends(program: &Program, board: &Board, check: &ICheck) -> Vec<String> {
    fn walk(program: &Program, board: &Board, e: &IExpr, out: &mut Vec<String>) {
        let why = match e {
            IExpr::Given(_) => return,
            IExpr::Else(_, b) | IExpr::Bin(BinOp::Else, _, b) => {
                return walk(program, board, b, out);
            }
            IExpr::CurveRead(..) => Some(format!(
                "`{}` may be read past the end of its curve",
                messages::expr(program, board, e)
            )),
            IExpr::TimeAt(..) => Some(format!(
                "`{}` is not given where its net may not reach the voltage",
                messages::expr(program, board, e)
            )),
            _ => None,
        };
        if let Some(why) = why
            && !out.contains(&why)
        {
            out.push(why);
        }
        for c in children(e) {
            walk(program, board, c, out);
        }
    }
    let mut out = Vec::new();
    if let Some(g) = &check.guard {
        walk(program, board, g, &mut out);
    }
    walk(program, board, &check.cond, &mut out);
    out
}

/// The check's message, `{expr}` and `{self}` filled in (09 4.5).
fn message(
    cx: &mut Cx<'_>,
    lower: &mut Lower<'_>,
    check: &ICheck,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
) -> String {
    let program = cx.program();
    let board = lower.board();
    let reader = Reader {
        program,
        domains: None,
        found: None,
    };
    let mut out = String::new();
    for piece in &check.message {
        match piece {
            IPiece::Text(t) => out.push_str(t),
            IPiece::SelfPath(_) => out.push_str(&messages::self_path(program, board, check.inst)),
            IPiece::Expr(e) => out.push_str(&reader.expr(lower, e, sub, dc, &mut cx.work)),
        }
    }
    out
}

/// What the condition reads, each with its range (09 4.5.3), then the offers it names that
/// are used, each with what it is joined to (07b 4.3).
fn values(
    cx: &mut Cx<'_>,
    lower: &mut Lower<'_>,
    check: &ICheck,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
) -> Vec<(String, String)> {
    let program = cx.program();
    let board = lower.board();
    let mut reads: Vec<&IExpr> = Vec::new();
    fn walk<'e>(e: &'e IExpr, out: &mut Vec<&'e IExpr>) {
        match e {
            IExpr::Slot(_) | IExpr::Voltage(..) => {
                if !out.contains(&e) {
                    out.push(e);
                }
            }
            e => {
                for c in children(e) {
                    walk(c, out);
                }
            }
        }
    }
    walk(&check.cond, &mut reads);
    let reader = Reader {
        program,
        domains: None,
        found: None,
    };
    let mut out: Vec<(String, String)> = reads
        .into_iter()
        .map(|e| {
            let path = messages::expr(program, board, e);
            (path, reader.expr(lower, e, sub, dc, &mut cx.work))
        })
        .collect();
    for offer in named_offers(program, board, check) {
        let o = &board.offers[offer.index()];
        if !o.used {
            continue;
        }
        out.push((
            offer_path(board, offer),
            format!("joined to {}", joined_to(program, board, offer)),
        ));
    }
    out
}

/// The offers of the check's part that its condition names, as the source writes it (the
/// elaborator answers `used(...)` with a constant).
fn named_offers(program: &Program, board: &Board, check: &ICheck) -> Vec<OfferId> {
    let Some(decl) = program.def(check.def).checks.get(check.index) else {
        return Vec::new();
    };
    let mut members = Vec::new();
    places(&decl.cond, &mut members);
    let mut out = Vec::new();
    for m in members {
        if let Some(o) = board
            .offers
            .iter()
            .position(|o| o.part == check.inst && o.member == m)
            .map(OfferId::new)
            && !out.contains(&o)
        {
            out.push(o);
        }
    }
    out
}

/// The first member of every place of `e` written from its own block.
fn places(e: &TExpr, out: &mut Vec<netsmith_semantics::ids::MemberId>) {
    let place = |p: &netsmith_semantics::ir::Place, out: &mut Vec<_>| {
        if matches!(p.base, Base::Block)
            && let Some(Step::Member(_, m)) = p.steps.first()
        {
            out.push(*m);
        }
    };
    match &e.kind {
        TExprKind::Place(p) | TExprKind::Given(p) => place(p, out),
        TExprKind::Neg(a) | TExprKind::Not(a) => places(a, out),
        TExprKind::Bin(_, a, b)
        | TExprKind::Tolerance(a, b)
        | TExprKind::Else(a, b)
        | TExprKind::CurveRead(a, b) => {
            places(a, out);
            places(b, out);
        }
        TExprKind::Range(a, b) => {
            for x in a.iter().chain(b.iter()) {
                places(x, out);
            }
        }
        TExprKind::Math(_, args) | TExprKind::Set(args) | TExprKind::Call(_, args) => {
            for a in args {
                places(a, out);
            }
        }
        TExprKind::Question(_, args) => {
            for a in args {
                if let QArg::Expr(a) = a {
                    places(a, out);
                }
            }
        }
        TExprKind::Aggregate {
            set, filter, body, ..
        } => {
            places(set, out);
            if let Some(f) = filter {
                places(f, out);
            }
            places(body, out);
        }
        TExprKind::Curve(_, points) => {
            for (x, y) in points {
                places(x, out);
                places(y, out);
            }
        }
        TExprKind::If(c, a, b) => {
            places(c, out);
            places(a, out);
            places(b, out);
        }
        TExprKind::Match(on, arms) => {
            places(on, out);
            for (_, a) in arms {
                places(a, out);
            }
        }
        TExprKind::Const(_) | TExprKind::Template(_) | TExprKind::Error => {}
    }
}

/// An offer's path from the board: `.u.uart0`.
fn offer_path(board: &Board, offer: OfferId) -> String {
    let o = &board.offers[offer.index()];
    board
        .insts
        .iter()
        .position(|i| i.parent == Some((o.part, o.member)))
        .map(|i| messages::inst_path(board, InstId::new(i)))
        .unwrap_or_else(|| messages::inst_path(board, o.part))
}

/// What an offer's lines are joined to: the instance every other pin on their nets is in
/// (`.console.uart`), or those pins.
fn joined_to(program: &Program, board: &Board, offer: OfferId) -> String {
    let o = &board.offers[offer.index()];
    let own: Vec<PinId> = o
        .lines
        .iter()
        .map(|l| board.lines[l.index()].node)
        .collect();
    let mut others: Vec<PinId> = Vec::new();
    for &node in &own {
        for &p in &board.net(board.pin(node).net).pins {
            if !own.contains(&p) && !others.contains(&p) {
                others.push(p);
            }
        }
    }
    let ancestors = |i: InstId| {
        let mut out = vec![i];
        let mut cur = i;
        while let Some((parent, _)) = board.inst(cur).parent {
            out.push(parent);
            cur = parent;
        }
        out.reverse();
        out
    };
    let chains: Vec<Vec<InstId>> = others
        .iter()
        .map(|&p| ancestors(board.pin(p).owner))
        .collect();
    let common = chains.first().map(|first| {
        let mut n = first.len();
        for c in &chains[1..] {
            n = n.min(c.iter().zip(first).take_while(|(a, b)| a == b).count());
        }
        first[..n].to_vec()
    });
    match common.and_then(|c| c.last().copied()) {
        Some(i) if board.inst(i).parent.is_some() => messages::inst_path(board, i),
        _ => others
            .iter()
            .map(|&p| messages::pin_path(program, board, p))
            .collect::<Vec<_>>()
            .join(", "),
    }
}
