//! Lines on pins (07b 4.1–4.3; design 4.3): each used offer's lines matched to the physical
//! pins they may go on (Hopcroft–Karp), the least complete matching in line order, the lock
//! first; and row S5, a pool too small for its takers, found by König's deficient set
//! (`messages::POOL_SHORT`).
//!
//! - **Which lines take a pin** (07b 4.2.1). A taker's line (`.status: .u.gpio`) always does.
//!   A line of the offered instance itself does when that instance is joined: one of its
//!   lines is on a net with another pin. A `Pin` pool offer's own node is its first instance,
//!   so a pool that only declarations take from gives its node no pin.
//! - **Domains** (07b 4.2.2–4.2.3): `ILine::candidates`, less what a constant narrowing of
//!   `.pin` leaves out, in the order of the lock's pin for the line, then the pool's rows.
//! - **The least matching.** Hopcroft–Karp gives a maximum matching. Then, for each line in
//!   `LineId` order, the first pin of its domain that still leaves a matching as large is
//!   kept: moving the line there frees its old pin, and the line that held the new one looks
//!   for an augmenting path that no kept line is on.
//! - **Short** (S5). A line the maximum matching leaves out has an alternating search: its
//!   pins, the lines that hold them, their pins, and so on. The lines reached outnumber the
//!   pins reached (König), and that set is reported: by its pool when its pins are the
//!   pool's, every line by its path.
//!
//! Messages of this file that await the owner's review: the S5 forms for a set whose pins
//! are a pool's pins less some the board joins directly (``the pool App has 3 pins left, and
//! the board takes 4: ...``) and for one that is no pool's (``the lines `.a`, `.b` may go on
//! 1 pin: .p0; a pin carries one line``).
//!
//! This file belongs to P5 (wave C).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use netsmith_elaborate::messages::relative;
use netsmith_elaborate::model::{Board, InstId, LineId, OfferId, PinId, PinSource, Slotted};
use netsmith_semantics::diag::Diagnostic;

use crate::Cx;
use crate::messages::{POOL_SHORT, inst_path, pin_path};
use crate::model::Pins;

/// The pin each line of a used offer goes on.
pub(crate) fn assign(cx: &mut Cx<'_>, board: &Board) -> Pins {
    let program = cx.program();
    let lines = taking(board);
    let lock = cx.project.lock.map(|l| &l.pins);
    // Each line's domain, as pins, in the order of preference.
    let mut pins: Vec<PinId> = Vec::new();
    let mut index: BTreeMap<PinId, usize> = BTreeMap::new();
    let mut adj: Vec<Vec<usize>> = Vec::with_capacity(lines.len());
    for &l in &lines {
        let line = &board.lines[l.index()];
        let mut dom: Vec<PinId> = line
            .candidates
            .iter()
            .copied()
            .filter(|p| line.narrowed.as_ref().is_none_or(|(n, _)| n.contains(p)))
            .collect();
        if let Some(locked) = lock.and_then(|m| m.get(&bare(&pin_path(program, board, line.node))))
            && let Some(k) = dom
                .iter()
                .position(|&p| bare(&pin_path(program, board, p)) == *locked)
        {
            let p = dom.remove(k);
            dom.insert(0, p);
        }
        adj.push(
            dom.into_iter()
                .map(|p| {
                    *index.entry(p).or_insert_with(|| {
                        pins.push(p);
                        pins.len() - 1
                    })
                })
                .collect(),
        );
    }
    let mut m = Matching::new(&adj, pins.len());
    m.maximum(&mut cx.work.work);
    m.least(&mut cx.work.work);
    if !lines.is_empty() {
        cx.work.matchings += 1;
    }
    if m.size() < lines.len() {
        short(cx, board, &lines, &pins, &m);
    }
    lines
        .iter()
        .enumerate()
        .filter_map(|(i, &l)| m.left[i].map(|p| (l, pins[p])))
        .collect()
}

/// The lines that take a pin (07b 4.2.1), in `LineId` order.
fn taking(board: &Board) -> Vec<LineId> {
    let mut out = Vec::new();
    for (o, offer) in board.offers.iter().enumerate() {
        if !offer.used {
            continue;
        }
        let own: Vec<LineId> = offer
            .lines
            .iter()
            .copied()
            .filter(|&l| of_instance(board, OfferId::new(o), board.lines[l.index()].node))
            .collect();
        let joined = own.iter().any(|&l| {
            board
                .net(board.pin(board.lines[l.index()].node).net)
                .pins
                .len()
                > 1
        });
        out.extend(
            offer
                .lines
                .iter()
                .copied()
                .filter(|l| joined || !own.contains(l)),
        );
    }
    out.sort();
    out
}

/// Whether the line node `node` belongs to the offered instance of `offer` itself, not to a
/// declaration that takes from it.
fn of_instance(board: &Board, offer: OfferId, node: PinId) -> bool {
    let o = &board.offers[offer.index()];
    let pin = board.pin(node);
    if (pin.owner, pin.member) == (o.part, o.member) {
        return true;
    }
    let mut cur: InstId = pin.owner;
    while let Some((parent, m)) = board.inst(cur).parent {
        if (parent, m) == (o.part, o.member) {
            return true;
        }
        cur = parent;
    }
    false
}

/// A path without its leading dot, as the lock keys it.
fn bare(path: &str) -> String {
    path.strip_prefix('.').unwrap_or(path).to_string()
}

/// A matching of lines (left) to pins (right) over `adj`, each line's pins in its order of
/// preference.
struct Matching<'a> {
    adj: &'a [Vec<usize>],
    left: Vec<Option<usize>>,
    right: Vec<Option<usize>>,
}

impl<'a> Matching<'a> {
    fn new(adj: &'a [Vec<usize>], pins: usize) -> Matching<'a> {
        Matching {
            adj,
            left: vec![None; adj.len()],
            right: vec![None; pins],
        }
    }

    fn size(&self) -> usize {
        self.left.iter().flatten().count()
    }

    /// Hopcroft–Karp: phases of a breadth-first layering from the free lines, then
    /// vertex-disjoint shortest augmenting paths along it.
    fn maximum(&mut self, work: &mut u64) {
        let n = self.adj.len();
        loop {
            let mut dist: Vec<usize> = vec![usize::MAX; n];
            let mut queue = VecDeque::new();
            for (l, d) in dist.iter_mut().enumerate() {
                if self.left[l].is_none() {
                    *d = 0;
                    queue.push_back(l);
                }
            }
            let mut found = false;
            while let Some(l) = queue.pop_front() {
                for &p in &self.adj[l] {
                    *work += 1;
                    match self.right[p] {
                        None => found = true,
                        Some(m) if dist[m] == usize::MAX => {
                            dist[m] = dist[l] + 1;
                            queue.push_back(m);
                        }
                        Some(_) => {}
                    }
                }
            }
            if !found {
                return;
            }
            for l in 0..n {
                if self.left[l].is_none() {
                    self.layered(l, &mut dist, work);
                }
            }
        }
    }

    /// An augmenting path from `l` along the layers `dist`.
    fn layered(&mut self, l: usize, dist: &mut [usize], work: &mut u64) -> bool {
        for k in 0..self.adj[l].len() {
            let p = self.adj[l][k];
            *work += 1;
            let ok = match self.right[p] {
                None => true,
                Some(m) => dist[m] == dist[l] + 1 && self.layered(m, dist, work),
            };
            if ok {
                self.left[l] = Some(p);
                self.right[p] = Some(l);
                return true;
            }
        }
        dist[l] = usize::MAX;
        false
    }

    /// Makes the matching the least in line order, keeping its size: each matched line in
    /// turn takes the first pin of its domain from which the others still match.
    fn least(&mut self, work: &mut u64) {
        let mut kept = vec![false; self.adj.len()];
        for l in 0..self.adj.len() {
            let Some(had) = self.left[l] else { continue };
            for k in 0..self.adj[l].len() {
                let p = self.adj[l][k];
                if p == had {
                    break;
                }
                if let Some(o) = self.right[p]
                    && kept[o]
                {
                    continue;
                }
                let (left, right) = (self.left.clone(), self.right.clone());
                let holder = self.right[p];
                self.right[had] = None;
                self.left[l] = Some(p);
                self.right[p] = Some(l);
                kept[l] = true;
                let moved = match holder {
                    None => true,
                    Some(o) => {
                        self.left[o] = None;
                        let mut seen = vec![false; self.right.len()];
                        seen[p] = true;
                        self.augment(o, &kept, &mut seen, work)
                    }
                };
                if moved {
                    break;
                }
                self.left = left;
                self.right = right;
            }
            kept[l] = true;
        }
    }

    /// An augmenting path from the free line `l` that moves no kept line (Kuhn's search).
    fn augment(&mut self, l: usize, kept: &[bool], seen: &mut [bool], work: &mut u64) -> bool {
        for k in 0..self.adj[l].len() {
            let p = self.adj[l][k];
            *work += 1;
            if seen[p] {
                continue;
            }
            seen[p] = true;
            let ok = match self.right[p] {
                None => true,
                Some(o) => !kept[o] && self.augment(o, kept, seen, work),
            };
            if ok {
                self.left[l] = Some(p);
                self.right[p] = Some(l);
                return true;
            }
        }
        false
    }

    /// The lines and pins an alternating search reaches from the free line `l` (König).
    fn reach(&self, l: usize) -> (BTreeSet<usize>, BTreeSet<usize>) {
        let mut lines = BTreeSet::from([l]);
        let mut pins = BTreeSet::new();
        let mut todo = vec![l];
        while let Some(x) = todo.pop() {
            for &p in &self.adj[x] {
                if pins.insert(p)
                    && let Some(o) = self.right[p]
                    && lines.insert(o)
                {
                    todo.push(o);
                }
            }
        }
        (lines, pins)
    }
}

/// Reports each set of lines that has fewer pins than lines (S5).
fn short(cx: &mut Cx<'_>, board: &Board, lines: &[LineId], pins: &[PinId], m: &Matching<'_>) {
    // The deficient sets, merged where they share a pin.
    let mut sets: Vec<(BTreeSet<usize>, BTreeSet<usize>)> = Vec::new();
    for l in 0..lines.len() {
        if m.left[l].is_some() {
            continue;
        }
        let (mut ls, mut ps) = m.reach(l);
        let mut k = 0;
        while k < sets.len() {
            if !sets[k].1.is_disjoint(&ps) || !sets[k].0.is_disjoint(&ls) {
                let (a, b) = sets.remove(k);
                ls.extend(a);
                ps.extend(b);
            } else {
                k += 1;
            }
        }
        sets.push((ls, ps));
    }
    let program = cx.program();
    let mut found = Vec::new();
    for (ls, ps) in sets {
        let set_lines: Vec<LineId> = ls.iter().map(|&i| lines[i]).collect();
        let set_pins: BTreeSet<PinId> = ps.iter().map(|&i| pins[i]).collect();
        // A line whose narrowing leaves none of its pins is the narrowing's error.
        if set_pins.is_empty()
            && set_lines
                .iter()
                .all(|l| board.lines[l.index()].narrowed.is_some())
        {
            continue;
        }
        let part = board.offers[board.lines[set_lines[0].index()].offer.index()].part;
        let names: Vec<String> = set_lines
            .iter()
            .map(|l| {
                format!(
                    "`{}`",
                    pin_path(program, board, board.lines[l.index()].node)
                )
            })
            .collect();
        let names = names.join(", ");
        let message = match pool_of(cx, board, part, &set_pins) {
            Some((pool, true)) => format!(
                "the pool {pool} has {} pins, and the board takes {}: {names}",
                set_pins.len(),
                set_lines.len()
            ),
            Some((pool, false)) => format!(
                "the pool {pool} has {} pins left, and the board takes {}: {names}",
                set_pins.len(),
                set_lines.len()
            ),
            None => {
                let to = inst_path(board, part);
                let list: Vec<String> = set_pins
                    .iter()
                    .map(|&p| relative(&pin_path(program, board, p), &to))
                    .collect();
                let word = if set_pins.len() == 1 { "pin" } else { "pins" };
                format!(
                    "the lines {names} may go on {} {word}: {}; a pin carries one line",
                    set_pins.len(),
                    list.join(", ")
                )
            }
        };
        found.push(Diagnostic::error(
            POOL_SHORT,
            board.inst(part).declared,
            message,
        ));
    }
    for d in found {
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
}

/// The pool of `part` whose pins `set` is: `(name, true)` when it is every pin of the pool,
/// `(name, false)` when it is those the board does not join directly.
fn pool_of(
    cx: &Cx<'_>,
    board: &Board,
    part: InstId,
    set: &BTreeSet<PinId>,
) -> Option<(String, bool)> {
    let inst = board.inst(part);
    let def = cx.program().def(inst.def);
    for pool in &def.pools {
        let all: BTreeSet<PinId> = pool
            .pins
            .iter()
            .filter_map(|m| match inst.members.get(m.index()) {
                Some(Slotted::Pin(p)) => Some(*p),
                _ => None,
            })
            .collect();
        if all == *set {
            return Some((pool.name.clone(), true));
        }
        let free: BTreeSet<PinId> = all
            .iter()
            .copied()
            .filter(|&p| {
                matches!(board.pin(p).source, PinSource::Row { .. })
                    && board.net(board.pin(p).net).pins.len() == 1
            })
            .collect();
        if !set.is_empty() && free == *set {
            return Some((pool.name.clone(), false));
        }
    }
    None
}

/// The line assignment of an elaborated board, with what it reported and counted: for the
/// tests (`internals`). A resolve assigns the lines itself.
pub fn assign_lines(
    project: &crate::Project<'_>,
    elaborated: &netsmith_elaborate::Elaborated,
) -> (Pins, Vec<Diagnostic>, crate::Work) {
    let mut cx = Cx::new(project, elaborated.board.def, crate::Work::default());
    let pins = assign(&mut cx, &elaborated.board);
    (pins, cx.diagnostics, cx.work)
}
