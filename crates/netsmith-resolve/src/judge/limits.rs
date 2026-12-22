//! Absolute limits (07 4.1.6; 07b 4.1.4): each physical pin's `abs_min` and `abs_max` against
//! the operating point, in the base state and in each case.
//!
//! - A pin's limits are its row's, against the pin its `from` names, and they bound the voltage
//!   of the pin's net from that pin's net. A line put on a pin takes the pin's limits on the
//!   line's net (07b 4.1.4).
//! - The voltage is the operating point's: in the base state its `voltages`, else the DC
//!   analysis asked over the box; in a case the case's, and a pin on a net that is off in the
//!   case is not judged there. A voltage the analysis does not give is not judged.
//! - It fails when the voltage can pass the limit: above the maximum or below the minimum,
//!   the widening recorded when only the outer bound passes it (01 4.1). A ranged limit is
//!   judged at its strict end: the low end of a maximum, the high end of a minimum.
//!
//! Its message awaits the owner's review ([`LIMIT`]): ``.u.vin.pos can reach 6.6V from
//! .u.vin.neg, above its absolute maximum of 6V``.
//!
//! This file belongs to P9.

use netsmith_elaborate::model::{Board, CaseId, InstId, NetId, PinId, PinSource, Slotted};
use netsmith_semantics::ir::{Base, PinFacts, Place, QTy, Step};
use netsmith_semantics::source::At;
use netsmith_semantics::{Program, Severity};

use super::lower;
use crate::Cx;
use crate::messages;
use crate::model::{
    AtomBox, Bounds, CaseResult, DcOracle, DcQ, DcResult, Finding, Graph, Iv, Judged, Origin,
    Outcome, Pins, Widening,
};

/// The rule of a pin whose voltage can pass its absolute limit (awaiting the owner's review).
pub const LIMIT: &str = "07-abs-limit";

/// Judges `board`'s pins' absolute limits against `dc` and `cases`, adding to `judged`. A
/// voltage the base state's `dc` lacks is asked of `oracle` over the picks' box `atoms`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    pins: &Pins,
    atoms: &AtomBox,
    oracle: &mut dyn DcOracle,
    dc: &DcResult,
    cases: &[CaseResult],
    judged: &mut Judged,
) {
    let program = cx.program();
    let sub = lower::full_box(graph, atoms);
    for limit in limits(program, board, pins) {
        let base = voltage(dc, limit.net, limit.from).or_else(|| {
            let b = oracle.bounds(DcQ::Voltage(limit.net, limit.from), &sub);
            known(b)
        });
        if let Some(v) = base {
            judged
                .findings
                .extend(finding(program, board, &limit, v, None, ""));
        }
        for case in cases {
            if case.dc.off_nets.contains(&limit.net) || case.dc.off_nets.contains(&limit.from) {
                continue;
            }
            let Some(v) = voltage(&case.dc, limit.net, limit.from) else {
                continue;
            };
            let name = &board.cases[case.case.index()].name;
            judged.findings.extend(finding(
                program,
                board,
                &limit,
                v,
                Some(case.case),
                &format!("in the case {name}: "),
            ));
        }
    }
}

/// One pin's limits, resolved on the board.
struct Limit {
    /// The pin the message names: the line on the pin, or the pin.
    named: PinId,
    from: NetId,
    from_pin: PinId,
    net: NetId,
    part: InstId,
    min: Option<f64>,
    max: Option<f64>,
    min_at: At,
    max_at: At,
}

/// Every physical pin with an absolute limit, in pin order.
fn limits(program: &Program, board: &Board, pins: &Pins) -> Vec<Limit> {
    let mut out = Vec::new();
    for (i, node) in board.pins.iter().enumerate() {
        let PinSource::Row { table, row, .. } = node.source else {
            continue;
        };
        let pin = PinId::new(i);
        let Some(part) = part_of(board, node.owner) else {
            continue;
        };
        let def = program.def(board.inst(part).def);
        let Some(r) = def.pins.get(table).and_then(|t| t.rows.get(row)) else {
            continue;
        };
        let PinFacts {
            abs_min,
            abs_max,
            from,
            ..
        } = &r.facts;
        if abs_min.is_none() && abs_max.is_none() {
            continue;
        }
        let Some(from_pin) = from.as_ref().and_then(|f| resolve(board, part, f)) else {
            continue;
        };
        // A line put on the pin carries its net (07b 4.1.4).
        let line = pins
            .iter()
            .find(|&(_, &p)| p == pin)
            .map(|(l, _)| board.lines[l.index()].node);
        let named = line.unwrap_or(pin);
        out.push(Limit {
            named,
            from: board.pin(from_pin).net,
            from_pin,
            net: board.pin(named).net,
            part,
            // A ranged limit is judged at its strict end (the owner's decision of
            // 2026-12-22): `abs_max 5.5V..6V` at 5.5V, `abs_min -0.5V..-0.3V` at -0.3V.
            min: abs_min.as_ref().and_then(|r| r.hi.or(r.lo)),
            max: abs_max.as_ref().and_then(|r| r.lo.or(r.hi)),
            min_at: r.abs_min_at.unwrap_or(r.at),
            max_at: r.abs_max_at.unwrap_or(r.at),
        });
    }
    out
}

/// The pin `place` names from the part `part`'s block.
fn resolve(board: &Board, part: InstId, place: &Place) -> Option<PinId> {
    if !matches!(place.base, Base::Block) {
        return None;
    }
    let mut cur = part;
    let mut found = None;
    for step in &place.steps {
        let Step::Member(_, m) = step else {
            return None;
        };
        if found.is_some() {
            return None;
        }
        match board.inst(cur).members.get(m.index())? {
            Slotted::Inst(i) => cur = *i,
            Slotted::Pin(p) => found = Some(*p),
            _ => return None,
        }
    }
    found
}

fn part_of(board: &Board, inst: InstId) -> Option<InstId> {
    let mut i = inst;
    loop {
        if board.inst(i).kind == netsmith_elaborate::model::InstKind::Part {
            return Some(i);
        }
        i = board.inst(i).parent?.0;
    }
}

/// The voltage from `a` to `b` an operating point gives.
fn voltage(dc: &DcResult, a: NetId, b: NetId) -> Option<Bounds> {
    if a == b {
        return Some(Bounds {
            outer: Iv::point(0.0),
            inner: Some(Iv::point(0.0)),
        });
    }
    if let Some(v) = dc.voltages.get(&(a, b)) {
        return known(*v);
    }
    dc.voltages.get(&(b, a)).and_then(|v| {
        known(Bounds {
            outer: -v.outer,
            inner: v.inner.map(|i| -i),
        })
    })
}

/// A voltage the analysis gives: one with a finite end.
fn known(b: Bounds) -> Option<Bounds> {
    (b.outer.lo.is_finite() || b.outer.hi.is_finite()).then_some(b)
}

/// The findings of one pin's limits against the voltage `v`.
fn finding(
    program: &Program,
    board: &Board,
    limit: &Limit,
    v: Bounds,
    case: Option<CaseId>,
    prefix: &str,
) -> Vec<Finding> {
    let volt = QTy {
        dim: netsmith_semantics::units::Dim::VOLT,
        temp: netsmith_semantics::units::TempKind::None,
    };
    let point = |x: f64| messages::range(Iv::point(x), volt);
    let pin = messages::pin_path(program, board, limit.named);
    let from = messages::pin_path(program, board, limit.from_pin);
    let mut out = Vec::new();
    let mut push = |widened: Option<Widening>, text: String, at: At| {
        out.push(Finding {
            origin: Origin::Tool(LIMIT),
            case,
            severity: Severity::Error,
            outcome: Outcome::Fails,
            message: format!("{prefix}{text}"),
            values: vec![(
                format!("voltage({pin}, {from})"),
                messages::range(v.outer, volt),
            )],
            widened,
            at,
            inst: board.inst(limit.part).path.clone(),
        });
    };
    if let Some(max) = limit.max
        && v.outer.hi > max
    {
        let widened = match v.inner {
            Some(i) if i.hi <= max => Some(Widening {
                outer: v.outer,
                inner: i,
            }),
            None => Some(Widening {
                outer: v.outer,
                inner: v.outer,
            }),
            _ => None,
        };
        push(
            widened,
            format!(
                "{pin} can reach {} from {from}, above its absolute maximum of {}",
                point(v.outer.hi),
                point(max)
            ),
            limit.max_at,
        );
    }
    if let Some(min) = limit.min
        && min > v.outer.lo
    {
        let widened = match v.inner {
            Some(i) if min <= i.lo => Some(Widening {
                outer: v.outer,
                inner: i,
            }),
            None => Some(Widening {
                outer: v.outer,
                inner: v.outer,
            }),
            _ => None,
        };
        push(
            widened,
            format!(
                "{pin} can fall to {} from {from}, below its absolute minimum of {}",
                point(v.outer.lo),
                point(min)
            ),
            limit.min_at,
        );
    }
    out
}
