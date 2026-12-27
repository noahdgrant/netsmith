//! Joins become nets (05 4.1–4.5; 06 4.3.1; design 3.2): union-find over the pin nodes by
//! every join's pairs, the chains' terminals (`chains::build`) and every alias, then one
//! [`Net`](crate::model::Net) per set, named by a `.net` narrowing, a default in force, or the
//! part pin of it whose path sorts first, and marked a boundary when it carries a pin of a bundle the board declares.
//!
//! - **Which statements count.** A join, a chain or a `.net` narrowing counts when it is
//!   unconditional or every arm around it is taken ([`active`]); one in an arm the flow left
//!   "either" is the flow's error (11 4.3.6), and a case's statements are kept apart (14
//!   4.1.2).
//! - **Pairs.** Each pair of `Join::pairs` resolves to two pins (one union), two groups
//!   (member `[i]` with member `[i]`, the tail with the tail, `groups::pair`), or two
//!   interface instances (a group of interfaces joined to a group is one pair: their pins pair
//!   by member, less `own`). Two tails joined tie their counts (`CountVar::same_as`); two
//!   groups that cannot pair `[i]` with `[i]` for every count (different fixed counts, a tail
//!   on one side only, tails from different indexes) are 05's strict join.
//!   The checker has expanded every whole join and every join by name already (05 4.2.2).
//! - **Offers taken by joins** (open question 15). Each join or chain that names a `Pin` pool
//!   offer directly (`.reg.control ~ .u.gpio`) takes one instance of it, as a declaration
//!   would: the first the offer's own line node, each later one a new line of the offer.
//! - **Aliases** (07 4.1.4). A part's pin with no row that its part joins to a pin with one
//!   becomes `PinSource::Alias` of that pin.
//! - **Nets** are made in the order of their first pin in the board's depth-first order of
//!   declaration (`tree_order`), whatever round of the tree made it; a net's pins are in that
//!   order too.
//! - **Names** (05 4.5): every `&=` and `?=` of a pin's `.net` to a constant text, grouped by
//!   the net. Two different narrowings are 05's error (row 3 of design 1.2), two different
//!   defaults 04's (04 4.4.3; the same text twice is one). The name is the first narrowing,
//!   else the default in force, else `net-` and the path of the net's part pin whose path
//!   sorts first ([`naming_pin`]; open question 6: no tail, no port), so statement order never
//!   moves a name.
//! - **Boundaries** (open question 14): a net that carries a `Port` pin of a bundle the board
//!   declares itself.
//!
//! **How this meets the flow.** The flow's classes are built before the nets, so once the
//! union-find is done this file merges the `.net` slots of each net into one class
//! (`classes::merge`; design 3.3), which `flow::record` then reads. This file reads the `.net`
//! narrowings and defaults itself, and it alone reports their two faults: the flow leaves
//! the `.net` slots (a pin's built-in member `net`) out of its contradiction and two-defaults
//! rules, so no fault is reported twice.
//!
//! Rules: 05's two names on one net (row 3 of design 1.2), two nets of one board with one
//! name (the owner, 2026-12-22), 04's two defaults for `.net`, and 05's strict join for two
//! groups whose counts a member gives.
//!
//! This file belongs to EP2.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ir::walk::Section;
use netsmith_semantics::ir::{Link, OfferPlacement, Place, Program, RelOp, Stmt, TExprKind, Value};
use netsmith_semantics::source::At;

use crate::chains;
use crate::classes;
use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::messages;
use crate::model::{
    Board, CountId, CountRef, Group, InstId, InstKind, Mult, Net, NetId, NetName, PinId, PinSource,
    SlotId, Slotted,
};
use crate::places::{self, Resolved};
use crate::system;
use crate::tree::{self, ArmState};
use crate::uf::UnionFind;

/// Joined pins that name their net differently (05 4.5.3; row 3 of design 1.2).
pub const TWO_NAMES: &str = "05-two-net-names";

/// Two different defaults on the `.net` of pins on one net (04 4.4.3): the checker's rule
/// across definitions.
pub const TWO_DEFAULTS: &str = "04-two-defaults";

/// Two nets of one board, not joined, with one name (the owner, 2026-12-22).
pub const ONE_NAME_TWO_NETS: &str = "05-one-name-two-nets";

/// Two groups whose counts differ joined member by member (05 4.3.3): the checker's rule,
/// for a count only elaboration knows.
pub const NO_PARTNER: &str = "05-no-partner";

/// Builds `cx.board.nets` and sets every pin node's `net`.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    let taken = takes(cx, stmts, oracle);
    let mut uf = UnionFind::new(cx.board.pins.len());
    let mut ties = Vec::new();
    for (i, s) in stmts.iter().enumerate() {
        let Stmt::Join(j) = s.stmt else { continue };
        // A system's join makes no net (06 4.7.2): it is a link (`system::build`).
        if !active(cx, s) || system::crosses(cx, s) {
            continue;
        }
        for (l, r) in &j.pairs {
            let a = taken.of(i, places::resolve(cx, oracle, &s.env, l));
            let b = taken.of(i, places::resolve(cx, oracle, &s.env, r));
            let mut pairs = Vec::new();
            let mut short = Vec::new();
            pair(
                cx.program, &cx.board, &a, &b, &mut pairs, &mut short, &mut ties,
            );
            for (x, y) in pairs {
                uf.union(x, y);
            }
            for s in short {
                let d = Diagnostic::error(NO_PARTNER, j.at, s);
                if !cx.diagnostics.contains(&d) {
                    cx.report(d);
                }
            }
        }
    }
    chains::build(cx, stmts, oracle, &taken, &mut uf);
    tie(&mut cx.board, &ties);
    make(&mut cx.board, &mut uf);
    aliases(&mut cx.board);
    boundaries(&mut cx.board);
    let named: Vec<Vec<SlotId>> = cx
        .board
        .nets
        .iter()
        .map(|n| n.pins.iter().map(|&p| cx.board.pin(p).net_name).collect())
        .collect();
    classes::merge(&mut cx.board, &named);
    names(cx, stmts, oracle);
    cx.nets_built = true;
}

/// The instances of `Pin` pool offers that joins and chains take (open question 15): each
/// statement that names such an offer directly (`.reg.control ~ .u.gpio`) takes one instance
/// of it, as a declaration would. The first takes the offer's own line node, and each later
/// one a new line node of the offer (`tree::another_line`), by the statement's index.
#[derive(Default)]
pub(crate) struct Taken(BTreeMap<(usize, PinId), PinId>);

impl Taken {
    /// What the statement `i` names, with the instance it takes in place of the offer's node.
    pub(crate) fn of(&self, i: usize, r: Resolved) -> Resolved {
        match r {
            Resolved::Pin(p) => Resolved::Pin(self.0.get(&(i, p)).copied().unwrap_or(p)),
            r => r,
        }
    }
}

/// Finds what each join and chain of `stmts` takes of a `Pin` pool offer, making a line node
/// for each statement after the first that names one.
fn takes(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) -> Taken {
    let mut named: Vec<(usize, PinId)> = Vec::new();
    for (i, s) in stmts.iter().enumerate() {
        if !active(cx, s) || system::crosses(cx, s) {
            continue;
        }
        let places: Vec<&Place> = match s.stmt {
            Stmt::Join(j) => j.pairs.iter().flat_map(|(l, r)| [l, r]).collect(),
            Stmt::Chain(c) => c
                .links
                .iter()
                .filter_map(|l| match l {
                    Link::Pin(p) => Some(p),
                    _ => None,
                })
                .collect(),
            _ => continue,
        };
        for p in places {
            if let Resolved::Pin(pin) = places::resolve(cx, oracle, &s.env, p)
                && pool_pin_offer(cx.program, &cx.board, pin)
                && !named.contains(&(i, pin))
            {
                named.push((i, pin));
            }
        }
    }
    let mut taken = Taken::default();
    let mut first: BTreeSet<PinId> = BTreeSet::new();
    for (i, pin) in named {
        if !first.insert(pin) {
            let node = tree::another_line(cx, pin);
            taken.0.insert((i, pin), node);
        }
    }
    taken
}

/// Whether `pin` is the own line node of an offer of a `Pin` on a pool (`offer .gpio: Pin
/// bidirectional on App`), not a taker's line.
fn pool_pin_offer(program: &Program, board: &Board, pin: PinId) -> bool {
    let node = board.pin(pin);
    let PinSource::Line(l) = node.source else {
        return false;
    };
    let o = &board.offers[board.lines[l.index()].offer.index()];
    if (node.owner, node.member) != (o.part, o.member) {
        return false;
    }
    program
        .def(board.inst(o.part).def)
        .offers
        .iter()
        .any(|x| x.member == o.member && matches!(x.placement, OfferPlacement::Pool(_)))
}

/// Whether a statement holds on this board before the solve: it is in no case, and every arm
/// around it is taken.
pub(crate) fn active(cx: &Cx<'_>, s: &Placed<'_>) -> bool {
    !matches!(s.section, Section::Case(_))
        && s.arms.iter().all(|(inst, arm)| {
            tree::arm_state(cx.program, &cx.board, *inst, s.def, *arm) == ArmState::Taken
        })
}

/// The part (or open generic) a pin of the instance `inst` belongs to: `inst` itself, or the
/// nearest one above it through interfaces and offers. `None` for a pin of a board's or a
/// module's bundle, or of a taker.
pub(crate) fn part_of(board: &Board, inst: InstId) -> Option<InstId> {
    let mut cur = inst;
    loop {
        let i = board.inst(cur);
        match i.kind {
            InstKind::Part | InstKind::Contract => return Some(cur),
            InstKind::Interface | InstKind::Offer => cur = i.parent?.0,
            InstKind::Board | InstKind::Module | InstKind::Taker => return None,
        }
    }
}

/// Whether the instance `inst` is the board or a bundle the board declares itself, at any
/// depth of its interfaces: where a pin is a port of the board.
pub(crate) fn board_bundle(board: &Board, inst: InstId) -> bool {
    let mut cur = inst;
    loop {
        let i = board.inst(cur);
        match i.kind {
            InstKind::Board => return true,
            InstKind::Interface => match i.parent {
                Some((p, _)) => cur = p,
                None => return false,
            },
            _ => return false,
        }
    }
}

/// The pin pairs two resolved sides of a join make, the message of each pair of groups that
/// cannot pair `[i]` with `[i]`, and the counts two joined tails tie.
pub(crate) fn pair(
    program: &Program,
    board: &Board,
    a: &Resolved,
    b: &Resolved,
    out: &mut Vec<(PinId, PinId)>,
    short: &mut Vec<String>,
    ties: &mut Vec<(CountId, CountId)>,
) {
    match (a, b) {
        (Resolved::Pin(x), Resolved::Pin(y)) => out.push((*x, *y)),
        (
            Resolved::Inst(x) | Resolved::Element(x, _),
            Resolved::Inst(y) | Resolved::Element(y, _),
        ) => insts(program, board, *x, *y, out, short, ties),
        (Resolved::Group(g), Resolved::Group(h)) => {
            let p = groups::pair(g, h);
            if p.mismatch {
                short.push(counts(program, board, g, h));
            }
            ties.extend(p.tie);
            for (x, y) in p.pairs {
                slotted(program, board, x, y, out, short, ties);
            }
        }
        _ => {}
    }
}

fn slotted(
    program: &Program,
    board: &Board,
    a: &Slotted,
    b: &Slotted,
    out: &mut Vec<(PinId, PinId)>,
    short: &mut Vec<String>,
    ties: &mut Vec<(CountId, CountId)>,
) {
    let r = |s: &Slotted| match s {
        Slotted::Pin(p) => Resolved::Pin(*p),
        Slotted::Inst(i) => Resolved::Inst(*i),
        Slotted::Group(g) => Resolved::Group(g.clone()),
        _ => Resolved::Unresolved,
    };
    pair(program, board, &r(a), &r(b), out, short, ties);
}

/// Sets each count's `same_as` from `ties` and the ties it has already: the lowest count of
/// those tied together, directly or through others. A system's joins add theirs.
pub(crate) fn tie(board: &mut Board, ties: &[(CountId, CountId)]) {
    let mut root: Vec<usize> = board
        .counts
        .iter()
        .enumerate()
        .map(|(c, v)| v.same_as.map_or(c, CountId::index))
        .collect();
    fn find(root: &mut [usize], mut x: usize) -> usize {
        while root[x] != x {
            root[x] = root[root[x]];
            x = root[x];
        }
        x
    }
    for &(a, b) in ties {
        let (ra, rb) = (find(&mut root, a.index()), find(&mut root, b.index()));
        // The lower stays the root, so a set's root is its lowest count.
        root[ra.max(rb)] = ra.min(rb);
    }
    for (c, count) in board.counts.iter_mut().enumerate() {
        let first = find(&mut root, c);
        count.same_as = (first != c).then_some(CountId::new(first));
    }
}

/// Two interface instances joined whole: each pin to the pin of the same member (of the same
/// name, for two definitions), at every depth, less `own` members (05 4.2.2).
fn insts(
    program: &Program,
    board: &Board,
    a: InstId,
    b: InstId,
    out: &mut Vec<(PinId, PinId)>,
    short: &mut Vec<String>,
    ties: &mut Vec<(CountId, CountId)>,
) {
    let (ia, ib) = (board.inst(a), board.inst(b));
    for (m, member) in program.def(ia.def).members.iter().enumerate() {
        if member.own {
            continue;
        }
        let mb = if ia.def == ib.def {
            Some(m)
        } else {
            program
                .def(ib.def)
                .members
                .iter()
                .position(|x| x.name == member.name && !x.own)
        };
        let Some(mb) = mb else { continue };
        let (Some(x), Some(y)) = (ia.members.get(m), ib.members.get(mb)) else {
            continue;
        };
        slotted(program, board, x, y, out, short, ties);
    }
}

/// 05's strict join for two groups that cannot pair `[i]` with `[i]`: two different fixed
/// counts name the members left over; a tail on one side only, or tails from different
/// indexes, ask for one count (awaiting the owner's wording).
fn counts(program: &Program, board: &Board, g: &Group, h: &Group) -> String {
    let name = |x: &Group| {
        let path = match groups::elements(x).first().map(|e| &e.0) {
            Some(Slotted::Pin(p)) => messages::pin_path(program, board, *p),
            Some(Slotted::Inst(i)) => messages::inst_path(board, *i),
            _ => String::new(),
        };
        match path.rfind('[') {
            Some(k) => path[..k].to_string(),
            None => path,
        }
    };
    let (lname, rname) = (name(g), name(h));
    let (gn, hn) = (g.explicit.len(), h.explicit.len());
    if g.tail.is_none() && h.tail.is_none() {
        let (long, short) = if gn > hn { (&lname, hn) } else { (&rname, gn) };
        let left_over: Vec<String> = (short..gn.max(hn))
            .map(|i| format!("`{long}[{i}]`"))
            .collect();
        return format!(
            "`{lname}` is a group of {gn} and `{rname}` a group of {hn}; a join pairs `[i]` with `[i]`, so these have no partner: {}",
            left_over.join(", ")
        );
    }
    let count = |x: &Group| match x.count {
        CountRef::Var(c) => {
            let v = &board.counts[c.index()];
            format!(
                "{}..{}",
                v.lo,
                v.hi.map(|h| h.to_string()).unwrap_or_default()
            )
        }
        CountRef::Fixed(n) => n.to_string(),
        CountRef::Member(_) => x.explicit.len().to_string(),
    };
    format!(
        "`{lname}` is a group of {} and `{rname}` a group of {}; a join pairs `[i]` with `[i]`, so their counts must be one: give both the same count, or ranges from the same lowest count",
        count(g),
        count(h)
    )
}

/// `mult` with each factor's count the one a join ties it to (`CountVar::same_as`): two
/// tails joined are one tail.
fn tied(board: &Board, mult: &Mult) -> Mult {
    let mut out = mult.clone();
    for f in &mut out.factors {
        if let Some(c) = board.counts[f.count.index()].same_as {
            f.count = c;
        }
    }
    out
}

/// Every pin in the board's depth-first order of declaration: each instance's members in
/// the order its definition declares them, an instance member's pins where it is declared,
/// a group's explicit members then its tail. The tree makes some pins late (a member of an
/// arm taken in a later round, a group whose count waited, a taker, another line of an
/// offer a join takes), so their ids are not this order. A pin the walk does not reach (a
/// line node a join made, open question 15) comes right after the pin of its member.
pub(crate) fn tree_order(board: &Board) -> Vec<PinId> {
    fn walk(board: &Board, inst: InstId, seen: &mut [bool], out: &mut Vec<PinId>) {
        for s in &board.inst(inst).members {
            slotted(board, s, seen, out);
        }
    }
    fn slotted(board: &Board, s: &Slotted, seen: &mut [bool], out: &mut Vec<PinId>) {
        match s {
            Slotted::Pin(p) => {
                if !std::mem::replace(&mut seen[p.index()], true) {
                    out.push(*p);
                }
            }
            Slotted::Inst(i) => walk(board, *i, seen, out),
            Slotted::Group(g) => {
                for (e, _) in groups::elements(g) {
                    slotted(board, &e, seen, out);
                }
            }
            _ => {}
        }
    }
    let mut seen = vec![false; board.pins.len()];
    let mut out = Vec::with_capacity(board.pins.len());
    if !board.insts.is_empty() {
        walk(board, InstId::BOARD, &mut seen, &mut out);
    }
    for p in (0..board.pins.len()).map(PinId::new) {
        if seen[p.index()] {
            continue;
        }
        let node = board.pin(p);
        let key = (node.owner, node.member, node.elem);
        let after = out.iter().rposition(|&q| {
            let x = board.pin(q);
            (x.owner, x.member, x.elem) == key
        });
        match after {
            Some(k) => out.insert(k + 1, p),
            None => out.push(p),
        }
    }
    out
}

/// One net per set of `uf`, in the order of their first pins in the board's depth-first
/// order of declaration ([`tree_order`]); a net's pins in that order too.
fn make(board: &mut Board, uf: &mut UnionFind) {
    let mut of_root: BTreeMap<PinId, NetId> = BTreeMap::new();
    let mut nets: Vec<Net> = Vec::new();
    for pin in tree_order(board) {
        let p = pin.index();
        let root = uf.find(pin);
        let net = *of_root.entry(root).or_insert_with(|| {
            nets.push(Net {
                pins: Vec::new(),
                name: NetName::Derived(String::new()),
                boundary: false,
                mult: tied(board, &board.pins[p].mult),
            });
            NetId::new(nets.len() - 1)
        });
        let mult = tied(board, &board.pins[p].mult);
        let n = &mut nets[net.index()];
        n.pins.push(pin);
        n.mult = n.mult.shared(&mult);
        board.pins[p].net = net;
    }
    board.nets = nets;
}

/// A part's pin with no row on one net with a pin of the same part that has one is its alias
/// (07 4.1.4). The part's own join put them there; a pin with no row that is on no such net
/// stays a `Port` (the checker refuses one that is joined to anything).
fn aliases(board: &mut Board) {
    for p in 0..board.pins.len() {
        let pin = &board.pins[p];
        if pin.source != PinSource::Port {
            continue;
        }
        let Some(part) = part_of(board, pin.owner) else {
            continue;
        };
        if board.inst(part).kind != InstKind::Part {
            continue;
        }
        let target = board.net(pin.net).pins.iter().copied().find(|&q| {
            let other = board.pin(q);
            matches!(other.source, PinSource::Row { .. })
                && part_of(board, other.owner) == Some(part)
        });
        if let Some(q) = target {
            board.pins[p].source = PinSource::Alias(q);
        }
    }
}

/// A net that carries a port of a bundle the board declares is a boundary (open question 14).
fn boundaries(board: &mut Board) {
    for n in 0..board.nets.len() {
        let boundary = board.nets[n].pins.iter().any(|&p| {
            let pin = board.pin(p);
            pin.source == PinSource::Port && board_bundle(board, pin.owner)
        });
        board.nets[n].boundary = boundary;
    }
}

/// A `.net` stated to a constant text.
struct Said {
    text: String,
    at: At,
    pin: PinId,
    slot: SlotId,
}

/// Names every net (05 4.5), and reports two names or two defaults on one.
fn names(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    let mut narrowed: BTreeMap<NetId, Vec<Said>> = BTreeMap::new();
    let mut defaulted: BTreeMap<NetId, Vec<Said>> = BTreeMap::new();
    for s in stmts {
        let Stmt::Relation(r) = s.stmt else { continue };
        if !matches!(r.op, RelOp::Narrow | RelOp::Default) || !active(cx, s) {
            continue;
        }
        let TExprKind::Const(Value::Text(text)) = &r.right.kind else {
            continue;
        };
        let TExprKind::Place(place) = &r.left.kind else {
            continue;
        };
        let Resolved::Slot(slot) = places::resolve(cx, oracle, &s.env, place) else {
            continue;
        };
        let Some(pin) = net_slot(cx.program, &cx.board, slot) else {
            continue;
        };
        let said = Said {
            text: text.clone(),
            at: r.at,
            pin,
            slot,
        };
        let net = cx.board.pin(pin).net;
        let list = if r.op == RelOp::Narrow {
            &mut narrowed
        } else {
            &mut defaulted
        };
        list.entry(net).or_default().push(said);
    }
    let mut by: Vec<(NetId, &Said)> = Vec::new();
    for n in 0..cx.board.nets.len() {
        let net = NetId::new(n);
        let given = narrowed.get(&net).map(Vec::as_slice).unwrap_or(&[]);
        let defaults = defaulted.get(&net).map(Vec::as_slice).unwrap_or(&[]);
        if let Some(first) = given.first()
            && let Some(other) = given.iter().find(|x| x.text != first.text)
        {
            let message = format!(
                "these pins are one net but name it differently: `{}` on `{}`, `{}` on `{}`",
                first.text,
                messages::pin_path(cx.program, &cx.board, first.pin),
                other.text,
                messages::pin_path(cx.program, &cx.board, other.pin),
            );
            cx.report(
                Diagnostic::error(TWO_NAMES, other.at, message)
                    .with_related(first.at, "the first name"),
            );
        }
        if let Some(first) = defaults.first()
            && let Some(other) = defaults.iter().find(|x| x.text != first.text)
        {
            let name = messages::slot_path(cx.program, &cx.board, first.slot);
            let (w1, w2) = messages::two_lines(cx.sources, first.at, other.at);
            let message = format!(
                "{name} has two defaults, at {w1} and {w2}; keep one, and state the other with &="
            );
            cx.report(
                Diagnostic::error(TWO_DEFAULTS, other.at, message)
                    .with_related(first.at, "the first default"),
            );
        }
        let name = match (given.first(), defaults.first()) {
            (Some(g), _) => {
                by.push((net, g));
                NetName::Given(g.text.clone(), g.at)
            }
            (None, Some(d)) => {
                by.push((net, d));
                NetName::Default(d.text.clone(), d.at)
            }
            (None, None) => NetName::Derived(derived(cx.program, &cx.board, net)),
        };
        cx.board.nets[n].name = name;
    }
    one_name_one_net(cx, &by);
}

/// Two nets of one board that are not joined and have one name (the owner, 2026-12-22): `by`
/// is each named net with the statement whose name it has. Only nets with a part's pin
/// count, and none with a pin of an open generic. In a system each board's nets are its own,
/// so two boards may each have a `GND`.
fn one_name_one_net(cx: &mut Cx<'_>, by: &[(NetId, &Said)]) {
    let mut first: BTreeMap<(InstId, &str), &Said> = BTreeMap::new();
    let mut found = Vec::new();
    for &(net, said) in by {
        // A net with no part's pin is no copper, and one with a pin of an open generic may be
        // joined by the provider it gets.
        let sources = || {
            cx.board
                .net(net)
                .pins
                .iter()
                .map(|&p| &cx.board.pin(p).source)
        };
        if !sources().any(|s| matches!(s, PinSource::Row { .. } | PinSource::Alias(_)))
            || sources().any(|s| matches!(s, PinSource::Contract))
        {
            continue;
        }
        let owner = cx.board.pin(said.pin).owner;
        let key = (system::board_root(&cx.board, owner), said.text.as_str());
        match first.get(&key) {
            None => {
                first.insert(key, said);
            }
            Some(one) => {
                let message = format!(
                    "two nets are named {}: {}'s and {}'s; join them or rename one",
                    said.text,
                    messages::pin_path(cx.program, &cx.board, one.pin),
                    messages::pin_path(cx.program, &cx.board, said.pin),
                );
                found.push(
                    Diagnostic::error(ONE_NAME_TWO_NETS, said.at, message)
                        .with_related(one.at, "the other net's name"),
                );
            }
        }
    }
    for d in found {
        cx.report(d);
    }
}

/// The pin whose built-in `.net` the slot `slot` is.
fn net_slot(program: &Program, board: &Board, slot: SlotId) -> Option<PinId> {
    let s = board.slot(slot);
    let pin = s.pin?;
    let pin_def = program.builtins.pin?;
    (program.member(pin_def, s.member).name == "net").then_some(pin)
}

/// `net-` and the path of the pin [`naming_pin`] names the net after.
fn derived(program: &Program, board: &Board, net: NetId) -> String {
    let (_, pin) = naming_pin(program, board, net);
    let path = messages::pin_path(program, board, pin);
    format!("net-{}", path.strip_prefix('.').unwrap_or(&path))
}

/// The pin a net nobody names is called after (05 4.5.4), and its rank: of the net's pins with
/// no tail beyond the net's own, its part pin with a row whose path sorts first by
/// [`messages::path_order`] (rank 0), failing one its alias (1, a part's pin with no row, 07
/// 4.1.4), its pin of an open generic (2), of a line (3), or any pin (4), each the first by
/// path; with no pin outside a tail, its first pin by path. Ports are no part pins (open question 6). A design net made of several nets (a
/// line's and its pin's) takes the name of the one of the lowest rank, then the first path.
pub fn naming_pin(program: &Program, board: &Board, net: NetId) -> (u8, PinId) {
    let n = board.net(net);
    let rank = |p: PinId| match board.pin(p).source {
        PinSource::Row { .. } => 0,
        PinSource::Alias(_) => 1,
        PinSource::Contract => 2,
        PinSource::Line(_) => 3,
        _ => 4,
    };
    // No tail beyond the net's own: a net all inside `.stages[1..]` is named by a pin of
    // that stage, not of a tail inside it.
    let path = |p: PinId| messages::pin_path(program, board, p);
    let first = |pins: &mut dyn Iterator<Item = (u8, PinId)>| {
        pins.map(|(r, p)| (r, path(p), p))
            .min_by(|a, b| a.0.cmp(&b.0).then_with(|| messages::path_order(&a.1, &b.1)))
            .map(|(r, _, p)| (r, p))
    };
    first(
        &mut n
            .pins
            .iter()
            .filter(|&&p| board.pin(p).mult == n.mult)
            .map(|&p| (rank(p), p)),
    )
    .or_else(|| first(&mut n.pins.iter().map(|&p| (4, p))))
    .expect("a net has a pin")
}
