//! The voltage the routed tracks of a power net drop at its current (issue #652).
//!
//! A track is sized for heat before the board is routed (ADR 0036; the old design stage's `guidelines`
//! says why a drop budget is not part of that sizing), and the voltage it drops depends on the
//! length the router then draws. This measures it on the routed board, on the net's copper as
//! the one network of current (`netsmith_geom::Network`, which `track_current`, `via_current`
//! and `board resistance` read): each piece of track is a resistance
//! `rho * length / (width * thickness)`, each via's barrel one between the layers it joins, a pad
//! joins what ends in it with none, and the network is solved by Kirchhoff's laws
//! (`netsmith_geom::Network::currents`). The drop of the net is the most any of its pins sees
//! from a source pin (issue #1541). `fab` compares it with a budget, [`DEFAULT_DROP_BUDGET`] of
//! the rail's voltage, and reports a net over it as a guideline (the `track drop` rule); `board
//! nets` and `board drc` print it too (issue #1540).
//!
//! # Decisions (decided by the agent under the owner's delegation, issues #652 and #1541)
//!
//! - **Each pin at what it draws, the net's current in all.** A pin whose current is known draws
//!   that: one that states the current of its branch (issue #1113), or one whose current the
//!   model knows below its net's (the design's `pin_currents`, issue #1333: a divider's resistor
//!   carries the voltage across it over its resistance, from the DC analysis, and an input
//!   none). A pin whose current is not known (a connector's, a regulator's output, a
//!   capacitor's) may draw the net's whole current, its worst-case current
//!   (`intent().net_currents`), and may be the source: which pin is the source is not known here,
//!   so each pin of no known current is tried as one (every pin, when all the pins' currents are
//!   known), its pads joined by the part. From a source the network gives each pin's current its
//!   way through the copper, shared between parallel ways as their resistances share it. The
//!   drop at a pin is the sum, over the other pins, of what each takes times the resistance the
//!   two share; the pins that drop most at it take their currents first, up to the net's
//!   current in all, the most it can be. The net's drop is the largest over every source and
//!   pin. A net of pins of no known current so drops its whole current through the resistance
//!   between two of its pins, the largest: an upper bound on the drop from the source to any
//!   load, pessimistic in the same way as the worst-case current of ADR 0036 (amendment 2), and
//!   exact for a net with one source and one load. The path listed ([`TrackDrop::runs`]) is the
//!   way of least resistance from the source to the load, each run at its share of the
//!   currents; any way through the solved copper sums to the same drop.
//! - **The drawn width, copper at 20 °C.** The copper is the process's outer copper
//!   (`stackup.copper_weight`), at the resistivity of annealed copper at 20 °C,
//!   [`COPPER_RESISTIVITY`]. A track warm from its current, or finished narrower than drawn
//!   (the fabricator's width tolerance), drops a few per cent more; the budget is a guide, not
//!   a limit, so neither is added. A track on an inner signal layer is in the inner copper
//!   (`stackup.inner_copper`, issue #833): it counts as the outer track of the same resistance,
//!   its width times the inner copper over the outer, so the narrowest and the widths of a
//!   path are of outer copper. A via's barrel is its plated hole (the process's hole plating)
//!   over the height between its layers.
//! - **Not measured.** A pad's copper and a teardrop are taken as no resistance. A net that is a
//!   plane, an outer pour or has a zone of the routes file is not measured: its copper is an
//!   area. It is not left out in silence (issue #1765): [`Routed::track_drops_unmeasured`](crate::stage::Routed::track_drops_unmeasured) names
//!   each such net with tracks and a current, and why, and `fab` notes it. Two pins that only a
//!   zone or each other's copper joins are not a pair.
//! - **A branch draws its own current** (issues #1113 and #1541). The pad of a pin that states
//!   the current of its branch, or whose current the model knows, draws that current and is
//!   never a source while a pin of no known current is on the net: the net's whole current
//!   through a divider's thin track would be a drop that never happens.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use netsmith_geom::{Artwork, CurrentDraw as Draw, CurrentFlow as Flow};

use crate::{LayerId, PadRef, Pt};

/// The resistivity of annealed copper at 20 °C, in ohm millimetres (1.72e-8 ohm metres: the
/// International Annealed Copper Standard, 100 % IACS): the network's.
pub use netsmith_geom::COPPER_RESISTIVITY;

/// The part of a rail's voltage that its tracks may drop before `fab` says so: 1 %. A choice of
/// this tool's (issue #652), and no published figure.
pub const DEFAULT_DROP_BUDGET: f64 = 0.01;

/// How near its budget a net's drop must be for its path to be listed piece by piece: half of
/// it (issue #1610). A choice of this tool's: a net far within its budget needs no widening.
pub const NEAR_DROP_BUDGET: f64 = 0.5;

/// One run of a [`TrackDrop`]'s path: a length of track at one width, or a via's barrel
/// between two layers, and the current it carries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropRun {
    /// In mm.
    pub length: f64,
    /// In mm, of outer copper.
    pub width: f64,
    /// In amperes: its share of what the pins past it draw, the net's current in all.
    pub current: f64,
    /// Where the run starts and ends, from the source towards the load (issue #1610).
    pub from: Pt,
    pub to: Pt,
    /// The run's track and its layer: an index into the tracks the path was measured from (for
    /// [`Routed::track_drops`](crate::stage::Routed::track_drops), into [`Routed::tracks`](crate::stage::Routed::tracks)), and its drawn width in mm, which differs
    /// from `width` on an inner layer.
    pub track: Option<usize>,
    pub layer: Option<LayerId>,
    pub drawn: f64,
    /// For a via's barrel between two layers next to each other (at `from`, of no length and no
    /// width), its resistance in ohms; `None` for a track.
    pub via: Option<f64>,
}

impl DropRun {
    /// The run's resistance at `width` in copper `thickness` mm thick, in ohms: a barrel's its
    /// own, at any width.
    fn ohms(&self, width: f64, thickness: f64) -> f64 {
        match self.via {
            Some(r) => r,
            None if width > 0.0 && thickness > 0.0 => {
                COPPER_RESISTIVITY * self.length / (width * thickness)
            }
            None => 0.0,
        }
    }
}

/// A net whose track drop is not measured ([`Routed::track_drops_unmeasured`](crate::stage::Routed::track_drops_unmeasured), issue #1765).
#[derive(Debug, Clone, PartialEq)]
pub struct DropUnmeasured {
    pub net: String,
    /// Why, starting `not measured: zone:`.
    pub why: String,
}

/// The drop of one net's tracks at its current.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackDrop {
    pub net: String,
    /// The most current a run of the path carries, in amperes: the net's worst-case current
    /// where the pins past the run include one of no known current.
    pub current: f64,
    /// The resistance of the path, in ohms.
    pub resistance: f64,
    /// The two pads of the path: the source (a pad of a pin of no known current) and the load.
    pub from: PadRef,
    pub to: PadRef,
    /// The length of track on the path between them, in mm, and its narrowest track.
    pub length: f64,
    pub narrowest: f64,
    /// Each run of the path: what [`TrackDrop::width_for`] widens.
    pub runs: Vec<DropRun>,
    /// The copper's thickness, in mm.
    pub thickness: f64,
}

impl TrackDrop {
    /// The voltage the path drops, in volts: each run's resistance times its current.
    pub fn drop(&self) -> f64 {
        self.drop_at(0.0)
    }

    /// Whether every run carries the net's whole current: a path with no pin of a known current
    /// past any of its runs.
    pub fn whole_current(&self) -> bool {
        self.runs
            .iter()
            .all(|r| r.current >= self.current * (1.0 - 1e-9))
    }

    /// The drop with every track run narrower than `width` widened to it.
    fn drop_at(&self, width: f64) -> f64 {
        if self.thickness <= 0.0 {
            return 0.0;
        }
        self.runs
            .iter()
            .map(|r| r.current * r.ohms(r.width.max(width), self.thickness))
            .sum()
    }

    /// The least width, in steps of 0.01 mm, that every run of the path narrower than it would
    /// need to be widened to so that the path drops no more than `volts`: what a `.min_track` on
    /// the rail would ask. `None` when no width up to 50 mm does.
    pub fn width_for(&self, volts: f64) -> Option<f64> {
        if self.thickness <= 0.0 || self.current <= 0.0 {
            return None;
        }
        (1..=5000)
            .map(|k| k as f64 / 100.0)
            .find(|&w| self.drop_at(w) <= volts * (1.0 + 1e-9))
    }

    /// The pieces of the path (issue #1610): each track (the runs of one track next to each
    /// other on the path taken together) and each via, from the source to the load, with what
    /// each drops and, when the path drops more than `volts`, the drawn width each track needs
    /// so that it drops no more: [`TrackDrop::width_for`], the one width every narrower run is
    /// widened to, in the drawn copper of the track's layer. A via drops what its barrels do,
    /// and needs no width. [`DropPiece::worst_first`] orders them by their drop.
    pub fn pieces(&self, volts: f64) -> Vec<DropPiece> {
        let floor = if self.drop() > volts * (1.0 + 1e-9) {
            self.width_for(volts)
        } else {
            None
        };
        let mut pieces: Vec<DropPiece> = Vec::new();
        for r in &self.runs {
            let drop = if self.thickness > 0.0 {
                r.current * r.ohms(r.width, self.thickness)
            } else {
                0.0
            };
            if r.via.is_some() {
                // The barrels of one via, one after another, are one piece.
                if let Some(last) = pieces.last_mut()
                    && last.via == Some(r.from)
                {
                    last.current = last.current.max(r.current);
                    last.drop += drop;
                    continue;
                }
                pieces.push(DropPiece {
                    step: pieces.len(),
                    via: Some(r.from),
                    track: None,
                    layer: None,
                    from: r.from,
                    to: r.from,
                    length: 0.0,
                    width: 0.0,
                    current: r.current,
                    drop,
                    needs: None,
                    unreachable: false,
                });
                continue;
            }
            let scale = if r.width > 0.0 {
                r.drawn / r.width
            } else {
                1.0
            };
            if let Some(last) = pieces.last_mut()
                && last.via.is_none()
                && last.track.is_some()
                && last.track == r.track
            {
                last.to = r.to;
                last.length += r.length;
                last.current = last.current.max(r.current);
                last.drop += drop;
                continue;
            }
            let (needs, unreachable) = match (floor, self.drop() > volts * (1.0 + 1e-9)) {
                (Some(w), _) if r.width < w - 1e-9 => (Some(round_up(w * scale)), false),
                (None, true) => (None, true),
                _ => (None, false),
            };
            pieces.push(DropPiece {
                step: pieces.len(),
                via: None,
                track: r.track,
                layer: r.layer,
                from: r.from,
                to: r.to,
                length: r.length,
                width: r.drawn,
                current: r.current,
                drop,
                needs,
                unreachable,
            });
        }
        pieces
    }
}

/// A width rounded up to the next 0.01 mm, as [`TrackDrop::width_for`] steps.
fn round_up(w: f64) -> f64 {
    (w * 100.0 - 1e-6).ceil() / 100.0
}

/// One piece of a [`TrackDrop`]'s path (issue #1610): a track, or a via the path changes layer
/// in, with its share of the drop and the width it needs. What `board nets` and `board drc` list
/// for a net near its budget, and what a tool that widens the path reads.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct DropPiece {
    /// Its place on the path, from the source: 0 is the first.
    pub step: usize,
    /// A via's place, for a via; `None` for a track.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<Pt>,
    /// The track: its index in the tracks the path was measured from (for
    /// [`Routed::track_drops`](crate::stage::Routed::track_drops), into [`Routed::tracks`](crate::stage::Routed::tracks)).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "layer_name")]
    pub layer: Option<LayerId>,
    /// Where it starts and ends, from the source towards the load, in the board's frame.
    pub from: Pt,
    pub to: Pt,
    /// In mm, drawn: on an inner layer, the width of the inner copper.
    pub length: f64,
    pub width: f64,
    /// The most current it carries, in amperes.
    pub current: f64,
    /// What it drops, in volts.
    pub drop: f64,
    /// The drawn width in mm it needs for the path to drop no more than the budget, when it is
    /// narrower than that and the path is over: `None` for a piece wide enough, or a path within.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<f64>,
    /// Whether no width up to 50 mm brings the path within the budget.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unreachable: bool,
}

fn layer_name<S: serde::Serializer>(l: &Option<LayerId>, s: S) -> Result<S::Ok, S::Error> {
    match l {
        Some(l) => s.serialize_str(l.name()),
        None => s.serialize_none(),
    }
}

impl DropPiece {
    /// The pieces in the order of their drop, the most first, and by their place on the path
    /// where two drop the same.
    pub fn worst_first(mut pieces: Vec<DropPiece>) -> Vec<DropPiece> {
        pieces.sort_by(|a, b| b.drop.total_cmp(&a.drop).then(a.step.cmp(&b.step)));
        pieces
    }
}

/// What a pin of a net draws, when it is known (issue #1541): a pin that states the current of
/// its branch, or one whose current the model knows (a divider's resistor, an input).
#[derive(Debug, Clone, PartialEq)]
pub struct PinDraw {
    /// The pin's path in the design: its pads, however many, draw this once.
    pub pin: String,
    /// In amperes.
    pub current: f64,
}

/// The copper [`drop_of`] measures in, in mm: the outer layers' (what [`TrackDrop::thickness`]
/// and a run's `width` are of), the inner layers', and the plating of the holes.
pub type DropCopper = netsmith_geom::CopperThickness;

/// One pin of a net, as [`drop_of`] reads it: its pads' places in the network, and what it
/// draws when that is known.
struct Pin {
    pads: Vec<(PadRef, usize)>,
    draws: Option<f64>,
}

/// The largest drop from a source pin to another pin of `net` on the copper of `art`, the net's
/// worst-case current `current`, as the header of this module says. `pads` are the net's pads
/// (each meaning every pad of its part with that number) with what each one's pin draws when it
/// is known. `None` when no two pins are joined by a track.
pub fn drop_of(
    art: &Artwork,
    net: &str,
    current: f64,
    pads: &[(PadRef, Option<PinDraw>)],
    copper: &DropCopper,
) -> Option<TrackDrop> {
    if copper.outer <= 0.0 {
        return None;
    }
    let conn = netsmith_geom::Connectivity::with_fills(art, &[]);
    let network = conn.network(net);
    // The pins, each once, with the places of their pads.
    let mut pins: Vec<(String, Pin)> = Vec::new();
    for (r, draws) in pads {
        let name = draws
            .as_ref()
            .map_or_else(|| r.to_string(), |d| d.pin.clone());
        let places: Vec<usize> = (0..art.pads.len())
            .filter(|&i| {
                let p = &art.pads[i];
                p.part == r.refdes && p.number == r.number && p.net.as_deref() == Some(net)
            })
            .filter_map(|i| conn.pad_node(i))
            .filter_map(|node| network.place(node))
            .collect();
        if places.is_empty() {
            continue;
        }
        let at = match pins.iter().position(|(n, _)| *n == name) {
            Some(k) => k,
            None => {
                pins.push((
                    name,
                    Pin {
                        pads: Vec::new(),
                        draws: draws.as_ref().map(|d| d.current),
                    },
                ));
                pins.len() - 1
            }
        };
        pins[at]
            .1
            .pads
            .extend(places.into_iter().map(|p| (r.clone(), p)));
    }
    let pins: Vec<Pin> = pins.into_iter().map(|(_, p)| p).collect();
    // The sources: the pins of no known current, or every pin when all are known.
    let sources: Vec<usize> = match (0..pins.len())
        .filter(|&k| pins[k].draws.is_none())
        .collect::<Vec<_>>()
    {
        none if none.is_empty() => (0..pins.len()).collect(),
        some => some,
    };
    let ohms = network.resistances(art, copper);
    // The artwork's track of each conductor that is a piece of one.
    let track_of: Vec<Option<usize>> = network
        .conductors
        .iter()
        .map(|c| match conn.nodes()[c.node].kind {
            netsmith_geom::CopperNodeKind::Track(t) => Some(t),
            _ => None,
        })
        .collect();
    let conductance: Vec<f64> = ohms
        .iter()
        .map(|&r| if r > 0.0 { 1.0 / r } else { f64::INFINITY })
        .collect();
    let mut worst: Option<(f64, PadRef, PadRef, Vec<DropRun>)> = None;
    for &s in &sources {
        // Every other pin draws: its own current, or the net's.
        let loads: Vec<usize> = (0..pins.len()).filter(|&k| k != s).collect();
        let draws: Vec<Draw> = loads
            .iter()
            .map(|&k| Draw {
                places: pins[k].pads.iter().map(|&(_, p)| p).collect(),
                current: pins[k].draws.unwrap_or(current),
            })
            .collect();
        let supply: Vec<usize> = pins[s].pads.iter().map(|&(_, p)| p).collect();
        let solved = network.currents(&draws, std::slice::from_ref(&supply), &conductance);
        let vertex = |p: usize| solved.vertex_of[p];
        // The way of least resistance from the source to each vertex, and the conductor it came
        // by: the path each drop is summed along (any way gives the same sum in the solved
        // network).
        let count = solved.vertex_of.iter().max().map_or(0, |m| m + 1);
        let mut next: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
        for (k, c) in network.conductors.iter().enumerate() {
            let (u, v) = (vertex(c.from), vertex(c.to));
            if u != v && matches!(solved.flows[k], Flow::Measured(_)) {
                next[u].push((v, k));
                next[v].push((u, k));
            }
        }
        let start = vertex(supply[0]);
        let mut best = vec![f64::INFINITY; count];
        let mut came: Vec<Option<usize>> = vec![None; count];
        best[start] = 0.0;
        // A resistance is never negative, so its bits order as its value does.
        let mut queue = BinaryHeap::from([Reverse((0u64, start))]);
        while let Some(Reverse((bits, u))) = queue.pop() {
            if bits != best[u].to_bits() {
                continue;
            }
            for &(v, k) in &next[u] {
                let r = best[u] + ohms[k];
                if r < best[v] - 1e-15 {
                    best[v] = r;
                    came[v] = Some(k);
                    queue.push(Reverse((r.to_bits(), v)));
                }
            }
        }
        for &t in &loads {
            let end = vertex(pins[t].pads[0].1);
            if !best[end].is_finite() {
                continue;
            }
            // The path back to the source: each conductor, and whether it is walked from its
            // `from` to its `to`.
            let mut path: Vec<(usize, bool)> = Vec::new();
            let mut at = end;
            while let Some(k) = came[at] {
                let c = &network.conductors[k];
                let forward = vertex(c.to) == at;
                path.push((k, forward));
                at = if forward {
                    vertex(c.from)
                } else {
                    vertex(c.to)
                };
            }
            path.reverse();
            if !path.iter().any(|&(k, _)| {
                matches!(
                    network.conductors[k].kind,
                    netsmith_geom::ConductorKind::Track { .. }
                )
            }) {
                continue;
            }
            let share = |k: usize, forward: bool, d: usize| -> f64 {
                let Flow::Measured(c) = &solved.flows[k] else {
                    return 0.0;
                };
                if forward { c[d] } else { -c[d] }
            };
            // The volts at the load for each ampere each draw takes; the draws that drop most
            // there take their currents first, the net's current in all.
            let per: Vec<f64> = (0..draws.len())
                .map(|d| path.iter().map(|&(k, f)| share(k, f, d) * ohms[k]).sum())
                .collect();
            let mut order: Vec<usize> = (0..draws.len()).collect();
            order.sort_by(|&x, &y| per[y].total_cmp(&per[x]));
            let mut left = current;
            let mut taken = vec![0.0; draws.len()];
            for d in order {
                if per[d] <= 0.0 || left <= 0.0 {
                    break;
                }
                taken[d] = draws[d].current.min(left);
                left -= taken[d];
            }
            let volts: f64 = (0..draws.len()).map(|d| per[d] * taken[d]).sum();
            if worst.as_ref().is_some_and(|w| volts <= w.0 + 1e-15) {
                continue;
            }
            let runs = runs_of(art, &network, &path, &ohms, &track_of, copper, |k, f| {
                (0..draws.len()).map(|d| share(k, f, d) * taken[d]).sum()
            });
            // The pads at the path's two ends: of the source's, and of the load's, the one the
            // path leaves or reaches.
            let pad_at = |pin: &Pin, place: usize| {
                pin.pads
                    .iter()
                    .find(|&&(_, p)| p == place)
                    .unwrap_or(&pin.pads[0])
                    .0
                    .clone()
            };
            let ends = |&(k, f): &(usize, bool)| {
                let c = &network.conductors[k];
                if f { (c.from, c.to) } else { (c.to, c.from) }
            };
            let (first, last) = (ends(&path[0]).0, ends(&path[path.len() - 1]).1);
            worst = Some((volts, pad_at(&pins[s], first), pad_at(&pins[t], last), runs));
        }
    }
    let (_, from, to, runs) = worst?;
    let tracks = || runs.iter().filter(|r| r.via.is_none());
    Some(TrackDrop {
        net: net.to_string(),
        current: runs.iter().map(|r| r.current).fold(0.0, f64::max),
        resistance: runs.iter().map(|r| r.ohms(r.width, copper.outer)).sum(),
        from,
        to,
        length: tracks().map(|r| r.length).sum(),
        narrowest: tracks().map(|r| r.width).fold(f64::INFINITY, f64::min),
        runs,
        thickness: copper.outer,
    })
}

/// The runs of a path of conductors (each with whether it is walked from its `from`), each at
/// the current `amps` gives it: a track's in outer copper, a barrel's at its own resistance.
fn runs_of(
    art: &Artwork,
    network: &netsmith_geom::Network,
    path: &[(usize, bool)],
    ohms: &[f64],
    track_of: &[Option<usize>],
    copper: &DropCopper,
    amps: impl Fn(usize, bool) -> f64,
) -> Vec<DropRun> {
    let pt = |p: netsmith_geom::Pt| Pt::new(p.x, p.y);
    path.iter()
        .map(|&(k, forward)| {
            let c = &network.conductors[k];
            let current = amps(k, forward);
            match c.kind {
                netsmith_geom::ConductorKind::Track {
                    length,
                    width,
                    layer,
                    ends,
                } => {
                    let inner = layer != 0 && layer + 1 < art.copper.len();
                    let outer_width = if inner && copper.outer > 0.0 {
                        width * copper.inner / copper.outer
                    } else {
                        width
                    };
                    let (from, to) = if forward {
                        (ends[0], ends[1])
                    } else {
                        (ends[1], ends[0])
                    };
                    DropRun {
                        length,
                        width: outer_width,
                        current,
                        from: pt(from),
                        to: pt(to),
                        track: track_of[k],
                        layer: art.copper.get(layer).and_then(|l| LayerId::of_name(l)),
                        drawn: width,
                        via: None,
                    }
                }
                netsmith_geom::ConductorKind::Barrel { via, .. } => {
                    let at = pt(art.vias[via].at);
                    DropRun {
                        length: 0.0,
                        width: 0.0,
                        current,
                        from: at,
                        to: at,
                        track: None,
                        layer: None,
                        drawn: 0.0,
                        via: Some(ohms[k]),
                    }
                }
            }
        })
        .collect()
}

impl crate::stage::Routed {
    /// The drop of the routed tracks of each net with a known current, by net name, measured
    /// as the header of this module says. A net that is a plane, an outer pour or has a zone
    /// is left out, and so is one with no two pads joined by a track.
    pub fn track_drops(&self) -> Vec<TrackDrop> {
        let outer =
            self.placed.designed.process.stackup.copper_weight * netsmith_core::OUNCE_OF_COPPER;
        let copper = DropCopper {
            outer,
            inner: self
                .placed
                .designed
                .process
                .stackup
                .inner
                .as_ref()
                .map_or(outer, |i| i.copper),
            plating: self.placed.designed.process.hole_plating,
        };
        let measured: Vec<_> = self
            .designed()
            .intent()
            .net_currents
            .iter()
            .filter(|c| {
                c.current > 0.0
                    && self.tracks.iter().any(|t| t.net == c.net)
                    && !self.placed.designed.planes.iter().any(|p| p.net == c.net)
                    && !self.placed.designed.pours.iter().any(|p| p.net == c.net)
                    && !self.zones.iter().any(|z| z.net == c.net)
            })
            .collect();
        if measured.is_empty() {
            return Vec::new();
        }
        let Ok(art) = self.artwork() else {
            return Vec::new();
        };
        // The artwork holds the board's tracks in its order, so a run names the board's track.
        let same = art.tracks.len() == self.tracks.len();
        let mut drops = Vec::new();
        for c in measured {
            let Some(net) = self.placed.designed.nets.iter().find(|n| n.name == c.net) else {
                continue;
            };
            let pads: Vec<(PadRef, Option<PinDraw>)> = net
                .pads
                .iter()
                .map(|r| (r.clone(), self.designed().draw_of(&c.net, r)))
                .collect();
            drops.extend(
                drop_of(&art, &c.net, c.current, &pads, &copper).map(|mut d| {
                    for r in &mut d.runs {
                        if !same {
                            r.track = None;
                        }
                    }
                    d
                }),
            );
        }
        drops
    }

    /// The nets with a known current and routed tracks whose drop [`Routed::track_drops`](crate::stage::Routed::track_drops) does
    /// not measure, and why (issue #1765): a plane, an outer pour or a zone carries some of
    /// their current, and the resistance of an area is not measured.
    pub fn track_drops_unmeasured(&self) -> Vec<DropUnmeasured> {
        let mut out = Vec::new();
        for c in &self.designed().intent().net_currents {
            if c.current <= 0.0 || !self.tracks.iter().any(|t| t.net == c.net) {
                continue;
            }
            let mut areas: Vec<String> = Vec::new();
            areas.extend(
                (self
                    .placed
                    .designed
                    .planes
                    .iter()
                    .filter(|p| p.net == c.net))
                .map(|p| format!("a plane on {}", p.layer.name())),
            );
            areas.extend(
                (self.placed.designed.pours.iter().filter(|p| p.net == c.net))
                    .map(|p| format!("a pour on {}", p.layer.name())),
            );
            areas.extend((self.zones.iter().filter(|z| z.net == c.net)).map(|z| {
                let names: Vec<&str> = z.layers.iter().map(|l| l.name()).collect();
                format!("a zone on {}", names.join(", "))
            }));
            areas.dedup();
            if !areas.is_empty() {
                out.push(DropUnmeasured {
                    net: c.net.clone(),
                    why: format!(
                        "not measured: zone: {} carries some of its current, and the drop of an area is not measured",
                        areas.join("; ")
                    ),
                });
            }
        }
        out
    }
}

impl crate::stage::Designed {
    /// What the pin with `pad` on `net` draws, when it is known (issue #1541): the current its
    /// branch states (issue #1113), or the one the model knows for it (`pin_currents`, issue
    /// #1333: a divider's resistor carries the voltage across it over its resistance, an input
    /// none).
    pub fn draw_of(&self, net: &str, pad: &PadRef) -> Option<PinDraw> {
        if let Some(b) = self.branch_of(net, pad) {
            return Some(PinDraw {
                pin: b.path.clone(),
                current: b.current,
            });
        }
        self.intent()
            .pin_currents
            .iter()
            .find(|l| {
                l.net == net
                    && l.pins
                        .iter()
                        .any(|p| p.refdes == pad.refdes && p.pin == pad.number)
            })
            .map(|l| PinDraw {
                pin: l.path.clone(),
                current: l.current,
            })
    }
}

#[cfg(test)]
mod tests {
    use crate::{LayerId, Track};

    #[test]
    fn a_net_with_a_zone_says_its_drop_is_not_measured() {
        // Issue #1765: a zone of the routes file on a net with a current and tracks turned the
        // track drop off for the net, with no word of it.
        let mut board = crate::board::tests::led_board();
        let net = "VCC";
        board.placed.designed.intent_mut().net_currents = vec![netsmith_core::NetCurrent {
            net: net.into(),
            current: 2.0,
            ..Default::default()
        }];
        let (a, b) = (
            board.placed.designed.outline.min,
            board.placed.designed.outline.max,
        );
        board
            .tracks
            .push(Track::straight(net, LayerId::Top, a, b, 0.5));
        assert_eq!(board.track_drops_unmeasured(), Vec::new());
        let r = board.placed.designed.outline.expanded(-0.3);
        board.zones.push(crate::board::BoardZone {
            patch: false,
            net: net.into(),
            layers: vec![LayerId::Top],
            outline: r.corners().to_vec(),
            holes: Vec::new(),
            priority: 0,
            clearance: 0.2,
            min_width: 0.2,
            pads: crate::board::ZonePads::Thermal,
            thermal_gap: 0.3,
            spoke_width: 0.3,
            islands: crate::board::ZoneIslands::Remove,
            island_min_area: None,
        });
        assert!(board.track_drops().iter().all(|d| d.net != net));
        let unmeasured = board.track_drops_unmeasured();
        assert_eq!(unmeasured.len(), 1, "{unmeasured:?}");
        assert_eq!(unmeasured[0].net, net);
        assert!(
            unmeasured[0]
                .why
                .starts_with("not measured: zone: a zone on F.Cu carries some of its current"),
            "{}",
            unmeasured[0].why
        );
    }
}
