//! The design's nets (design 4.3): each elaborated net once per index of its multiplicity,
//! with the pads of its part pins, a tail net's derived name taking the copy's path, and the
//! errors of a net name a tail makes several (`messages::NET_TAIL_NAME`) and of two nets of one
//! name (`messages::DUPLICATE_NET`). Nets with no pad are dropped, and so is a net of one part
//! pin that no source names and no bundle of the board's own carries, as the old path drops it. This file belongs to W2.
//!
//! - **A copy of a net** is the net and an index, one entry per factor of the net's `mult`. A
//!   pin's copy is on the net's copy whose index is the start of the pin's own: a capacitor
//!   group in parallel on a rail (a net of multiplicity one) puts every capacitor's pads on one
//!   net, and a net inside `.stages[1..]` is one net per stage.
//! - **A line** (07b 4.2) is a pin node of its own, on a net of its own: the net of the line
//!   and the net of the physical pin `Resolved::pins` puts it on are one net of the design, as
//!   they are one node of the DC analysis.
//! - **A name** is the elaborated one (05 4.5): a `Given` name, then a `Default`, then the
//!   `Derived` one. A design net made of several elaborated nets (a line's and its pin's) takes
//!   the first `Given` name of them by net id, then the first `Default`, then the `Derived`
//!   one of the net whose naming pin ranks lowest and sorts first (`naming_pin`, 05 4.5.4). A `Derived` name takes the copy's index (`net-stages[2].r.a`), and on a member
//!   board of a system it is written from the board, as the board's own design is.
//!
//! What the graph reads of the nets (`graph.rs`) is a [`NetMap`]: the design net each copy of
//! an elaborated net is on.

use std::collections::BTreeMap;

use netsmith_core::{Net, PinRef};
use netsmith_elaborate::messages as paths;
use netsmith_elaborate::model::{IExpr, InstId, Mult, NetId, NetName, PinId, PinSource};
use netsmith_semantics::Diagnostic;
use netsmith_semantics::source::At;

use crate::Cx;
use crate::messages;
use crate::model::PartTable;

/// The nets of the board, sorted by name, each net's pins sorted by part position and pad.
/// Counts each net in `Work::nets`, and each net made of a copy of a tail net in
/// `Work::copies`.
pub(crate) fn nets(cx: &mut Cx<'_>, table: &PartTable) -> Vec<Net> {
    let map = NetMap::new(cx, table);
    let problems = problems(cx, &map);
    for d in problems {
        cx.report(d);
    }
    cx.work.nets += map.nets.len() as u64;
    cx.work.copies += map.copies;
    map.nets
}

/// The board's nets, and the design net each copy of an elaborated net with a pad is on.
#[derive(Debug, Clone, Default)]
pub(crate) struct NetMap {
    /// The design's nets, sorted by name.
    pub nets: Vec<Net>,
    /// The index in `nets` of each copy of an elaborated net that is on one.
    of: BTreeMap<Key, usize>,
    /// Each design net's name, where it comes from, and its first part pin, by its index in
    /// `nets`.
    named: Vec<Named>,
    /// The design nets made of a copy of a tail net.
    copies: u64,
}

/// A copy of an elaborated net: the net, and one index entry per factor of its `mult`.
type Key = (NetId, Vec<u32>);

/// What the errors of a design net read.
#[derive(Debug, Clone)]
struct Named {
    /// Where its name is stated: the `Given` or `Default` statement, `None` for a `Derived`
    /// name.
    stated: Option<At>,
    /// Its first part pin, as a message writes it (`.r1.a`), and where its part is declared.
    first: (String, At),
}

impl NetMap {
    /// The nets of the board whose parts are `table`.
    pub fn new(cx: &Cx<'_>, table: &PartTable) -> NetMap {
        let board = cx.board();
        // Each copy of a net a part pin with pads is on, with those pads, in table order.
        let mut keys: Vec<Key> = Vec::new();
        let mut ix: BTreeMap<Key, usize> = BTreeMap::new();
        let mut intern = |key: Key, keys: &mut Vec<Key>| {
            *ix.entry(key.clone()).or_insert_with(|| {
                keys.push(key);
                keys.len() - 1
            })
        };
        // The pads on each key, each with the part's position, and the key's first part pin.
        let mut pads: Vec<(usize, PinRef, usize, usize)> = Vec::new();
        for (pos, row) in table.rows.iter().enumerate() {
            for (k, pin) in row.pins.iter().enumerate() {
                let key = key_of(cx, pin.pin, &pin.index);
                let i = intern(key, &mut keys);
                for pad in &pin.pads {
                    pads.push((
                        i,
                        PinRef {
                            refdes: row.refdes.clone(),
                            pin: pad.clone(),
                        },
                        pos,
                        k,
                    ));
                }
            }
        }
        // A line and the physical pin it is put on are one net: each copy of a part with a
        // line put on one of its pins joins the line's net and the pin's.
        let mut lines_of: BTreeMap<InstId, Vec<(PinId, PinId)>> = BTreeMap::new();
        for (&line, &physical) in &cx.resolved.pins {
            let l = &board.lines[line.index()];
            let part = board.offers[l.offer.index()].part;
            lines_of.entry(part).or_default().push((l.node, physical));
        }
        let mut joins: Vec<(usize, usize)> = Vec::new();
        for row in &table.rows {
            for &(node, physical) in lines_of.get(&row.part.inst).into_iter().flatten() {
                let a = intern(key_of(cx, node, &row.part.index), &mut keys);
                let b = intern(key_of(cx, physical, &row.part.index), &mut keys);
                joins.push((a, b));
            }
        }
        let mut uf = Union::new(keys.len());
        for (a, b) in joins {
            uf.join(a, b);
        }
        // The design nets: the components of the keys that have a pad, in the order of their
        // first key.
        let mut comp_of_root: BTreeMap<usize, usize> = BTreeMap::new();
        let mut comps: Vec<Vec<usize>> = Vec::new();
        let mut comp = vec![0; keys.len()];
        for (k, c) in comp.iter_mut().enumerate() {
            let root = uf.find(k);
            *c = *comp_of_root.entry(root).or_insert_with(|| {
                comps.push(Vec::new());
                comps.len() - 1
            });
            comps[*c].push(k);
        }
        let mut pads_of: Vec<Vec<(usize, &PinRef, usize)>> = vec![Vec::new(); comps.len()];
        for (k, r, pos, pin) in &pads {
            pads_of[comp[*k]].push((*pos, r, *pin));
        }
        let mut made: Vec<(String, Named, Vec<PinRef>, bool)> = Vec::new();
        let mut made_of: BTreeMap<usize, usize> = BTreeMap::new();
        for (c, members) in comps.iter().enumerate() {
            let mut refs = std::mem::take(&mut pads_of[c]);
            if refs.is_empty() {
                continue;
            }
            let mut members: Vec<&Key> = members.iter().map(|&k| &keys[k]).collect();
            members.sort();
            let (name, stated) = name_of(cx, &members);
            // A part pin that nothing joins to another, on a net no source names and that no
            // bundle of the board's own carries, is on no net (the old path's rule,
            // `netsmith-check`'s `connect.rs`): an unused pin, or a header's contact that only
            // its `.mating` holds. A board's own rail or bus reaches past the board.
            let alone = refs.iter().all(|r| (r.0, r.2) == (refs[0].0, refs[0].2));
            let boundary = members.iter().any(|(net, _)| cx.board().net(*net).boundary);
            if alone && stated.is_none() && !boundary {
                continue;
            }
            let first = refs
                .iter()
                .min_by_key(|(pos, _, pin)| (*pos, *pin))
                .map(|&(pos, _, pin)| {
                    let row = &table.rows[pos];
                    (
                        format!(".{}.{}", row.tree_path, row.pins[pin].name),
                        board.inst(row.part.inst).declared,
                    )
                })
                .expect("a net with a pad has a part pin");
            refs.sort_by(|a, b| (a.0, &a.1.pin).cmp(&(b.0, &b.1.pin)));
            // Two pins of one part on the same pad are one physical pin; sorted, they are side
            // by side.
            let mut out: Vec<PinRef> = refs.into_iter().map(|(_, r, _)| r.clone()).collect();
            out.dedup();
            let copy = members.iter().any(|(n, _)| !board.net(*n).mult.is_one());
            made_of.insert(c, made.len());
            made.push((name, Named { stated, first }, out, copy));
        }
        let mut order: Vec<usize> = (0..made.len()).collect();
        order.sort_by(|&a, &b| made[a].0.cmp(&made[b].0).then(a.cmp(&b)));
        let mut rank = vec![0; made.len()];
        for (r, &m) in order.iter().enumerate() {
            rank[m] = r;
        }
        let mut of = BTreeMap::new();
        for (c, &m) in &made_of {
            for &k in &comps[*c] {
                of.insert(keys[k].clone(), rank[m]);
            }
        }
        let mut nets = Vec::with_capacity(made.len());
        let mut named = Vec::with_capacity(made.len());
        let mut copies = 0;
        let mut made: Vec<Option<_>> = made.into_iter().map(Some).collect();
        for &m in &order {
            let (name, n, pins, copy) = made[m].take().expect("each net once");
            copies += u64::from(copy);
            nets.push(Net { name, pins });
            named.push(n);
        }
        NetMap {
            nets,
            of,
            named,
            copies,
        }
    }

    /// The name of the design net the copy `index` of the pin node `pin` is on, when that net
    /// has a pad. `index` has an entry per factor of the pin's `mult` (or more).
    pub fn net_of_pin(&self, cx: &Cx<'_>, pin: PinId, index: &[u32]) -> Option<&str> {
        self.of
            .get(&key_of(cx, pin, index))
            .map(|&i| self.nets[i].name.as_str())
    }

    /// The names of the design nets every copy of the elaborated net `net` is on, in the order
    /// of the copies.
    pub fn names_of(&self, net: NetId) -> Vec<&str> {
        self.of
            .range((net, Vec::new())..)
            .take_while(|((n, _), _)| *n == net)
            .map(|(_, &i)| self.nets[i].name.as_str())
            .collect()
    }
}

/// The copy of the net of `pin` that the pin's copy `index` is on: the start of the index, an
/// entry per factor of the net's `mult`.
fn key_of(cx: &Cx<'_>, pin: PinId, index: &[u32]) -> Key {
    let net = cx.board().pin(pin).net;
    let n = cx.board().net(net).mult.factors.len().min(index.len());
    (net, index[..n].to_vec())
}

/// The name of a design net made of the copies `keys`, sorted by net id, and where it is
/// stated (module doc).
fn name_of(cx: &Cx<'_>, keys: &[&Key]) -> (String, Option<At>) {
    let board = cx.board();
    for &(net, _) in keys {
        if let NetName::Given(text, at) = &board.net(*net).name {
            return (text.clone(), Some(*at));
        }
    }
    for &(net, _) in keys {
        if let NetName::Default(text, at) = &board.net(*net).name {
            return (text.clone(), Some(*at));
        }
    }
    // A derived name is already its own board's path (`net-led.anode` on a system's board
    // `.led`, elaborate's `system::rename`), so only a tail's index is filled in. Of several,
    // the one of the lowest rank whose path sorts first (05 4.5.4), never the first by net id,
    // which follows the order of declaration.
    let named = keys
        .iter()
        .map(|&(net, index)| {
            let (rank, _) = netsmith_elaborate::naming_pin(cx.program(), board, *net);
            let text = crate::model::fill_path(board.net(*net).name.text(), index);
            (rank, text)
        })
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| paths::path_order(&a.1, &b.1)))
        .expect("a design net has an elaborated net");
    (named.1, None)
}

/// The errors of the board's nets: a `Given` or `Default` name on a net a tail makes several
/// (open question 6), and two design nets of one name.
fn problems(cx: &Cx<'_>, map: &NetMap) -> Vec<Diagnostic> {
    let board = cx.board();
    let program = cx.program();
    let mut out = Vec::new();
    let mut tail_named: Vec<&str> = Vec::new();
    for (n, net) in board.nets.iter().enumerate() {
        let (text, at) = match &net.name {
            NetName::Given(t, at) | NetName::Default(t, at) => (t.as_str(), *at),
            NetName::Derived(_) => continue,
        };
        // A net with no part's pin is no copper; and it is on this board.
        let Some(&first) = net.pins.iter().find(|&&p| {
            matches!(
                board.pin(p).source,
                PinSource::Row { .. } | PinSource::Alias(_)
            )
        }) else {
            continue;
        };
        if !cx.on_board(board.pin(first).owner) {
            continue;
        }
        let count = copies(cx, &net.mult);
        if count <= 1 {
            continue;
        }
        // The statement's place: the `.net` on this net the relation at `at` states (a default
        // is written once for every instance of its definition), else the first part pin's.
        let path = board
            .relations
            .iter()
            .filter(|r| r.written.at == at)
            .find_map(|r| match r.left {
                IExpr::Slot(s)
                    if board
                        .slot(s)
                        .pin
                        .is_some_and(|p| board.pin(p).net.index() == n) =>
                {
                    Some(paths::slot_path(program, board, s))
                }
                _ => None,
            })
            .unwrap_or_else(|| format!("{}.net", paths::pin_path(program, board, first)));
        out.push(Diagnostic::error(
            messages::NET_TAIL_NAME,
            at,
            messages::net_tail_name(&path, count, text),
        ));
        tail_named.push(text);
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, net) in map.nets.iter().enumerate() {
        if tail_named.contains(&net.name.as_str()) {
            continue;
        }
        let Some(&j) = seen.get(net.name.as_str()) else {
            seen.insert(&net.name, i);
            continue;
        };
        let (one, two) = (&map.named[j], &map.named[i]);
        let at = two.stated.unwrap_or(two.first.1);
        let other = one.stated.unwrap_or(one.first.1);
        out.push(
            Diagnostic::error(
                messages::DUPLICATE_NET,
                at,
                messages::duplicate_net(&net.name, &one.first.0, &two.first.0),
            )
            .with_related(other, "the other net"),
        );
    }
    out
}

/// How many things of multiplicity `mult` there are: the product over its factors of
/// `n - lo`, `n` the factor's count (`Resolved::counts`, through `CountVar::same_as`).
fn copies(cx: &Cx<'_>, mult: &Mult) -> u64 {
    let board = cx.board();
    mult.factors.iter().fold(1u64, |acc, f| {
        let var = &board.counts[f.count.index()];
        let n = cx
            .resolved
            .counts
            .get(&f.count)
            .or_else(|| var.same_as.and_then(|s| cx.resolved.counts.get(&s)))
            .copied()
            .unwrap_or(f.lo);
        acc.saturating_mul(u64::from(n.saturating_sub(f.lo)))
    })
}

/// A union-find over `0..n`.
struct Union {
    parent: Vec<usize>,
}

impl Union {
    fn new(n: usize) -> Union {
        Union {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}
