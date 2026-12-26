//! A point solve (design 3.5): modified nodal analysis of one island at one point of its
//! atoms, with partial pivoting in a fixed order, GMIN only on a singular matrix, and the
//! implicit states (diodes, switches) tried in a fixed mixed-radix order. Every operation is
//! `+ - * /` and comparison, with no fused multiply-add, so it gives the same bits on every
//! target.
//!
//! - **Unknowns:** the island's free nodes (a floating island's first node is its reference,
//!   at 0 V), then one current per branch: a resistance under [`MIN_RESISTANCE`] (a bead, a
//!   link), a diode that conducts, a pin that drives, and a held pair that is not fixed. Each
//!   free node's row is its current balance, each term weighted by the copies of the element
//!   its node sees.
//! - **States:** the implicit elements' combinations are tried in order, bit `j` of the
//!   combination being the `j`th implicit element on; the first that is consistent within
//!   [`CURRENT_SLACK`] and [`VOLTAGE_SLACK`] is the answer (a conducting diode carries no less
//!   than zero, a blocking one has no more than its drop across it; a MOS switch is on when
//!   its gate drive reaches its threshold, either way when nothing sets its gate).
//! - **A pin that drives** is an ideal source to the lowest (low) or the highest (high) of its
//!   part's `power` nets at the point, or open (released); a power net of its island is read
//!   off a solve with every pin released (open question 4a).
//! - **A regulator's input** draws what its output gives, which the caller passes as the
//!   held pair's current: a linear one that current and its quiescent current, a switching
//!   one the output power over its efficiency and its input voltage, by a fixed point from
//!   zero when the input voltage is the island's (rising rounds, half steps after 60, at most
//!   400). An input below 1 mV is a collapse.
//! - **A board at a point** ([`board`]) solves its islands in the order of the power tree:
//!   an island whose regulators' outputs are drawn on by islands solved already comes after
//!   them. A held pair gives what the nodes on its side of the tree of held pairs draw. A
//!   catch diode's share (07 4.2.10) is worked out last, from the regulator's input and output
//!   voltages and what its output gives, and is in no balance.
//!
//! Every linear solve counts in `Work::dc_solves` (and 16 units of `Work::work`), with a
//! checkpoint every 256.
//!
//! This file belongs to P4 (wave B).

use std::collections::BTreeMap;

use netsmith_elaborate::model::{DcId, NetId, PinId};

use super::netlist::{
    Catch, Contrib, Draw, Drive, ElemIx, ElemKind, HeldIx, MIN_RESISTANCE, Netlist, NodeIx,
};
use crate::Work;
use crate::model::{AtomPoint, IslandId};

/// A conductance from every free node to the reference, added only to a matrix that is
/// singular without it (a node a blocking diode leaves to nothing): a picoamp per megavolt.
pub const GMIN: f64 = 1e-15;

/// A pivot below this, relative to the largest entry of the matrix, is zero.
const SINGULAR: f64 = 1e-13;

/// A state wrong by no more than this is kept: a conducting diode may carry `-1 pA`, a
/// blocking one have 1 nV across it the wrong way.
pub const CURRENT_SLACK: f64 = 1e-12;
pub const VOLTAGE_SLACK: f64 = 1e-9;

/// The rounds of a switching regulator's fixed point, and the round half steps start at.
const MAX_ROUNDS: usize = 400;
const HALF_STEP_FROM: usize = 60;

/// An input below this at a regulator that draws a power is a collapse (design 3.7).
pub const COLLAPSE_VOLTS: f64 = 1e-3;

/// The most combinations of implicit states one island is solved for.
pub const MAX_STATES: u64 = 1 << 16;

/// The work units of one linear solve (design 4.7).
pub const WORK_PER_SOLVE: u64 = 16;

/// An island's operating point: its node voltages, branch currents and states.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    pub island: IslandId,
    /// Each free node's potential, aligned with `Island::nodes`.
    pub voltages: Vec<f64>,
    /// Each element's current, aligned with `Island::elements`: from its first terminal to
    /// its second, a regulator's into its input.
    pub currents: Vec<f64>,
    /// What each held pair it solves gives out of its `pos`, aligned with `Island::held`.
    pub held: Vec<f64>,
    /// Each driven pin's current, into the pin, aligned with `Island::driven`.
    pub driven: Vec<f64>,
    /// What it draws from each fixed node, aligned with `Island::fixed`.
    pub draws: Vec<f64>,
    /// Each implicit element on, aligned with `Island::implicit`.
    pub states: Vec<bool>,
    /// Whether each implicit element's state agrees with the solution, aligned with
    /// `Island::implicit`: a conducting diode carries no less than zero, a blocking one has no
    /// more than its drop across it, and a MOS switch's gate drive is on its state's side of
    /// the threshold (either, when nothing sets its gate).
    pub agrees: Vec<bool>,
    /// The matrix was singular, and GMIN was added.
    pub gmin: bool,
    /// A regulator whose input fell to nothing, and the input voltage it fell to.
    pub collapse: Option<(ElemIx, f64)>,
}

/// One combination of states solved: its solution, and whether the states are its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub solution: Solution,
    pub consistent: bool,
}

/// What an island's solve reads.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    /// Each parameter's value, by `ParamIx`.
    pub values: &'a [f64],
    /// Each fixed node's potential, by `NodeIx` ([`Netlist::potentials`]).
    pub potentials: &'a [f64],
    /// What each held pair gives, by `HeldIx`: a regulator's input reads its output's.
    pub loads: &'a [f64],
}

/// The operating point of `island` at `point`; `None` when no state of it is consistent, or
/// when it waits for a value. Solves the board at the point ([`board`]) for what the
/// regulators of the island give, and counts each solve in `Work::dc_solves`.
pub fn solve(
    netlist: &Netlist,
    island: IslandId,
    point: &AtomPoint,
    work: &mut Work,
) -> Option<Solution> {
    let values = netlist.values_at(point);
    board(netlist, &values, work)
        .islands
        .get(island.index())
        .cloned()
        .flatten()
}

/// The first consistent operating point of `island`, its implicit states tried in order;
/// `None` when it waits, a value it reads is not known, or no state is consistent.
pub fn solve_island(
    netlist: &Netlist,
    island: IslandId,
    inputs: &Inputs<'_>,
    work: &mut Work,
) -> Option<Solution> {
    let k = netlist.islands[island.index()].implicit.len();
    if k >= 64 || (1u64 << k) > MAX_STATES {
        return None;
    }
    let drives = drives(netlist, island, inputs, work)?;
    for combination in 0..(1u64 << k) {
        let states: Vec<bool> = (0..k).map(|j| combination >> j & 1 == 1).collect();
        if let Some(a) = attempt(netlist, island, inputs, &states, &drives, false, work)
            && a.consistent
        {
            return Some(a.solution);
        }
    }
    None
}

/// The operating point of `island` with its implicit elements in `states` (aligned with
/// `Island::implicit`), consistent or not; `None` when it cannot be solved.
pub fn solve_state(
    netlist: &Netlist,
    island: IslandId,
    inputs: &Inputs<'_>,
    states: &[bool],
    work: &mut Work,
) -> Option<Attempt> {
    let drives = drives(netlist, island, inputs, work)?;
    attempt(netlist, island, inputs, states, &drives, false, work)
}

/// As [`solve_state`], with the reference of each driven pin given instead of found from the
/// potentials at the point: `refs` holds, aligned with `Island::driven`, an index into the
/// pin's `Driven::refs`. Over a box the highest (or lowest) power net may change, so the
/// range analysis tries each reference the box does not rule out (design 3.6).
pub fn solve_driven(
    netlist: &Netlist,
    island: IslandId,
    inputs: &Inputs<'_>,
    states: &[bool],
    refs: &[usize],
    work: &mut Work,
) -> Option<Attempt> {
    let isl = &netlist.islands[island.index()];
    let mut drives = Vec::with_capacity(isl.driven.len());
    for (j, &d) in isl.driven.iter().enumerate() {
        let dr = &netlist.driven[d];
        let state = inputs.values.get(dr.state).copied().unwrap_or(f64::NAN);
        if state.is_nan() {
            return None;
        }
        if dr.drive == Drive::OpenDrain && state >= 0.5 {
            drives.push(None);
            continue;
        }
        let to = refs.get(j).and_then(|&k| dr.refs.get(k)).copied();
        drives.push(to.filter(|&r| r != dr.node));
    }
    attempt(netlist, island, inputs, states, &drives, false, work)
}

/// Where each driven pin of the island goes: the node it is a source to, or nowhere.
fn drives(
    netlist: &Netlist,
    island: IslandId,
    inputs: &Inputs<'_>,
    work: &mut Work,
) -> Option<Vec<Option<NodeIx>>> {
    let isl = &netlist.islands[island.index()];
    if isl.driven.is_empty() {
        return Some(Vec::new());
    }
    let free_ref = isl.driven.iter().any(|&d| {
        netlist.driven[d]
            .refs
            .iter()
            .any(|&r| !netlist.nodes[r].fixed)
    });
    // A power net the island solves is read off a solve with every pin released.
    let released = if free_ref {
        let none = vec![None; isl.driven.len()];
        let k = isl.implicit.len();
        let mut found = None;
        for combination in 0..(1u64 << k.min(16)) {
            let states: Vec<bool> = (0..k).map(|j| combination >> j & 1 == 1).collect();
            if let Some(a) = attempt(netlist, island, inputs, &states, &none, false, work)
                && a.consistent
            {
                found = Some(a.solution);
                break;
            }
        }
        Some(found?)
    } else {
        None
    };
    let potential = |node: NodeIx| -> f64 {
        if netlist.nodes[node].fixed {
            return inputs.potentials[node];
        }
        released
            .as_ref()
            .and_then(|s| {
                isl.nodes
                    .iter()
                    .position(|&n| n == node)
                    .map(|i| s.voltages[i])
            })
            .unwrap_or(f64::NAN)
    };
    let mut out = Vec::with_capacity(isl.driven.len());
    for &d in &isl.driven {
        let dr = &netlist.driven[d];
        let state = inputs.values.get(dr.state).copied().unwrap_or(f64::NAN);
        if state.is_nan() {
            return None;
        }
        let high = state >= 0.5;
        if dr.drive == Drive::OpenDrain && high {
            out.push(None);
            continue;
        }
        let mut best: Option<(NodeIx, f64)> = None;
        for &r in &dr.refs {
            let v = potential(r);
            if v.is_nan() {
                return None;
            }
            let better = match best {
                None => true,
                Some((_, b)) => {
                    if high {
                        v > b
                    } else {
                        v < b
                    }
                }
            };
            if better {
                best = Some((r, v));
            }
        }
        out.push(best.map(|(r, _)| r).filter(|&r| r != dr.node));
    }
    Some(out)
}

/// Where a terminal's potential comes from in one solve.
#[derive(Debug, Clone, Copy)]
enum At {
    Row(usize),
    Known(f64),
}

/// A branch: a current unknown from `a` to `b`, with `v(a) - v(b) - r * i = e`.
#[derive(Debug, Clone, Copy)]
struct Branch {
    a: NodeIx,
    b: NodeIx,
    wa: f64,
    wb: f64,
    r: f64,
    e: f64,
}

/// A conductance of one solve: the element (its index in the island), its nodes, the
/// conductance and the weights at its nodes.
type Cond = (usize, NodeIx, NodeIx, f64, f64, f64);

/// What a branch is of.
#[derive(Debug, Clone, Copy)]
enum Of {
    Elem(usize),
    Held(usize),
    Driven(usize),
}

/// The matrix and the right side of one solve.
struct Sys {
    size: usize,
    m: Vec<f64>,
    rhs: Vec<f64>,
}

impl Sys {
    fn new(size: usize) -> Sys {
        Sys {
            size,
            m: vec![0.0; size * size],
            rhs: vec![0.0; size],
        }
    }

    fn add(&mut self, row: usize, col: usize, v: f64) {
        self.m[row * self.size + col] += v;
    }

    /// `coef * (sum of c * v(node))` added to the row `row`, the known ones to its right side.
    fn terms(&mut self, row: usize, coef: f64, terms: &[(At, f64)]) {
        for &(at, c) in terms {
            match at {
                At::Row(col) => self.add(row, col, coef * c),
                At::Known(v) => self.rhs[row] -= coef * (c * v),
            }
        }
    }

    /// Gaussian elimination with partial pivoting, the rows in order; a pivot below `tiny`
    /// times the largest entry is zero.
    fn solve(mut self, tiny: f64) -> Option<Vec<f64>> {
        let s = self.size;
        let mut scale = 0.0f64;
        for v in &self.m {
            scale = scale.max(v.abs());
        }
        let threshold = (tiny * scale).max(1e-30);
        for col in 0..s {
            let mut pivot = col;
            for row in col + 1..s {
                if self.m[row * s + col].abs() > self.m[pivot * s + col].abs() {
                    pivot = row;
                }
            }
            let large = self.m[pivot * s + col].abs() >= threshold;
            if !large {
                return None;
            }
            if pivot != col {
                for k in 0..s {
                    self.m.swap(col * s + k, pivot * s + k);
                }
                self.rhs.swap(col, pivot);
            }
            for row in col + 1..s {
                let f = self.m[row * s + col] / self.m[col * s + col];
                if f == 0.0 {
                    continue;
                }
                for k in col..s {
                    let sub = f * self.m[col * s + k];
                    self.m[row * s + k] -= sub;
                }
                let sub = f * self.rhs[col];
                self.rhs[row] -= sub;
            }
        }
        let mut x = vec![0.0; s];
        for row in (0..s).rev() {
            let mut sum = self.rhs[row];
            for (k, xk) in x.iter().enumerate().skip(row + 1) {
                sum -= self.m[row * s + k] * xk;
            }
            x[row] = sum / self.m[row * s + row];
        }
        x.iter().all(|v| v.is_finite()).then_some(x)
    }
}

/// Counts one linear solve.
fn count(work: &mut Work) {
    work.dc_solves += 1;
    work.work += WORK_PER_SOLVE;
    if work.dc_solves.is_multiple_of(256) {
        netsmith_core::job::checkpoint();
    }
}

/// One combination of states with the pins' drives, solved; `raised` solves every branch of
/// a resistance as a conductance of at least [`MIN_RESISTANCE`] (a loop of shorts).
fn attempt(
    netlist: &Netlist,
    island: IslandId,
    inputs: &Inputs<'_>,
    states: &[bool],
    drives: &[Option<NodeIx>],
    raised: bool,
    work: &mut Work,
) -> Option<Attempt> {
    let isl = &netlist.islands[island.index()];
    if !isl.waits.is_empty() {
        return None;
    }
    let values = inputs.values;
    let val = |p: usize| values.get(p).copied().unwrap_or(f64::NAN);
    if isl.params.iter().any(|&p| val(p).is_nan()) {
        return None;
    }
    if isl.fixed.iter().any(|&n| inputs.potentials[n].is_nan()) {
        return None;
    }
    let on = |e: ElemIx| {
        isl.implicit
            .iter()
            .position(|&x| x == e)
            .is_none_or(|j| states.get(j).copied().unwrap_or(false))
    };
    // The unknown nodes: every free node, but a floating island's first, at 0 V.
    let ground = isl.floating.then(|| isl.nodes[0]);
    let mut row_of: BTreeMap<NodeIx, usize> = BTreeMap::new();
    for &n in &isl.nodes {
        if Some(n) != ground {
            let r = row_of.len();
            row_of.insert(n, r);
        }
    }
    let at = |n: NodeIx| -> At {
        match row_of.get(&n) {
            Some(&r) => At::Row(r),
            None if Some(n) == ground => At::Known(0.0),
            None => At::Known(inputs.potentials[n]),
        }
    };
    // The branches, and the conductances.
    let mut branches: Vec<(Of, Branch)> = Vec::new();
    let mut conductances: Vec<Cond> = Vec::new();
    for (i, &e) in isl.elements.iter().enumerate() {
        let el = &netlist.elements[e];
        let w = |t: usize| el.weights[t].at(values);
        let resistance =
            |a: NodeIx, b: NodeIx, r: f64, branches: &mut Vec<(Of, Branch)>, cs: &mut Vec<Cond>| {
                if r < MIN_RESISTANCE && !raised {
                    branches.push((
                        Of::Elem(i),
                        Branch {
                            a,
                            b,
                            wa: w(0),
                            wb: w(1),
                            r,
                            e: 0.0,
                        },
                    ));
                } else {
                    cs.push((i, a, b, 1.0 / r.max(MIN_RESISTANCE), w(0), w(1)));
                }
            };
        match el.kind {
            ElemKind::Resistor { a, b, r } | ElemKind::Switch { a, b, r } => {
                resistance(a, b, val(r), &mut branches, &mut conductances);
            }
            ElemKind::Link { a, b } => resistance(a, b, 0.0, &mut branches, &mut conductances),
            ElemKind::Mos {
                drain, source, r, ..
            } => {
                if on(e) {
                    resistance(drain, source, val(r), &mut branches, &mut conductances);
                }
            }
            ElemKind::Diode { a, k, vf } => {
                if on(e) {
                    branches.push((
                        Of::Elem(i),
                        Branch {
                            a,
                            b: k,
                            wa: w(0),
                            wb: w(1),
                            r: 0.0,
                            e: val(vf),
                        },
                    ));
                }
            }
            ElemKind::Regulator { .. } => {}
        }
    }
    for (i, &h) in isl.held.iter().enumerate() {
        let held = &netlist.held[h];
        branches.push((
            Of::Held(i),
            Branch {
                a: held.pos,
                b: held.neg,
                wa: 1.0,
                wb: 1.0,
                r: 0.0,
                e: val(held.value),
            },
        ));
    }
    for (i, &d) in isl.driven.iter().enumerate() {
        if let Some(r) = drives.get(i).copied().flatten() {
            let dr = &netlist.driven[d];
            let w = dr.weight.at(values);
            branches.push((
                Of::Driven(i),
                Branch {
                    a: dr.node,
                    b: r,
                    wa: w,
                    wb: w,
                    r: 0.0,
                    e: 0.0,
                },
            ));
        }
    }
    // The regulators' inputs: each draws a current, fixed or by a fixed point.
    struct Sink {
        elem: usize,
        pos: NodeIx,
        neg: NodeIx,
        wa: f64,
        wb: f64,
        /// The linear draw, or the switching power over the efficiency.
        fixed: Option<f64>,
        power: f64,
    }
    let mut sinks: Vec<Sink> = Vec::new();
    for (i, &e) in isl.elements.iter().enumerate() {
        let el = &netlist.elements[e];
        if let ElemKind::Regulator {
            pos,
            neg,
            output,
            draw,
        } = el.kind
        {
            let load = inputs.loads.get(output).copied().unwrap_or(f64::NAN);
            if load.is_nan() {
                return None;
            }
            let (fixed, power) = match draw {
                Draw::Linear { quiescent } => (Some(load + val(quiescent)), 0.0),
                Draw::Switching { efficiency } => {
                    let vout = val(netlist.held[output].value);
                    (None, vout * load / val(efficiency))
                }
            };
            sinks.push(Sink {
                elem: i,
                pos,
                neg,
                wa: el.weights[0].at(values),
                wb: el.weights[1].at(values),
                fixed,
                power,
            });
        }
    }
    let nodes = row_of.len();
    let size = nodes + branches.len();
    let mut draw: Vec<f64> = sinks.iter().map(|s| s.fixed.unwrap_or(0.0)).collect();
    let mut gmin = false;
    let mut collapse = None;
    let solve_with = |draw: &[f64], gmin: bool, work: &mut Work| -> Option<Vec<f64>> {
        let mut sys = Sys::new(size);
        for &(_, a, b, g, wa, wb) in &conductances {
            let current = [(at(a), g), (at(b), -g)];
            if let At::Row(ra) = at(a) {
                sys.terms(ra, wa, &current);
            }
            if let At::Row(rb) = at(b) {
                sys.terms(rb, -wb, &current);
            }
        }
        for (k, (_, br)) in branches.iter().enumerate() {
            let col = nodes + k;
            if let At::Row(ra) = at(br.a) {
                sys.add(ra, col, br.wa);
            }
            if let At::Row(rb) = at(br.b) {
                sys.add(rb, col, -br.wb);
            }
            sys.terms(col, 1.0, &[(at(br.a), 1.0), (at(br.b), -1.0)]);
            sys.add(col, col, -br.r);
            sys.rhs[col] += br.e;
        }
        for (s, &i) in sinks.iter().zip(draw) {
            if let At::Row(ra) = at(s.pos) {
                sys.rhs[ra] -= s.wa * i;
            }
            if let At::Row(rb) = at(s.neg) {
                sys.rhs[rb] += s.wb * i;
            }
        }
        for &i in &isl.injections {
            let inj = &netlist.injections[i];
            if let At::Row(r) = at(inj.node) {
                sys.rhs[r] -= inj.weight.at(values) * val(inj.current);
            }
        }
        if gmin {
            let mut big = 0.0f64;
            for r in 0..nodes {
                big = big.max(sys.m[r * size + r]);
            }
            let g = GMIN.max(1e-12 * big);
            for r in 0..nodes {
                sys.add(r, r, g);
            }
        }
        count(work);
        sys.solve(if gmin { 0.0 } else { SINGULAR })
    };
    let solve_any = |draw: &[f64], gmin: &mut bool, work: &mut Work| -> Option<Vec<f64>> {
        if let Some(x) = solve_with(draw, false, work) {
            return Some(x);
        }
        *gmin = true;
        solve_with(draw, true, work)
    };
    let mut x = solve_any(&draw, &mut gmin, work);
    if x.is_none() {
        // A loop of shorts: every branch of a resistance as the least conductance.
        let shorts = branches.iter().any(|(of, br)| {
            matches!(of, Of::Elem(i) if !matches!(netlist.elements[isl.elements[*i]].kind, ElemKind::Diode { .. }))
                && br.e == 0.0
        });
        if shorts && !raised {
            return attempt(netlist, island, inputs, states, drives, true, work);
        }
        return None;
    }
    let potential = |x: &[f64], n: NodeIx| match at(n) {
        At::Row(r) => x[r],
        At::Known(v) => v,
    };
    if sinks.iter().any(|s| s.fixed.is_none()) {
        // The fixed point: each switching input draws what its power asks at the voltage the
        // last round left it, from zero, rising to the least fixed point.
        let mut settled = false;
        let mut last = (0, 0.0);
        for round in 1..=MAX_ROUNDS {
            let cur = x.as_ref()?;
            let mut worst = 0.0f64;
            let mut size = 0.0f64;
            let mut next = draw.clone();
            for (k, s) in sinks.iter().enumerate() {
                if s.fixed.is_some() {
                    continue;
                }
                let vin = potential(cur, s.pos) - potential(cur, s.neg);
                last = (isl.elements[s.elem], vin);
                if vin < COLLAPSE_VOLTS {
                    collapse = Some(last);
                    break;
                }
                let want = s.power / vin;
                let step = if round > HALF_STEP_FROM { 0.5 } else { 1.0 };
                worst = worst.max((want - draw[k]).abs());
                size = size.max(want.abs());
                next[k] = draw[k] + step * (want - draw[k]);
            }
            if collapse.is_some() {
                break;
            }
            if worst <= 1e-12 + 1e-10 * size {
                settled = true;
                break;
            }
            draw = next;
            x = solve_any(&draw, &mut gmin, work);
        }
        if !settled && collapse.is_none() {
            collapse = Some(last);
        }
    }
    let x = x?;
    let v = |n: NodeIx| potential(&x, n);
    let branch_current = |of: &dyn Fn(&Of) -> bool| -> Option<f64> {
        branches
            .iter()
            .position(|(o, _)| of(o))
            .map(|k| x[nodes + k])
    };
    // Each element's current, from its first terminal to its second.
    let mut currents = vec![0.0; isl.elements.len()];
    for (i, &e) in isl.elements.iter().enumerate() {
        let el = &netlist.elements[e];
        currents[i] = match el.kind {
            ElemKind::Regulator { .. } => {
                let k = sinks.iter().position(|s| s.elem == i).unwrap_or(0);
                draw.get(k).copied().unwrap_or(0.0)
            }
            ElemKind::Diode { .. } if !on(e) => 0.0,
            ElemKind::Mos { .. } if !on(e) => 0.0,
            _ => match branch_current(&|o| matches!(o, Of::Elem(j) if *j == i)) {
                Some(c) => c,
                None => conductances
                    .iter()
                    .find(|c| c.0 == i)
                    .map_or(0.0, |&(_, a, b, g, _, _)| g * (v(a) - v(b))),
            },
        };
    }
    let held: Vec<f64> = (0..isl.held.len())
        .map(|i| -branch_current(&|o| matches!(o, Of::Held(j) if *j == i)).unwrap_or(0.0))
        .collect();
    let driven: Vec<f64> = (0..isl.driven.len())
        .map(|i| branch_current(&|o| matches!(o, Of::Driven(j) if *j == i)).unwrap_or(0.0))
        .collect();
    // What leaves each node into the island's things: its draw from a fixed node, and the
    // balance at a floating island's reference.
    let mut leaving: BTreeMap<NodeIx, f64> = BTreeMap::new();
    let mut add = |n: NodeIx, c: f64| *leaving.entry(n).or_insert(0.0) += c;
    for (i, &e) in isl.elements.iter().enumerate() {
        let el = &netlist.elements[e];
        let t = el.kind.terminals();
        add(t[0], el.weights[0].at(values) * currents[i]);
        add(t[1], -(el.weights[1].at(values) * currents[i]));
    }
    for (i, &h) in isl.held.iter().enumerate() {
        add(netlist.held[h].pos, -held[i]);
        add(netlist.held[h].neg, held[i]);
    }
    for (i, &d) in isl.driven.iter().enumerate() {
        let dr = &netlist.driven[d];
        let w = dr.weight.at(values);
        add(dr.node, w * driven[i]);
        if let Some(r) = drives.get(i).copied().flatten() {
            add(r, -(w * driven[i]));
        }
    }
    for &i in &isl.injections {
        let inj = &netlist.injections[i];
        add(inj.node, inj.weight.at(values) * val(inj.current));
    }
    let draws: Vec<f64> = isl
        .fixed
        .iter()
        .map(|n| leaving.get(n).copied().unwrap_or(0.0))
        .collect();
    // The states: what each implicit element's solution says of it.
    let joined = joined(netlist, island, &branches, &conductances);
    let mut agrees = Vec::with_capacity(isl.implicit.len());
    for (j, &e) in isl.implicit.iter().enumerate() {
        let i = isl.elements.iter().position(|&x| x == e).unwrap_or(0);
        let state = states.get(j).copied().unwrap_or(false);
        let ok = match netlist.elements[e].kind {
            ElemKind::Diode { a, k, vf } => {
                if state {
                    currents[i] >= -CURRENT_SLACK
                } else {
                    v(a) - v(k) <= val(vf) + VOLTAGE_SLACK
                }
            }
            ElemKind::Mos {
                p_channel,
                source,
                gate,
                threshold,
                ..
            } => {
                if !joined(gate) {
                    true
                } else {
                    let drive = if p_channel {
                        v(source) - v(gate)
                    } else {
                        v(gate) - v(source)
                    };
                    if state {
                        drive >= val(threshold) - VOLTAGE_SLACK
                    } else {
                        drive <= val(threshold) + VOLTAGE_SLACK
                    }
                }
            }
            _ => true,
        };
        agrees.push(ok);
    }
    let mut consistent = agrees.iter().all(|&ok| ok);
    if let Some(g) = ground {
        let res = leaving.get(&g).copied().unwrap_or(0.0);
        let scale = leaving.values().fold(0.0f64, |m, c| m.max(c.abs()));
        consistent &= res.abs() <= CURRENT_SLACK + 1e-9 * scale;
    }
    let voltages = isl.nodes.iter().map(|&n| v(n)).collect();
    Some(Attempt {
        solution: Solution {
            island,
            voltages,
            currents,
            held,
            driven,
            draws,
            states: states.to_vec(),
            agrees,
            gmin,
            collapse,
        },
        consistent,
    })
}

/// For each node of an island, whether a conducting path joins it to a fixed node: a MOS
/// switch whose gate none does floats, and may be either way.
fn joined<'a>(
    netlist: &'a Netlist,
    island: IslandId,
    branches: &[(Of, Branch)],
    conductances: &[Cond],
) -> impl Fn(NodeIx) -> bool + 'a {
    let isl = &netlist.islands[island.index()];
    let mut parent: BTreeMap<NodeIx, NodeIx> = BTreeMap::new();
    fn find(p: &mut BTreeMap<NodeIx, NodeIx>, x: NodeIx) -> NodeIx {
        let mut r = x;
        while let Some(&up) = p.get(&r) {
            if up == r {
                break;
            }
            r = up;
        }
        r
    }
    // Every fixed node is one class: the held pairs hold it.
    const HELD: NodeIx = usize::MAX;
    let join = |p: &mut BTreeMap<NodeIx, NodeIx>, a: NodeIx, b: NodeIx| {
        let key = |n: NodeIx| if netlist.nodes[n].fixed { HELD } else { n };
        let (ra, rb) = (find(p, key(a)), find(p, key(b)));
        if ra != rb {
            p.insert(ra.min(rb), ra.min(rb));
            p.insert(ra.max(rb), ra.min(rb));
        }
    };
    for (_, br) in branches {
        join(&mut parent, br.a, br.b);
    }
    for &(_, a, b, _, _, _) in conductances {
        join(&mut parent, a, b);
    }
    let held_class = find(&mut parent, HELD);
    let classes: BTreeMap<NodeIx, bool> = isl
        .nodes
        .iter()
        .map(|&n| (n, find(&mut parent, n) == held_class))
        .collect();
    move |n: NodeIx| netlist.nodes[n].fixed || classes.get(&n).copied().unwrap_or(false)
}

/// The islands that read one of the parameters `changed`, and those whose regulators'
/// outputs such an island draws on, in turn.
fn dirty_islands(netlist: &Netlist, changed: &[usize]) -> Vec<bool> {
    let mut dirty: Vec<bool> = netlist
        .islands
        .iter()
        .map(|isl| isl.params.iter().any(|p| changed.contains(p)))
        .collect();
    let mut touching: Vec<Vec<usize>> = vec![Vec::new(); netlist.nodes.len()];
    for (i, isl) in netlist.islands.iter().enumerate() {
        for &n in &isl.fixed {
            touching[n].push(i);
        }
    }
    loop {
        let mut moved = false;
        for (i, isl) in netlist.islands.iter().enumerate() {
            if dirty[i] {
                continue;
            }
            let feeds_dirty = isl.elements.iter().any(|&e| {
                let ElemKind::Regulator { output, .. } = netlist.elements[e].kind else {
                    return false;
                };
                let held = &netlist.held[output];
                match (held.island, &held.sides) {
                    (Some(j), _) => dirty[j.index()],
                    // What its `pos` side draws, as `load_of` takes it.
                    (None, Some((pos, _))) => {
                        pos.iter().any(|&n| touching[n].iter().any(|&j| dirty[j]))
                    }
                    (None, None) => false,
                }
            });
            if feeds_dirty {
                dirty[i] = true;
                moved = true;
            }
        }
        if !moved {
            return dirty;
        }
    }
}

/// A board's operating point at one point of its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardPoint {
    /// Each node's potential; not a number where it is not known.
    pub potentials: Vec<f64>,
    /// Each island's solution, by `IslandId`; `None` where it waits, a value is not known,
    /// no state is consistent, or its regulators' loads are not known.
    pub islands: Vec<Option<Solution>>,
    /// What each held pair gives out of its `pos`; not a number where it is not known.
    pub held: Vec<f64>,
    /// Each element's current; not a number where it is not known.
    pub elements: Vec<f64>,
    /// Each catch diode's share (07 4.2.10), by `CatchIx`; not a number where it is not known.
    pub catches: Vec<f64>,
    /// The current of each physical pin, line, module port and boundary pin that is known,
    /// positive into the pin (12 4.2.1).
    pub pins: BTreeMap<PinId, f64>,
}

impl BoardPoint {
    /// `voltage(a, b)`; `None` when either is not known, or they are in two galvanic
    /// networks, or in two islands of which one floats.
    pub fn voltage(&self, netlist: &Netlist, a: NetId, b: NetId) -> Option<f64> {
        let (na, nb) = (netlist.node(a), netlist.node(b));
        if netlist.galvanic[na] != netlist.galvanic[nb] {
            return None;
        }
        let floats = |n: NodeIx| {
            netlist.nodes[n]
                .island
                .is_some_and(|i| netlist.islands[i.index()].floating)
        };
        if na != nb
            && (floats(na) || floats(nb))
            && netlist.nodes[na].island != netlist.nodes[nb].island
        {
            return None;
        }
        let d = self.potentials[na] - self.potentials[nb];
        (!d.is_nan()).then_some(d)
    }

    /// An element's `current:`, with a catch diode's share (07 4.2.10).
    pub fn current(&self, netlist: &Netlist, dc: DcId) -> Option<f64> {
        let e = *netlist.of_dc.get(&dc)?;
        let mut c = self.elements[e];
        if let Some(k) = netlist.catches.iter().position(|x| x.diode == e) {
            c += self.catches[k];
        }
        (!c.is_nan()).then_some(c)
    }

    /// An element's `drop:`, from its first terminal to its second.
    pub fn drop(&self, netlist: &Netlist, dc: DcId) -> Option<f64> {
        let e = *netlist.of_dc.get(&dc)?;
        let t = netlist.elements[e].kind.terminals();
        let d = self.potentials[t[0]] - self.potentials[t[1]];
        (!d.is_nan()).then_some(d)
    }
}

/// The operating point of the whole board at `values` (by `ParamIx`): its islands in the
/// order of the power tree, what each held pair gives, and every pin's current.
pub fn board(netlist: &Netlist, values: &[f64], work: &mut Work) -> BoardPoint {
    board_again(netlist, values, None, work)
}

/// [`board`] at `values`, which differ from those `before` was solved at only in the
/// parameters `changed`: an island that reads none of them, and none of whose regulators'
/// outputs is drawn on by one that does, keeps its solution (07 4.2.7: a late parameter
/// worked out from the solve before).
pub(crate) fn board_again(
    netlist: &Netlist,
    values: &[f64],
    before: Option<(&BoardPoint, &[usize])>,
    work: &mut Work,
) -> BoardPoint {
    let potentials0 = netlist.potentials(values);
    let count = netlist.islands.len();
    let mut done: Vec<Option<Option<Solution>>> = vec![None; count];
    if let Some((at, changed)) = before {
        let dirty = dirty_islands(netlist, changed);
        for (i, d) in done.iter_mut().enumerate() {
            if !dirty[i] {
                *d = Some(at.islands[i].clone());
            }
        }
    }
    let mut loads = vec![f64::NAN; netlist.held.len()];
    // The islands that touch each fixed node.
    let mut touching: Vec<Vec<usize>> = vec![Vec::new(); netlist.nodes.len()];
    for (i, isl) in netlist.islands.iter().enumerate() {
        for &n in &isl.fixed {
            touching[n].push(i);
        }
    }
    // What the islands solved draw from `nodes`, when every island that touches them is.
    let side_draw = |nodes: &[NodeIx], done: &[Option<Option<Solution>>]| -> Option<f64> {
        let mut sum = 0.0;
        for &n in nodes {
            for &i in &touching[n] {
                let s = done[i].as_ref()?;
                let Some(s) = s else {
                    return Some(f64::NAN);
                };
                let k = netlist.islands[i].fixed.iter().position(|&f| f == n)?;
                sum += s.draws[k];
            }
        }
        Some(sum)
    };
    let load_of = |h: HeldIx, done: &[Option<Option<Solution>>]| -> Option<f64> {
        let held = &netlist.held[h];
        if let Some(i) = held.island {
            let s = done[i.index()].as_ref()?;
            let k = netlist.islands[i.index()]
                .held
                .iter()
                .position(|&x| x == h)?;
            return Some(s.as_ref().map_or(f64::NAN, |s| s.held[k]));
        }
        match &held.sides {
            None => Some(0.0),
            Some((pos, neg)) => side_draw(pos, done).or_else(|| side_draw(neg, done).map(|d| -d)),
        }
    };
    loop {
        let mut progress = false;
        for i in 0..count {
            if done[i].is_some() {
                continue;
            }
            let isl = &netlist.islands[i];
            let mut ready = true;
            for &e in &isl.elements {
                if let ElemKind::Regulator { output, .. } = netlist.elements[e].kind {
                    match load_of(output, &done) {
                        Some(l) => loads[output] = l,
                        None => ready = false,
                    }
                }
            }
            if !ready {
                continue;
            }
            let inputs = Inputs {
                values,
                potentials: &potentials0,
                loads: &loads,
            };
            done[i] = Some(solve_island(netlist, IslandId::new(i), &inputs, work));
            progress = true;
        }
        if !progress {
            break;
        }
    }
    let islands: Vec<Option<Solution>> = done.into_iter().map(Option::flatten).collect();
    let mut potentials = potentials0;
    for (i, isl) in netlist.islands.iter().enumerate() {
        for (k, &n) in isl.nodes.iter().enumerate() {
            potentials[n] = islands[i].as_ref().map_or(f64::NAN, |s| s.voltages[k]);
        }
    }
    let solved: Vec<Option<Option<Solution>>> = islands.iter().cloned().map(Some).collect();
    let held: Vec<f64> = (0..netlist.held.len())
        .map(|h| load_of(h, &solved).unwrap_or(f64::NAN))
        .collect();
    let mut elements = vec![f64::NAN; netlist.elements.len()];
    for (i, isl) in netlist.islands.iter().enumerate() {
        if let Some(s) = &islands[i] {
            for (k, &e) in isl.elements.iter().enumerate() {
                elements[e] = s.currents[k];
            }
        }
    }
    let catches: Vec<f64> = netlist
        .catches
        .iter()
        .map(|c| {
            let across = |pos: NodeIx, neg: NodeIx| potentials[pos] - potentials[neg];
            let ElemKind::Regulator { pos, neg, .. } = netlist.elements[c.regulator].kind else {
                return f64::NAN;
            };
            let out = &netlist.held[c.output];
            Catch::share(across(pos, neg), across(out.pos, out.neg), held[c.output])
        })
        .collect();
    let driven_current = |d: usize| -> f64 {
        let Some(i) = netlist.driven[d].island else {
            return f64::NAN;
        };
        let isl = &netlist.islands[i.index()];
        islands[i.index()]
            .as_ref()
            .and_then(|s| isl.driven.iter().position(|&x| x == d).map(|k| s.driven[k]))
            .unwrap_or(f64::NAN)
    };
    let mut pins = BTreeMap::new();
    for (&pin, terms) in &netlist.terms {
        let mut sum = 0.0;
        for &(c, coef) in terms {
            let x = match c {
                Contrib::Elem(e) => elements[e],
                Contrib::Held(h) => held[h],
                Contrib::Inject(i) => {
                    let inj = &netlist.injections[i];
                    values.get(inj.current).copied().unwrap_or(f64::NAN)
                }
                Contrib::Driven(d) => driven_current(d),
                Contrib::Catch(k) => catches[k],
            };
            sum += coef * x;
        }
        if !sum.is_nan() {
            pins.insert(pin, sum);
        }
    }
    for (&line, &phys) in &netlist.lines {
        if let Some(&c) = pins.get(&phys) {
            pins.insert(line, c);
        }
    }
    for port in &netlist.ports {
        let mut sum = 0.0;
        for (p, w, sign) in &port.pins {
            let c = pins.get(p).copied().unwrap_or(f64::NAN);
            if c != 0.0 {
                sum += sign * (w.at(values) * c);
            }
        }
        for &(e, sign) in &port.links {
            sum += sign * elements[e];
        }
        if !sum.is_nan() {
            pins.insert(port.pin, sum);
        }
    }
    BoardPoint {
        potentials,
        islands,
        held,
        elements,
        catches,
        pins,
    }
}
