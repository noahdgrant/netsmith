//! The power tree of a board the reset road built (switch plan E, #1861), read from its
//! resolve's operating point (`netsmith_resolve`'s `DcResult`) as the old road's is read from
//! the solved model, into the same [`PowerTree`].
//!
//! - **A node** is a rail of the board: a pair the DC analysis holds (a source's rail, a
//!   regulator's output, a rail held from outside the board) or feeds through a chain (a fuse,
//!   a filter, a switch, a mate's contacts), and the pair of every `Rail` of the board, by its
//!   `pos` net, with that pair's voltage.
//! - **Its draws** are the currents of the pins on the `pos` net: each rail of a part there
//!   (`mcu.vdd`), each pin of a part that is not on a rail and carries a current (a
//!   connector's contact, a resistor's end), and a rail the board itself declares that current
//!   enters or leaves it by. A pin inside a converter that has a port on the net is that port
//!   (`ldo.vin`, not `ldo.regulator.vin`). A current into the pin is a load; out of it, a
//!   supply.
//! - **An edge** is a part whose DC statement carries current from one rail to another: a
//!   regulator and a load switch from input to output, a diode from anode to cathode, a
//!   resistor the way its current runs. It is named by the shallowest module around the part
//!   that has a port on both rails (`ldo (LdoStage)`), else by the part.
//! - **A capacity** is a regulator's `max_current`, or its `max_output_current`.
//! - **A system's tree** has every board's rails, and an edge for each mate or join whose
//!   pins are on two rails, from the rail that is held to the one it feeds.
//!
//! A range is the resolve's sure bound (`Bounds::outer`), shown as the points it evaluated
//! (`Bounds::inner`) when the two differ only by the residue of the arithmetic.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_editor::api::{Draw, Edge, EdgeKind, PowerNode, PowerTree, Range, Stage};
use netsmith_elaborate::model::{
    Board, InstId, InstKind, NetId, Operand, PinId, PinSource, Slotted,
};
use netsmith_quantity::{Dimension, Quantity};
use netsmith_resolve::model::Bounds;
use netsmith_semantics::ir::DcElement;

use super::{Budget, api_location, classify, draws, issues_of, node_id, range_of, supplies};
use crate::ResetTrace;

/// The power tree of one board the reset road built, with its issues.
pub fn board_tree(trace: &ResetTrace) -> PowerTree {
    let cx = Cx::new(trace);
    let mut tree = cx.tree(&[(trace.root, None)]);
    tree.issues = issues_of(&tree);
    tree
}

/// The power tree of a system the reset road built, from the traces of its boards (one
/// resolve, the system's): each board a scope named by its member, and an edge for each mate
/// or join that joins two of their rails.
pub fn system_tree(members: &[(String, &ResetTrace)]) -> PowerTree {
    let Some((_, first)) = members.first() else {
        return PowerTree {
            title: String::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            stages: Vec::new(),
            issues: Vec::new(),
        };
    };
    let cx = Cx::new(first);
    let scopes: Vec<(InstId, Option<String>)> = members
        .iter()
        .map(|(name, t)| (t.root, Some(name.clone())))
        .collect();
    let mut tree = cx.tree(&scopes);
    if let Some(system) = &first.resolved.elaborated.system {
        let held: BTreeSet<NetId> = first.resolved.dc.held.iter().map(|&(p, _)| p).collect();
        for link in &system.links {
            let side = |pin: PinId| {
                let net = cx.board.pin(pin).net;
                let id = cx.node_of(&scopes, net)?;
                Some((net, id))
            };
            let (Some((a, a_id)), Some((b, b_id))) = (side(link.left), side(link.right)) else {
                continue;
            };
            // From the rail that is held to the one it feeds.
            let (from, to) = if held.contains(&b) && !held.contains(&a) {
                (b_id, a_id)
            } else {
                (a_id, b_id)
            };
            let label = format!(
                "{} ~ {}",
                cx.board.inst(cx.board.pin(link.left).owner).path,
                cx.board.inst(cx.board.pin(link.right).owner).path
            );
            if !tree
                .edges
                .iter()
                .any(|e| e.from == from && e.to == to && e.label == label)
            {
                tree.edges.push(Edge {
                    from,
                    to,
                    label,
                    kind: EdgeKind::Join,
                    at: Some(api_location(first.locate(link.at))),
                });
            }
        }
    }
    tree.issues = issues_of(&tree);
    tree
}

struct Cx<'a> {
    trace: &'a ResetTrace,
    board: &'a Board,
    program: &'a netsmith_semantics::Program,
    /// [`Cx::find_rails`].
    rails: BTreeMap<NetId, NetId>,
}

impl<'a> Cx<'a> {
    fn new(trace: &'a ResetTrace) -> Cx<'a> {
        let mut cx = Cx {
            trace,
            board: &trace.resolved.elaborated.board,
            program: &trace.checked.program,
            rails: BTreeMap::new(),
        };
        cx.rails = cx.find_rails();
        cx
    }

    /// Whether `inst` is `scope` or inside it.
    fn inside(&self, inst: InstId, scope: InstId) -> bool {
        let mut cur = inst;
        loop {
            if cur == scope {
                return true;
            }
            match self.board.inst(cur).parent {
                Some((parent, _)) => cur = parent,
                None => return false,
            }
        }
    }

    /// The path of `inst` below `scope`: `stage.regulator` of `power.stage.regulator`.
    fn below(&self, inst: InstId, scope: InstId) -> String {
        let path = &self.board.inst(inst).path.0;
        let prefix = &self.board.inst(scope).path.0;
        if prefix.is_empty() {
            return path.clone();
        }
        path.strip_prefix(prefix.as_str())
            .and_then(|p| p.strip_prefix('.'))
            .unwrap_or(path)
            .to_string()
    }

    /// The name of the type of `inst`.
    fn type_name(&self, inst: InstId) -> &str {
        &self.program.def(self.board.inst(inst).def).name
    }

    fn declared(&self, inst: InstId) -> netsmith_editor::api::Location {
        api_location(self.trace.locate(self.board.inst(inst).declared))
    }

    /// The scope a net is on: the first of `scopes` its first pin is inside.
    fn scope_of<'s>(
        &self,
        scopes: &'s [(InstId, Option<String>)],
        net: NetId,
    ) -> Option<&'s (InstId, Option<String>)> {
        let pin = *self.board.net(net).pins.first()?;
        let owner = self.board.pin(pin).owner;
        scopes.iter().find(|(s, _)| self.inside(owner, *s))
    }

    /// The id of the node of `net`, if it is a rail's `pos` net in one of `scopes`.
    fn node_of(&self, scopes: &[(InstId, Option<String>)], net: NetId) -> Option<String> {
        self.rails.get(&net)?;
        let (_, prefix) = self.scope_of(scopes, net)?;
        Some(node_id(prefix.as_deref(), self.board.net(net).name.text()))
    }

    /// The rails, by their `pos` net, each with its `neg` net: the pairs the analysis holds
    /// and feeds, and the nets of every `Rail` of the board (a part's output that a chain
    /// feeds, which the analysis lists with the board's own rails only).
    fn find_rails(&self) -> BTreeMap<NetId, NetId> {
        let dc = &self.trace.resolved.dc;
        let mut out = BTreeMap::new();
        for &(pos, neg) in dc.held.iter().chain(&dc.fed) {
            out.entry(pos).or_insert(neg);
        }
        for inst in &self.board.insts {
            if inst.kind != InstKind::Interface {
                continue;
            }
            let def = self.program.def(inst.def);
            if def.name != "Rail" {
                continue;
            }
            let pin = |name: &str| match inst.members.get(def.member_named(name)?.index())? {
                Slotted::Pin(p) => Some(self.board.pin(*p).net),
                _ => None,
            };
            if let (Some(pos), Some(neg)) = (pin("pos"), pin("neg"))
                && pos != neg
            {
                out.entry(pos).or_insert(neg);
            }
        }
        out
    }

    /// A value member of `inst` by its name, as the resolve settled it.
    fn value(&self, inst: InstId, name: &str) -> Option<Bounds> {
        let i = self.board.inst(inst);
        let member = self.program.def(i.def).member_named(name)?;
        match i.members.get(member.index())? {
            Slotted::Value(slot) => self.trace.resolved.values.get(slot.index()).copied(),
            _ => None,
        }
    }

    /// The pin a DC operand enters or leaves by: a pin, or a rail's `pos`.
    fn terminal(operand: Option<&Operand>) -> Option<PinId> {
        match operand? {
            Operand::Pin(p) => Some(*p),
            Operand::Rail { pos, .. } => Some(*pos),
            _ => None,
        }
    }

    /// Whether the module `m` has a port with a pin on `net`.
    fn has_port_on(&self, m: InstId, net: NetId) -> bool {
        self.port_on(m, net).is_some()
    }

    /// The port of `m` (an interface it declares) with a pin on `net`.
    fn port_on(&self, m: InstId, net: NetId) -> Option<InstId> {
        self.board.net(net).pins.iter().find_map(|&p| {
            let pin = self.board.pin(p);
            let owner = pin.owner;
            (matches!(pin.source, PinSource::Port)
                && self
                    .board
                    .inst(owner)
                    .parent
                    .is_some_and(|(parent, _)| parent == m))
            .then_some(owner)
        })
    }

    fn tree(&self, scopes: &[(InstId, Option<String>)]) -> PowerTree {
        let rails = &self.rails;
        let dc = &self.trace.resolved.dc;
        let mut edges: Vec<Edge> = Vec::new();
        let mut stages: Vec<Stage> = Vec::new();
        // For each node, what can be drawn from it: the node, the limit, who gives it, and
        // the instance that states it.
        let mut capacity: Vec<(String, f64, String, InstId)> = Vec::new();
        // The converters of each scope: the instance that names each edge.
        let mut converters: Vec<(InstId, InstId)> = Vec::new();

        for (scope, prefix) in scopes {
            let prefix = prefix.as_deref();
            let node = |net: NetId| {
                (rails.contains_key(&net)
                    && self.scope_of(scopes, net).map(|s| s.0) == Some(*scope))
                .then(|| node_id(prefix, self.board.net(net).name.text()))
            };
            for d in &self.board.dc {
                if !self.inside(d.inst, *scope) {
                    continue;
                }
                let pins = match d.element {
                    DcElement::LinearRegulator
                    | DcElement::SwitchingRegulator
                    | DcElement::LoadSwitch => (
                        Self::terminal(d.operands.get("input")),
                        Self::terminal(d.operands.get("output")),
                    ),
                    DcElement::Diode => (
                        Self::terminal(d.operands.get("anode")),
                        Self::terminal(d.operands.get("cathode")),
                    ),
                    DcElement::Resistor => {
                        let from = Self::terminal(d.operands.get("from"));
                        let to = Self::terminal(d.operands.get("to"));
                        // The way its current runs: out of `from`'s net when it enters by `from`.
                        let back = from
                            .and_then(|p| dc.pin_currents.get(&p))
                            .is_some_and(|c| c.outer.hi < 0.0);
                        if back { (to, from) } else { (from, to) }
                    }
                    _ => continue,
                };
                let (Some(input), Some(output)) = pins else {
                    continue;
                };
                let (a, b) = (self.board.pin(input).net, self.board.pin(output).net);
                let (Some(from), Some(to)) = (node(a), node(b)) else {
                    continue;
                };
                if from == to {
                    continue;
                }
                // The shallowest module around the part with a port on both rails names it.
                let mut named = d.inst;
                let mut cur = d.inst;
                while let Some((parent, _)) = self.board.inst(cur).parent {
                    if parent == *scope
                        || self.board.inst(parent).kind != InstKind::Module
                        || !self.has_port_on(parent, a)
                        || !self.has_port_on(parent, b)
                    {
                        break;
                    }
                    named = parent;
                    cur = parent;
                }
                converters.push((*scope, named));
                let label = format!("{} ({})", self.below(named, *scope), self.type_name(named));
                let at = self.declared(named);
                if !stages.iter().any(|s| s.label == label) {
                    let efficiency = match d.operands.get("efficiency") {
                        Some(Operand::Value(slot)) => {
                            self.trace.resolved.values.get(slot.index()).copied()
                        }
                        _ => None,
                    };
                    let settled = efficiency.and_then(|b| range(Dimension::NONE, b));
                    stages.push(Stage {
                        label: label.clone(),
                        efficiency_unsettled: efficiency.is_some() && settled.is_none(),
                        efficiency: settled,
                        at: Some(at.clone()),
                    });
                }
                if matches!(
                    d.element,
                    DcElement::LinearRegulator | DcElement::SwitchingRegulator
                ) {
                    let rating = [d.inst, named].into_iter().find_map(|i| {
                        self.value(i, "max_current")
                            .or_else(|| self.value(i, "max_output_current"))
                            .filter(|b| b.outer.hi.is_finite())
                            .map(|b| (i, b.outer.hi))
                    });
                    if let Some((holder, limit)) = rating
                        && !capacity.iter().any(|(n, _, _, h)| *n == to && *h == holder)
                    {
                        let who = format!(
                            "{} ({})",
                            self.below(holder, *scope),
                            self.type_name(holder)
                        );
                        capacity.push((to.clone(), limit, who, holder));
                    }
                }
                if !edges
                    .iter()
                    .any(|e| e.from == from && e.to == to && e.label == label)
                {
                    edges.push(Edge {
                        from,
                        to,
                        label,
                        kind: EdgeKind::Converts,
                        at: Some(at),
                    });
                }
            }
        }

        let mut nodes: Vec<PowerNode> = Vec::new();
        for (&pos, &neg) in rails {
            let Some(&(scope, ref prefix)) = self.scope_of(scopes, pos) else {
                continue;
            };
            let id = node_id(prefix.as_deref(), self.board.net(pos).name.text());
            let voltage = dc
                .voltages
                .get(&(pos, neg))
                .and_then(|b| range(Dimension::VOLTAGE, *b));
            // Each draw by who it is, its current summed.
            let mut draws_of: BTreeMap<String, Summed> = BTreeMap::new();
            for &p in &self.board.net(pos).pins {
                let pin = self.board.pin(p);
                let owner = pin.owner;
                let current = dc.pin_currents.get(&p).copied();
                let known = current
                    .filter(|c| c.outer.lo.is_finite() && c.outer.hi.is_finite())
                    .map(shown);
                let zero = known.is_some_and(|(lo, hi)| lo.abs() <= 1e-12 && hi.abs() <= 1e-12);
                let (who, kind, at) = match pin.source {
                    PinSource::Row { .. } => {
                        let rail = self.board.inst(owner).kind == InstKind::Interface;
                        // A converter's pin is its port on the net.
                        let port = converters
                            .iter()
                            .filter(|(s, c)| *s == scope && *c != owner && self.inside(owner, *c))
                            .find_map(|(_, c)| self.port_on(*c, pos));
                        match port {
                            Some(port) => (self.below(port, scope), "rail", port),
                            None if rail => (self.below(owner, scope), "rail", owner),
                            // A pin of a part that is on no rail counts when it carries a
                            // current: a capacitor's or an idle contact's does not.
                            None if zero || known.is_none() => continue,
                            None => {
                                let i = self.board.inst(owner);
                                let name = &self.program.def(i.def).member(pin.member).name;
                                (
                                    format!("{}.{name}", self.below(owner, scope)),
                                    "chain",
                                    owner,
                                )
                            }
                        }
                    }
                    // A rail the board declares: where current enters or leaves it.
                    PinSource::Port
                        if self
                            .board
                            .inst(owner)
                            .parent
                            .is_some_and(|(parent, _)| parent == scope) =>
                    {
                        let definite = current.is_some_and(|c| {
                            let q = |lo, hi| Quantity::interval(Dimension::CURRENT, lo, hi).ok();
                            q(c.outer.lo, c.outer.hi).is_some_and(|q| supplies(&q) || draws(&q))
                        });
                        if !definite {
                            continue;
                        }
                        (self.below(owner, scope), "rail", owner)
                    }
                    _ => continue,
                };
                let entry = draws_of.entry(who).or_insert_with(|| Summed {
                    kind,
                    current: Some((0.0, 0.0)),
                    at,
                });
                entry.current = match (entry.current, known) {
                    (Some((a, b)), Some((lo, hi))) => Some((a + lo, b + hi)),
                    _ => None,
                };
            }
            let mut node = PowerNode {
                id: id.clone(),
                net: self.board.net(pos).name.text().to_string(),
                board: prefix.clone(),
                voltage,
                loads: Vec::new(),
                supplies: Vec::new(),
                demand: None,
                capacity: None,
                capacity_from: None,
                budget: Budget::Unknown,
                at: None,
            };
            for (who, Summed { kind, current, at }) in draws_of {
                let range = current
                    .and_then(|(lo, hi)| Quantity::interval(Dimension::CURRENT, lo, hi).ok());
                let item = Draw {
                    who,
                    kind: kind.to_string(),
                    range: range.as_ref().map(range_of),
                    at: Some(self.declared(at)),
                };
                match &range {
                    Some(q) if supplies(q) => node.supplies.push(item),
                    _ => node.loads.push(item),
                }
            }
            nodes.push(node);
        }

        let mut tree = PowerTree {
            title: String::new(),
            nodes,
            edges,
            stages,
            issues: Vec::new(),
        };
        for (node, limit, from, holder) in capacity {
            if let Some(n) = tree.nodes.iter_mut().find(|n| n.id == node) {
                if n.at.is_none() {
                    n.at = Some(self.declared(holder));
                }
                let total = n.capacity.as_ref().map_or(0.0, |c| c.hi) + limit;
                n.capacity = Quantity::interval(Dimension::CURRENT, 0.0, total)
                    .ok()
                    .map(|q| range_of(&q));
                n.capacity_from = Some(match &n.capacity_from {
                    Some(old) => format!("{old}, {from}"),
                    None => from,
                });
            }
        }
        for node in &mut tree.nodes {
            if node.at.is_none() {
                node.at = node
                    .supplies
                    .iter()
                    .chain(&node.loads)
                    .find_map(|d| d.at.clone());
            }
        }
        classify(&mut tree, &[]);
        tree
    }
}

/// The draws of one `who` on a node: its kind, its current summed (`None` when one of them is
/// not known), and the instance whose declaration it points at.
struct Summed {
    kind: &'static str,
    current: Option<(f64, f64)>,
    at: InstId,
}

/// The ends of a range to show: the sure bound, or the points evaluated when the sure bound
/// is theirs but for the residue of the arithmetic.
fn shown(b: Bounds) -> (f64, f64) {
    let (lo, hi) = (b.outer.lo, b.outer.hi);
    match b.inner {
        Some(inner) => {
            let scale = lo.abs().max(hi.abs()).max(1e-12);
            let close = |x: f64, y: f64| (x - y).abs() <= scale * 1e-9;
            if close(lo, inner.lo) && close(hi, inner.hi) {
                (inner.lo, inner.hi)
            } else {
                (lo, hi)
            }
        }
        None => (lo, hi),
    }
}

/// A settled range as the editor's API has it; `None` when the resolve did not bound it.
fn range(dim: Dimension, b: Bounds) -> Option<Range> {
    quantity(dim, b).map(|q| range_of(&q))
}

/// The quantity kind of the language's unit `dim`, for the six kinds the editor shows a
/// settled value of: volts, amperes, watts, ohms, farads and henries.
fn dimension_of(dim: netsmith_semantics::units::Dim) -> Option<Dimension> {
    use netsmith_semantics::units::Dim;
    [
        (Dim::VOLT, Dimension::VOLTAGE),
        (Dim::AMPERE, Dimension::CURRENT),
        (Dim::WATT, Dimension::POWER),
        (Dim::OHM, Dimension::RESISTANCE),
        (Dim::FARAD, Dimension::CAPACITANCE),
        (Dim::HENRY, Dimension::INDUCTANCE),
    ]
    .into_iter()
    .find_map(|(d, out)| (d == dim).then_some(out))
}

/// A settled range of a value in the language's unit `dim`, as the editor's API has it, its
/// ends as [`shown`] gives them: what the part card's solved values show. `None` when the
/// resolve did not bound it, or `dim` is not volts, amperes, watts, ohms, farads or henries.
pub fn settled_range(dim: netsmith_semantics::units::Dim, b: Bounds) -> Option<Range> {
    range(dimension_of(dim)?, b)
}

/// `lo..hi` of a value in the language's unit `dim` as a range's text (`3.135V..3.465V`);
/// `None` when an end is not finite, or `dim` is none of those [`settled_range`] knows.
pub fn range_text(dim: netsmith_semantics::units::Dim, lo: f64, hi: f64) -> Option<String> {
    if !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    Quantity::interval(dimension_of(dim)?, lo, hi)
        .ok()
        .map(|q| q.to_string())
}

/// A settled range as a quantity of `dim`, its ends as [`shown`] gives them; `None` when the
/// resolve did not bound it. The part card's solved values read it too.
pub fn quantity(dim: Dimension, b: Bounds) -> Option<Quantity> {
    if !b.outer.lo.is_finite() || !b.outer.hi.is_finite() {
        return None;
    }
    let (lo, hi) = shown(b);
    Quantity::interval(dim, lo, hi).ok()
}
