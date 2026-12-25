//! The DAG (design 2.1): every relation, check and value of the board as nodes over atoms,
//! with each slot replaced by its quantity's defining node and equal nodes shared.
//!
//! - **Atoms**, in this order: each count variable (one per count a join ties, 05 4.3.3),
//!   each cell of an order in a column (one for every instance of a group, 02 rule 5), each
//!   driven pin's state (07 4.2.8), then the stated ranges, curve points and either values as
//!   the quantities reach them. A cell's domain is every value until the search gives it its
//!   rows (P5); a stated range's is its narrowings intersected, or its default in force.
//! - **Sharing:** a node is made once for each operator and operands, so two reads of one
//!   quantity are one node. A circle's member is a `Clip`, never shared: it is solved as an
//!   interval from its narrowings, by rounds of its equations each intersected with what it
//!   has (design 2.6), up to [`CIRCLE_ROUNDS`].
//! - **A read** of a slot is its quantity's value; of a quantity nothing states, a
//!   `Node::Unknown` naming the slot read (04 4.5.1). `voltage(a, b)` is the quantity an alias
//!   makes it, its negation from `b` to `a`, or else the DC analysis's. A count is its atom,
//!   `connected(line, pin)` is known once the lines are placed, and a template (a `.label`)
//!   is the judge's to render.
//! - **Constraints**, in this order: the requirements (quantity order, then `RelId`), the
//!   agreements, the relations that define nothing (`RelId` order), and the checks.
//! - **Pins that share a current.** The ports of one module or board on one net (a buck's
//!   `.vin.neg` and `.vout.neg`), and a physical pin with the pins of no row joined to it in
//!   its part (an IC's GND pin, which its `.vin.neg` and `.sw.neg` are), carry one current
//!   between them: each pin's own equation (Rail's `.neg.current == -.current`) is its share,
//!   and one agreement holds the sum of the shares to the port's sum or the pin's DC current,
//!   in place of an agreement of each share with the whole.
//! - Two definitions whose values are both constant and share no value are an error now
//!   (04 4.2.2); every other agreement is judged with the rest.
//!
//! This file belongs to P2.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use netsmith_elaborate::model::{
    Board, CountId, IExpr, IPiece, InstId, InstKind, OrderId, PinId, PinSource, RelId, SlotId,
};
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::ir::{AggKind, PinKind, RelOp, Ty, Value};
use netsmith_semantics::source::At;
use netsmith_semantics::{Diagnostic, Program};

use super::alias::Aliases;
use super::causal::{self, Cand, Causal, Plan, PortOwners};
use crate::Cx;
use crate::model::quantity::{Held, QDef};
use crate::model::{
    Atom, AtomBox, AtomId, AtomKind, Constraint, ConstraintOf, DcQ, Dom, Graph, Iv, NoDc, Node,
    NodeId, Pins, QId, Quantity, Req, Val,
};

/// The most rounds a circle's intervals are revised (design 2.6): a count of work, never a
/// time.
pub(crate) const CIRCLE_ROUNDS: usize = 64;

/// The graph of `board`, its quantities, atoms, nodes and constraints.
pub(crate) fn build(
    cx: &mut Cx<'_>,
    board: &Board,
    pins: &Pins,
    aliases: &Aliases,
    causal: &Causal,
) -> Graph {
    let program = cx.program();
    let sources = cx.sources();
    let mut b = Builder {
        program,
        sources,
        board,
        pins,
        aliases,
        causal,
        nodes: Vec::new(),
        interned: HashMap::new(),
        atoms: Vec::new(),
        values: vec![None; aliases.groups.len()],
        defs: vec![None; aliases.groups.len()],
        busy: BTreeSet::new(),
        counts: BTreeMap::new(),
        cells: BTreeMap::new(),
        circle_rhs: BTreeMap::new(),
        extra: Vec::new(),
        diagnostics: Vec::new(),
        owners: PortOwners,
        work: 0,
    };
    b.first_atoms();
    for &g in &causal.order {
        b.value(g);
    }
    for g in 0..aliases.groups.len() {
        b.value(g);
    }
    // The circles' equations, once every member has its `Clip`.
    for (members, _) in &causal.circles {
        for &g in members {
            let rhs = match b.causal.quantities[g].plan {
                Plan::Circle { cand: Some(i), .. } => {
                    let cand = b.causal.quantities[g].cands[i].clone();
                    let (node, def) = b.cand(&cand);
                    b.defs[g] = Some(def);
                    node
                }
                _ => {
                    let (node, def) = b.stated(g);
                    b.defs[g] = Some(def);
                    node
                }
            };
            b.circle_rhs.insert(g, rhs);
        }
    }
    let constraints = b.constraints();
    let mut graph = b.graph(constraints);
    let Builder {
        diagnostics,
        work,
        circle_rhs,
        ..
    } = b;
    cx.work.work += work;
    for d in diagnostics {
        cx.report(d);
    }
    for (members, started) in &causal.circles {
        if *started && !solve_circle(cx, &mut graph, members, &circle_rhs) {
            report_empty_circle(cx, board, aliases, causal, members);
        }
    }
    for q in &mut graph.quantities {
        q.atoms = atoms_of(&graph.nodes, q.value);
    }
    graph
}

/// The operands of a node, in order.
pub(crate) fn operands(node: &Node) -> Vec<NodeId> {
    match node {
        Node::Atom(_)
        | Node::Const(_)
        | Node::Dc(_)
        | Node::UpAt(_)
        | Node::LineOn { .. }
        | Node::Pin(_)
        | Node::Clip(_)
        | Node::Absent
        | Node::Unknown(_) => Vec::new(),
        Node::Neg(a) | Node::Not(a) | Node::Given(a) | Node::TimeAt(_, a) => vec![*a],
        Node::Bin(_, a, b) | Node::Tolerance(a, b) | Node::Else(a, b) | Node::CurveRead(a, b) => {
            vec![*a, *b]
        }
        Node::Range(a, b) => a.iter().chain(b.iter()).copied().collect(),
        Node::Math(_, args) => args.clone(),
        Node::Curve(_, points) => points.iter().flat_map(|(x, y)| [*x, *y]).collect(),
        Node::If(c, a, b) => vec![*c, *a, *b],
        Node::Match(on, arms) => std::iter::once(*on)
            .chain(arms.iter().map(|(_, a)| *a))
            .collect(),
        Node::Agg { terms, tail, .. } => terms
            .iter()
            .copied()
            .chain(tail.iter().map(|(_, t)| *t))
            .collect(),
    }
}

/// The atoms `node` reads, in id order (not through `Node::Dc`).
pub(crate) fn atoms_of(nodes: &[Node], node: NodeId) -> Vec<AtomId> {
    let mut seen = BTreeSet::new();
    let mut out = BTreeSet::new();
    let mut todo = vec![node];
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        match &nodes[n.index()] {
            Node::Atom(a) => {
                out.insert(*a);
            }
            other => todo.extend(operands(other)),
        }
    }
    out.into_iter().collect()
}

/// The DC quantities `node` reads, in order (07 4.2.7: a value that reads the analysis's
/// results is worked out from them, `Param::Late`).
pub(crate) fn dc_of(nodes: &[Node], node: NodeId) -> Vec<DcQ> {
    let mut seen = BTreeSet::new();
    let mut out = BTreeSet::new();
    let mut todo = vec![node];
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        match &nodes[n.index()] {
            Node::Dc(q) => {
                out.insert(*q);
            }
            other => todo.extend(operands(other)),
        }
    }
    out.into_iter().collect()
}

/// The pin kinds in the order of the built-in enum `PinKind`'s variants (as the elaborator's
/// `pins.rs` reads them).
const KINDS: [PinKind; 8] = [
    PinKind::Power,
    PinKind::Input,
    PinKind::Output,
    PinKind::Bidirectional,
    PinKind::TriState,
    PinKind::OpenDrain,
    PinKind::Passive,
    PinKind::NoConnect,
];

struct Builder<'a> {
    program: &'a Program,
    sources: &'a netsmith_semantics::Sources,
    board: &'a Board,
    pins: &'a Pins,
    aliases: &'a Aliases,
    causal: &'a Causal,
    nodes: Vec<Node>,
    /// Each shared node by its printed form, which names its operands by id (looked up,
    /// never iterated).
    interned: HashMap<String, NodeId>,
    atoms: Vec<Atom>,
    /// Each quantity's value, once made.
    values: Vec<Option<NodeId>>,
    defs: Vec<Option<QDef>>,
    /// The quantities whose value is being made (a guard against a read of itself).
    busy: BTreeSet<usize>,
    counts: BTreeMap<CountId, AtomId>,
    cells: BTreeMap<(OrderId, usize), AtomId>,
    /// A circle member's equation's side.
    circle_rhs: BTreeMap<usize, NodeId>,
    /// Narrowings of a stated quantity that are not its value: `(quantity, rel)`.
    extra: Vec<(usize, RelId)>,
    diagnostics: Vec<Diagnostic>,
    owners: PortOwners,
    work: u64,
}

impl Builder<'_> {
    fn intern(&mut self, node: Node) -> NodeId {
        self.work += 1;
        let key = format!("{node:?}");
        if let Some(&id) = self.interned.get(&key) {
            return id;
        }
        let id = NodeId::new(self.nodes.len());
        self.nodes.push(node);
        self.interned.insert(key, id);
        id
    }

    fn fresh(&mut self, node: Node) -> NodeId {
        let id = NodeId::new(self.nodes.len());
        self.nodes.push(node);
        id
    }

    fn atom(&mut self, kind: AtomKind, dom: Dom) -> AtomId {
        let id = AtomId::new(self.atoms.len());
        self.atoms.push(Atom { kind, dom });
        id
    }

    fn atom_node(&mut self, a: AtomId) -> NodeId {
        self.intern(Node::Atom(a))
    }

    /// The counts, the cells and the driven pins.
    fn first_atoms(&mut self) {
        let board = self.board;
        for (i, var) in board.counts.iter().enumerate() {
            let c = CountId::new(i);
            if var.same_as.is_some_and(|s| s != c) {
                continue;
            }
            let hi = var.hi.map_or(f64::INFINITY, f64::from);
            let a = self.atom(
                AtomKind::Count(c),
                Dom::Range(Iv {
                    lo: f64::from(var.lo),
                    hi,
                }),
            );
            self.counts.insert(c, a);
        }
        for (i, var) in board.counts.iter().enumerate() {
            if let Some(s) = var.same_as
                && let Some(&a) = self.counts.get(&s)
            {
                self.counts.entry(CountId::new(i)).or_insert(a);
            }
        }
        for (o, order) in board.orders.iter().enumerate() {
            let width = order.columns.iter().map(Vec::len).max().unwrap_or(0);
            for j in 0..width {
                let slot = order
                    .columns
                    .iter()
                    .find_map(|c| c.get(j).copied().flatten());
                let Some(slot) = slot else { continue };
                let dom = match bare(&board.slot(slot).ty) {
                    Ty::Quantity(_) | Ty::Curve { .. } => Dom::Range(Iv::ENTIRE),
                    _ => Dom::States(BTreeSet::new()),
                };
                let a = self.atom(
                    AtomKind::Cell {
                        order: OrderId::new(o),
                        column: j,
                    },
                    dom,
                );
                self.cells.insert((OrderId::new(o), j), a);
            }
        }
        let placed: BTreeSet<PinId> = self.pins.values().copied().collect();
        for (i, pin) in board.pins.iter().enumerate() {
            let id = PinId::new(i);
            let kind = match &pin.source {
                PinSource::Row { table, row, .. } if !placed.contains(&id) => {
                    self.kind(id).or_else(|| self.row_kind(id, *table, *row))
                }
                PinSource::Line(line) => match self.pins.get(line) {
                    Some(&target) => self.kind(id).or_else(|| match &board.pin(target).source {
                        PinSource::Row { table, row, .. } => self.row_kind(target, *table, *row),
                        _ => None,
                    }),
                    None => None,
                },
                _ => None,
            };
            if matches!(
                kind,
                Some(
                    PinKind::Output
                        | PinKind::Bidirectional
                        | PinKind::TriState
                        | PinKind::OpenDrain
                )
            ) {
                self.atom(AtomKind::Driven(id), Dom::States(BTreeSet::from([0, 1])));
            }
        }
    }

    /// The kind the design gives a pin's `.kind`, when it is one variant.
    fn kind(&self, pin: PinId) -> Option<PinKind> {
        let pin_kind = self.program.builtins.pin_kind?;
        let class = self
            .board
            .class(self.board.slot(self.board.pin(pin).kind).class);
        match &class.design {
            netsmith_elaborate::model::Design::Known(Value::Variant(e, v)) if *e == pin_kind => {
                KINDS.get(v.index()).copied()
            }
            netsmith_elaborate::model::Design::Known(Value::Variants(e, set))
                if *e == pin_kind && set.len() == 1 =>
            {
                KINDS.get(set.first()?.index()).copied()
            }
            _ => None,
        }
    }

    /// The kind a pin's row declares.
    fn row_kind(&self, pin: PinId, table: usize, row: usize) -> Option<PinKind> {
        let part = part_of(self.board, self.board.pin(pin).owner)?;
        let def = self.program.def(self.board.inst(part).def);
        def.pins.get(table)?.rows.get(row)?.facts.kind
    }

    fn group_of_slot(&self, s: SlotId) -> usize {
        self.aliases.of_class[self.board.slot(s).class.index()]
    }

    /// The value of quantity `g`.
    fn value(&mut self, g: usize) -> NodeId {
        if let Some(v) = self.values[g] {
            return v;
        }
        if !self.busy.insert(g) {
            // A read of itself the matching did not see: nothing gives it a value.
            let slot = self.rep(g);
            return self.intern(Node::Unknown(slot.into_iter().collect()));
        }
        let plan = &self.causal.quantities[g];
        let (node, def) = match plan.plan.clone() {
            Plan::Def(i) => {
                let cand = plan.cands[i].clone();
                self.cand(&cand)
            }
            Plan::Circle { circle, .. } => {
                let members = self.causal.circles[circle].0.clone();
                for &m in &members {
                    if self.values[m].is_none() {
                        let start = causal::start(self.board, &self.aliases.groups[m])
                            .map_or(Iv::ENTIRE, |(lo, hi)| Iv { lo, hi });
                        let clip = self.fresh(Node::Clip(start));
                        self.values[m] = Some(clip);
                    }
                }
                self.busy.remove(&g);
                return self.values[g].expect("a circle member's clip");
            }
            Plan::Stated => self.stated(g),
            Plan::Absent => (self.intern(Node::Absent), QDef::Absent),
            Plan::Unknown if let Some(v) = self.builtin_default(g) => {
                let node = self.intern(Node::Const(v));
                (node, QDef::Stated(node))
            }
            Plan::Unknown if let Some(ty) = self.unstated_enum(g) => self.discrete(g, &ty),
            Plan::Unknown => {
                let slot = self.rep(g);
                (
                    self.intern(Node::Unknown(slot.into_iter().collect())),
                    QDef::Unknown,
                )
            }
        };
        self.busy.remove(&g);
        self.values[g] = Some(node);
        self.defs[g] = Some(def);
        node
    }

    /// The enum type of quantity `g` when nothing states it and it is not `optional`: it is
    /// every variant (03 rule 8; 14 4.3.2; the owner's decision of 2026-12-22), as
    /// `board(Environment).life` is `Life::New` and `Life::End` on a board that leaves it.
    fn unstated_enum(&self, g: usize) -> Option<Ty> {
        let board = self.board;
        let mut slots = self.aliases.groups[g]
            .classes
            .iter()
            .flat_map(|&c| board.class(c).slots.iter().copied());
        let first = slots.next()?;
        let ty = bare(&board.slot(first).ty).clone();
        let either = self.aliases.groups[g].classes.iter().all(|&c| {
            matches!(
                board.class(c).design,
                netsmith_elaborate::model::Design::Either
            )
        });
        let optional = std::iter::once(first)
            .chain(slots)
            .any(|s| board.slot(s).optional);
        (matches!(ty, Ty::Enum(_)) && either && !optional).then_some(ty)
    }

    /// The default of 12 2.1 of a part's built-in member nothing states (`.fitted` is
    /// `true`): the stages after the checker give it (`netsmith_semantics::builtins`). A
    /// `.label`'s is a template, the judge's to render.
    fn builtin_default(&self, g: usize) -> Option<Value> {
        let board = self.board;
        let program = self.program;
        self.aliases.groups[g].classes.iter().find_map(|&c| {
            board.class(c).slots.iter().find_map(|&s| {
                let slot = board.slot(s);
                let owner = board.inst(slot.owner);
                if slot.pin.is_some() || owner.kind != InstKind::Part {
                    return None;
                }
                let member = program.member(owner.def, slot.member);
                let builtin = match member.origin {
                    netsmith_semantics::ir::Origin::BuiltIn => true,
                    netsmith_semantics::ir::Origin::Inherited { from, .. } => {
                        Some(from) == program.builtins.part
                    }
                    _ => false,
                };
                if !builtin || member.name == "label" {
                    return None;
                }
                netsmith_semantics::default_of(program, &member.name)
            })
        })
    }

    /// The slot a message names for quantity `g`: its first that is no pin's built-in.
    fn rep(&self, g: usize) -> Option<SlotId> {
        let slots = || {
            self.aliases.groups[g]
                .classes
                .iter()
                .flat_map(|&c| self.board.class(c).slots.iter().copied())
        };
        slots()
            .find(|&s| self.board.slot(s).pin.is_none())
            .or_else(|| slots().next())
    }

    /// A candidate's node, and the definition it makes.
    fn cand(&mut self, cand: &Cand) -> (NodeId, QDef) {
        match cand {
            Cand::Fixed(slot) => {
                let node = self.fixed(*slot);
                (node, QDef::Fixed(node))
            }
            Cand::Cell { order, column } => {
                let a = self.cells[&(*order, *column)];
                (self.atom_node(a), QDef::Atom(a))
            }
            Cand::Equation(r) => {
                let node = self.expr(&self.board.relations[r.index()].right);
                (node, QDef::Equation(*r, node))
            }
            Cand::Guarded(rels) => {
                let node = self.guarded(rels);
                (node, QDef::Guarded(rels.clone(), node))
            }
            Cand::PortSum(pin) => {
                let node = self.port_sum(*pin);
                (node, QDef::PortSum(*pin, node))
            }
            Cand::Dc(q) => (self.intern(Node::Dc(*q)), QDef::Dc(*q)),
        }
    }

    /// What the board's structure fixes a slot at: a pin's `.net` is its net's name, a placed
    /// line's `.pin` its pin.
    fn fixed(&mut self, slot: SlotId) -> NodeId {
        let board = self.board;
        if let Some(pin) = board.pins.iter().find(|p| p.net_name == slot) {
            let name = board.net(pin.net).name.text().to_string();
            return self.intern(Node::Const(Value::Text(name)));
        }
        let placed = board
            .lines
            .iter()
            .enumerate()
            .find(|(_, l)| l.pin_slot == slot)
            .and_then(|(i, _)| self.pins.get(&netsmith_elaborate::model::LineId::new(i)));
        match placed {
            Some(&pin) => self.intern(Node::Pin(pin)),
            None => self.intern(Node::Unknown(vec![slot])),
        }
    }

    /// Equations in arms the solver decides: each where its guard holds, and where none does
    /// not given for an `optional` member, unknown for another (11 4.1.4).
    fn guarded(&mut self, rels: &[RelId]) -> NodeId {
        let board = self.board;
        let left = match board.relations[rels[0].index()].left {
            IExpr::Slot(s) => Some(s),
            _ => None,
        };
        let mut value = match left {
            Some(s) if board.slot(s).optional => self.intern(Node::Absent),
            s => self.intern(Node::Unknown(s.into_iter().collect())),
        };
        for r in rels.iter().rev() {
            let r = &board.relations[r.index()];
            let rhs = self.expr(&r.right);
            let guard = match &r.guard {
                Some(g) => self.expr(g),
                None => self.intern(Node::Const(Value::Bool(true))),
            };
            value = self.intern(Node::If(guard, rhs, value));
        }
        value
    }

    /// A port's current: the sum of its part pins', negated for a board's own bundle.
    ///
    /// When the DC analysis gives every one of those pins' currents, the port's is the
    /// analysis's too, which sums them at each of its solutions: on a board of a system, what
    /// the board's regulator gives and what its connector carries to the other board cancel
    /// there, where the sum of their two ranges straddles zero and fails a narrowing such as
    /// `.output.current &= 0mA..50mA`.
    fn port_sum(&mut self, port: PinId) -> NodeId {
        let terms = causal::port_terms(self.board, &self.owners, port);
        let mut explicit = Vec::new();
        // One pin's current is its sum already.
        let mut all_dc =
            terms.len() > 1 && !self.causal.linked_nets.contains(&self.board.pin(port).net);
        for (p, mult) in terms {
            let current = self.board.pin(p).current;
            let node = self.expr(&IExpr::Slot(current));
            all_dc &= mult.is_one()
                && matches!(self.nodes[node.index()], Node::Dc(DcQ::PinCurrent(q)) if q == p);
            if mult.is_one() {
                explicit.push(node);
            } else {
                let tail = self.intern(Node::Agg {
                    kind: AggKind::Sum,
                    terms: Vec::new(),
                    tail: Some((mult, node)),
                });
                explicit.push(tail);
            }
        }
        if all_dc {
            return self.intern(Node::Dc(DcQ::PinCurrent(port)));
        }
        let sum = self.intern(Node::Agg {
            kind: AggKind::Sum,
            terms: explicit,
            tail: None,
        });
        if causal::board_port(self.board, &self.owners, port) {
            self.intern(Node::Neg(sum))
        } else {
            sum
        }
    }

    /// The value of a quantity with no definition, from its narrowings and its default
    /// (04 4.1.2, 4.1.4, 4.4.1; 11 4.1.4).
    fn stated(&mut self, g: usize) -> (NodeId, QDef) {
        let board = self.board;
        let group = &self.aliases.groups[g];
        let first_slot = group
            .classes
            .iter()
            .find_map(|&c| board.class(c).slots.first().copied());
        let ty = first_slot.map_or(Ty::Error, |s| bare(&board.slot(s).ty).clone());
        if !matches!(ty, Ty::Quantity(_) | Ty::Curve { .. }) {
            return self.discrete(g, &ty);
        }
        let rels = self.causal.quantities[g].stated.clone();
        let mut consts: Vec<(RelId, Value)> = Vec::new();
        let mut exprs: Vec<RelId> = Vec::new();
        let mut arms: Vec<RelId> = Vec::new();
        let mut defaults: Vec<RelId> = Vec::new();
        for rel in rels {
            let r = &board.relations[rel.index()];
            if r.guard.is_some() {
                if r.op == RelOp::Default {
                    defaults.push(rel);
                } else {
                    arms.push(rel);
                }
                continue;
            }
            match &r.right {
                IExpr::Const(v) => consts.push((rel, v.clone())),
                _ => exprs.push(rel),
            }
        }
        arms.extend(defaults);
        // The unconditional narrowings intersected: an atom.
        let class = group
            .classes
            .iter()
            .copied()
            .find(|&c| !board.class(c).narrowings.is_empty() || board.class(c).default.is_some())
            .or(group.classes.first().copied());
        let mut base_value: Option<Value> = None;
        for (rel, v) in &consts {
            base_value = match base_value {
                None => Some(v.clone()),
                Some(cur) => match intersect(&cur, v) {
                    Some(x) => Some(x),
                    None => {
                        self.contradiction(g, consts[0].0, *rel);
                        Some(cur)
                    }
                },
            };
        }
        let mut atom_only = None;
        let base = match (&base_value, exprs.first()) {
            (Some(v), _) => {
                let (node, a) = self.stated_atom(class, v);
                atom_only = a;
                for &rel in &exprs {
                    self.extra.push((g, rel));
                }
                Some(node)
            }
            (None, Some(&rel)) => {
                for &other in &exprs[1..] {
                    self.extra.push((g, other));
                }
                Some(self.expr(&board.relations[rel.index()].right))
            }
            (None, None) => None,
        };
        let mut value = match base {
            Some(n) => n,
            None => {
                let slot = self.rep(g);
                self.intern(Node::Unknown(slot.into_iter().collect()))
            }
        };
        if arms.is_empty() {
            return match atom_only {
                Some(a) => (value, QDef::Atom(a)),
                None => (value, QDef::Stated(value)),
            };
        }
        for &rel in arms.iter().rev() {
            let r = &board.relations[rel.index()];
            let arm = match (&r.right, &base_value) {
                (IExpr::Const(v), base) => {
                    let v = match base {
                        Some(b) => intersect(b, v).unwrap_or_else(|| v.clone()),
                        None => v.clone(),
                    };
                    self.stated_atom(class, &v).0
                }
                (e, _) => self.expr(e),
            };
            let guard = match &r.guard {
                Some(gd) => self.expr(gd),
                None => self.intern(Node::Const(Value::Bool(true))),
            };
            value = self.intern(Node::If(guard, arm, value));
        }
        (value, QDef::Stated(value))
    }

    /// A stated constant as an atom (a range) or atoms (a curve's points); its node, and the
    /// atom when it is one.
    fn stated_atom(
        &mut self,
        class: Option<netsmith_elaborate::model::ClassId>,
        v: &Value,
    ) -> (NodeId, Option<AtomId>) {
        let Some(class) = class else {
            return (self.intern(Node::Const(v.clone())), None);
        };
        match v {
            Value::Range(r) => {
                let a = self.atom(AtomKind::Stated(class), Dom::Range(iv(r)));
                (self.atom_node(a), Some(a))
            }
            Value::Curve(kind, points) => {
                let mut nodes = Vec::new();
                for (i, (x, y)) in points.iter().enumerate() {
                    let xn = self.intern(Node::Const(Value::Range(*x)));
                    let a = self.atom(AtomKind::CurvePoint { class, point: i }, Dom::Range(iv(y)));
                    let yn = self.atom_node(a);
                    nodes.push((xn, yn));
                }
                (self.intern(Node::Curve(*kind, nodes)), None)
            }
            other => (self.intern(Node::Const(other.clone())), None),
        }
    }

    /// A `Bool`, an enum, a text or a pin nothing defines: what the design says of it.
    fn discrete(&mut self, g: usize, ty: &Ty) -> (NodeId, QDef) {
        use netsmith_elaborate::model::Design;
        let board = self.board;
        let group = &self.aliases.groups[g];
        let mut known: Option<Value> = None;
        let mut either: Option<netsmith_elaborate::model::ClassId> = None;
        for &c in &group.classes {
            let class = board.class(c);
            // An enum nothing states is every variant (03 rule 8); a `Bool` is the solver's
            // only where it is stated.
            let stated = !class.narrowings.is_empty()
                || class.default.is_some()
                || matches!(ty, Ty::Enum(_));
            match &class.design {
                Design::Known(v) => {
                    known.get_or_insert_with(|| v.clone());
                }
                Design::Either if stated => {
                    either.get_or_insert(c);
                }
                _ => {}
            }
        }
        if let Some(c) = either
            && let Some(states) = self.states(c, ty)
        {
            let kind = match ty {
                Ty::Enum(e) => AtomKind::EitherOf(c, *e),
                _ => AtomKind::Either(c),
            };
            let a = self.atom(kind, Dom::States(states));
            return (self.atom_node(a), QDef::Atom(a));
        }
        match known {
            Some(v) => {
                let node = self.intern(Node::Const(v));
                (node, QDef::Stated(node))
            }
            None => {
                let slot = self.rep(g);
                (
                    self.intern(Node::Unknown(slot.into_iter().collect())),
                    QDef::Unknown,
                )
            }
        }
    }

    /// The states an either `Bool` or enum class may be in.
    fn states(&self, c: netsmith_elaborate::model::ClassId, ty: &Ty) -> Option<BTreeSet<u32>> {
        let narrowed = &self.board.class(c).narrowed;
        match ty {
            Ty::Bool => Some(match narrowed {
                Some(Value::Bool(b)) => BTreeSet::from([u32::from(*b)]),
                _ => BTreeSet::from([0, 1]),
            }),
            Ty::Enum(e) => Some(match narrowed {
                Some(Value::Variant(_, v)) => BTreeSet::from([v.0]),
                Some(Value::Variants(_, set)) => set.iter().map(|v| v.0).collect(),
                _ => (0..self.program.enum_(*e).variants.len() as u32).collect(),
            }),
            _ => None,
        }
    }

    /// Reports two stated narrowings of one quantity that do not overlap (04 4.1.1), in the
    /// elaborator's words.
    fn contradiction(&mut self, g: usize, first: RelId, second: RelId) {
        let board = self.board;
        let (a, b) = (
            &board.relations[first.index()],
            &board.relations[second.index()],
        );
        let ty = self.rep(g).map_or(Ty::Error, |s| board.slot(s).ty.clone());
        let shown = |e: &IExpr| match e {
            IExpr::Const(v) => netsmith_semantics::display::value(self.program, v, &ty),
            _ => String::new(),
        };
        let path = match a.left {
            IExpr::Slot(s) => crate::messages::slot_path(self.program, board, s),
            _ => String::new(),
        };
        self.diagnostics.push(
            Diagnostic::error(
                CONTRADICTION,
                b.written.at,
                format!(
                    "contradiction on `{path}`: {} {} and {} {} do not overlap",
                    shown(&a.right),
                    crate::messages::line(self.sources, a.written.at, a.written.at),
                    shown(&b.right),
                    crate::messages::line(self.sources, a.written.at, b.written.at),
                ),
            )
            .with_related(a.written.at, "the first narrowing"),
        );
    }

    /// `e` as a node.
    fn expr(&mut self, e: &IExpr) -> NodeId {
        self.work += 1;
        let node = match e {
            IExpr::Const(v) => Node::Const(v.clone()),
            IExpr::Slot(s) => {
                let g = self.group_of_slot(*s);
                let v = self.value(g);
                if matches!(self.nodes[v.index()], Node::Unknown(_)) {
                    Node::Unknown(vec![*s])
                } else {
                    return v;
                }
            }
            IExpr::Count(c) => match self.counts.get(c) {
                Some(&a) => Node::Atom(a),
                None => Node::Unknown(Vec::new()),
            },
            IExpr::Absent => Node::Absent,
            IExpr::Pin(p) => Node::Pin(*p),
            IExpr::Neg(a) => Node::Neg(self.expr(a)),
            IExpr::Not(a) => Node::Not(self.expr(a)),
            IExpr::Bin(op, a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                Node::Bin(*op, a, b)
            }
            IExpr::Range(a, b) => {
                let a = a.as_ref().map(|x| self.expr(x));
                let b = b.as_ref().map(|x| self.expr(x));
                Node::Range(a, b)
            }
            IExpr::Tolerance(a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                Node::Tolerance(a, b)
            }
            IExpr::Else(a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                Node::Else(a, b)
            }
            IExpr::Given(a) => Node::Given(self.expr(a)),
            IExpr::Math(f, args) => Node::Math(*f, args.iter().map(|a| self.expr(a)).collect()),
            IExpr::Curve(kind, points) => Node::Curve(
                *kind,
                points
                    .iter()
                    .map(|(x, y)| (self.expr(x), self.expr(y)))
                    .collect(),
            ),
            IExpr::CurveRead(c, x) => {
                let (c, x) = (self.expr(c), self.expr(x));
                Node::CurveRead(c, x)
            }
            IExpr::If(c, a, b) => {
                let (c, a, b) = (self.expr(c), self.expr(a), self.expr(b));
                Node::If(c, a, b)
            }
            IExpr::Match(on, arms) => {
                let on = self.expr(on);
                let arms = arms
                    .iter()
                    .map(|(vs, a)| (vs.clone(), self.expr(a)))
                    .collect();
                Node::Match(on, arms)
            }
            IExpr::Agg { kind, terms, tail } => {
                let terms = terms.iter().map(|t| self.expr(t)).collect();
                let tail = tail.as_ref().map(|(m, t)| (m.clone(), self.expr(t)));
                Node::Agg {
                    kind: *kind,
                    terms,
                    tail,
                }
            }
            IExpr::Voltage(a, b) => {
                if let Some(&g) = self.aliases.of_voltage.get(&(*a, *b)) {
                    return self.value(g);
                }
                if let Some(&g) = self.aliases.of_voltage.get(&(*b, *a)) {
                    let v = self.value(g);
                    Node::Neg(v)
                } else {
                    Node::Dc(DcQ::Voltage(*a, *b))
                }
            }
            IExpr::UpAt(n) => Node::UpAt(*n),
            IExpr::TimeAt(n, v) => Node::TimeAt(*n, self.expr(v)),
            IExpr::LineOn { line, pin } => match self.pins.get(line) {
                Some(placed) => Node::Const(Value::Bool(placed == pin)),
                None => Node::LineOn {
                    line: *line,
                    pin: *pin,
                },
            },
            // A text with parts (a `.label`) is the judge's to render (12 4.1.5).
            IExpr::Template(pieces) => {
                for p in pieces {
                    if let IPiece::Expr(e) = p {
                        self.expr(e);
                    }
                }
                Node::Unknown(Vec::new())
            }
            IExpr::Pending(_) | IExpr::Unknown => Node::Unknown(Vec::new()),
        };
        self.intern(node)
    }

    /// The constraints (design 4.4.1).
    fn constraints(&mut self) -> Vec<Constraint> {
        let board = self.board;
        let mut out = Vec::new();
        // The requirements.
        let mut required: Vec<(usize, Req)> = Vec::new();
        for (g, plan) in self.causal.quantities.iter().enumerate() {
            for r in &plan.requirements {
                required.push((g, r.clone()));
            }
        }
        for &(g, rel) in &self.extra {
            if let IExpr::Slot(slot) = board.relations[rel.index()].left {
                required.push((g, Req { rel, slot }));
            }
        }
        for (g, req) in required {
            let r = &board.relations[req.rel.index()];
            let left = self.value(g);
            let right = self.expr(&r.right);
            let guard = r.guard.as_ref().map(|gd| self.expr(gd));
            out.push(Constraint {
                origin: ConstraintOf::Requirement(req),
                op: RelOp::Narrow,
                left,
                right,
                guard,
            });
        }
        // The agreements. Pins that share one current (the ports of one owner on one net, a
        // physical pin and the pins joined to it in its part) are held together: the sum of
        // their equations is the current they share, not each alone.
        let shared = self.shared_currents();
        let in_shared: BTreeSet<usize> = shared.iter().flat_map(|(m, _)| m.clone()).collect();
        let total_cand = |c: &Cand| matches!(c, Cand::PortSum(_) | Cand::Dc(DcQ::PinCurrent(_)));
        let mut equations: BTreeSet<RelId> = BTreeSet::new();
        for g in 0..self.causal.quantities.len() {
            let plan = &self.causal.quantities[g];
            for c in &plan.cands {
                match c {
                    Cand::Equation(r) => {
                        equations.insert(*r);
                    }
                    Cand::Guarded(rels) => equations.extend(rels.iter().copied()),
                    _ => {}
                }
            }
            let chosen = match plan.plan {
                Plan::Def(i) => i,
                Plan::Circle { cand: Some(i), .. } => i,
                _ => continue,
            };
            let others: Vec<Cand> = plan
                .cands
                .iter()
                .enumerate()
                .filter(|(i, c)| *i != chosen && !matches!(c, Cand::Fixed(_)))
                .map(|(_, c)| c.clone())
                .collect();
            let first = plan.cands[chosen].clone();
            for other in others {
                if in_shared.contains(&g)
                    && (total_cand(&first) || total_cand(&other))
                    && (matches!(first, Cand::Equation(_)) || matches!(other, Cand::Equation(_)))
                {
                    continue;
                }
                let left = self.value(g);
                let (right, _) = self.cand(&other);
                let rel = match &other {
                    Cand::Equation(r) => Some(*r),
                    Cand::Guarded(rels) => rels.first().copied(),
                    _ => None,
                };
                if self.disagree(g, &first, &other, left, right) {
                    continue;
                }
                out.push(Constraint {
                    origin: ConstraintOf::Agreement {
                        quantity: QId::new(g),
                        rel,
                    },
                    op: RelOp::Equate,
                    left,
                    right,
                    guard: None,
                });
            }
        }
        for (members, total) in shared {
            let mut shares = Vec::new();
            for &g in &members {
                let eq = self.causal.quantities[g]
                    .cands
                    .iter()
                    .find(|c| matches!(c, Cand::Equation(_)))
                    .cloned();
                // A pin with no equation of its own leaves the shares unknown: no agreement.
                let Some(eq) = eq else {
                    shares.clear();
                    break;
                };
                shares.push(self.cand(&eq).0);
            }
            if shares.is_empty() {
                continue;
            }
            let left = self.intern(Node::Agg {
                kind: AggKind::Sum,
                terms: shares,
                tail: None,
            });
            let (right, _) = self.cand(&total);
            out.push(Constraint {
                origin: ConstraintOf::Agreement {
                    quantity: QId::new(members[0]),
                    rel: None,
                },
                op: RelOp::Equate,
                left,
                right,
                guard: None,
            });
        }
        // The relations that define nothing.
        for (i, r) in board.relations.iter().enumerate() {
            let rel = RelId::new(i);
            if r.case.is_some() {
                continue;
            }
            let keep = match r.op {
                RelOp::AtMost | RelOp::AtLeast => true,
                RelOp::Equate => !self.aliases.rels.contains(&rel) && !equations.contains(&rel),
                RelOp::Narrow | RelOp::Default => false,
            };
            if !keep {
                continue;
            }
            let left = self.expr(&r.left);
            let right = self.expr(&r.right);
            let guard = r.guard.as_ref().map(|gd| self.expr(gd));
            out.push(Constraint {
                origin: ConstraintOf::Relation(rel),
                op: r.op,
                left,
                right,
                guard,
            });
        }
        // The checks.
        let yes = self.intern(Node::Const(Value::Bool(true)));
        for (i, check) in board.checks.iter().enumerate() {
            let left = self.expr(&check.cond);
            let guard = check.guard.as_ref().map(|gd| self.expr(gd));
            out.push(Constraint {
                origin: ConstraintOf::Check(netsmith_elaborate::model::CheckId::new(i)),
                op: RelOp::Equate,
                left,
                right: yes,
                guard,
            });
        }
        out
    }

    /// The quantities of pins that share one current, each set with what gives that current:
    /// the ports of one module or board on one net (their sum, elaborate Q14), and a
    /// physical pin with the pins of no row joined to it in its part (the DC analysis's
    /// current of the physical pin). Only sets of two or more quantities.
    fn shared_currents(&self) -> Vec<(Vec<usize>, Cand)> {
        let board = self.board;
        let mut out = Vec::new();
        let mut ports: BTreeMap<
            (InstId, netsmith_elaborate::model::NetId),
            (BTreeSet<usize>, PinId),
        > = BTreeMap::new();
        for (i, pin) in board.pins.iter().enumerate() {
            let p = PinId::new(i);
            if !matches!(pin.source, PinSource::Port) {
                continue;
            }
            let g = self.group_of_slot(pin.current);
            if !self.causal.quantities[g].cands.contains(&Cand::PortSum(p)) {
                continue;
            }
            let Some(owner) = self.owners.owner(board, pin.owner) else {
                continue;
            };
            ports
                .entry((owner, pin.net))
                .or_insert_with(|| (BTreeSet::new(), p))
                .0
                .insert(g);
        }
        for (members, p) in ports.into_values() {
            if members.len() > 1 {
                out.push((members.into_iter().collect(), Cand::PortSum(p)));
            }
        }
        for (phys, aliases) in causal::shared_physical(board) {
            let total = Cand::Dc(DcQ::PinCurrent(phys));
            let g = self.group_of_slot(board.pin(phys).current);
            if !self.causal.quantities[g].cands.contains(&total) {
                continue;
            }
            let mut members = BTreeSet::from([g]);
            members.extend(
                aliases
                    .iter()
                    .map(|&a| self.group_of_slot(board.pin(a).current)),
            );
            if members.len() > 1 {
                let mut members: Vec<usize> = members.into_iter().collect();
                // The physical pin's quantity first: the agreement is named after it.
                members.retain(|&m| m != g);
                members.insert(0, g);
                out.push((members, total));
            }
        }
        out
    }

    /// Whether two definitions of quantity `g` are constants that share no value, which is
    /// reported now (04 4.2.2).
    fn disagree(&mut self, g: usize, first: &Cand, other: &Cand, a: NodeId, b: NodeId) -> bool {
        let (Some(x), Some(y)) = (self.constant(a), self.constant(b)) else {
            return false;
        };
        if x.lo.max(y.lo) <= x.hi.min(y.hi) {
            return false;
        }
        let board = self.board;
        let Some(slot) = self.rep(g) else {
            return false;
        };
        let Ty::Quantity(q) = *bare(&board.slot(slot).ty) else {
            return false;
        };
        let at_of = |c: &Cand| match c {
            Cand::Equation(r) => Some(board.relations[r.index()].written.at),
            Cand::Guarded(rels) => rels.first().map(|r| board.relations[r.index()].written.at),
            _ => None,
        };
        let (fa, oa) = (at_of(first), at_of(other));
        let Some(at) = oa.or(fa) else { return false };
        let head = fa.or(oa).unwrap_or(at);
        let sources = self.sources;
        let place = |c: &Cand, at: Option<At>| match at {
            Some(at) => crate::messages::line(sources, head, at),
            None => match c {
                Cand::Cell { .. } => "(its row)".to_string(),
                Cand::PortSum(_) => "(the sum of its pins)".to_string(),
                _ => "(the operating point)".to_string(),
            },
        };
        let path = crate::messages::slot_path(self.program, board, slot);
        let message = format!(
            "the equations of `{path}` share no value: {} {} and {} {}",
            crate::messages::range(x, q),
            place(first, fa),
            crate::messages::range(y, q),
            place(other, oa),
        );
        let mut d = Diagnostic::error(AGREE, at, message);
        if let (Some(fa), Some(_)) = (fa, oa) {
            d = d.with_related(fa, "the first equation");
        }
        self.diagnostics.push(d);
        true
    }

    /// A node's value when it is a constant range or a stated point.
    fn constant(&self, n: NodeId) -> Option<Iv> {
        match &self.nodes[n.index()] {
            Node::Const(Value::Range(r)) => Some(iv(r)),
            Node::Atom(a) => match (&self.atoms[a.index()].kind, &self.atoms[a.index()].dom) {
                (AtomKind::Stated(_), Dom::Range(x)) => Some(*x),
                _ => None,
            },
            _ => None,
        }
    }

    fn graph(&mut self, constraints: Vec<Constraint>) -> Graph {
        let board = self.board;
        let aliases = self.aliases;
        let mut quantities = Vec::with_capacity(aliases.groups.len());
        for (g, group) in aliases.groups.iter().enumerate() {
            let mut slots: Vec<SlotId> = group
                .classes
                .iter()
                .flat_map(|&c| board.class(c).slots.iter().copied())
                .collect();
            slots.sort();
            let worked_out = slots
                .iter()
                .copied()
                .filter(|s| aliases.worked_slots.contains(s))
                .collect();
            quantities.push(Quantity {
                slots,
                worked_out,
                def: self.defs[g].clone().unwrap_or(QDef::Unknown),
                requirements: self.causal.quantities[g].requirements.clone(),
                atoms: Vec::new(),
                value: self.values[g].expect("every quantity has a value"),
                voltages: group.voltages.clone(),
            });
        }
        let of_slot = board
            .slots
            .iter()
            .map(|s| QId::new(aliases.of_class[s.class.index()]))
            .collect();
        let held = aliases
            .held
            .iter()
            .map(|(&(pos, neg), &by)| Held {
                pos,
                neg,
                by,
                quantity: aliases.of_voltage.get(&(pos, neg)).map(|&g| QId::new(g)),
            })
            .collect();
        let voltages = aliases
            .of_voltage
            .iter()
            .map(|(&pair, &g)| (pair, QId::new(g)))
            .collect();
        let circles = self
            .causal
            .circles
            .iter()
            .map(|(m, _)| m.iter().map(|&g| QId::new(g)).collect())
            .collect();
        Graph {
            quantities,
            atoms: std::mem::take(&mut self.atoms),
            nodes: std::mem::take(&mut self.nodes),
            of_slot,
            constraints,
            held,
            fed: aliases.fed.iter().copied().collect(),
            voltages,
            circles,
            times: BTreeMap::new(),
            differences: BTreeMap::new(),
        }
    }
}

/// The rule of two definitions of one quantity that share no value (04 4.2.2).
pub(crate) const AGREE: &str = "04-agree";
/// The elaborator's rule of two narrowings that do not overlap (04 4.1.1).
pub(crate) const CONTRADICTION: &str = "04-contradiction";

/// Solves a circle of equations as intervals (design 2.6): each round, each member's
/// interval is intersected with what its equation gives over the atoms' domains, until no
/// end moves or [`CIRCLE_ROUNDS`] are spent. `false` when an intersection is empty: the
/// rounds are sound, so no value inside the narrowings holds every equation.
fn solve_circle(
    cx: &mut Cx<'_>,
    graph: &mut Graph,
    members: &[usize],
    rhs: &BTreeMap<usize, NodeId>,
) -> bool {
    let sub = AtomBox {
        doms: graph.atoms.iter().map(|a| a.dom.clone()).collect(),
    };
    for _ in 0..CIRCLE_ROUNDS {
        let mut moved = false;
        for &g in members {
            let clip = graph.quantities[g].value;
            let Node::Clip(cur) = graph.nodes[clip.index()] else {
                continue;
            };
            let Some(&side) = rhs.get(&g) else { continue };
            cx.work.work += 1;
            let Val::Num(b) = crate::eval::expr::eval(graph, side, &sub, &mut NoDc, &mut cx.work)
            else {
                continue;
            };
            let (lo, hi) = (cur.lo.max(b.outer.lo), cur.hi.min(b.outer.hi));
            if lo > hi {
                return false;
            }
            let near = |a: f64, b: f64| {
                a == b
                    || (a.is_finite()
                        && b.is_finite()
                        && (a - b).abs() <= 1e-12 * a.abs().max(b.abs()))
            };
            if !near(lo, cur.lo) || !near(hi, cur.hi) {
                graph.nodes[clip.index()] = Node::Clip(Iv { lo, hi });
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    true
}

/// Reports a circle whose equations share no value inside its narrowings: ``these equations
/// share no value inside their narrowings: `.a` (line 4) and `.b` (line 5)`` (wording awaits
/// the owner's review).
fn report_empty_circle(
    cx: &mut Cx<'_>,
    board: &Board,
    aliases: &Aliases,
    causal: &Causal,
    members: &[usize],
) {
    let Some((at, list)) = causal::circle_list(cx, board, aliases, &causal.quantities, members)
    else {
        return;
    };
    let message = format!("these equations share no value inside their narrowings: {list}");
    cx.report(Diagnostic::error(causal::CIRCLE, at, message));
}

/// A type with its `optional` taken off.
fn bare(ty: &Ty) -> &Ty {
    match ty {
        Ty::Optional(t) => bare(t),
        t => t,
    }
}

/// A constant range as an interval, an open end infinite.
fn iv(r: &ConstRange) -> Iv {
    Iv {
        lo: r.lo.unwrap_or(f64::NEG_INFINITY),
        hi: r.hi.unwrap_or(f64::INFINITY),
    }
}

/// Two constants intersected, exactly: `None` when they share no value.
fn intersect(a: &Value, b: &Value) -> Option<Value> {
    match (a, b) {
        (Value::Range(x), Value::Range(y)) => {
            let lo = match (x.lo, y.lo) {
                (Some(p), Some(q)) => Some(p.max(q)),
                (p, q) => p.or(q),
            };
            let hi = match (x.hi, y.hi) {
                (Some(p), Some(q)) => Some(p.min(q)),
                (p, q) => p.or(q),
            };
            if let (Some(l), Some(h)) = (lo, hi)
                && l > h
            {
                return None;
            }
            Some(Value::Range(ConstRange { lo, hi }))
        }
        (Value::Variants(e, x), Value::Variants(_, y)) => {
            let both: BTreeSet<_> = x.intersection(y).copied().collect();
            (!both.is_empty()).then_some(Value::Variants(*e, both))
        }
        (Value::Variants(_, x), Value::Variant(e, v))
        | (Value::Variant(e, v), Value::Variants(_, x)) => {
            x.contains(v).then_some(Value::Variant(*e, *v))
        }
        (x, y) => (x == y).then(|| x.clone()),
    }
}

/// The part a pin of instance `inst` belongs to, through interfaces and offers.
fn part_of(board: &Board, inst: InstId) -> Option<InstId> {
    let mut cur = inst;
    loop {
        let i = board.inst(cur);
        match i.kind {
            InstKind::Part | InstKind::Contract => return Some(cur),
            InstKind::Interface | InstKind::Offer => cur = i.parent?.0,
            _ => return None,
        }
    }
}
