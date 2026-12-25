//! Definitions (design 2.1, steps 2 and 3): each quantity takes one definition (an equation,
//! a DC output or a row cell) by a matching that keeps the dependencies acyclic where it can
//! (Tarjan's strongly connected components, then a block-lower-triangular order); the other
//! definitions become agreement checks; narrowings and defaults of a defined quantity become
//! requirements; and a circle with no narrowing is named (04 4.5.3).
//!
//! - **The candidates** of a quantity, in the order of preference: what the board's
//!   structure fixes (a pin's `.net`, a placed line's `.pin`); a cell of an order's row (a
//!   row is a real part: it works out its columns, open question 2); each equation `==` whose
//!   right side is not bare, in `RelId` order; the equations in arms the solver decides, as
//!   one (each where its guard holds, not given elsewhere); a port's sum of the part pins on its net; and
//!   the DC analysis (a physical pin's `.current` when an element or a mate names the pin, an
//!   element's `current:` or `drop:`, a `voltage(a, b)` an alias names on a pair nothing
//!   holds). A default on a mated contact's `.current` gives way to the mate (06 4.7.3).
//! - **A physical pin that pins of no row are joined to** in its part (an IC's GND pin, the
//!   `.neg` of two rails) takes the DC analysis's current first: it carries all of their
//!   currents, and each one's equation is its share (`nodes.rs`).
//! - **A quantity with none** is stated: its narrowings intersected and its default in force
//!   are an atom, a narrowing whose ends read members is that range (04 4.1.4), and the arms
//!   the solver decides choose among them (11 4.1.4). A narrowing or a default on a slot an
//!   alias works out is a requirement still (04 4.1.3). A physical pin's `.current` that
//!   nothing states and no element names is left to the DC analysis (an `input` draws
//!   nothing, open question 4b).
//! - **The matching:** passes over the quantities in id order give each the first candidate
//!   whose reads are all settled, until none moves; what is left reads itself through a
//!   circle. Tarjan's algorithm over the rest, each with its first candidate, gives its blocks
//!   in dependency order: a block of one settles once what it reads has, a block of more (or
//!   of one that reads itself) is a circle. A circle with a narrowing on one of its members
//!   is solved as intervals from it (design 2.6, `nodes.rs`); one with none is named.
//! - **What DC reads:** a quantity of the DC analysis reads every value of its galvanic
//!   network (elements' operands but their outputs, the held values, the currents stated for
//!   pins no element names, not one an equation works out) and, through each regulator whose input is on it, the network of
//!   the regulator's output; a regulator's output with a catch diode (07 4.2.10) reads what its
//!   input's network reads. The networks are cut at the held pairs' negative nets, which
//!   every island shares (design 3.6).
//!
//! This file belongs to P2.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::system::System;
use netsmith_elaborate::model::{
    Board, ClassId, DcId, IExpr, IPiece, InstId, InstKind, NetId, OrderId, PinId, PinSource, RelId,
    SlotId, Yields,
};
use netsmith_semantics::Diagnostic;
use netsmith_semantics::ir::{DcElement, RelOp, Value};

use super::alias::{AliasGroup, Aliases};
use crate::Cx;
use crate::model::quantity::Req;
use crate::model::{DcQ, Pins};

/// The rule of a circle of equations with no narrowing (04 4.5.3).
pub(crate) const CIRCLE: &str = "04-circle";

/// What may define a quantity (design 2.1, step 2).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cand {
    /// The structure of the board fixes this slot's value: a pin's `.net`, a line's `.pin`.
    Fixed(SlotId),
    /// The cell of an order's row in a column.
    Cell {
        order: OrderId,
        column: usize,
    },
    Equation(RelId),
    /// The equations of the quantity in arms the solver decides, each where its guard holds
    /// (11 4.1.4), in `RelId` order: not given (or unknown) where none does.
    Guarded(Vec<RelId>),
    /// A port's `.current`, the sum over the part pins on its net.
    PortSum(PinId),
    Dc(DcQ),
}

/// How a quantity gets its value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Plan {
    /// By its candidate `cands[i]`.
    Def(usize),
    /// A member of the circle `circle`, by its candidate `cands[cand]` (its stated value
    /// for `None`): solved as an interval from its narrowings.
    Circle { circle: usize, cand: Option<usize> },
    /// By its narrowings and its default (`QPlan::stated`).
    Stated,
    /// An `optional` member nothing states.
    Absent,
    /// Nothing gives it a value: a member nothing states, or a circle with no narrowing.
    Unknown,
}

/// One quantity's candidates, how it is defined, and what it requires.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QPlan {
    pub cands: Vec<Cand>,
    pub plan: Plan,
    /// The narrowings and the default that state its value, when it has no candidate: on
    /// the slots no alias works out.
    pub stated: Vec<RelId>,
    /// The narrowings and the default it must meet.
    pub requirements: Vec<Req>,
}

/// Each quantity's definition, its requirements and agreements, and the circles.
#[derive(Debug, Clone, Default)]
pub(crate) struct Causal {
    /// By quantity, as `Aliases::groups`.
    pub quantities: Vec<QPlan>,
    /// The quantities in the order they settle: each after what its value reads.
    pub order: Vec<usize>,
    /// The circles, each its quantities in id order, and whether a narrowing starts it.
    pub circles: Vec<(Vec<usize>, bool)>,
    /// The nets a system's join of ports links (not a mate, whose contacts are part pins): a
    /// board's pin on one gives the current of the link, which the DC analysis has as a
    /// branch of its own and not as the sum of the part pins.
    pub linked_nets: BTreeSet<NetId>,
}

/// What a candidate reads: quantities, and DC networks.
#[derive(Debug, Clone, Default)]
struct Deps {
    qs: Vec<usize>,
    comps: Vec<usize>,
}

/// The definitions of `board`'s quantities. Reports the circles with no narrowing.
pub(crate) fn define(
    cx: &mut Cx<'_>,
    board: &Board,
    system: Option<&System>,
    pins: &Pins,
    aliases: &Aliases,
) -> Causal {
    let nq = aliases.groups.len();
    let group_of_slot = |s: SlotId| aliases.of_class[board.slot(s).class.index()];

    // The candidates. A mate's link names its contacts' part pins, as an element does.
    let mut cands: Vec<BTreeSet<Cand>> = vec![BTreeSet::new(); nq];
    let mated: Vec<(PinId, PinId)> = crate::dc::netlist::mated(board, system)
        .into_iter()
        .flatten()
        .collect();
    let mut element_pins = element_pins(board);
    element_pins.extend(mated.iter().flat_map(|&(l, r)| [l, r]));
    // A mated contact's `.current` is the current through it: a default on it (a header's
    // `?= 0A`, what its wires carry when it has none) gives way, as to a narrowing (04 4.1.1).
    let mated_classes: BTreeSet<ClassId> = mated
        .iter()
        .flat_map(|&(l, r)| [l, r])
        .map(|p| board.slot(board.pin(p).current).class)
        .collect();
    for &p in &element_pins {
        cands[group_of_slot(board.pin(p).current)].insert(Cand::Dc(DcQ::PinCurrent(p)));
    }
    for (i, dc) in board.dc.iter().enumerate() {
        for (name, q) in [
            ("current", DcQ::Current(DcId::new(i))),
            ("drop", DcQ::Drop(DcId::new(i))),
        ] {
            if let Some(netsmith_elaborate::model::Operand::Value(s)) = dc.operands.get(name) {
                cands[group_of_slot(*s)].insert(Cand::Dc(q));
            }
        }
    }
    for (pair, &g) in &aliases.of_voltage {
        if !aliases.held.contains_key(pair) {
            cands[g].insert(Cand::Dc(DcQ::Voltage(pair.0, pair.1)));
        }
    }
    let mut guarded: BTreeMap<usize, Vec<RelId>> = BTreeMap::new();
    for (i, r) in board.relations.iter().enumerate() {
        let rel = RelId::new(i);
        if r.op != RelOp::Equate || r.case.is_some() || aliases.rels.contains(&rel) {
            continue;
        }
        if let IExpr::Slot(s) = r.left {
            if r.guard.is_some() {
                guarded.entry(group_of_slot(s)).or_default().push(rel);
            } else {
                cands[group_of_slot(s)].insert(Cand::Equation(rel));
            }
        }
    }
    for (g, rels) in guarded {
        cands[g].insert(Cand::Guarded(rels));
    }
    for (o, order) in board.orders.iter().enumerate() {
        for columns in &order.columns {
            for (j, s) in columns.iter().enumerate() {
                if let Some(s) = s {
                    cands[group_of_slot(*s)].insert(Cand::Cell {
                        order: OrderId::new(o),
                        column: j,
                    });
                }
            }
        }
    }
    let owners = PortOwners::new(board);
    for (i, pin) in board.pins.iter().enumerate() {
        // An area's copper is a sum of no pins: it carries no current (12 4.2 rule 6).
        if matches!(pin.source, PinSource::Port | PinSource::Area)
            && owners.owner(board, pin.owner).is_some()
        {
            cands[group_of_slot(pin.current)].insert(Cand::PortSum(PinId::new(i)));
        }
        cands[group_of_slot(pin.net_name)].insert(Cand::Fixed(pin.net_name));
    }
    for line in pins.keys() {
        let slot = board.lines[line.index()].pin_slot;
        cands[group_of_slot(slot)].insert(Cand::Fixed(slot));
    }

    // What states each quantity, and what it requires.
    let net_names: BTreeSet<SlotId> = board.pins.iter().map(|p| p.net_name).collect();
    let mut plans: Vec<QPlan> = Vec::with_capacity(nq);
    for (g, group) in aliases.groups.iter().enumerate() {
        let cands: Vec<Cand> = cands[g].iter().cloned().collect();
        let cell = cands.iter().find_map(|c| match c {
            Cand::Cell { order, .. } => Some(*order),
            _ => None,
        });
        let fixed = cands.iter().any(|c| matches!(c, Cand::Fixed(_)));
        let mut stated = Vec::new();
        let mut requirements = Vec::new();
        for &c in &group.classes {
            let class = board.class(c);
            if fixed && class.slots.iter().any(|s| net_names.contains(s)) {
                // A net's name is the nets' (05 4.5), not a value to judge.
                continue;
            }
            let mut rels: Vec<RelId> = class.narrowings.clone();
            if let Some(d) = class.default {
                let r = &board.relations[d.index()];
                let in_force =
                    !matches!(r.default, Some(Yields::GaveWay)) && !mated_classes.contains(&c);
                // A cell stands in for its column's default where it is not empty
                // (elaborate Q10): the default is no requirement on the cell.
                let cell_fallback = cell.is_some() && class.from_order == cell;
                if in_force && !cell_fallback {
                    rels.push(d);
                }
            }
            let required = !cands.is_empty() || aliases.worked_classes.contains(&c);
            for rel in rels {
                if required {
                    if let IExpr::Slot(slot) = board.relations[rel.index()].left {
                        requirements.push(Req { rel, slot });
                    }
                } else {
                    stated.push(rel);
                }
            }
        }
        stated.sort();
        requirements.sort_by_key(|r| r.rel);
        plans.push(QPlan {
            cands,
            plan: Plan::Unknown,
            stated,
            requirements,
        });
    }
    // A physical pin's current that nothing states: the DC analysis's (open question 4b).
    for (g, plan) in plans.iter_mut().enumerate() {
        if !plan.cands.is_empty() || !plan.stated.is_empty() {
            continue;
        }
        let physical = aliases.groups[g].classes.iter().find_map(|&c| {
            board.class(c).slots.iter().find_map(|&s| {
                let slot = board.slot(s);
                let pin = slot.pin?;
                (board.pin(pin).current == s
                    && matches!(board.pin(pin).source, PinSource::Row { .. }))
                .then_some(pin)
            })
        });
        if let Some(pin) = physical {
            plan.cands.push(Cand::Dc(DcQ::PinCurrent(pin)));
        }
    }

    // A physical pin that pins of no row are joined to inside its part (a GND pin that two
    // rails' `.neg` share) carries all of their currents: its `.current` is the DC
    // analysis's, and each rail's equation is its share (`nodes.rs` holds their sum to it).
    for p in shared_physical(board).into_keys() {
        let plan = &mut plans[group_of_slot(board.pin(p).current)];
        let dc = Cand::Dc(DcQ::PinCurrent(p));
        if let Some(i) = plan.cands.iter().position(|c| *c == dc) {
            let c = plan.cands.remove(i);
            plan.cands.insert(0, c);
        }
    }

    // What each option reads.
    let dc = Networks::new(board, pins, aliases, &plans, &element_pins);
    let mut work = 0u64;
    let options: Vec<Vec<Deps>> = plans
        .iter()
        .map(|plan| {
            if plan.cands.is_empty() {
                let mut deps = Deps::default();
                for &rel in &plan.stated {
                    let r = &board.relations[rel.index()];
                    reads(board, aliases, &dc, &r.right, &mut deps, &mut work);
                    if let Some(guard) = &r.guard {
                        reads(board, aliases, &dc, guard, &mut deps, &mut work);
                    }
                }
                vec![deps]
            } else {
                plan.cands
                    .iter()
                    .map(|c| cand_deps(board, aliases, &dc, &owners, c, &mut work))
                    .collect()
            }
        })
        .collect();

    // The passes.
    let mut settled = vec![false; nq];
    let mut order = Vec::with_capacity(nq);
    let mut comp_ready = vec![false; dc.reads.len()];
    let ready = |deps: &Deps,
                 g: usize,
                 settled: &[bool],
                 comp_ready: &mut [bool],
                 work: &mut u64|
     -> bool {
        for &q in &deps.qs {
            *work += 1;
            if q == g || !settled[q] {
                return false;
            }
        }
        for &c in &deps.comps {
            if comp_ready[c] {
                continue;
            }
            for &q in &dc.reads[c] {
                *work += 1;
                if q == g || !settled[q] {
                    return false;
                }
            }
            comp_ready[c] = true;
        }
        // A network that reads `g` is not ready for `g`, even once marked ready.
        !deps
            .comps
            .iter()
            .any(|&c| dc.reads[c].binary_search(&g).is_ok())
    };
    loop {
        let mut moved = false;
        for g in 0..nq {
            if settled[g] {
                continue;
            }
            let plan = &plans[g];
            let choice = if plan.cands.is_empty() {
                ready(&options[g][0], g, &settled, &mut comp_ready, &mut work).then_some(None)
            } else {
                (0..plan.cands.len())
                    .find(|&i| ready(&options[g][i], g, &settled, &mut comp_ready, &mut work))
                    .map(Some)
            };
            if let Some(choice) = choice {
                plans[g].plan = settle_plan(board, &aliases.groups[g], &plans[g], choice);
                settled[g] = true;
                order.push(g);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    // What is left reads itself through a circle: Tarjan over the first options.
    let left: Vec<usize> = (0..nq).filter(|&g| !settled[g]).collect();
    let mut circles = Vec::new();
    if !left.is_empty() {
        let edges = |g: usize| -> Vec<usize> {
            let deps = &options[g][0];
            let mut out: BTreeSet<usize> = deps.qs.iter().copied().collect();
            for &c in &deps.comps {
                out.extend(dc.reads[c].iter().copied());
            }
            out.into_iter().filter(|&q| !settled[q]).collect()
        };
        let adjacency: BTreeMap<usize, Vec<usize>> = left.iter().map(|&g| (g, edges(g))).collect();
        for block in tarjan(&left, &adjacency) {
            work += block.len() as u64;
            let cyclic = block.len() > 1 || adjacency[&block[0]].contains(&block[0]);
            if !cyclic {
                let g = block[0];
                let plan = &plans[g];
                let choice = if plan.cands.is_empty() {
                    None
                } else {
                    let i = (0..plan.cands.len())
                        .find(|&i| ready(&options[g][i], g, &settled, &mut comp_ready, &mut work))
                        .unwrap_or(0);
                    Some(i)
                };
                plans[g].plan = settle_plan(board, &aliases.groups[g], &plans[g], choice);
                settled[g] = true;
                order.push(g);
                continue;
            }
            let mut members = block.clone();
            members.sort();
            let started = members
                .iter()
                .any(|&g| start(board, &aliases.groups[g]).is_some());
            let k = circles.len();
            for &g in &members {
                plans[g].plan = if started {
                    Plan::Circle {
                        circle: k,
                        cand: (!plans[g].cands.is_empty()).then_some(0),
                    }
                } else {
                    Plan::Unknown
                };
                settled[g] = true;
                order.push(g);
            }
            if !started {
                report_circle(cx, board, aliases, &plans, &members);
            }
            circles.push((members, started));
        }
    }
    cx.work.work += work;
    let linked_nets = match system {
        Some(system) => system
            .links
            .iter()
            .zip(crate::dc::netlist::mated(board, Some(system)))
            .filter(|(_, contacts)| contacts.is_none())
            .flat_map(|(l, _)| [board.pin(l.left).net, board.pin(l.right).net])
            .collect(),
        None => BTreeSet::new(),
    };
    Causal {
        quantities: plans,
        order,
        circles,
        linked_nets,
    }
}

/// The plan of a quantity that settles by `choice` (its candidate, or `None` for its stated
/// value).
fn settle_plan(board: &Board, group: &AliasGroup, plan: &QPlan, choice: Option<usize>) -> Plan {
    match choice {
        Some(i) => Plan::Def(i),
        None if !plan.stated.is_empty() => Plan::Stated,
        None => {
            let slots = || group.classes.iter().flat_map(|&c| &board.class(c).slots);
            let optional = slots().next().is_some() && slots().all(|&s| board.slot(s).optional);
            if optional {
                Plan::Absent
            } else {
                Plan::Unknown
            }
        }
    }
}

/// The interval a circle's member starts from: its constant narrowings, intersected.
pub(crate) fn start(board: &Board, group: &AliasGroup) -> Option<(f64, f64)> {
    let mut out: Option<(f64, f64)> = None;
    for &c in &group.classes {
        if let Some(Value::Range(r)) = &board.class(c).narrowed {
            let (lo, hi) = (
                r.lo.unwrap_or(f64::NEG_INFINITY),
                r.hi.unwrap_or(f64::INFINITY),
            );
            out = Some(match out {
                None => (lo, hi),
                Some((a, b)) => (a.max(lo), b.min(hi)),
            });
        }
    }
    out
}

/// Reports a circle with no narrowing (04 4.5.3): ``these equations wait on each other:
/// `.a` (line 3) and `.b` (line 4); state one of them with &=`` (wording awaits review).
fn report_circle(
    cx: &mut Cx<'_>,
    board: &Board,
    aliases: &Aliases,
    plans: &[QPlan],
    members: &[usize],
) {
    let Some((first, list)) = circle_list(cx, board, aliases, plans, members) else {
        return;
    };
    let message = format!("these equations wait on each other: {list}; state one of them with &=");
    cx.report(Diagnostic::error(CIRCLE, first, message));
}

/// The members of a circle as its messages name them, `` `.a` (line 3) and `.b` (line 4) ``,
/// and the place of the first equation.
pub(crate) fn circle_list(
    cx: &Cx<'_>,
    board: &Board,
    aliases: &Aliases,
    plans: &[QPlan],
    members: &[usize],
) -> Option<(netsmith_semantics::source::At, String)> {
    let program = cx.program();
    let sources = cx.sources();
    let mut named: Vec<(String, Option<netsmith_semantics::source::At>)> = Vec::new();
    for &g in members {
        let rel = plans[g].cands.iter().find_map(|c| match c {
            Cand::Equation(r) => Some(*r),
            _ => None,
        });
        let slot = match rel.map(|r| &board.relations[r.index()].left) {
            Some(IExpr::Slot(s)) => Some(*s),
            _ => aliases.groups[g]
                .classes
                .first()
                .and_then(|&c| board.class(c).slots.first().copied()),
        };
        let Some(slot) = slot else { continue };
        let path = crate::messages::slot_path(program, board, slot);
        named.push((path, rel.map(|r| board.relations[r.index()].written.at)));
    }
    let first = named.iter().find_map(|(_, at)| *at)?;
    let parts: Vec<String> = named
        .iter()
        .map(|(path, at)| match at {
            Some(at) => format!("`{path}` {}", crate::messages::line(sources, first, *at)),
            None => format!("`{path}`"),
        })
        .collect();
    let list = match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.join(""),
    };
    Some((first, list))
}

/// Tarjan's strongly connected components of `nodes` by `adjacency`, iteratively, in
/// dependency order (a block after every block it reads).
fn tarjan(nodes: &[usize], adjacency: &BTreeMap<usize, Vec<usize>>) -> Vec<Vec<usize>> {
    let mut index: BTreeMap<usize, usize> = BTreeMap::new();
    let mut low: BTreeMap<usize, usize> = BTreeMap::new();
    let mut on_stack: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    let mut next = 0usize;
    for &root in nodes {
        if index.contains_key(&root) {
            continue;
        }
        // (node, the next edge to look at)
        let mut call: Vec<(usize, usize)> = vec![(root, 0)];
        index.insert(root, next);
        low.insert(root, next);
        next += 1;
        stack.push(root);
        on_stack.insert(root);
        while let Some(&mut (v, ref mut i)) = call.last_mut() {
            let edges = &adjacency[&v];
            if *i < edges.len() {
                let w = edges[*i];
                *i += 1;
                if let std::collections::btree_map::Entry::Vacant(e) = index.entry(w) {
                    e.insert(next);
                    low.insert(w, next);
                    next += 1;
                    stack.push(w);
                    on_stack.insert(w);
                    call.push((w, 0));
                } else if on_stack.contains(&w) {
                    let lw = index[&w].min(low[&v]);
                    low.insert(v, lw);
                }
                continue;
            }
            call.pop();
            if let Some(&(u, _)) = call.last() {
                let lu = low[&u].min(low[&v]);
                low.insert(u, lu);
            }
            if low[&v] == index[&v] {
                let mut block = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack.remove(&w);
                    block.push(w);
                    if w == v {
                        break;
                    }
                }
                out.push(block);
            }
        }
    }
    out
}

/// The pins an element names (its `Pin` and `Rail` operands).
fn element_pins(board: &Board) -> BTreeSet<PinId> {
    let mut out = BTreeSet::new();
    for dc in &board.dc {
        for operand in dc.operands.values() {
            match operand {
                netsmith_elaborate::model::Operand::Pin(p) => {
                    out.insert(*p);
                }
                netsmith_elaborate::model::Operand::Rail { pos, neg } => {
                    out.insert(*pos);
                    out.insert(*neg);
                }
                _ => {}
            }
        }
    }
    out
}

/// What a candidate reads.
fn cand_deps(
    board: &Board,
    aliases: &Aliases,
    dc: &Networks,
    owners: &PortOwners,
    cand: &Cand,
    work: &mut u64,
) -> Deps {
    let mut deps = Deps::default();
    match cand {
        Cand::Fixed(_) | Cand::Cell { .. } => {}
        Cand::Equation(r) => reads(
            board,
            aliases,
            dc,
            &board.relations[r.index()].right,
            &mut deps,
            work,
        ),
        Cand::Guarded(rels) => {
            for r in rels {
                let r = &board.relations[r.index()];
                reads(board, aliases, dc, &r.right, &mut deps, work);
                if let Some(g) = &r.guard {
                    reads(board, aliases, dc, g, &mut deps, work);
                }
            }
        }
        Cand::PortSum(pin) => {
            for (p, _) in port_terms(board, owners, *pin) {
                *work += 1;
                deps.qs
                    .push(aliases.of_class[board.slot(board.pin(p).current).class.index()]);
            }
        }
        Cand::Dc(q) => deps.comps = dc.of_question(board, *q),
    }
    deps.qs.sort();
    deps.qs.dedup();
    deps.comps.sort();
    deps.comps.dedup();
    deps
}

/// The quantities and DC networks `e` reads.
fn reads(
    board: &Board,
    aliases: &Aliases,
    dc: &Networks,
    e: &IExpr,
    deps: &mut Deps,
    work: &mut u64,
) {
    *work += 1;
    let mut go = |e: &IExpr, deps: &mut Deps| reads(board, aliases, dc, e, deps, work);
    match e {
        IExpr::Slot(s) => deps.qs.push(aliases.of_class[board.slot(*s).class.index()]),
        IExpr::Voltage(a, b) => match aliases
            .of_voltage
            .get(&(*a, *b))
            .or_else(|| aliases.of_voltage.get(&(*b, *a)))
        {
            Some(&g) => deps.qs.push(g),
            None => deps
                .comps
                .extend(dc.of_question(board, DcQ::Voltage(*a, *b))),
        },
        IExpr::Neg(a) | IExpr::Not(a) | IExpr::Given(a) | IExpr::TimeAt(_, a) => go(a, deps),
        IExpr::Bin(_, a, b)
        | IExpr::Tolerance(a, b)
        | IExpr::Else(a, b)
        | IExpr::CurveRead(a, b) => {
            go(a, deps);
            go(b, deps);
        }
        IExpr::Range(a, b) => {
            for x in [a, b].into_iter().flatten() {
                go(x, deps);
            }
        }
        IExpr::Math(_, args) => {
            for a in args {
                go(a, deps);
            }
        }
        IExpr::Curve(_, points) => {
            for (x, y) in points {
                go(x, deps);
                go(y, deps);
            }
        }
        IExpr::If(c, a, b) => {
            go(c, deps);
            go(a, deps);
            go(b, deps);
        }
        IExpr::Match(on, arms) => {
            go(on, deps);
            for (_, a) in arms {
                go(a, deps);
            }
        }
        IExpr::Agg { terms, tail, .. } => {
            for t in terms {
                go(t, deps);
            }
            if let Some((_, t)) = tail {
                go(t, deps);
            }
        }
        IExpr::Template(pieces) => {
            for p in pieces {
                if let IPiece::Expr(e) = p {
                    go(e, deps);
                }
            }
        }
        IExpr::Const(_)
        | IExpr::Count(_)
        | IExpr::Absent
        | IExpr::Pin(_)
        | IExpr::UpAt(_)
        | IExpr::LineOn { .. }
        | IExpr::Pending(_)
        | IExpr::Unknown => {}
    }
}

/// The instance whose port sums a port pin's current: the nearest module or board above
/// the pin's owner, through interfaces. `None` inside a part or a taker.
pub(crate) struct PortOwners;

impl PortOwners {
    fn new(_board: &Board) -> PortOwners {
        PortOwners
    }

    pub(crate) fn owner(&self, board: &Board, inst: InstId) -> Option<InstId> {
        let mut cur = inst;
        loop {
            let i = board.inst(cur);
            match i.kind {
                InstKind::Module | InstKind::Board => return Some(cur),
                InstKind::Interface => cur = i.parent?.0,
                _ => return None,
            }
        }
    }
}

/// Whether `inst` is `owner` or inside it.
fn inside(board: &Board, mut inst: InstId, owner: InstId) -> bool {
    loop {
        if inst == owner {
            return true;
        }
        match board.inst(inst).parent {
            Some((p, _)) => inst = p,
            None => return false,
        }
    }
}

/// The part pins a port's current sums, each with how many it stands for as the port sees
/// it: the physical pins on the port's net inside its owner, every one on the net for a
/// board's own bundle (design 3.1), and none for an area's copper (12 4.2 rule 6). `pub(crate)` for the nodes.
pub(crate) fn port_terms(
    board: &Board,
    owners: &PortOwners,
    port: PinId,
) -> Vec<(PinId, netsmith_elaborate::model::Mult)> {
    let pin = board.pin(port);
    if pin.source == PinSource::Area {
        return Vec::new();
    }
    let Some(owner) = owners.owner(board, pin.owner) else {
        return Vec::new();
    };
    let whole = owner == InstId::BOARD || board.inst(owner).kind == InstKind::Board;
    board
        .net(pin.net)
        .pins
        .iter()
        .copied()
        .filter(|&p| {
            let q = board.pin(p);
            matches!(q.source, PinSource::Row { .. }) && (whole || inside(board, q.owner, owner))
        })
        .map(|p| (p, board.pin(p).mult.within(&pin.mult)))
        .collect()
}

/// The physical pins that a pin of no row is joined to inside their part (07 4.1.4), each
/// with those pins: a GND pin that the `.neg` of two rails share. `pub(crate)` for the nodes.
pub(crate) fn shared_physical(board: &Board) -> BTreeMap<PinId, Vec<PinId>> {
    let mut out: BTreeMap<PinId, Vec<PinId>> = BTreeMap::new();
    for (i, pin) in board.pins.iter().enumerate() {
        if matches!(pin.source, PinSource::Alias(_)) {
            let p = PinId::new(i);
            let phys = crate::dc::netlist::physical(board, p);
            if phys != p && matches!(board.pin(phys).source, PinSource::Row { .. }) {
                out.entry(phys).or_default().push(p);
            }
        }
    }
    out
}

/// Whether a port is a board's own: its sum is negated (12 2.2's sign).
pub(crate) fn board_port(board: &Board, owners: &PortOwners, port: PinId) -> bool {
    owners
        .owner(board, board.pin(port).owner)
        .is_some_and(|o| board.inst(o).kind == InstKind::Board)
}

/// The galvanic networks of the DC analysis, for what a DC quantity reads.
pub(crate) struct Networks {
    /// Each net's network, `None` for a held pair's negative net (shared by every island).
    comp_of_net: Vec<Option<usize>>,
    /// The networks a shared net touches.
    touching: BTreeMap<NetId, BTreeSet<usize>>,
    /// The quantities each network reads, with those of the networks it feeds through a
    /// regulator: sorted.
    pub reads: Vec<Vec<usize>>,
}

impl Networks {
    fn new(
        board: &Board,
        pins: &Pins,
        aliases: &Aliases,
        plans: &[QPlan],
        element_pins: &BTreeSet<PinId>,
    ) -> Networks {
        use netsmith_elaborate::model::Operand;
        let n = board.nets.len();
        let cut: BTreeSet<NetId> = aliases.held.keys().map(|&(_, neg)| neg).collect();
        let net = |p: PinId| board.pin(p).net;
        let pos_of = |o: Option<&Operand>| match o {
            Some(Operand::Pin(p)) | Some(Operand::Rail { pos: p, .. }) => Some(net(*p)),
            _ => None,
        };
        // The branches.
        let mut branches: Vec<(NetId, NetId)> = Vec::new();
        for dc in &board.dc {
            let get = |k: &str| pos_of(dc.operands.get(k));
            let pair = match dc.element {
                DcElement::Resistor => (get("from"), get("to")),
                DcElement::Diode => (get("anode"), get("cathode")),
                DcElement::Nmos | DcElement::Pmos => (get("drain"), get("source")),
                DcElement::LoadSwitch => (get("input"), get("output")),
                _ => continue,
            };
            if let (Some(a), Some(b)) = pair {
                branches.push((a, b));
            }
        }
        for (line, pin) in pins {
            branches.push((net(board.lines[line.index()].node), net(*pin)));
        }
        let mut uf: Vec<usize> = (0..n).collect();
        fn find(uf: &mut [usize], x: usize) -> usize {
            let mut r = x;
            while uf[r] != r {
                r = uf[r];
            }
            let mut c = x;
            while uf[c] != r {
                let next = uf[c];
                uf[c] = r;
                c = next;
            }
            r
        }
        for &(a, b) in &branches {
            if cut.contains(&a) || cut.contains(&b) {
                continue;
            }
            let (ra, rb) = (find(&mut uf, a.index()), find(&mut uf, b.index()));
            if ra != rb {
                uf[ra.max(rb)] = ra.min(rb);
            }
        }
        let mut comp_of_root: BTreeMap<usize, usize> = BTreeMap::new();
        let mut comp_of_net = vec![None; n];
        for (i, slot) in comp_of_net.iter_mut().enumerate() {
            if cut.contains(&NetId::new(i)) {
                continue;
            }
            let r = find(&mut uf, i);
            let next = comp_of_root.len();
            *slot = Some(*comp_of_root.entry(r).or_insert(next));
        }
        let nc = comp_of_root.len();
        let mut touching: BTreeMap<NetId, BTreeSet<usize>> = BTreeMap::new();
        let mut touch = |a: NetId, b: NetId, comp_of_net: &[Option<usize>]| {
            if let (true, Some(c)) = (cut.contains(&a), comp_of_net[b.index()]) {
                touching.entry(a).or_default().insert(c);
            }
            if let (true, Some(c)) = (cut.contains(&b), comp_of_net[a.index()]) {
                touching.entry(b).or_default().insert(c);
            }
        };
        for &(a, b) in &branches {
            touch(a, b, &comp_of_net);
        }
        for &(pos, neg) in aliases.held.keys() {
            touch(pos, neg, &comp_of_net);
        }
        let mut networks = Networks {
            comp_of_net,
            touching,
            reads: vec![Vec::new(); nc],
        };

        // What each network reads, and the networks it feeds.
        let group_of_slot = |s: SlotId| aliases.of_class[board.slot(s).class.index()];
        let mut reads: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nc];
        let mut feeds: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nc];
        for dc in &board.dc {
            let mut nets: Vec<NetId> = Vec::new();
            for operand in dc.operands.values() {
                match operand {
                    Operand::Pin(p) => nets.push(net(*p)),
                    Operand::Rail { pos, neg } => nets.extend([net(*pos), net(*neg)]),
                    _ => {}
                }
            }
            let regulator = matches!(
                dc.element,
                DcElement::LinearRegulator | DcElement::SwitchingRegulator
            );
            let input = if regulator {
                pos_of(dc.operands.get("input"))
            } else {
                None
            };
            let at: Vec<usize> = match input {
                Some(i) => networks.of_net(i),
                None => nets.iter().flat_map(|&x| networks.of_net(x)).collect(),
            };
            for (name, operand) in &dc.operands {
                if let (Operand::Value(s), false) = (operand, matches!(*name, "current" | "drop")) {
                    for &c in &at {
                        reads[c].insert(group_of_slot(*s));
                    }
                }
            }
            if let (Some(i), Some(o)) = (input, pos_of(dc.operands.get("output"))) {
                for a in networks.of_net(i) {
                    feeds[a].extend(networks.of_net(o));
                }
            }
        }
        // A catch diode's share reads its regulator's input voltage (07 4.2.10): the output's
        // network reads what the input's does.
        for (_, r) in crate::dc::netlist::catch_diodes(board) {
            let dc = &board.dc[r.index()];
            if let (Some(i), Some(o)) = (
                pos_of(dc.operands.get("input")),
                pos_of(dc.operands.get("output")),
            ) {
                for b in networks.of_net(o) {
                    feeds[b].extend(networks.of_net(i));
                }
            }
        }
        for pair in aliases.held.keys() {
            if let Some(&g) = aliases.of_voltage.get(pair) {
                for c in networks.of_net(pair.0) {
                    reads[c].insert(g);
                }
            }
        }
        // The currents stated for pins no element names.
        for (i, pin) in board.pins.iter().enumerate() {
            if !matches!(pin.source, PinSource::Row { .. }) || element_pins.contains(&PinId::new(i))
            {
                continue;
            }
            // Only a stated current: one an equation works out reads what it reads, and one
            // the DC analysis answers (nothing states it) is no input to it.
            let g = group_of_slot(pin.current);
            if !plans[g].cands.is_empty() {
                continue;
            }
            for c in networks.of_net(pin.net) {
                reads[c].insert(g);
            }
        }
        // Each network with what the networks it feeds read.
        for (c, out) in networks.reads.iter_mut().enumerate() {
            let mut seen = BTreeSet::from([c]);
            let mut todo = vec![c];
            let mut all = BTreeSet::new();
            while let Some(x) = todo.pop() {
                all.extend(reads[x].iter().copied());
                for &y in &feeds[x] {
                    if seen.insert(y) {
                        todo.push(y);
                    }
                }
            }
            *out = all.into_iter().collect();
        }
        networks
    }

    /// The networks a net is in: its own, or for a shared net every one it touches.
    fn of_net(&self, net: NetId) -> Vec<usize> {
        match self.comp_of_net[net.index()] {
            Some(c) => vec![c],
            None => self
                .touching
                .get(&net)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default(),
        }
    }

    /// The networks a DC quantity reads.
    fn of_question(&self, board: &Board, q: DcQ) -> Vec<usize> {
        let mut out = match q {
            DcQ::Voltage(a, b) => {
                let mut v = self.of_net(a);
                v.extend(self.of_net(b));
                v
            }
            DcQ::PinCurrent(p) => self.of_net(board.pin(p).net),
            DcQ::Current(d) | DcQ::Drop(d) => {
                let dc = &board.dc[d.index()];
                let mut v = Vec::new();
                for operand in dc.operands.values() {
                    if let netsmith_elaborate::model::Operand::Pin(p) = operand {
                        v.extend(self.of_net(board.pin(*p).net));
                    }
                }
                v
            }
        };
        out.sort();
        out.dedup();
        out
    }
}
