//! The power tree (design 3.7): the islands from the sources down, a regulator's input
//! current from its output's load, a switching regulator's fixed point on its own input
//! voltage (at a point, and over the box as an interval), and a collapse when a source cannot
//! give what its load asks.
//!
//! - **Order** ([`order`]): an island that draws on a regulator's output is downstream of the
//!   island of the regulator's input, and comes first: what a regulator draws is what its
//!   output gives.
//! - **At a point** the fixed point is the point solve's (`point::attempt`: rising rounds from
//!   zero, half steps after 60, at most 400), which gives the inner bound.
//! - **Over the box** ([`fixed_point`]): with each switching input drawing a given current
//!   the island is linear, and its input voltage falls as the draw rises. The draws are
//!   bounded by two rising iterations from zero, `I = P / (eff * Vin(I))`: the low with the
//!   least power, the highest efficiency and the highest input voltage at the low draws, the
//!   high with the most power, the lowest efficiency and the lowest input voltage at the high
//!   draws. Every low iterate is below every point's least fixed point; the high one, once it
//!   settles, is raised a little and kept only if it is a post-fixed point (`G(U) <= U`), which
//!   bounds every point's least fixed point from above. An input that falls to
//!   [`COLLAPSE_VOLTS`] at the high draws, or a high iteration that never settles, gives no
//!   bound: the source cannot give what the load asks.
//!
//! This file belongs to P6 (wave C).

use std::collections::BTreeSet;

use super::netlist::{ElemKind, Netlist};
use super::point::COLLAPSE_VOLTS;
use crate::model::{IslandId, Iv};

/// The most rounds of an interval fixed point.
const ROUNDS: usize = 200;

/// The islands in power-tree order, downstream first.
pub fn order(netlist: &Netlist) -> Vec<IslandId> {
    let count = netlist.islands.len();
    // The islands that touch each fixed node.
    let mut touching = vec![Vec::new(); netlist.nodes.len()];
    for (i, isl) in netlist.islands.iter().enumerate() {
        for &n in &isl.fixed {
            touching[n].push(i);
        }
    }
    let downstream = |i: usize| -> Vec<usize> {
        let mut out = BTreeSet::new();
        for &e in &netlist.islands[i].elements {
            if let ElemKind::Regulator { output, .. } = netlist.elements[e].kind {
                let held = &netlist.held[output];
                if let Some(j) = held.island {
                    out.insert(j.index());
                } else if let Some((pos, _)) = &held.sides {
                    for &n in pos {
                        out.extend(touching[n].iter().copied());
                    }
                }
            }
        }
        out.remove(&i);
        out.into_iter().collect()
    };
    let mut seen = vec![false; count];
    let mut out = Vec::with_capacity(count);
    fn visit(
        i: usize,
        seen: &mut [bool],
        out: &mut Vec<IslandId>,
        downstream: &dyn Fn(usize) -> Vec<usize>,
    ) {
        if seen[i] {
            return;
        }
        seen[i] = true;
        for j in downstream(i) {
            visit(j, seen, out, downstream);
        }
        out.push(IslandId::new(i));
    }
    for i in 0..count {
        visit(i, &mut seen, &mut out, &downstream);
    }
    out
}

/// The currents the switching inputs of one island draw over a box, by the interval fixed
/// point: `power[j]` is the `j`th input's output power and `efficiency[j]` its efficiency,
/// and `vin(draws)` is the hull of each input's voltage over the box with each input drawing
/// `draws[j]`. `None` when the high draws find no fixed point (a collapse) or `vin` has no
/// answer.
pub(crate) fn fixed_point(
    power: &[Iv],
    efficiency: &[Iv],
    vin: &mut dyn FnMut(&[f64]) -> Option<Vec<Iv>>,
) -> Option<Vec<Iv>> {
    let n = power.len();
    if efficiency.iter().any(|e| e.lo.is_nan() || e.lo <= 0.0) {
        return None;
    }
    let most: Vec<f64> = power.iter().map(|p| p.hi.max(0.0)).collect();
    let least: Vec<f64> = power.iter().map(|p| p.lo.max(0.0)).collect();
    let high = |v: &[Iv]| -> Option<Vec<f64>> {
        (0..n)
            .map(|j| {
                let vmin = v[j].lo;
                (vmin > COLLAPSE_VOLTS).then(|| most[j] / (efficiency[j].lo * vmin))
            })
            .collect()
    };
    // The high draws: rising from zero to the least fixed point of the largest map.
    let mut u = vec![0.0; n];
    let mut settled = false;
    for _ in 0..ROUNDS {
        let v = vin(&u)?;
        let next = high(&v)?;
        let done = next
            .iter()
            .zip(&u)
            .all(|(a, b)| (a - b).abs() <= 1e-12 * a.abs() + 1e-15);
        u = next;
        if done {
            settled = true;
            break;
        }
    }
    if !settled {
        return None;
    }
    let up: Vec<f64> = u.iter().map(|x| x * (1.0 + 1e-9) + 1e-12).collect();
    let v_up = vin(&up)?;
    let g = high(&v_up)?;
    if g.iter().zip(&up).any(|(g, u)| g > u) {
        return None;
    }
    // The low draws: rising from zero, every iterate below every point's fixed point.
    let mut l = vec![0.0; n];
    for _ in 0..ROUNDS {
        let v = vin(&l)?;
        let next: Vec<f64> = (0..n)
            .map(|j| {
                let vmax = v[j].hi;
                if vmax > 0.0 {
                    least[j] / (efficiency[j].hi * vmax)
                } else {
                    l[j]
                }
            })
            .collect();
        let done = next
            .iter()
            .zip(&l)
            .all(|(a, b)| (a - b).abs() <= 1e-12 * a.abs() + 1e-15);
        // Each iterate is a lower bound; keep the last one that is no higher than the high.
        l = next.iter().zip(&up).map(|(a, b)| a.min(*b)).collect();
        if done {
            break;
        }
    }
    // An output that gives power back draws at most that over the lowest input.
    for j in 0..n {
        if power[j].lo < 0.0 {
            l[j] = power[j].lo / (efficiency[j].lo * v_up[j].lo);
        }
    }
    Some((0..n).map(|j| Iv::new(l[j], up[j])).collect())
}
