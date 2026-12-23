//! The connection findings: which connections are missing (`unconnected_items`) and which
//! tracks and vias lead nowhere (`track_dangling`, `via_dangling`), read from the board's one
//! connectivity model ([`crate::connectivity`]), which holds the join rule: exact shapes that
//! run into each other by more than [`super::shape::JOIN`], as KiCad joins them (issue #1334),
//! the arc exception of issue #1542 ([`super::shape::ARC_TOUCH`]), and pours joined through
//! their fill. Copper that only touches, or misses by less than [`NEAR_MISS`], is said so in the
//! finding, so a near miss is never silent. Each net's separate pieces are joined, in the
//! finding, by the shortest connections between their anchors, which is how KiCad's ratsnest
//! picks them.

use super::checks::Out;
use super::model::{Copper, Kind, Model};
use super::shape::{Shape, gap, joined};
use super::{Finding, Rule};
use crate::connectivity::{Connectivity, Dangle, PourReach};
use crate::geom::Pt;
use std::collections::BTreeMap;

/// Copper of one net this near other copper of it, and not joined, is a near miss: the finding
/// that the two are not connected says how far apart they are (issue #1334).
pub(crate) const NEAR_MISS: f64 = 0.01;

/// What a finding adds of copper that misses other copper of its net by `gap` mm.
fn near_miss(gap: f64, what: &str) -> String {
    if gap >= NEAR_MISS {
        String::new()
    } else if gap < 1e-6 {
        format!(
            "; it only touches {what}, and copper that touches without running into it is not joined (as in KiCad): run it into it"
        )
    } else {
        format!("; it misses {what} by {gap:.4} mm: run it into it")
    }
}

/// Whether the round end of a track at `end`, of half width `half`, is joined to copper made of
/// `shapes` (a pad's, a via's, a straight track's): it runs into them by more than [`JOIN`]. The
/// rule the check joins a track's end by, and the one `board nets` traces a net's length by
/// (issue #1582), so the two never disagree on what a track's end reaches.
pub fn end_joins(end: Pt, half: f64, shapes: &[Shape]) -> bool {
    crate::connectivity::end_joins(end, half, shapes)
}

/// Whether two pieces of copper, each made of its shapes, are joined: some shape of one runs
/// into some shape of the other by more than [`JOIN`] (two pads that overlap, a via in a pad).
pub fn copper_joins(a: &[Shape], b: &[Shape]) -> bool {
    a.iter().any(|sa| b.iter().any(|sb| joined(sa, sb)))
}

/// The copper of a pad, as the check joins it: its outline's shapes.
pub fn pad_copper(pad: &crate::artwork::Pad) -> Vec<Shape> {
    super::model::outline_shapes(&crate::pads::outline(pad))
}

pub(crate) fn run(m: &Model<'_>, findings: &mut Vec<Finding>) {
    let conn = m.connectivity();
    let mut out = Out { m, findings };
    missing_connections(&mut out, conn);
    dangling(&mut out, conn);
}

/// The copper of one net as a graph (issue #1113): its items (indices into the model's), then
/// its fill pieces, joined as the connectivity joins them ([`crate::connectivity`]).
pub(crate) struct NetGraph {
    pub items: Vec<usize>,
    /// The neighbours of each node: `0..items.len()` are the items, the rest the fill pieces.
    pub adj: Vec<Vec<usize>>,
}

/// The graph of `net`'s copper.
pub(crate) fn net_graph(m: &Model<'_>, net: &str) -> NetGraph {
    let conn = m.connectivity();
    let n = m.items.len();
    let mine = |i: &usize| conn.nodes()[*i].net.as_deref() == Some(net);
    let items: Vec<usize> = (0..n).filter(mine).collect();
    let fills: Vec<usize> = (n..conn.nodes().len()).filter(mine).collect();
    let index = |node: usize| {
        if node < n {
            items.binary_search(&node).ok()
        } else {
            fills.binary_search(&node).ok().map(|k| items.len() + k)
        }
    };
    let adj = items
        .iter()
        .chain(&fills)
        .map(|&node| conn.neighbours(node).filter_map(index).collect())
        .collect();
    NetGraph { items, adj }
}

/// Whether the copper of its net joins the pad `number` of `part` (any pad of that number) to a
/// fill of its net ([`crate::connectivity::Connectivity::pad_reaches_pour`]); `None` when there
/// is no such pad on a net.
pub(crate) fn pad_reaches_pour(m: &Model<'_>, part: &str, number: &str) -> Option<PourReach> {
    let conn = m.connectivity();
    let pads: Vec<usize> = (0..m.art.pads.len())
        .filter(|&i| m.art.pads[i].part == part && m.art.pads[i].number == number)
        .collect();
    let mut answers: Vec<PourReach> = pads
        .iter()
        .filter_map(|&p| conn.pad_reaches_pour(p))
        .collect();
    if answers.is_empty() {
        return None;
    }
    if answers.contains(&PourReach::Joined) {
        return Some(PourReach::Joined);
    }
    Some(
        answers
            .iter()
            .position(|a| matches!(a, PourReach::NotMeasured(_)))
            .map_or(PourReach::Apart, |k| answers.swap_remove(k)),
    )
}

/// The least gap between the copper of two items.
fn copper_gap(a: &Copper, b: &Copper) -> f64 {
    a.shapes
        .iter()
        .flat_map(|sa| b.shapes.iter().map(move |sb| gap(sa, sb).d))
        .fold(f64::MAX, f64::min)
}

/// A piece of a net: items that are joined, and where they can be joined to another.
struct Piece {
    items: Vec<usize>,
}

fn missing_connections(out: &mut Out<'_>, conn: &Connectivity) {
    let m = out.m;
    let mut nets: BTreeMap<&str, BTreeMap<usize, Piece>> = BTreeMap::new();
    for (i, c) in m.items.iter().enumerate() {
        let Some(net) = c.net.as_deref() else {
            continue;
        };
        let root = conn.piece_of(i);
        nets.entry(net)
            .or_default()
            .entry(root)
            .or_insert_with(|| Piece { items: Vec::new() })
            .items
            .push(i);
    }
    for (net, pieces) in nets {
        if pieces.len() < 2 {
            continue;
        }
        let pieces: Vec<Piece> = pieces.into_values().collect();
        let anchors: Vec<Vec<(Pt, usize)>> = pieces
            .iter()
            .map(|p| {
                p.items
                    .iter()
                    .flat_map(|&i| m.items[i].anchors.iter().map(move |q| (*q, i)))
                    .collect()
            })
            .collect();
        // The shortest joins between pieces: Prim's tree on the distance between anchors.
        // `near[b]` is the nearest anchor pair from the tree to piece `b`.
        let mut in_tree = vec![false; pieces.len()];
        let mut near: Vec<Option<(f64, usize, usize)>> = vec![None; pieces.len()];
        let add = |x: usize,
                   in_tree: &mut Vec<bool>,
                   near: &mut Vec<Option<(f64, usize, usize)>>| {
            in_tree[x] = true;
            for b in (0..pieces.len()).filter(|b| !in_tree[*b]) {
                for &(qa, ia) in &anchors[x] {
                    for &(qb, ib) in &anchors[b] {
                        let d = qa.dist(qb);
                        // At equal distances KiCad takes the item on a layer the other
                        // has, then a track, then the longer.
                        let score = |i: usize, j: usize| {
                            let (a, b) = (&m.items[i], &m.items[j]);
                            let shared = a.layers.iter().any(|l| b.layers.contains(l));
                            let tracks = [i, j]
                                .iter()
                                .filter(|k| matches!(m.items[**k].kind, Kind::Track(_)))
                                .count();
                            (shared, tracks, (a.length + b.length).to_bits())
                        };
                        let better = near[b].is_none_or(|n| {
                            d < n.0 - 1e-9 || (d < n.0 + 1e-9 && score(ia, ib) > score(n.1, n.2))
                        });
                        if better {
                            near[b] = Some((d, ia, ib));
                        }
                    }
                }
            }
        };
        add(0, &mut in_tree, &mut near);
        for _ in 1..pieces.len() {
            let next = (0..pieces.len())
                .filter(|b| !in_tree[*b])
                .filter_map(|b| near[b].map(|n| (b, n)))
                .min_by(|x, y| x.1.0.total_cmp(&y.1.0));
            let Some((b, (d, ia, ib))) = next else { break };
            let (ca, cb) = (&m.items[ia], &m.items[ib]);
            let (qa, qb) = nearest_anchors(ca, cb);
            add(b, &mut in_tree, &mut near);
            // KiCad draws no line between points that coincide (two layers of copper laid
            // one over the other with no via between them).
            if d < 1e-6 {
                continue;
            }
            let miss = near_miss(copper_gap(ca, cb), &cb.item.what);
            out.push(
                Rule::UnconnectedItems,
                format!(
                    "net {net}: {} is not connected to {}, {d:.3} mm away{miss}",
                    ca.item.what, cb.item.what
                ),
                Pt::new((qa.x + qb.x) / 2.0, (qa.y + qb.y) / 2.0),
                None,
                vec![ca.item.clone(), cb.item.clone()],
            );
        }
    }
}

fn nearest_anchors(a: &Copper, b: &Copper) -> (Pt, Pt) {
    let mut best = (f64::MAX, a.anchors[0], b.anchors[0]);
    for &qa in &a.anchors {
        for &qb in &b.anchors {
            let d = qa.dist(qb);
            if d < best.0 {
                best = (d, qa, qb);
            }
        }
    }
    (best.1, best.2)
}

/// Tracks with an end that touches nothing and vias that join fewer than two layers, as the
/// connectivity finds them ([`Connectivity::dangling`]).
fn dangling(out: &mut Out<'_>, conn: &Connectivity) {
    let m = out.m;
    for d in conn.dangling() {
        match d {
            Dangle::TrackEnd { node: i, end } => {
                let c = &m.items[i];
                let Kind::Track(t) = c.kind else { continue };
                let track = &m.art.tracks[t];
                let layer = c.layers[0];
                // The copper of the net the end only just misses.
                let at = &Shape::disc(end, track.width / 2.0);
                let miss = m
                    .items
                    .iter()
                    .enumerate()
                    .filter(|&(j, o)| j != i && o.net == c.net && o.layers.contains(&layer))
                    .filter(|(_, o)| o.bounds.expanded(NEAR_MISS).overlaps(&at.bounds))
                    .flat_map(|(_, o)| o.shapes.iter().map(move |s| (gap(s, at).d, o)))
                    .filter(|(g, _)| *g < NEAR_MISS)
                    .min_by(|x, y| x.0.total_cmp(&y.0))
                    .map(|(g, o)| near_miss(g, &o.item.what))
                    .unwrap_or_default();
                out.push(
                    Rule::TrackDangling,
                    format!(
                        "{} has an end that touches nothing of net {}{miss}",
                        c.item.what,
                        c.net.as_deref().unwrap_or("")
                    ),
                    end,
                    Some(&track.layer),
                    vec![c.item.clone()],
                );
            }
            Dangle::Via {
                node: i,
                cluster,
                layers,
            } => {
                let c = &m.items[i];
                let beside = if cluster > 0 {
                    format!(" with the {cluster} via(s) its copper touches")
                } else {
                    String::new()
                };
                out.push(
                    Rule::ViaDangling,
                    format!(
                        "{}{beside} is joined to copper of its net on {layers} layer(s); a via needs at least two",
                        c.item.what
                    ),
                    c.item.at,
                    None,
                    vec![c.item.clone()],
                );
            }
        }
    }
}
