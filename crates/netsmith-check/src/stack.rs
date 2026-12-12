//! Boards stacked on stack-through connectors (issue #1744, ADR 0147).
//!
//! A stack-through connector (`.mating.gender` `"stack_through"`) is a socket on one face of its
//! board and long pins on the other: one part, one pin for each contact, so the same contact
//! meets the board above and the board below. It is in up to two mates, one on each face, and
//! each mate is written as any other (`.lower.j1.mating ~ .upper.j1.mating`). The mates say which
//! boards are neighbours, so they give the order of the stack.
//!
//! What a mate checks between two connectors, a stack checks along the whole _line_ of a contact:
//! the nets that the contacts of the system's mates join, however many boards they cross.
//!
//! - [`Checker::admit_mates`] holds the connectors to what can be built: an ordinary header or
//!   socket is in one mate, a stack-through one in one on each face, and the boards of a stack
//!   are in an order (no ring, and no header or socket at both ends of a column of them).
//! - [`Checker::read_lines`] reads each line of a stack as one: ground, power and signals on it
//!   agree, and a board that only passes power or ground through has that role on its contacts,
//!   though it wires nothing to them.
//! - [`Checker::join_stack_ports`] joins the ports on a line's boards, neighbours or not.
//! - [`Checker::require_stack_current`] asks each contact between two neighbouring boards for the
//!   current that crosses there.
//!
//! # The current between two boards
//!
//! A line that is a rail has ports on several boards, each with the current its board draws
//! (negative) or gives (positive), and the joined ports add up to zero. Cut the stack between two
//! neighbours, and call the ports on the two sides `L` and `U`: the current that crosses is the
//! sum of `U`, and it is also the negative of the sum of `L`. Each is a range, so the true value
//! is in both, and the most that can cross one way is the lower of the two upper ends:
//! `min(sum U, -sum L)`, and the other way `min(-sum U, sum L)`. So a side of loads gives exactly
//! what it draws, however much the supply on the other side could give, and with a supply on
//! both sides neither is asked for more than the loads on the far side take. A side with no
//! port carries nothing across. The ground contacts carry the sum of this over the rails that
//! return through them.
//!
//! As for any mate, each connector is asked for the whole current on its own: two connectors
//! side by side that both carry a line are not taken to share it, and only a board's declared
//! ports draw.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use netsmith_lang::ast::{BinOp, CmpOp};
use netsmith_quantity::{Dimension, Quantity};

use crate::checker::Checker;
use crate::mate::{Meeting, Side, and_list};
use crate::model::{Domain, FieldId, InstId, Mate, MateDecl, Member, RExpr, Relation, Role};

/// `.mating.gender` of a stack-through connector.
pub(crate) const STACK_THROUGH: &str = "stack_through";

/// A contact between two boards of a mate: which mate, and the two sides.
type Sides = Vec<(Side, Side)>;

/// The lines that the contacts of a system's mates make of the nets of its boards, whatever
/// their roles. A net is named by its root in the checker's union-find (one root for each net
/// of each board).
#[derive(Default)]
pub(crate) struct Nodes {
    parent: HashMap<usize, usize>,
}

impl Nodes {
    pub(crate) fn of(&self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(&x) {
            if p == x {
                break;
            }
            x = p;
        }
        x
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        if a != b {
            self.parent.insert(a.max(b), a.min(b));
        }
    }
}

/// A port of a board whose every pin is on a line of a stack: its kind, and for each pin's path
/// below the port the line it is on.
type PortKey = (Option<(usize, usize)>, Vec<(String, usize)>);

impl Checker<'_> {
    /// Whether a connector part says it is stack-through.
    pub(crate) fn is_stack_through(&self, part: InstId) -> bool {
        self.text(part, "gender").as_deref() == Some(STACK_THROUGH)
    }

    /// Whether either connector of a mate is stack-through, which makes it a mate of a stack.
    pub(crate) fn is_stack_mate(&self, a: InstId, b: InstId) -> bool {
        self.is_stack_through(a) || self.is_stack_through(b)
    }

    // ---- which mates can be built ----------------------------------------------------------

    /// The mates that can be built, in the order the source states them. A connector that is in
    /// more mates than it has faces, and a mate that leaves a stack with no order, are reported
    /// and left out.
    pub(crate) fn admit_mates(&mut self) -> Vec<MateDecl> {
        let decls = self.model.mate_decls.clone();
        let mut used: HashMap<InstId, Vec<InstId>> = HashMap::new();
        let mut admitted: Vec<MateDecl> = Vec::new();
        for decl in decls {
            let mut ok = true;
            for (part, other, at) in [(decl.a, decl.b, decl.a_at), (decl.b, decl.a, decl.b_at)] {
                let Some(partners) = used.get(&part) else {
                    continue;
                };
                if let Some(message) = self.no_second_face(part, partners, other) {
                    self.report(decl.source, at, message);
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            if self.is_stack_mate(decl.a, decl.b)
                && let Some(message) = self.breaks_the_order(&admitted, &decl)
            {
                self.fail(&decl, message);
                continue;
            }
            used.entry(decl.a).or_default().push(decl.b);
            used.entry(decl.b).or_default().push(decl.a);
            admitted.push(decl);
        }
        self.refuse_stack_subsets(&admitted, &used);
        admitted
    }

    /// Why `part`, already mated to `partners`, cannot be mated to `other` as well.
    fn no_second_face(&self, part: InstId, partners: &[InstId], other: InstId) -> Option<String> {
        if !self.is_stack_through(part) {
            return Some(format!(
                "{} is already mated; a connector mates with one other",
                self.shown(part)
            ));
        }
        let [first] = partners else {
            return Some(format!(
                "{} is already mated on both its faces; a stack-through connector mates with one connector above it and one below it",
                self.shown(part)
            ));
        };
        let board = self.model.board_of(other)?;
        if self.model.board_of(*first) == Some(board) {
            return Some(format!(
                "{} is mated to two connectors of `.{}`; a stack-through connector has one board above it and one below it",
                self.shown(part),
                self.model.path_of(board)
            ));
        }
        let (a, b) = (self.text(*first, "gender")?, self.text(other, "gender")?);
        if a == b && a != STACK_THROUGH {
            let (face, takes) = if a == "header" {
                ("socket", "a socket")
            } else {
                ("pin", "a header")
            };
            return Some(format!(
                "{} is stack-through and is mated to two {a}s ({} and {}); only its {face} face takes a {a}, and the other takes {takes} or another stack-through connector",
                self.shown(part),
                self.shown(*first),
                self.shown(other)
            ));
        }
        None
    }

    /// Why a mate of a stack, added to those admitted, leaves boards with no order: a ring, a
    /// column of connectors with a header or a socket at both ends, or two columns that put the
    /// same two boards the other way round.
    fn breaks_the_order(&self, admitted: &[MateDecl], decl: &MateDecl) -> Option<String> {
        let mut mates: Vec<(InstId, InstId)> = admitted
            .iter()
            .filter(|d| self.is_stack_mate(d.a, d.b))
            .map(|d| (d.a, d.b))
            .collect();
        let boards = |a: InstId, b: InstId| (self.model.board_of(a), self.model.board_of(b));
        // A ring of boards: the two boards of the new mate are already in one stack, through
        // other boards. A second column between two neighbours is no ring.
        let (x, y) = boards(decl.a, decl.b);
        let (x, y) = (x?, y?);
        let neighbours = mates.iter().any(|&(a, b)| {
            let (p, q) = boards(a, b);
            (p, q) == (Some(x), Some(y)) || (p, q) == (Some(y), Some(x))
        });
        if !neighbours {
            let mut reached = BTreeSet::from([x]);
            let mut todo = vec![x];
            while let Some(at) = todo.pop() {
                for &(a, b) in &mates {
                    let (Some(p), Some(q)) = boards(a, b) else {
                        continue;
                    };
                    for (from, to) in [(p, q), (q, p)] {
                        if from == at && reached.insert(to) {
                            todo.push(to);
                        }
                    }
                }
            }
            if reached.contains(&y) {
                return Some(format!(
                    "the mate of {} and {} closes a ring of boards: `.{}` and `.{}` are already in one stack through other boards, and the boards of a stack are one above another",
                    self.shown(decl.a),
                    self.shown(decl.b),
                    self.model.path_of(x),
                    self.model.path_of(y)
                ));
            }
        }
        mates.push((decl.a, decl.b));
        // Which board is below which, as far as the columns with a header or a socket say.
        let mut below: BTreeMap<(InstId, InstId), InstId> = BTreeMap::new();
        for column in columns(&mates) {
            let (first, last) = (column[0], column[column.len() - 1]);
            let plain = |p: InstId| {
                self.text(p, "gender")
                    .filter(|g| g == "header" || g == "socket")
            };
            let (start, end) = (plain(first), plain(last));
            if column.len() > 2
                && let (Some(start), Some(end)) = (&start, &end)
                && start == end
            {
                return Some(format!(
                    "the stack from {} to {} ends in a {start} at both ends; a stack has a socket or a stack-through connector at its bottom and a header or a stack-through connector at its top",
                    self.shown(first),
                    self.shown(last)
                ));
            }
            // Whether the column goes up from its first connector: a socket is below what
            // it takes, and a header above.
            let up = match (start.as_deref(), end.as_deref()) {
                (Some("socket"), _) | (_, Some("header")) => true,
                (Some("header"), _) | (_, Some("socket")) => false,
                _ => continue,
            };
            for pair in column.windows(2) {
                let (lower, upper) = if up {
                    (pair[0], pair[1])
                } else {
                    (pair[1], pair[0])
                };
                let (Some(l), Some(u)) = boards(lower, upper) else {
                    continue;
                };
                let key = (l.min(u), l.max(u));
                if below.insert(key, l).is_some_and(|was| was != l) {
                    return Some(format!(
                        "the mates put `.{0}` below `.{1}` and also `.{1}` below `.{0}`: their stack-through connectors point both ways",
                        self.model.path_of(l),
                        self.model.path_of(u)
                    ));
                }
            }
        }
        None
    }

    /// A `.mating.contacts` subset on a stack-through connector that is mated on both faces
    /// would be said for both mates, and every contact passes through.
    fn refuse_stack_subsets(&mut self, admitted: &[MateDecl], used: &HashMap<InstId, Vec<InstId>>) {
        let mut seen: HashSet<InstId> = HashSet::new();
        for decl in admitted {
            for part in [decl.a, decl.b] {
                if !self.is_stack_through(part)
                    || used.get(&part).is_none_or(|p| p.len() < 2)
                    || !seen.insert(part)
                    || !self.states_contacts(part)
                {
                    continue;
                }
                let message = format!(
                    "`.{}.mating.contacts` narrows a stack-through connector that is mated on both its faces, and every contact passes through it; leave it unset (a smaller plain connector can only mate the end of a stack)",
                    self.model.path_of(part)
                );
                self.fail(decl, message);
            }
        }
    }

    // ---- a line through the stack ----------------------------------------------------------

    /// The lines that the contacts of every mate make.
    pub(crate) fn nodes(&self, read: &[Option<Sides>]) -> Nodes {
        let mut nodes = Nodes::default();
        for sides in read.iter().flatten() {
            for (a, b) in sides {
                if let (Some(a), Some(b)) = (a.root, b.root) {
                    nodes.join(a, b);
                }
            }
        }
        nodes
    }

    /// The lines of the contacts of the mates of stacks.
    pub(crate) fn stack_nodes(
        &self,
        decls: &[MateDecl],
        read: &[Option<Sides>],
        nodes: &Nodes,
    ) -> BTreeSet<usize> {
        decls
            .iter()
            .zip(read)
            .filter(|(d, _)| self.is_stack_mate(d.a, d.b))
            .filter_map(|(_, sides)| sides.as_ref())
            .flatten()
            .filter_map(|(a, b)| a.root.or(b.root))
            .map(|r| nodes.of(r))
            .collect()
    }

    /// Read each line of a stack as one. Ground, power and a signal cannot share it, however
    /// many boards are between them; a fault that two boards of one mate show is that
    /// contact's, and is left to it. A board that only passes power or ground through has that
    /// role on its contacts. Returns the lines that were refused here.
    pub(crate) fn read_lines(
        &mut self,
        decls: &[MateDecl],
        read: &mut [Option<Sides>],
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
    ) -> BTreeSet<usize> {
        // The nets of each line, each once, and the first mate on it.
        let mut lines: BTreeMap<usize, (usize, BTreeMap<usize, Side>)> = BTreeMap::new();
        let mut shown_by_a_contact: BTreeSet<usize> = BTreeSet::new();
        for (index, sides) in read.iter().enumerate() {
            for (a, b) in sides.iter().flatten() {
                let Some(node) = a.root.or(b.root).map(|r| nodes.of(r)) else {
                    continue;
                };
                if !stacked.contains(&node) {
                    continue;
                }
                if matches!(self.meet(a, b), Meeting::Refused(_)) {
                    shown_by_a_contact.insert(node);
                }
                let (_, members) = lines
                    .entry(node)
                    .or_insert_with(|| (index, BTreeMap::new()));
                for s in [a, b] {
                    if let Some(root) = s.root {
                        members.entry(root).or_insert_with(|| s.clone());
                    }
                }
            }
        }
        self.require_wired_grounds(decls, read, nodes, stacked);
        let mut refused = BTreeSet::new();
        let mut roles: HashMap<usize, Role> = HashMap::new();
        for (node, (first, members)) in lines {
            let has = |role: Role| members.values().any(|s| s.role == role);
            let (power, ground, signal) = (has(Role::Power), has(Role::Ground), has(Role::Signal));
            if (power && ground) || ((power || ground) && signal) {
                refused.insert(node);
                if !shown_by_a_contact.contains(&node) {
                    let on: Vec<String> = members
                        .values()
                        .filter(|s| s.role != Role::Open)
                        .map(|s| {
                            let board = self.model.board_of(s.pin);
                            format!(
                                "{} on `{}` of `.{}`",
                                s.role.word(),
                                s.net.as_deref().unwrap_or_default(),
                                board.map(|b| self.model.path_of(b)).unwrap_or_default()
                            )
                        })
                        .collect();
                    let message = format!(
                        "a line through the stack is {}: the stack-through contacts join these nets, which cannot share one",
                        and_list(&on)
                    );
                    self.fail(&decls[first], message);
                }
            } else if power {
                roles.insert(node, Role::Power);
            } else if ground {
                roles.insert(node, Role::Ground);
            }
        }
        for sides in read.iter_mut().flatten() {
            for (a, b) in sides.iter_mut() {
                for s in [a, b] {
                    if s.role == Role::Open
                        && let Some(&role) = s.root.and_then(|r| roles.get(&nodes.of(r)))
                    {
                        s.role = role;
                    }
                }
            }
        }
        refused
    }

    /// A board that takes power or a signal from a stack wires some contact to its ground.
    /// The roles are the board's own here, before the lines give the contacts it only passes
    /// theirs: the ground that runs past a board is not that board's ground. A stack with no
    /// ground line at all is left to the mate, which says so.
    fn require_wired_grounds(
        &mut self,
        decls: &[MateDecl],
        read: &[Option<Sides>],
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
    ) {
        let mut wired: BTreeSet<InstId> = BTreeSet::new();
        // For each board that uses the stack: the first mate and contact that shows it, the
        // connector's pin and what it is.
        let mut uses: BTreeMap<InstId, (usize, usize, InstId, Role)> = BTreeMap::new();
        let mut grounded = vec![false; decls.len()];
        for (index, sides) in read.iter().enumerate() {
            for (n, (a, b)) in sides.iter().flatten().enumerate() {
                let Some(node) = a.root.or(b.root).map(|r| nodes.of(r)) else {
                    continue;
                };
                if !stacked.contains(&node) {
                    continue;
                }
                grounded[index] |= a.role == Role::Ground || b.role == Role::Ground;
                for s in [a, b] {
                    let Some(board) = self.model.board_of(s.pin) else {
                        continue;
                    };
                    match s.role {
                        Role::Ground => {
                            wired.insert(board);
                        }
                        Role::Power | Role::Signal => {
                            uses.entry(board).or_insert((index, n + 1, s.pin, s.role));
                        }
                        Role::Open => {}
                    }
                }
            }
        }
        for (board, (index, n, pin, role)) in uses {
            if wired.contains(&board) || !grounded[index] {
                continue;
            }
            let connector = self.model.owner_of(pin).expect("a connector's pin");
            let message = format!(
                "`.{}` takes power or signals from the stack (contact {n} is {} on {}) but wires no contact to its ground, so it shares no ground with the other boards",
                self.model.path_of(board),
                role.word(),
                self.shown(connector)
            );
            self.fail(&decls[index], message);
        }
    }

    /// Power rails on one line of a stack are one voltage, also where no board's port joins
    /// them (a regulator's output wired straight to the connector, with boards between it and
    /// the rail it feeds). Rails that a port join equates already are left to it.
    pub(crate) fn equate_stack_rails(
        &mut self,
        read: &[Option<Sides>],
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
    ) {
        let mut rails: BTreeMap<usize, Vec<FieldId>> = BTreeMap::new();
        for (a, b) in read.iter().flatten().flatten() {
            for s in [a, b] {
                let Some(node) = s.root.map(|r| nodes.of(r)).filter(|n| stacked.contains(n)) else {
                    continue;
                };
                if s.role != Role::Power {
                    continue;
                }
                if let Some(v) = self.rail_voltage(s) {
                    let list = rails.entry(node).or_default();
                    if !list.contains(&v) {
                        list.push(v);
                    }
                }
            }
        }
        // Which voltages are equated already, directly or through others.
        let mut equal: HashMap<FieldId, FieldId> = HashMap::new();
        fn root(equal: &HashMap<FieldId, FieldId>, mut x: FieldId) -> FieldId {
            while let Some(&p) = equal.get(&x) {
                x = p;
            }
            x
        }
        for (a, b) in self.model.equalities.clone() {
            let (a, b) = (root(&equal, a), root(&equal, b));
            if a != b {
                equal.insert(a, b);
            }
        }
        for list in rails.into_values() {
            for pair in list.windows(2) {
                let (a, b) = (root(&equal, pair[0]), root(&equal, pair[1]));
                if a != b {
                    equal.insert(a, b);
                    self.model.equalities.push((pair[0], pair[1]));
                }
            }
        }
    }

    // ---- the ports of a stack ---------------------------------------------------------------

    /// Join the ports that a stack's lines carry: ports of one kind, on different boards, whose
    /// pins of one path are on one line, whether or not the boards are neighbours. The mates
    /// between two neighbours that each derive their own join have none of their own here. A
    /// join is listed on the mate by which the walk from the bottom reaches its second board.
    pub(crate) fn join_stack_ports(
        &mut self,
        mates: &mut [Mate],
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
        refused: &BTreeSet<usize>,
    ) {
        if stacked.is_empty() {
            return;
        }
        let (order, reached_by) = self.walk(mates);
        let mut groups: BTreeMap<PortKey, Vec<(usize, InstId)>> = BTreeMap::new();
        for (at, &board) in order.iter().enumerate() {
            for port in self.ports_of(board) {
                if let Some(key) = self.port_key(port, nodes, stacked, refused) {
                    groups.entry(key).or_default().push((at, port));
                }
            }
        }
        // Ports joined already, directly or through others, by a mate that derived the join.
        let mut joined: HashMap<InstId, InstId> = HashMap::new();
        fn root(joined: &HashMap<InstId, InstId>, mut x: InstId) -> InstId {
            while let Some(&p) = joined.get(&x) {
                x = p;
            }
            x
        }
        for &(p, q) in &self.model.joins {
            let (p, q) = (root(&joined, p), root(&joined, q));
            if p != q {
                joined.insert(p, q);
            }
        }
        let mut ambiguous: HashSet<InstId> = HashSet::new();
        for ((_, lines), ports) in groups {
            let boards: BTreeSet<usize> = ports.iter().map(|&(at, _)| at).collect();
            if boards.len() < 2 {
                continue;
            }
            // Two ports of one board on the same lines leave the stack unable to say which of
            // them the other boards' ports are joined to.
            let twice = boards.iter().find_map(|&at| {
                let own: Vec<InstId> = ports.iter().filter(|p| p.0 == at).map(|p| p.1).collect();
                (own.len() > 1).then_some(own)
            });
            if let Some(own) = twice {
                if own.iter().any(|p| ambiguous.contains(p)) {
                    continue;
                }
                ambiguous.extend(own.iter().copied());
                let other = ports
                    .iter()
                    .map(|p| p.1)
                    .find(|p| !own.contains(p))
                    .expect("another board");
                let Some(mate) = self.mate_on(mates, &lines, nodes) else {
                    continue;
                };
                let mut names: Vec<String> = own
                    .iter()
                    .map(|&p| format!("`.{}`", self.model.path_of(p)))
                    .collect();
                names.sort();
                let message = format!(
                    "{} are all on the lines of the stack that `.{}` is on, so the stack cannot say which of them is joined to it; give the board one port for that net",
                    names.join(", "),
                    self.model.path_of(other)
                );
                self.report(mates[mate].source, mates[mate].span, message);
                continue;
            }
            for pair in ports.windows(2) {
                let (p, q) = (pair[0].1, pair[1].1);
                let (rp, rq) = (root(&joined, p), root(&joined, q));
                if rp == rq {
                    continue;
                }
                let board = self.model.board_of(q).expect("a board's port");
                let Some(&mate) = reached_by
                    .get(&board)
                    .or_else(|| reached_by.get(&self.model.board_of(p).expect("a board's port")))
                else {
                    continue;
                };
                let span = mates[mate].span;
                if self.connect_interfaces(p, q, span, false) {
                    joined.insert(rp, rq);
                    self.model.joins.push((p, q));
                    mates[mate].ports.push((p, q));
                }
            }
        }
    }

    /// The line each pin of a port is on, when every pin is on a line of a stack.
    fn port_key(
        &mut self,
        port: InstId,
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
        refused: &BTreeSet<usize>,
    ) -> Option<PortKey> {
        let kind = self.model.instance(port).def;
        let mut lines = Vec::new();
        for (path, pin) in self.port_pins(port) {
            let node = nodes.of(self.find(pin.0));
            if !stacked.contains(&node) || refused.contains(&node) {
                return None;
            }
            lines.push((path, node));
        }
        (!lines.is_empty()).then_some((kind, lines))
    }

    /// The first mate of a stack with a contact on one of `lines`.
    fn mate_on(
        &mut self,
        mates: &[Mate],
        lines: &[(String, usize)],
        nodes: &Nodes,
    ) -> Option<usize> {
        (0..mates.len()).find(|&m| {
            self.is_stack_mate(mates[m].a, mates[m].b)
                && mates[m].contacts.iter().any(|c| {
                    let node = nodes.of(self.find(c.a.pin.0));
                    lines.iter().any(|l| l.1 == node)
                })
        })
    }

    /// The boards the mates reach, walking out from a board with one neighbour (an end of a
    /// stack) in each set of mated boards, and the mate by which each other board is reached.
    fn walk(&self, mates: &[Mate]) -> (Vec<InstId>, HashMap<InstId, usize>) {
        let ends: Vec<Option<(InstId, InstId)>> = mates
            .iter()
            .map(|m| Some((self.model.board_of(m.a)?, self.model.board_of(m.b)?)))
            .collect();
        let mut starts: Vec<InstId> = ends.iter().flatten().flat_map(|&(a, b)| [a, b]).collect();
        starts.sort();
        starts.dedup();
        let neighbours = |board: InstId| {
            ends.iter()
                .flatten()
                .filter_map(|&(a, b)| {
                    (a == board)
                        .then_some(b)
                        .or_else(|| (b == board).then_some(a))
                })
                .collect::<BTreeSet<InstId>>()
                .len()
        };
        starts.sort_by_key(|&b| (neighbours(b) > 1, b));
        let mut order = Vec::new();
        let mut reached_by = HashMap::new();
        let mut seen = BTreeSet::new();
        for start in starts {
            if !seen.insert(start) {
                continue;
            }
            let mut todo = VecDeque::from([start]);
            while let Some(at) = todo.pop_front() {
                order.push(at);
                for (m, end) in ends.iter().enumerate() {
                    let Some((a, b)) = *end else { continue };
                    let other = if a == at {
                        b
                    } else if b == at {
                        a
                    } else {
                        continue;
                    };
                    if seen.insert(other) {
                        reached_by.insert(other, m);
                        todo.push_back(other);
                    }
                }
            }
        }
        (order, reached_by)
    }

    /// A join the author wrote between two ports that the stack joins, though no one mate
    /// carries both: why it is refused, if it is.
    pub(crate) fn joined_by_stack(
        &mut self,
        a: InstId,
        b: InstId,
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
    ) -> Option<String> {
        if self.model.board_of(a) == self.model.board_of(b) {
            return None;
        }
        let other = self.port_pins(b);
        let shared = self.port_pins(a).into_iter().any(|(path, x)| {
            other.iter().any(|(p, y)| {
                let (x, y) = (nodes.of(self.find(x.0)), nodes.of(self.find(y.0)));
                *p == path && x == y && stacked.contains(&x)
            })
        });
        shared.then(|| {
            format!(
                "`.{}` and `.{}` are already joined by the stack, whose mates carry them from board to board; remove this one (a port join is for ports that no connector carries)",
                self.model.path_of(a),
                self.model.path_of(b)
            )
        })
    }

    // ---- the current between two boards -----------------------------------------------------

    /// The requirement that the contacts between each two neighbouring boards of a stack carry
    /// the current that crosses there (the module docs say how it is worked out). A mate of
    /// two ordinary connectors that carries a line of a stack (a card plugged into one board of
    /// it) is judged the same way for that line.
    pub(crate) fn require_stack_current(
        &mut self,
        mates: &[Mate],
        read: &[Option<Sides>],
        nodes: &Nodes,
        stacked: &BTreeSet<usize>,
    ) {
        // The mates of each pair of neighbours that carry a line of a stack.
        let mut gaps: BTreeMap<(InstId, InstId), Vec<usize>> = BTreeMap::new();
        for (m, mate) in mates.iter().enumerate() {
            let on_stack = read[m]
                .iter()
                .flatten()
                .any(|(a, _)| a.root.is_some_and(|r| stacked.contains(&nodes.of(r))));
            if !on_stack {
                continue;
            }
            let (Some(a), Some(b)) = (self.model.board_of(mate.a), self.model.board_of(mate.b))
            else {
                continue;
            };
            gaps.entry((a.min(b), a.max(b))).or_default().push(m);
        }
        if gaps.is_empty() {
            return;
        }
        // Every port that is joined and draws: its board, and the lines of its `pos` and `neg`.
        let mut ports: Vec<InstId> = self.model.joins.iter().flat_map(|&(a, b)| [a, b]).collect();
        ports.sort_by_key(|&p| self.model.path_of(p));
        ports.dedup();
        // A port that a `~` alone joins to a port of the stack is on that port's lines: what it
        // draws comes through them.
        let mut lines: HashMap<InstId, (usize, usize)> = HashMap::new();
        let mut draws: HashMap<InstId, FieldId> = HashMap::new();
        for &port in &ports {
            let (Some((current, pos)), Some(Member::Inst(neg))) =
                (self.model.draw_of(port), self.model.member(port, "neg"))
            else {
                continue;
            };
            draws.insert(port, current);
            let line = (nodes.of(self.find(pos.0)), nodes.of(self.find(neg.0)));
            lines.insert(port, line);
        }
        let carried: BTreeSet<usize> = gaps
            .values()
            .flatten()
            .filter_map(|&m| read[m].as_ref())
            .flatten()
            .filter_map(|(a, _)| a.root)
            .map(|r| nodes.of(r))
            .collect();
        for join in self.model.explicit_joins.clone() {
            for (from, to) in [(join.a, join.b), (join.b, join.a)] {
                if let Some(&line) = lines.get(&from)
                    && carried.contains(&line.0)
                    && lines.get(&to).is_some_and(|l| !carried.contains(&l.0))
                {
                    lines.insert(to, line);
                }
            }
        }

        let mut relations = Vec::new();
        for (&(u, v), gap) in &gaps {
            let sides = self.sides_of(mates, &gaps, u, v);
            // The currents of the ports of one rail on each side of the gap.
            let across = |rail: usize, ground: Option<usize>| -> Option<(RExpr, RExpr)> {
                let mut sum: [Vec<FieldId>; 2] = Default::default();
                for &port in &ports {
                    let (Some(&(pos, neg)), Some(&current)) = (lines.get(&port), draws.get(&port))
                    else {
                        continue;
                    };
                    if pos != rail || ground.is_some_and(|g| g != neg) {
                        continue;
                    }
                    let Some(&side) = self.model.board_of(port).and_then(|b| sides.get(&b)) else {
                        continue;
                    };
                    sum[side].push(current);
                }
                let [lower, upper] = sum.map(add);
                let (lower, upper) = (lower?, upper?);
                let neg = |e: &RExpr| RExpr::Neg(Box::new(e.clone()));
                Some((
                    RExpr::Min(Box::new(upper.clone()), Box::new(neg(&lower))),
                    RExpr::Min(Box::new(neg(&upper)), Box::new(lower)),
                ))
            };
            // For each line carried across: the role and how many contacts of each mate.
            let mut carriers: BTreeMap<usize, (Role, BTreeMap<usize, usize>)> = BTreeMap::new();
            for &m in gap {
                for (a, b) in read[m].iter().flatten() {
                    let Some(root) = a.root else { continue };
                    if a.role != b.role
                        || !matches!(a.role, Role::Power | Role::Ground)
                        || !stacked.contains(&nodes.of(root))
                    {
                        continue;
                    }
                    let (_, count) = carriers
                        .entry(nodes.of(root))
                        .or_insert_with(|| (a.role, BTreeMap::new()));
                    *count.entry(m).or_default() += 1;
                }
            }
            for (node, (role, contacts)) in carriers {
                let currents = if role == Role::Power {
                    across(node, None)
                } else {
                    // The rails that return through this ground add up.
                    let rails: BTreeSet<usize> = ports
                        .iter()
                        .filter_map(|p| lines.get(p))
                        .filter(|l| l.1 == node)
                        .map(|l| l.0)
                        .collect();
                    let terms: Vec<(RExpr, RExpr)> = rails
                        .into_iter()
                        .filter_map(|r| across(r, Some(node)))
                        .collect();
                    let total = |way: fn(&(RExpr, RExpr)) -> RExpr| {
                        terms
                            .iter()
                            .map(way)
                            .reduce(|x, y| RExpr::Bin(BinOp::Add, Box::new(x), Box::new(y)))
                    };
                    total(|t| t.0.clone()).zip(total(|t| t.1.clone()))
                };
                let Some((one, other)) = currents else {
                    continue;
                };
                for (m, contacts) in contacts {
                    for part in [mates[m].a, mates[m].b] {
                        let Some(rating) = self.field(part, "pin_current") else {
                            continue;
                        };
                        let count =
                            Quantity::point(Dimension::NONE, contacts as f64).expect("a count");
                        let capacity = RExpr::Bin(
                            BinOp::Mul,
                            Box::new(RExpr::Const(count)),
                            Box::new(RExpr::Field(rating)),
                        );
                        for current in [one.clone(), other.clone()] {
                            relations.push(Relation {
                                lhs: capacity.clone(),
                                op: CmpOp::Ge,
                                rhs: current,
                                source: mates[m].source,
                                span: mates[m].span,
                                written: None,
                                own: false,
                            });
                        }
                    }
                }
            }
        }
        std::sync::Arc::make_mut(&mut self.model.relations).extend(relations);
    }

    /// Which side of the gap between neighbours `u` and `v` each board is on: 0 with `u`, 1
    /// with `v`. The other boards of the stack say first; a board that hangs off one of them by
    /// an ordinary mate or a `~` is on its side.
    fn sides_of(
        &self,
        mates: &[Mate],
        gaps: &BTreeMap<(InstId, InstId), Vec<usize>>,
        u: InstId,
        v: InstId,
    ) -> HashMap<InstId, usize> {
        let stack: Vec<(InstId, InstId)> = mates
            .iter()
            .filter(|m| self.is_stack_mate(m.a, m.b))
            .filter_map(|m| Some((self.model.board_of(m.a)?, self.model.board_of(m.b)?)))
            .collect();
        let mut all: Vec<(InstId, InstId)> = gaps.keys().copied().collect();
        let ends = mates
            .iter()
            .map(|m| (m.a, m.b))
            .chain(self.model.explicit_joins.iter().map(|j| (j.a, j.b)));
        for (a, b) in ends {
            if let (Some(a), Some(b)) = (self.model.board_of(a), self.model.board_of(b)) {
                all.push((a, b));
            }
        }
        let mut sides = HashMap::from([(u, 0), (v, 1)]);
        for edges in [&stack, &all] {
            let mut grew = true;
            while grew {
                grew = false;
                for &(a, b) in edges.iter() {
                    if (a, b) == (u, v) || (a, b) == (v, u) {
                        continue;
                    }
                    for (from, to) in [(a, b), (b, a)] {
                        if let Some(&side) = sides.get(&from)
                            && !sides.contains_key(&to)
                        {
                            sides.insert(to, side);
                            grew = true;
                        }
                    }
                }
            }
        }
        sides
    }

    fn states_contacts(&self, part: InstId) -> bool {
        self.field(part, "contacts")
            .is_some_and(|f| matches!(self.model.field(f).domain, Domain::Quantity(_)))
    }
}

/// The columns that mates make of connectors: each a chain of connectors from one end to the
/// other. A connector is in two mates at most, so a set of them is a chain or a ring; a ring of
/// connectors is a ring of boards, which is refused before.
fn columns(mates: &[(InstId, InstId)]) -> Vec<Vec<InstId>> {
    let mut next: BTreeMap<InstId, Vec<InstId>> = BTreeMap::new();
    for &(a, b) in mates {
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let mut seen: BTreeSet<InstId> = BTreeSet::new();
    let mut out = Vec::new();
    for (&start, partners) in &next {
        if partners.len() != 1 || seen.contains(&start) {
            continue;
        }
        let mut column = vec![start];
        seen.insert(start);
        let mut at = start;
        while let Some(&to) = next[&at].iter().find(|p| !seen.contains(p)) {
            column.push(to);
            seen.insert(to);
            at = to;
        }
        out.push(column);
    }
    out
}

/// The sum of the currents, `None` for none.
fn add(fields: Vec<FieldId>) -> Option<RExpr> {
    fields
        .into_iter()
        .map(RExpr::Field)
        .reduce(|x, y| RExpr::Bin(BinOp::Add, Box::new(x), Box::new(y)))
}
