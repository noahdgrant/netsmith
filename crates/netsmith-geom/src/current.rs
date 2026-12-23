//! The DC current in each conductor of a net's [`Network`] (issue #1767): Kirchhoff's laws on the
//! copper as a network of resistors, so that each track is held to the current that flows in it
//! and not to its net's whole current.
//!
//! **What flows in.** Each pin whose current is known draws it ([`Draw`]: the most it takes, the
//! design's `.current` or what the model finds through it), and the pads of the pins whose
//! current is not known (a regulator's output, a capacitor's, a connector's) supply what the
//! draws take ([`Network::currents`]'s `supplies`). The pads of one pin are one place: the part
//! joins them. Every draw is taken as anything from nothing up to its current, so a conductor is
//! held to the most it carries over all of them: the sum, over the draws, of its share of each.
//!
//! **How it is solved.** The places and conductors fall apart into blocks (the biconnected
//! components: a track that closes no loop is a block of its own). A block's currents depend only
//! on what enters it at each of its places, and that is what the copper beyond each place draws,
//! however the copper beyond is drawn. A block of one conductor carries all that the places past
//! it draw, whatever its resistance. A loop is solved by its node voltages, directly (Gaussian
//! elimination, one solve for each place it feeds) up to [`MAX_DENSE_PLACES`] places, and by
//! conjugate gradients past that, each conductor's conductance as the caller gives it (the
//! inverse of [`crate::Conductor::ohms`]). The work is counted ([`Currents::work`]).
//!
//! **What is not measured, and said.**
//! - A conductor of a loop that holds two places of supply ([`Unknown::BetweenSupplies`]): how
//!   the supplies share the current is not known, nor so what flows between them.
//! - A conductor of a loop through a fill ([`Flow::NotMeasured`]): a fill is one place of no
//!   resistance (an area's resistance is not modelled), so the share of the loop's current that
//!   passes through the conductor is not known. What is known is that it carries no more than all
//!   that the loop feeds: the flow of a resistive network runs from its supplies to its draws and
//!   never round a loop, so no conductor carries more than what enters. A loop passes through a
//!   fill only where two of its conductors end at a fill's place on two joints ([`Network`]'s
//!   header): two tracks that end at one via in a fill share the via's joint, and the fill parts
//!   nothing of their current.
//! - A conductor whose two ends are one place ([`Unknown::Shorted`]: a pad, a via, or a fill,
//!   covers it).
//! - A piece of the net with no place of supply ([`Unknown::NoSupply`]).
//! - Copper that leads to no pad, away from the supply ([`Unknown::LeadsNowhere`]): unfinished
//!   copper, which carries nothing yet and is held as it will be when it is joined.

use crate::connectivity::Network;

/// The most places of a loop solved directly (Gaussian elimination, some tens of millions of
/// operations at most); a larger loop is solved by conjugate gradients, each solve at most
/// `20 n + 100` iterations for `n` places.
pub const MAX_DENSE_PLACES: usize = 400;

/// A pin that draws a current from its net: the places of its pads (joined inside the part) and
/// the most it takes, in amperes.
#[derive(Debug, Clone, PartialEq)]
pub struct Draw {
    pub places: Vec<usize>,
    pub current: f64,
}

/// Why the current in a conductor is not known.
#[derive(Debug, Clone, PartialEq)]
pub enum Unknown {
    /// It lies in a loop, or is a track, between places of supply, whose shares are not known.
    BetweenSupplies,
    /// Its piece of the net has no place of supply: what feeds the draws is not known.
    NoSupply,
    /// Both its ends are one place: the fills listed (their nodes) join them, or with none, a
    /// pad's or a via's copper.
    Shorted { fills: Vec<usize> },
    /// Past it, away from the supply, is no pad: the copper is unfinished, and what it will
    /// carry is not known.
    LeadsNowhere,
}

/// What flows in one conductor.
#[derive(Debug, Clone, PartialEq)]
pub enum Flow {
    /// For each draw, by its index, the current from the conductor's `from` to its `to` for each
    /// ampere the draw takes (signed).
    Measured(Vec<f64>),
    /// It lies in a loop through the fills listed (their nodes), whose resistance is not
    /// modelled: it carries at most what the draws listed (their indices) take.
    NotMeasured {
        fills: Vec<usize>,
        draws: Vec<usize>,
    },
    Unknown(Unknown),
}

/// The flow in each conductor of a [`Network`], by its index, and the draws' currents.
#[derive(Debug, Clone, PartialEq)]
pub struct Currents {
    pub flows: Vec<Flow>,
    pub draws: Vec<f64>,
    /// The vertex of each place: the places of the pads of one pin (a draw's, a supply's) are
    /// one vertex, and so the conductors' `from` and `to` are read through it.
    pub vertex_of: Vec<usize>,
    /// The work of the solves, a count: the places of the loops solved directly and the
    /// iterations of those solved by conjugate gradients.
    pub work: usize,
}

/// The least share of a draw's current counted as flowing in a conductor.
pub(crate) const SHARE_EPS: f64 = 1e-9;

impl Currents {
    /// The most the conductor `k` carries, in amperes, over every draw taking anything up to its
    /// current; `None` when it is not known.
    pub fn worst(&self, k: usize) -> Option<f64> {
        match &self.flows[k] {
            Flow::Measured(c) => Some(
                c.iter()
                    .zip(&self.draws)
                    .map(|(s, i)| s.abs() * i.abs())
                    .sum(),
            ),
            Flow::NotMeasured { draws, .. } => {
                Some(draws.iter().map(|&d| self.draws[d].abs()).sum())
            }
            Flow::Unknown(_) => None,
        }
    }

    /// The draws that send some current through conductor `k`.
    pub fn draws_through(&self, k: usize) -> Vec<usize> {
        match &self.flows[k] {
            Flow::Measured(c) => (0..c.len()).filter(|&d| c[d].abs() > SHARE_EPS).collect(),
            Flow::NotMeasured { draws, .. } => draws.clone(),
            Flow::Unknown(_) => Vec::new(),
        }
    }
}

/// Union-find over places.
struct Sets(Vec<usize>);

impl Sets {
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a] = b;
        }
    }
}

impl Network {
    /// The current in each conductor when the `draws` take their currents and the `supplies`
    /// (each the places of the pads of one pin whose current is not known) give it, the
    /// conductance of each conductor by its index in `conductance` (any unit: only the ratios
    /// count), as the module's header says.
    pub fn currents(
        &self,
        draws: &[Draw],
        supplies: &[Vec<usize>],
        conductance: &[f64],
    ) -> Currents {
        let mut work = 0;
        // The places, with the pads of each pin joined.
        let mut sets = Sets((0..self.places).collect());
        for group in draws
            .iter()
            .map(|d| d.places.as_slice())
            .chain(supplies.iter().map(Vec::as_slice))
        {
            for w in group.windows(2) {
                sets.join(w[0], w[1]);
            }
        }
        let mut vertex = vec![usize::MAX; self.places];
        let mut count = 0;
        for p in 0..self.places {
            let r = sets.find(p);
            if vertex[r] == usize::MAX {
                vertex[r] = count;
                count += 1;
            }
            vertex[p] = vertex[r];
        }
        let mut supply = vec![false; count];
        for &p in supplies.iter().flatten() {
            supply[vertex[p]] = true;
        }
        let mut drawn: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (d, draw) in draws.iter().enumerate() {
            if let Some(&p) = draw.places.first() {
                drawn[vertex[p]].push(d);
            }
        }
        let mut fills: Vec<Vec<usize>> = vec![Vec::new(); count];
        for &(node, p) in &self.fill_places {
            fills[vertex[p]].push(node);
        }
        // The conductors as edges between vertices; one whose ends are one vertex is shorted.
        let mut flows: Vec<Option<Flow>> = vec![None; self.conductors.len()];
        let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
        let ends: Vec<(usize, usize)> = self
            .conductors
            .iter()
            .map(|c| (vertex[c.from], vertex[c.to]))
            .collect();
        for (e, &(u, v)) in ends.iter().enumerate() {
            if u == v {
                // A fill shorts it only where its two ends are on two joints.
                let [a, b] = self.conductors[e].joints;
                flows[e] = Some(Flow::Unknown(Unknown::Shorted {
                    fills: if a == b { Vec::new() } else { fills[u].clone() },
                }));
            } else {
                adj[u].push((v, e));
                adj[v].push((u, e));
            }
        }
        let blocks = blocks(&adj);
        let mut side = vec![usize::MAX; count];
        let mut in_block = vec![usize::MAX; self.conductors.len()];
        let mut component = vec![usize::MAX; count];
        // The vertices of each piece, and whether it has a supply.
        let mut fed: Vec<bool> = Vec::new();
        for start in 0..count {
            if component[start] != usize::MAX {
                continue;
            }
            let id = fed.len();
            let mut stack = vec![start];
            component[start] = id;
            let mut any = false;
            while let Some(v) = stack.pop() {
                any |= supply[v];
                for &(w, _) in &adj[v] {
                    if component[w] == usize::MAX {
                        component[w] = id;
                        stack.push(w);
                    }
                }
            }
            fed.push(any);
        }
        for (b, block) in blocks.iter().enumerate() {
            let mut places: Vec<usize> =
                block.iter().flat_map(|&e| [ends[e].0, ends[e].1]).collect();
            places.sort_unstable();
            places.dedup();
            if !fed[component[places[0]]] {
                for &e in block {
                    flows[e] = Some(Flow::Unknown(Unknown::NoSupply));
                }
                continue;
            }
            for &e in block {
                in_block[e] = b;
            }
            // Each place of the piece by the place of the block it reaches without the block.
            let mut supplied: Vec<usize> = Vec::new();
            let mut feeds: Vec<Vec<usize>> = vec![Vec::new(); places.len()];
            for (k, &start) in places.iter().enumerate() {
                let mut stack = vec![start];
                side[start] = b * count + k;
                let mut has_supply = false;
                while let Some(v) = stack.pop() {
                    has_supply |= supply[v];
                    feeds[k].extend(&drawn[v]);
                    for &(w, e) in &adj[v] {
                        if in_block[e] != b && side[w] != b * count + k {
                            side[w] = b * count + k;
                            stack.push(w);
                        }
                    }
                }
                if has_supply {
                    supplied.push(k);
                }
            }
            let [t] = supplied[..] else {
                for &e in block {
                    flows[e] = Some(Flow::Unknown(Unknown::BetweenSupplies));
                }
                continue;
            };
            let index = |v: usize| places.binary_search(&v).expect("a place of the block");
            // Copper that leads to no pad past the supply's side is unfinished: what it will
            // carry is not known.
            if (0..places.len()).all(|k| k == t || feeds[k].is_empty()) {
                for &e in block {
                    flows[e] = Some(Flow::Unknown(Unknown::LeadsNowhere));
                }
                continue;
            }
            if let [e] = block[..] {
                // Two places: all that the far one draws flows from the supply's side to it.
                let other = 1 - t;
                let sign = if index(ends[e].0) == t { 1.0 } else { -1.0 };
                let mut c = vec![0.0; draws.len()];
                for &d in &feeds[other] {
                    c[d] = sign;
                }
                flows[e] = Some(Flow::Measured(c));
                continue;
            }
            // The fills the loop passes through: at a fill's place, its ends on two joints.
            let through: Vec<usize> = places
                .iter()
                .filter(|&&v| {
                    if fills[v].is_empty() {
                        return false;
                    }
                    let mut joints: Vec<usize> = block
                        .iter()
                        .flat_map(|&e| {
                            let c = &self.conductors[e];
                            [(ends[e].0, c.joints[0]), (ends[e].1, c.joints[1])]
                        })
                        .filter(|&(p, _)| p == v)
                        .map(|(_, j)| j)
                        .collect();
                    joints.sort_unstable();
                    joints.dedup();
                    joints.len() > 1
                })
                .flat_map(|&v| fills[v].clone())
                .collect();
            if !through.is_empty() {
                let mut fed_draws: Vec<usize> = (0..places.len())
                    .filter(|&k| k != t)
                    .flat_map(|k| feeds[k].clone())
                    .collect();
                fed_draws.sort_unstable();
                for &e in block {
                    flows[e] = Some(Flow::NotMeasured {
                        fills: through.clone(),
                        draws: fed_draws.clone(),
                    });
                }
                continue;
            }
            // Node voltages with the supply's place at none: one solve for each place that feeds
            // draws, a unit current drawn there.
            let n = places.len();
            let conduct: Vec<f64> = block
                .iter()
                .map(|&e| conductance[e].clamp(1e-12, 1e12))
                .collect();
            let keep: Vec<usize> = (0..n).filter(|&k| k != t).collect();
            let row = |k: usize| keep.binary_search(&k).ok();
            // The reduced Laplacian, by its rows' entries that are not zero.
            let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); keep.len()];
            let mut add = |r: Option<usize>, c: Option<usize>, y: f64| {
                if let (Some(r), Some(c)) = (r, c) {
                    match rows[r].iter_mut().find(|(j, _)| *j == c) {
                        Some((_, v)) => *v += y,
                        None => rows[r].push((c, y)),
                    }
                }
            };
            for (&e, &y) in block.iter().zip(&conduct) {
                let (a, b) = (row(index(ends[e].0)), row(index(ends[e].1)));
                add(a, a, y);
                add(b, b, y);
                add(a, b, -y);
                add(b, a, -y);
            }
            let drawn_at: Vec<usize> = (0..n).filter(|&k| k != t && !feeds[k].is_empty()).collect();
            let rhs: Vec<Vec<f64>> = keep
                .iter()
                .map(|&r| {
                    drawn_at
                        .iter()
                        .map(|&s| if s == r { -1.0 } else { 0.0 })
                        .collect()
                })
                .collect();
            let volts = if keep.len() <= MAX_DENSE_PLACES {
                work += keep.len();
                let mut a = vec![vec![0.0; keep.len()]; keep.len()];
                for (r, entries) in rows.iter().enumerate() {
                    for &(c, v) in entries {
                        a[r][c] = v;
                    }
                }
                solve(a, rhs)
            } else {
                let (x, iterations) = solve_iterative(&rows, &rhs);
                work += iterations;
                x
            };
            let at = |k: usize, j: usize| -> f64 {
                if k == t {
                    0.0
                } else {
                    volts[keep.binary_search(&k).expect("a kept place")][j]
                }
            };
            for (&e, &y) in block.iter().zip(&conduct) {
                let (a, b) = (index(ends[e].0), index(ends[e].1));
                let mut c = vec![0.0; draws.len()];
                for (j, &s) in drawn_at.iter().enumerate() {
                    let i = y * (at(a, j) - at(b, j));
                    for &d in &feeds[s] {
                        c[d] = i;
                    }
                }
                flows[e] = Some(Flow::Measured(c));
            }
        }
        Currents {
            flows: flows
                .into_iter()
                .map(|f| f.unwrap_or(Flow::Unknown(Unknown::NoSupply)))
                .collect(),
            draws: draws.iter().map(|d| d.current).collect(),
            vertex_of: vertex,
            work,
        }
    }
}

/// The blocks (biconnected components) of a multigraph, each as its edges: Tarjan's, without
/// recursion. `adj[v]` lists `(w, edge)`.
fn blocks(adj: &[Vec<(usize, usize)>]) -> Vec<Vec<usize>> {
    let n = adj.len();
    let mut disc = vec![0usize; n];
    let mut low = vec![0usize; n];
    let mut timer = 0;
    let mut edges: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for root in 0..n {
        if disc[root] != 0 {
            continue;
        }
        timer += 1;
        disc[root] = timer;
        low[root] = timer;
        // (vertex, the edge it was reached by, the next of its links to follow)
        let mut stack: Vec<(usize, usize, usize)> = vec![(root, usize::MAX, 0)];
        while let Some(top) = stack.last_mut() {
            let (v, by, next) = *top;
            if next < adj[v].len() {
                top.2 += 1;
                let (w, e) = adj[v][next];
                if e == by {
                    continue;
                }
                if disc[w] == 0 {
                    edges.push(e);
                    timer += 1;
                    disc[w] = timer;
                    low[w] = timer;
                    stack.push((w, e, 0));
                } else if disc[w] < disc[v] {
                    edges.push(e);
                    low[v] = low[v].min(disc[w]);
                }
                continue;
            }
            stack.pop();
            if let Some(&(u, _, _)) = stack.last() {
                low[u] = low[u].min(low[v]);
                if low[v] >= disc[u] {
                    let mut block = Vec::new();
                    while let Some(e) = edges.pop() {
                        block.push(e);
                        if e == by {
                            break;
                        }
                    }
                    out.push(block);
                }
            }
        }
    }
    out
}

/// `a x = b` for each column of `b`, by Gaussian elimination with partial pivoting; `a` is a
/// reduced Laplacian of a joined block, so it is not singular.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = a.len();
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))
            .unwrap_or(col);
        a.swap(col, pivot);
        b.swap(col, pivot);
        let p = a[col][col];
        if p.abs() < f64::MIN_POSITIVE {
            continue;
        }
        for row in col + 1..n {
            let f = a[row][col] / p;
            if f == 0.0 {
                continue;
            }
            for k in col..n {
                a[row][k] -= f * a[col][k];
            }
            for k in 0..b[row].len() {
                b[row][k] -= f * b[col][k];
            }
        }
    }
    let m = b.first().map_or(0, Vec::len);
    let mut x = vec![vec![0.0; m]; n];
    for row in (0..n).rev() {
        for k in 0..m {
            let mut s = b[row][k];
            for j in row + 1..n {
                s -= a[row][j] * x[j][k];
            }
            x[row][k] = if a[row][row].abs() < f64::MIN_POSITIVE {
                0.0
            } else {
                s / a[row][row]
            };
        }
    }
    x
}

/// `a x = b` for each column of `b` by conjugate gradients, Jacobi preconditioned, each column
/// to a residual of `1e-12` of its own or at most `20 n + 100` iterations (the best found then
/// stands); and the iterations taken. `a` is a reduced Laplacian of a joined block, symmetric
/// and positive definite, given by its rows' entries that are not zero.
fn solve_iterative(rows: &[Vec<(usize, f64)>], b: &[Vec<f64>]) -> (Vec<Vec<f64>>, usize) {
    let n = rows.len();
    let diagonal: Vec<f64> = (0..n)
        .map(|k| {
            rows[k]
                .iter()
                .find(|(j, _)| *j == k)
                .map_or(0.0, |&(_, v)| v)
        })
        .collect();
    let m = b.first().map_or(0, Vec::len);
    let mut x = vec![vec![0.0; m]; n];
    let mut iterations = 0;
    let dot = |p: &[f64], q: &[f64]| p.iter().zip(q).map(|(u, v)| u * v).sum::<f64>();
    let pre = |r: &[f64]| -> Vec<f64> {
        (0..n)
            .map(|k| {
                if diagonal[k] > 0.0 {
                    r[k] / diagonal[k]
                } else {
                    0.0
                }
            })
            .collect()
    };
    for col in 0..m {
        let mut r: Vec<f64> = (0..n).map(|k| b[k][col]).collect();
        let tolerance = 1e-12 * dot(&r, &r).sqrt().max(f64::MIN_POSITIVE);
        let mut z = pre(&r);
        let mut p = z.clone();
        let mut rz = dot(&r, &z);
        let mut sol = vec![0.0; n];
        let most = 20 * n + 100;
        let mut k = 0;
        while dot(&r, &r).sqrt() > tolerance && k < most {
            k += 1;
            let q: Vec<f64> = rows
                .iter()
                .map(|row| row.iter().map(|&(j, v)| v * p[j]).sum())
                .collect();
            let pq = dot(&p, &q);
            if pq <= 0.0 {
                break;
            }
            let alpha = rz / pq;
            for i in 0..n {
                sol[i] += alpha * p[i];
                r[i] -= alpha * q[i];
            }
            z = pre(&r);
            let next = dot(&r, &z);
            let beta = next / rz;
            rz = next;
            for i in 0..n {
                p[i] = z[i] + beta * p[i];
            }
        }
        iterations += k;
        for (i, v) in sol.into_iter().enumerate() {
            x[i][col] = v;
        }
    }
    (x, iterations)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::connectivity::{Conductor, ConductorKind};
    use crate::geom::Pt;

    /// A track of `width` and length 1 from `from` to `to`, each end on a joint of its own, as a
    /// track's ends are that run into a fill.
    fn conductor(from: usize, to: usize, width: f64) -> Conductor {
        Conductor {
            node: 0,
            from,
            to,
            joints: [1000 + 2 * from, 1001 + 2 * to],
            kind: ConductorKind::Track {
                length: 1.0,
                width,
                layer: 0,
                ends: [Pt::default(); 2],
            },
        }
    }

    fn network(places: usize, conductors: Vec<Conductor>, fills: Vec<(usize, usize)>) -> Network {
        Network {
            places,
            conductors,
            place_of: Vec::new(),
            via_places: Vec::new(),
            unmeasured: Vec::new(),
            fill_places: fills,
            joint_of: Vec::new(),
        }
    }

    /// Each conductor's width over its length: its conductance in copper of one thickness.
    fn width(net: &Network) -> Vec<f64> {
        net.conductors
            .iter()
            .map(|c| match c.kind {
                ConductorKind::Track { length, width, .. } => width / length,
                ConductorKind::Barrel { .. } => 1.0,
            })
            .collect()
    }

    #[test]
    fn two_conductors_side_by_side_share_a_current_as_their_conductances_divide_it() {
        // A current divider by hand: 1 A from place 0 to place 1 through a conductance of 1 and
        // one of 3 splits 0.25 A and 0.75 A. The trunk from place 2 (the supply) to place 0
        // carries all of it whatever its width.
        let net = network(
            3,
            vec![
                conductor(0, 1, 1.0),
                conductor(0, 1, 3.0),
                conductor(2, 0, 0.1),
            ],
            Vec::new(),
        );
        let draws = [Draw {
            places: vec![1],
            current: 1.0,
        }];
        let c = net.currents(&draws, &[vec![2]], &width(&net));
        assert!((c.worst(0).unwrap() - 0.25).abs() < 1e-12, "{c:?}");
        assert!((c.worst(1).unwrap() - 0.75).abs() < 1e-12, "{c:?}");
        assert!((c.worst(2).unwrap() - 1.0).abs() < 1e-12, "{c:?}");
        // From 0 to 1, as the conductors are drawn; the trunk from 2 to 0.
        assert_eq!(c.flows[0], Flow::Measured(vec![0.25]));
        assert_eq!(c.flows[2], Flow::Measured(vec![1.0]));
    }

    #[test]
    fn a_loop_fed_from_one_side_shares_each_draw_by_the_copper() {
        // A square 0-1-2-3 of equal conductors, supplied at 0 and drawn at 2: half each way.
        // A spur 2-4 to a second draw carries only that.
        let net = network(
            5,
            vec![
                conductor(0, 1, 1.0),
                conductor(1, 2, 1.0),
                conductor(2, 3, 1.0),
                conductor(3, 0, 1.0),
                conductor(2, 4, 1.0),
            ],
            Vec::new(),
        );
        let draws = [
            Draw {
                places: vec![2],
                current: 2.0,
            },
            Draw {
                places: vec![4],
                current: 0.5,
            },
        ];
        let c = net.currents(&draws, &[vec![0]], &width(&net));
        for k in 0..4 {
            assert!((c.worst(k).unwrap() - 1.25).abs() < 1e-12, "{k}: {c:?}");
        }
        assert!((c.worst(4).unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(c.draws_through(4), vec![1]);
    }

    #[test]
    fn copper_between_two_supplies_is_not_known() {
        // Supplies at both ends of a track: what flows between them is not known; the branch
        // from its middle to a draw is.
        let net = network(
            4,
            vec![
                conductor(0, 1, 1.0),
                conductor(1, 2, 1.0),
                conductor(1, 3, 0.1),
            ],
            Vec::new(),
        );
        let draws = [Draw {
            places: vec![3],
            current: 0.001,
        }];
        let c = net.currents(&draws, &[vec![0], vec![2]], &width(&net));
        assert_eq!(c.flows[0], Flow::Unknown(Unknown::BetweenSupplies));
        assert_eq!(c.flows[1], Flow::Unknown(Unknown::BetweenSupplies));
        assert_eq!(c.worst(2), Some(0.001));
        // A stub off the trunk that leads to no pad is not known either.
        let net = network(
            5,
            vec![
                conductor(0, 1, 1.0),
                conductor(1, 2, 1.0),
                conductor(1, 3, 0.1),
                conductor(1, 4, 0.1),
            ],
            Vec::new(),
        );
        let c = net.currents(&draws, &[vec![0], vec![2]], &width(&net));
        assert_eq!(c.flows[3], Flow::Unknown(Unknown::LeadsNowhere));
        // With no supply nothing is known.
        let c = net.currents(&draws, &[], &width(&net));
        assert!(
            c.flows
                .iter()
                .all(|f| *f == Flow::Unknown(Unknown::NoSupply))
        );
    }

    #[test]
    fn a_loop_through_a_fill_is_not_measured_and_is_held_to_all_it_feeds() {
        // Place 1 is a fill (node 7): the loop 0-1-2 through it shares the draw at 2 by the
        // fill's resistance, which is not modelled.
        let net = network(
            3,
            vec![
                conductor(0, 1, 1.0),
                conductor(1, 2, 1.0),
                conductor(0, 2, 0.1),
            ],
            vec![(7, 1)],
        );
        let draws = [Draw {
            places: vec![2],
            current: 0.3,
        }];
        let c = net.currents(&draws, &[vec![0]], &width(&net));
        for k in 0..3 {
            assert_eq!(
                c.flows[k],
                Flow::NotMeasured {
                    fills: vec![7],
                    draws: vec![0]
                }
            );
            assert_eq!(c.worst(k), Some(0.3));
        }
        // A track from the fill to a draw, no loop, is measured all the same.
        let net = network(
            3,
            vec![conductor(0, 1, 1.0), conductor(1, 2, 0.1)],
            vec![(7, 1)],
        );
        let c = net.currents(&draws, &[vec![0]], &width(&net));
        assert_eq!(c.flows[1], Flow::Measured(vec![1.0]));
        // A track both of whose ends the fill holds is shorted by it.
        let net = network(
            3,
            vec![
                conductor(0, 1, 1.0),
                conductor(1, 1, 0.1),
                conductor(1, 2, 0.1),
            ],
            vec![(7, 1)],
        );
        let c = net.currents(&draws, &[vec![0]], &width(&net));
        assert_eq!(
            c.flows[1],
            Flow::Unknown(Unknown::Shorted { fills: vec![7] })
        );
    }

    #[test]
    fn two_tracks_that_end_at_one_via_in_a_fill_are_a_loop_the_fill_does_not_part() {
        // The loop 0-1-2 of the test above, its two tracks at place 1 (a fill, node 7) both
        // ending at one via in it, one joint: the fill is no part of the loop, which is solved
        // by the copper (#1794 took it as a loop through the fill).
        let mut net = network(
            3,
            vec![
                conductor(0, 1, 1.0),
                conductor(1, 2, 1.0),
                conductor(0, 2, 2.0),
            ],
            vec![(7, 1)],
        );
        net.conductors[0].joints[1] = 50;
        net.conductors[1].joints[0] = 50;
        let draws = [Draw {
            places: vec![2],
            current: 0.3,
        }];
        let c = net.currents(&draws, &[vec![0]], &width(&net));
        // The way through the via (two conductances of 1 in series, 0.5) against 2: a fifth.
        assert!((c.worst(0).unwrap() - 0.3 / 5.0).abs() < 1e-12, "{c:?}");
        assert!(
            (c.worst(2).unwrap() - 0.3 * 4.0 / 5.0).abs() < 1e-12,
            "{c:?}"
        );
    }

    #[test]
    fn a_loop_past_the_direct_solve_is_solved_by_conjugate_gradients_to_the_same_shares() {
        // A ring of 600 equal conductors, fed at place 0 and drawn at place 200: a third of the
        // ring one way, two thirds the other, so 2/3 and 1/3 of the current.
        let n = 600;
        let net = network(
            n,
            (0..n).map(|k| conductor(k, (k + 1) % n, 1.0)).collect(),
            Vec::new(),
        );
        let draws = [Draw {
            places: vec![200],
            current: 1.0,
        }];
        let c = net.currents(&draws, &[vec![0]], &width(&net));
        assert!(
            (c.worst(0).unwrap() - 2.0 / 3.0).abs() < 1e-9,
            "{:?}",
            c.worst(0)
        );
        assert!((c.worst(n - 1).unwrap() - 1.0 / 3.0).abs() < 1e-9);
        // The work is counted: the iterations of the solve, more than none and within its cap.
        assert!(c.work > 0 && c.work <= 20 * n + 100, "{}", c.work);
    }
}
