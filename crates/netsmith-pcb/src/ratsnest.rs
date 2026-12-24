//! The ratsnest: the connections that are still to be routed.
//!
//! Each net's pads are joined by a minimum spanning tree of straight lines between pad
//! centres, which is the shortest set of lines that leaves no pad cut off. Pads that
//! routed copper already joins count as one, so a fully routed board has no ratsnest.
//!
//! A net that is poured as a plane on an inner layer is joined by the plane, so its pads
//! need no lines between them. A through-hole pad and a via of the net reach the plane
//! where they stand; any other pad needs a via to it, and has a line to the plane until
//! one is dropped.
//!
//! An outer pour of a plane's net joins such a pad too, through a via it reaches (issue #834):
//! where a pad of the net is still cut off and the net has a via, the pour is filled as the
//! Gerbers fill it, less the copper narrower than its minimum width that KiCad's fill trims
//! ([`Routed::plane_pour_fills`](crate::stage::Routed::plane_pour_fills)), and each piece joins what it reaches as a zone's piece does
//! (below). The router drops the via beside a pad where this joins the pad without it. A board
//! whose plane nets have no via (one not routed yet) is not filled, and its pads keep their
//! lines as before; [`Routed::router_ratsnest`](crate::stage::Routed::router_ratsnest) never fills a plane's pours.
//!
//! Pads of one net whose copper lies one on the other, on a layer both have, are one piece with no
//! copper added (the plated holes a QFN footprint draws inside its exposed pad, as KiCad and the
//! design rules check count them): the router draws no track between them.
//!
//! Copper joins where it runs into other copper, as KiCad's connectivity has it (issue #1334): a
//! track's end nearer to a pad (its box) than half the track's width, so an end on the pad's
//! edge, joins it, and a round end that only touches the edge does not (the design rules check
//! says so: [`netsmith_geom::COPPER_JOIN`]); a track over a pad, two tracks of one layer whose copper
//! meets (end to end, or an end on the other's middle, as a hand-routed board has them), and a
//! via on a pad or on a track. An end on another track's middle joins it while it lies nearer
//! to the other's centre line than the two half widths together, whatever the widths; an end that
//! only touches an arc's edge joins it, as KiCad's hit test of an arc has it (issue #1542). A net a
//! routes file locks ([`crate::routes`]) is joined by its
//! pours on the outer layers too: the router adds nothing to it, so the pour is how its pads
//! meet, and a pour joins the pads, tracks and vias of its net on its layer, as the design rules
//! check takes it (its fill is not computed).
//!
//! **A pour joins by its fill (issue #1770).** An outer pour of any other net with no plane, on
//! a layer with no zone of a routes file, joins what its fill reaches: the pour is filled as the
//! Gerbers fill it, round the copper the board has, and joined by the connectivity model (below).
//! A pad the fill joins by fewer than two spokes and tracks (KiCad's `starved_thermal`, counted as
//! [`netsmith_geom::ThermalJoin::starved`] counts it) is not joined by it and keeps its line: the
//! check fails the board on it, so the router gives it a join of its own. On a two-layer board
//! poured with ground on both faces, ground needs no line where the fills join its pads.
//!
//! A zone of a routes file ([`crate::BoardZone`]) joins what of its net its fill reaches, on
//! every net, locked or not: the fill is computed ([`Routed::zone_fills`](crate::stage::Routed::zone_fills), the Gerbers' fill, each
//! zone less its clearances round other nets' copper), and each piece of it joins the pads of
//! its net with copper on its layer whose centre it covers or whose box holds a corner of it
//! (a thermal relief's spokes reach the pad's centre; a pad the zone does not join keeps its
//! clearance), the vias whose centre it covers, and the tracks of its layer that run into it. On
//! a layer with such a zone, the design's pour or plane is not drawn where a zone of its own net
//! restates it; under zones of other nets it is drawn round them, and its fill, computed with
//! theirs, joins what it reaches as theirs does (issue #1314). Either way it gives no join of its
//! own there.
//!
//! **The connectivity model (issues #1768, #1769).** Once a board has routed copper or a fill,
//! [`Routed::ratsnest`](crate::stage::Routed::ratsnest) joins its tracks, vias, teardrops, pads and the fills above by the board's one
//! connectivity model ([`netsmith_geom::Connectivity`], built from the board file in memory):
//! exact shapes that run into each other, as the design rules check and KiCad join them, so a pad
//! under a wider track of its net is joined, and a fill joins a pad whose copper it runs into,
//! its centre or not. The rules above for a plane and for a locked net's pour still add their
//! joins. The router starts from [`Routed::router_ratsnest`](crate::stage::Routed::router_ratsnest), the same list but for a plane net's
//! outer pours, which join nothing there (`netsmith_router`'s `pour_pads` takes out the ways to
//! the plane they make needless once the board is routed); on a board with no plane it is
//! [`Routed::ratsnest`](crate::stage::Routed::ratsnest). [`Routed::ratsnest_without_pour_fills`](crate::stage::Routed::ratsnest_without_pour_fills), the boxes and centre lines with no fill, is
//! only the cheap first pass.

use crate::board::rect_distance;
use crate::board::{BoardNet, BoardPour, FixedCopper, LayerId, PadRef, Placed, Plane, Track, Via};
use crate::copper::{Area, ZoneFill};
use crate::geometry::{Pt, Rect};

/// Copper this close to a pad, or to other copper, touches it.
const TOUCH: f64 = 1e-6;

/// Whether copper at `distance` from other copper, reaching `reach` round its centre line, runs
/// into it: KiCad joins it when the distance is less than the reach, strictly (issue #1334).
fn runs_into(distance: f64, reach: f64) -> bool {
    distance < reach - netsmith_geom::COPPER_JOIN
}

/// Whether a track's end at `end`, its copper reaching `reach` round it, is joined to `other`:
/// it lies nearer to the other's centre line than the two reaches together, so the round end
/// runs into the other's copper, whatever the two widths (a T of a narrow track on a wide one),
/// as KiCad 9 joins them. An arc's edge counts as on it, as KiCad's hit test of an arc has it,
/// and a straight track's does not (issue #1542).
fn end_on_track(other: &Track, end: Pt, reach: f64) -> bool {
    let (d, reach) = (other.distance_to(end), reach + other.width / 2.0);
    if other.arc().is_some() {
        d <= reach + netsmith_geom::COPPER_ARC_TOUCH
    } else {
        runs_into(d, reach)
    }
}

/// One line still to be routed.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Ratline {
    pub net: String,
    pub from: PadRef,
    pub to: PadRef,
    pub from_at: Pt,
    pub to_at: Pt,
    /// The line is from a pad to its net's plane, which is not a place on the board: `to`
    /// is `from` and the line has no length.
    pub to_plane: bool,
}

impl std::fmt::Display for Ratline {
    /// `net GND: D1.1 to J1.2`, or `net GND: D1.1 to the plane`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.to_plane {
            write!(f, "net {}: {} to the plane", self.net, self.from)
        } else {
            write!(f, "net {}: {} to {}", self.net, self.from, self.to)
        }
    }
}

impl Ratline {
    pub fn length(&self) -> f64 {
        self.from_at.distance(self.to_at)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ratsnest {
    pub lines: Vec<Ratline>,
}

/// A pad of a net that has lines, and the piece of the net it is on: two pads of one net with
/// the same `piece` are joined already, by copper, a plane or a fill
/// ([`Routed::ratsnest_with_pieces`](crate::stage::Routed::ratsnest_with_pieces)). The number means nothing across nets.
#[derive(Debug, Clone, PartialEq)]
pub struct PadPiece {
    pub net: String,
    pub pad: PadRef,
    /// The pad's centre, which tells apart two pads of one number.
    pub at: Pt,
    pub piece: usize,
}

/// The outer pours whose fill joins what it reaches (issue #1770), of the nets `first` (the
/// ratsnest's cheap first pass) still has lines of: a net no routes file locks (a locked net's
/// pour joins its layer whole, the module's header) and with no plane (a plane's outer pours
/// are filled only to reach a via, [`Routed::ratsnest`](crate::stage::Routed::ratsnest)), on a layer no zone of a routes file is on
/// (there the zone's fill is the pour's). A fill that cannot be made joins nothing.
fn net_pours(board: &crate::stage::Routed, first: &Ratsnest) -> crate::copper::PourFills {
    let mut nets: Vec<&str> = first
        .lines
        .iter()
        .map(|l| l.net.as_str())
        .filter(|&net| {
            !board.fixed.is_locked(net)
                && !board.placed.designed.planes.iter().any(|p| p.net == net)
                && board
                    .placed
                    .designed
                    .pours
                    .iter()
                    .any(|p| p.net == net && !board.zoned(p.layer))
        })
        .collect();
    nets.sort_unstable();
    nets.dedup();
    if nets.is_empty() {
        return crate::copper::PourFills::default();
    }
    crate::copper::net_pour_fills(board, &nets).unwrap_or_default()
}

/// One pad that a net reaches.
pub struct Node {
    pub pad: PadRef,
    pub centre: Pt,
    pub bounds: Rect,
    pub front: bool,
    pub back: bool,
}

/// The pads a net reaches. A net that names a pad number reaches every pad of that
/// footprint with the number, and KiCad does not count them as joined to each other, so
/// each is a node of its own.
pub fn nodes_of(parts: &[Placed], net: &BoardNet) -> Vec<Node> {
    let mut nodes = Vec::new();
    for pad in &net.pads {
        let Some(part) = parts.iter().find(|p| p.refdes == pad.refdes) else {
            continue;
        };
        nodes.extend(part.footprint.pads_numbered(&pad.number).map(|p| {
            let (front, back) = part.pad_layers(p);
            Node {
                pad: pad.clone(),
                centre: part.pad_centre(p),
                bounds: part.pad_bounds(p),
                front,
                back,
            }
        }));
    }
    nodes
}

/// Sets that merge, as a vector of parents.
struct Sets(Vec<usize>);

impl Sets {
    fn new(n: usize) -> Self {
        Self((0..n).collect())
    }

    fn find(&mut self, i: usize) -> usize {
        let mut root = i;
        while self.0[root] != root {
            root = self.0[root];
        }
        let mut at = i;
        while self.0[at] != root {
            at = std::mem::replace(&mut self.0[at], root);
        }
        root
    }

    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        self.0[a.max(b)] = a.min(b);
        true
    }
}

fn near(a: Pt, b: Pt) -> bool {
    a.distance(b) < TOUCH
}

/// Whether the copper of two tracks of one layer meets: an end of one lies on the other's
/// copper (a track that ends on another's middle), or their centre lines cross.
fn tracks_touch(a: &Track, b: &Track) -> bool {
    let ends_on = |x: &Track, y: &Track| {
        [x.from, x.to]
            .iter()
            .any(|&e| end_on_track(y, e, x.width / 2.0))
    };
    if ends_on(a, b) || ends_on(b, a) {
        return true;
    }
    let (pa, pb) = (a.centre_line(), b.centre_line());
    pa.windows(2)
        .any(|p| pb.windows(2).any(|q| crosses(p[0], p[1], q[0], q[1])))
}

/// Whether segment `a`-`b` crosses segment `c`-`d` (their insides meet at one point).
fn crosses(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let side = |p: Pt, q: Pt, r: Pt| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(a, b, c), side(a, b, d));
    let (d3, d4) = (side(c, d, a), side(c, d, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Whether the pad has copper on the layer: an inner layer holds only a through-hole pad.
fn has_layer(node: &Node, layer: LayerId) -> bool {
    match layer {
        LayerId::Top => node.front,
        LayerId::Bottom => node.back,
        LayerId::Inner(_) => node.front && node.back,
    }
}

/// Whether copper round `at`, reaching `reach` from it (half a track's width, a via's radius),
/// runs into the pad's box on the layer (`None`: on either face), as the ratsnest joins copper to
/// a pad. `netsmith layout move` asks it of the ends of the routes file (issue #1627).
pub fn on_pad(node: &Node, at: Pt, reach: f64, layer: Option<LayerId>) -> bool {
    let on_layer = match layer {
        Some(layer) => has_layer(node, layer),
        None => node.front || node.back,
    };
    on_layer && runs_into(rect_distance(&node.bounds, &Rect::new(at, at)), reach)
}

/// Whether the copper of two pads lies one on the other: the centre of one is inside the box of
/// the other. (The boxes alone would join two pads that only meet at their corners.)
fn overlap(a: &Node, b: &Node) -> bool {
    let inside = |p: &Node, q: &Node| {
        p.bounds
            .expanded(TOUCH)
            .contains(&Rect::new(q.centre, q.centre))
    };
    inside(a, b) || inside(b, a)
}

/// Whether the track's centre line runs through the pad (its box) on the track's layer: a
/// track drawn over a pad of its net, as a hand-routed board has it, joins the pad.
fn runs_over(node: &Node, track: &Track) -> bool {
    let on_layer = has_layer(node, track.layer);
    let b = node.bounds.expanded(TOUCH);
    on_layer
        && track
            .centre_line()
            .windows(2)
            .any(|w| segment_meets_box(w[0], w[1], &b))
}

/// Whether segment `a`-`b` has a point inside box `r` (Liang and Barsky's clipping).
fn segment_meets_box(a: Pt, b: Pt, r: &Rect) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a.x - r.min.x),
        (dx, r.max.x - a.x),
        (-dy, a.y - r.min.y),
        (dy, r.max.y - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                lo = lo.max(t);
            } else {
                hi = hi.min(t);
            }
        }
    }
    lo <= hi
}

impl crate::stage::Routed {
    /// The ratsnest of a board as it is placed and routed. Nets are taken in board order.
    pub fn ratsnest(&self) -> Ratsnest {
        self.ratsnest_with_pieces().0
    }

    /// [`Routed::ratsnest`](crate::stage::Routed::ratsnest), with the piece of each pad of a net that has lines: which pads its copper
    /// and fills already join ([`PadPiece`]).
    pub fn ratsnest_with_pieces(&self) -> (Ratsnest, Vec<PadPiece>) {
        let first = self.ratsnest_without_pour_fills();
        if first.is_empty() {
            return (first, Vec::new());
        }
        // A pad of a plane net still cut off from its plane, on an outer layer poured with its
        // net, may reach it through the pour and a via the pour covers (the module's header).
        let poured = |l: &Ratline| {
            l.to_plane
                && self.vias.iter().any(|v| v.net == l.net)
                && self.placed.designed.pours.iter().any(|p| {
                    p.net == l.net
                        && !self.zoned(p.layer)
                        && self.designed().part(&l.from.refdes).is_some_and(|part| {
                            part.footprint.pads_numbered(&l.from.number).any(|pad| {
                                match (p.layer, part.pad_layers(pad)) {
                                    (LayerId::Top, (front, _)) => front,
                                    (LayerId::Bottom, (_, back)) => back,
                                    (LayerId::Inner(_), (front, back)) => front && back,
                                }
                            })
                        })
                })
        };
        // A fill that cannot be made joins nothing.
        let fills = if first.lines.iter().any(poured) {
            self.plane_pour_fills().unwrap_or_default()
        } else {
            Vec::new()
        };
        Ratsnest::with_fills(self, fills, &net_pours(self, &first), true)
    }

    /// The ratsnest the router starts from: [`Routed::ratsnest`](crate::stage::Routed::ratsnest) but for the outer pours of a plane's
    /// net, which join nothing but what every pour of a locked net joins, so that the router
    /// gives each pad of a plane net a way to its plane of its own before it knows where the
    /// other copper goes (`netsmith_router`'s `pour_pads` takes the ways the pour makes
    /// redundant out again). The pours of any other net join what their fill reaches, as in
    /// [`Routed::ratsnest`](crate::stage::Routed::ratsnest) (issue #1770): on a board with no plane the two are the same.
    pub fn router_ratsnest(&self) -> Ratsnest {
        let first = self.ratsnest_without_pour_fills();
        if first.is_empty() {
            return first;
        }
        Ratsnest::with_fills(self, Vec::new(), &net_pours(self, &first), true).0
    }

    /// The ratsnest of a board with the routed copper joined by boxes and centre lines, and the
    /// outer pours joining nothing but what every pour of a locked net joins: the cheap first
    /// pass of [`Routed::ratsnest`](crate::stage::Routed::ratsnest), which fills nothing; a net with no line in it has none in
    /// [`Routed::ratsnest`](crate::stage::Routed::ratsnest) either.
    pub fn ratsnest_without_pour_fills(&self) -> Ratsnest {
        Ratsnest::with_fills(
            self,
            Vec::new(),
            &crate::copper::PourFills::default(),
            false,
        )
        .0
    }
}

impl Ratsnest {
    /// The ratsnest with `more` fills joining what they reach, beside those of the zones, and
    /// the fills of `pours` joining what they reach but the pads they starve; with `exact`, the
    /// routed copper and the fills joined by the board's connectivity model ([`Exact`]). The
    /// fills of `pours` are joined by the model alone: where it is not built they join nothing.
    fn with_fills(
        board: &crate::stage::Routed,
        more: Vec<ZoneFill>,
        pours: &crate::copper::PourFills,
        exact: bool,
    ) -> (Ratsnest, Vec<PadPiece>) {
        // A fill that cannot be made (the Gerbers say why) joins nothing.
        let mut fills = board.zone_fills().unwrap_or_default();
        fills.extend(more);
        let exact = if exact {
            Exact::of(board, &fills, pours)
        } else {
            None
        };
        let zoned: Vec<LayerId> = board
            .zones
            .iter()
            .flat_map(|z| z.layers.iter().copied())
            .collect();
        // The sense copper the board file carves the pours round (issue #1174) joins no pour
        // or plane.
        let carved = crate::kelvin::sense_carves(board);
        Self::from_parts(
            board.designed().copper_count(),
            &board.placed.designed.parts,
            &board.placed.designed.nets,
            (&board.placed.designed.planes, &board.placed.designed.pours),
            &board.tracks,
            &board.vias,
            &board.fixed,
            (&zoned, &fills),
            &board.designed().intent().branch_currents,
            &carved,
            exact.as_ref(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_parts(
        layers: u32,
        parts: &[Placed],
        nets: &[BoardNet],
        (planes, pours): (&[Plane], &[BoardPour]),
        tracks: &[Track],
        vias: &[Via],
        fixed: &FixedCopper,
        (zoned, fills): (&[LayerId], &[ZoneFill]),
        branches: &[netsmith_core::BranchCurrent],
        carved: &[crate::kelvin::SenseCarve],
        exact: Option<&Exact>,
    ) -> (Ratsnest, Vec<PadPiece>) {
        let mut lines = Vec::new();
        let mut pieces_out = Vec::new();
        for net in nets {
            let nodes = nodes_of(parts, net);
            // The pads of the pins that state the current of their branch (issue #1113).
            let branch: Vec<bool> = nodes
                .iter()
                .map(|node| {
                    branches.iter().any(|b| {
                        b.net == net.name
                            && b.pins
                                .iter()
                                .any(|p| p.refdes == node.pad.refdes && p.pin == node.pad.number)
                    })
                })
                .collect();
            let (track_at, tracks): (Vec<usize>, Vec<&Track>) = tracks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.net == net.name)
                .unzip();
            let (via_at, vias): (Vec<usize>, Vec<&Via>) = vias
                .iter()
                .enumerate()
                .filter(|(_, v)| v.net == net.name)
                .unzip();
            // Items (pads, then tracks, then vias) that no pour or plane joins: a sense pin's
            // copper, which the pours are carved round.
            let mut alone = vec![false; nodes.len() + tracks.len() + vias.len()];
            for c in carved.iter().filter(|c| c.net == net.name) {
                for (k, node) in nodes.iter().enumerate() {
                    alone[k] |= c.copper.pads.contains(&node.pad);
                }
                for (k, at) in track_at.iter().enumerate() {
                    alone[nodes.len() + k] |= c.copper.tracks.contains(at);
                }
                for (k, at) in via_at.iter().enumerate() {
                    alone[nodes.len() + tracks.len() + k] |= c.copper.vias.contains(at);
                }
            }
            // The layers of the net's planes, which a via reaches if it has copper on one: every
            // via but a blind or a buried one that ends short of them (issue #1015).
            let plane_layers: Vec<LayerId> = planes
                .iter()
                .filter(|p| p.net == net.name && !zoned.contains(&p.layer))
                .map(|p| p.layer)
                .collect();
            let plane = !plane_layers.is_empty();
            // A locked net's pours join it (the module's header), and its pads unless the pour
            // joins none (`.pads &= PadConnection::None`, as the design rules check takes it).
            let poured: Vec<(LayerId, bool)> = if fixed.is_locked(&net.name) {
                pours
                    .iter()
                    .filter(|p| p.net == net.name && !zoned.contains(&p.layer))
                    .map(|p| (p.layer, p.pads != Some(crate::board::ZonePads::None)))
                    .collect()
            } else {
                Vec::new()
            };
            let pieces: Vec<Piece> = fills
                .iter()
                .filter(|f| f.net == net.name)
                .flat_map(|f| f.areas.iter().filter_map(|a| Piece::of(&f.layer, a)))
                .collect();
            // The joins of the routed copper and the fills: the connectivity model's where it is
            // built, else the boxes and centre lines of `copper_joins` and `join_pieces`.
            let (joined, by_copper) = match exact {
                Some(e) => (e.pairs(&nodes, &track_at, &via_at), false),
                None => (join_pieces(layers, &nodes, &tracks, &vias, &pieces), true),
            };
            let reaches_plane: Vec<bool> = vias
                .iter()
                .map(|v| plane_layers.iter().any(|&l| v.on(l, layers)))
                .collect();
            let (net_lines, piece) = spanning_tree(
                layers,
                &net.name,
                &nodes,
                (&tracks, &vias),
                (plane, &reaches_plane),
                &poured,
                (&joined, by_copper),
                &branch,
                &alone,
            );
            if !net_lines.is_empty() {
                pieces_out.extend(nodes.iter().zip(piece).map(|(node, piece)| PadPiece {
                    net: net.name.clone(),
                    pad: node.pad.clone(),
                    at: node.centre,
                    piece,
                }));
            }
            lines.extend(net_lines);
        }
        (Ratsnest { lines }, pieces_out)
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The sum of every line's length, in mm.
    pub fn total_length(&self) -> f64 {
        self.lines
            .iter()
            .map(Ratline::length)
            .fold(0.0, |a, b| a + b)
    }
}

/// The joins of a board's routed copper and fills as the board's one connectivity model has
/// them ([`netsmith_geom::Connectivity`]): exact shapes that run into each other, as KiCad and the
/// design rules check join them, and each fill joined to what its copper runs into (issues #1768,
/// #1769), and the fills of a net's pours (issue #1770). [`Routed::ratsnest`](crate::stage::Routed::ratsnest) and the router's start
/// ([`Routed::router_ratsnest`](crate::stage::Routed::router_ratsnest)) read it.
pub(crate) struct Exact {
    art: netsmith_geom::Artwork,
    conn: netsmith_geom::Connectivity,
    /// The piece of each node of `conn`: its own, less the joins of a starved pad to the fill
    /// of a net's pour that starves it ([`crate::copper::PourFills`]).
    piece: Vec<usize>,
    /// The node of each track and via of the board, by its index in the board's lists.
    tracks: Vec<Option<usize>>,
    vias: Vec<Option<usize>>,
}

impl Exact {
    /// The connectivity of the board's copper with `fills` and the fills of `pours`, or `None`
    /// for a board with no routed copper and no fill (the boxes then say all there is), or
    /// whose copper cannot be drawn.
    fn of(
        board: &crate::stage::Routed,
        fills: &[ZoneFill],
        pours: &crate::copper::PourFills,
    ) -> Option<Exact> {
        if board.tracks.is_empty()
            && board.vias.is_empty()
            && fills.is_empty()
            && pours.fills.is_empty()
        {
            return None;
        }
        let art = board.artwork().ok()?;
        if art.tracks.len() != board.tracks.len() || art.vias.len() != board.vias.len() {
            return None;
        }
        let pt = |p: Pt| netsmith_geom::Pt::new(p.x, p.y);
        let ring = |r: &[Pt]| r.iter().map(|&p| pt(p)).collect::<Vec<_>>();
        let given: Vec<(String, String, Vec<netsmith_geom::PolygonArea>)> = fills
            .iter()
            .chain(&pours.fills)
            .map(|f| {
                let areas = f
                    .areas
                    .iter()
                    .map(|a| netsmith_geom::PolygonArea {
                        outer: ring(&a.outer),
                        holes: a.holes.iter().map(|h| ring(h)).collect(),
                    })
                    .collect();
                (f.layer.clone(), f.net.clone(), areas)
            })
            .collect();
        let conn = netsmith_geom::Connectivity::with_fills(&art, &given);
        let mut tracks = vec![None; board.tracks.len()];
        let mut vias = vec![None; board.vias.len()];
        // The nodes of the pads the fills of `pours` starve, with their layer's index.
        let mut starved: Vec<(usize, usize)> = Vec::new();
        for (i, n) in conn.nodes().iter().enumerate() {
            match n.kind {
                netsmith_geom::CopperNodeKind::Track(t) => tracks[t] = Some(i),
                netsmith_geom::CopperNodeKind::Via(v) => vias[v] = Some(i),
                netsmith_geom::CopperNodeKind::Pad(p) => {
                    let pad = &art.pads[p];
                    for (layer, refdes, number, at) in &pours.starved {
                        if *refdes == pad.part
                            && *number == pad.number
                            && (pad.at.x - at.x).hypot(pad.at.y - at.y) < 1e-3
                            && let Some(l) = art.copper.iter().position(|c| c == layer)
                        {
                            starved.push((i, l));
                        }
                    }
                }
                _ => {}
            }
        }
        // The fill nodes of `pours`: they follow the items and the fills of `fills`, in order.
        let first_pour: usize =
            conn.nodes().len() - pours.fills.iter().map(|f| f.areas.len()).sum::<usize>();
        let piece = if starved.is_empty() {
            (0..conn.nodes().len()).map(|i| conn.piece_of(i)).collect()
        } else {
            let cut = |a: usize, b: usize| {
                let (pad, fill) = if a < b { (a, b) } else { (b, a) };
                fill >= first_pour
                    && starved.iter().any(|&(p, l)| {
                        p == pad
                            && matches!(conn.nodes()[fill].kind,
                                netsmith_geom::CopperNodeKind::Fill { layer, .. } if layer == l)
                    })
            };
            let mut sets = Sets::new(conn.nodes().len());
            for a in 0..conn.nodes().len() {
                for b in conn.neighbours(a) {
                    if !cut(a, b) {
                        sets.join(a, b);
                    }
                }
            }
            (0..conn.nodes().len()).map(|i| sets.find(i)).collect()
        };
        Some(Exact {
            art,
            conn,
            piece,
            tracks,
            vias,
        })
    }

    /// The pairs of a net's items that one piece of copper holds, in [`spanning_tree`]'s
    /// numbering (the pads `nodes`, then the tracks and vias of the board at `track_at` and
    /// `via_at`): each item with the first of its piece.
    fn pairs(&self, nodes: &[Node], track_at: &[usize], via_at: &[usize]) -> Vec<(usize, usize)> {
        let pad = |node: &Node| {
            self.art
                .pads
                .iter()
                .enumerate()
                .filter(|(_, p)| p.part == node.pad.refdes && p.number == node.pad.number)
                .map(|(i, p)| (i, (p.at.x - node.centre.x).hypot(p.at.y - node.centre.y)))
                .filter(|&(_, d)| d < 1e-3)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .and_then(|(i, _)| self.conn.pad_node(i))
        };
        let items = nodes
            .iter()
            .map(pad)
            .chain(track_at.iter().map(|&i| self.tracks[i]))
            .chain(via_at.iter().map(|&i| self.vias[i]));
        let mut first: Vec<(usize, usize)> = Vec::new();
        let mut pairs = Vec::new();
        for (k, node) in items.enumerate() {
            let Some(node) = node else { continue };
            let piece = self.piece[node];
            match first.iter().find(|(p, _)| *p == piece) {
                Some(&(_, f)) => pairs.push((f, k)),
                None => first.push((piece, k)),
            }
        }
        pairs
    }
}

/// A piece of a zone's fill on a layer, with its box.
struct Piece<'a> {
    /// `Some` on an outer layer; `None` on an inner one, which only through-hole pads and vias
    /// reach.
    layer: Option<LayerId>,
    /// The layer, inner ones too, if it is a copper layer's name.
    copper: Option<LayerId>,
    area: &'a Area,
    bounds: Rect,
}

impl<'a> Piece<'a> {
    fn of(layer: &str, area: &'a Area) -> Option<Piece<'a>> {
        let first = *area.outer.first()?;
        let mut bounds = Rect::new(first, first);
        for p in &area.outer {
            bounds.min.x = bounds.min.x.min(p.x);
            bounds.min.y = bounds.min.y.min(p.y);
            bounds.max.x = bounds.max.x.max(p.x);
            bounds.max.y = bounds.max.y.max(p.y);
        }
        Some(Piece {
            layer: LayerId::of_name(layer).filter(|l| l.is_outer()),
            copper: LayerId::of_name(layer),
            area,
            bounds: bounds.expanded(TOUCH),
        })
    }

    fn covers(&self, p: Pt) -> bool {
        self.bounds.contains(&Rect::new(p, p))
            && inside(&self.area.outer, p)
            && !self.area.holes.iter().any(|h| inside(h, p))
    }

    /// Whether a track of its layer runs into it: a point of its centre line is in it, or the
    /// centre line crosses one of its rings.
    fn meets(&self, track: &Track) -> bool {
        let line = track.centre_line();
        line.iter().any(|&p| self.covers(p))
            || std::iter::once(&self.area.outer)
                .chain(&self.area.holes)
                .any(|ring| {
                    (0..ring.len()).any(|i| {
                        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                        line.windows(2).any(|w| crosses(w[0], w[1], a, b))
                    })
                })
    }
}

/// Whether `p` is inside the ring (the even-odd rule).
fn inside(ring: &[Pt], p: Pt) -> bool {
    let mut odd = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// What the pieces of a net's zones join, as pairs of items in [`spanning_tree`]'s numbering
/// (pads, then tracks, then vias): for each piece, each item it reaches with the first one.
fn join_pieces(
    layers: u32,
    nodes: &[Node],
    tracks: &[&Track],
    vias: &[&Via],
    pieces: &[Piece],
) -> Vec<(usize, usize)> {
    let (n, t) = (nodes.len(), tracks.len());
    let mut pairs = Vec::new();
    for piece in pieces {
        let mut reached: Vec<usize> = Vec::new();
        for (ni, node) in nodes.iter().enumerate() {
            let on = match piece.layer {
                Some(layer) => has_layer(node, layer),
                None => node.front && node.back,
            };
            let near = node.bounds.expanded(TOUCH);
            if on
                && rect_distance(&near, &piece.bounds) == 0.0
                && (piece.covers(node.centre)
                    || piece
                        .area
                        .outer
                        .iter()
                        .any(|&p| near.contains(&Rect::new(p, p))))
            {
                reached.push(ni);
            }
        }
        // A pad whose copper overlaps that of a pad the piece reaches, on a layer both have, is
        // reached too (a connector's shield pad made of a through-hole oval and a surface
        // rectangle of one number: the thermal relief of one cuts the other's spokes, but their
        // copper touches, as KiCad counts it).
        let direct = reached.clone();
        for (ni, node) in nodes.iter().enumerate() {
            let touches = |&ri: &usize| {
                let other = &nodes[ri];
                ((node.front && other.front) || (node.back && other.back))
                    && rect_distance(&node.bounds, &other.bounds) <= TOUCH
            };
            if !reached.contains(&ni) && direct.iter().any(touches) {
                reached.push(ni);
            }
        }
        for (ti, track) in tracks.iter().enumerate() {
            if piece.layer == Some(track.layer) && piece.meets(track) {
                reached.push(n + ti);
            }
        }
        for (vi, via) in vias.iter().enumerate() {
            if piece.copper.is_none_or(|l| via.on(l, layers)) && piece.covers(via.at) {
                reached.push(n + t + vi);
            }
        }
        if let Some((&first, rest)) = reached.split_first() {
            pairs.extend(rest.iter().map(|&other| (first, other)));
        }
    }
    pairs
}

/// The pairs of a net's items whose copper touches, with no pour or plane: items `0..n` are the
/// pads (`nodes`), then the tracks, then the vias. Pads whose copper lies one on the other, on
/// a layer both have, are one piece (as in KiCad and in the design rules check): the plated
/// holes drawn inside a QFN's exposed pad are the pad's own, and need no track to it or to
/// each other. A blind or a buried via joins copper on its own layers only (issue #1015).
fn copper_joins(
    layers: u32,
    nodes: &[Node],
    tracks: &[&Track],
    vias: &[&Via],
) -> Vec<(usize, usize)> {
    let (n, t) = (nodes.len(), tracks.len());
    let mut out = Vec::new();
    for (i, a) in nodes.iter().enumerate() {
        for (j, b) in nodes.iter().enumerate().skip(i + 1) {
            if (a.front && b.front || a.back && b.back) && overlap(a, b) {
                out.push((i, j));
            }
        }
    }
    for (ti, track) in tracks.iter().enumerate() {
        for (ni, node) in nodes.iter().enumerate() {
            let touches = [track.from, track.to]
                .iter()
                .any(|&end| on_pad(node, end, track.width / 2.0, Some(track.layer)))
                || runs_over(node, track);
            if touches {
                out.push((ni, n + ti));
            }
        }
        for (tj, other) in tracks.iter().enumerate().skip(ti + 1) {
            let meet = track.layer == other.layer
                && ([track.from, track.to]
                    .iter()
                    .any(|&a| [other.from, other.to].iter().any(|&b| near(a, b)))
                    || tracks_touch(track, other));
            if meet {
                out.push((n + ti, n + tj));
            }
        }
    }
    for (vi, via) in vias.iter().enumerate() {
        for (ni, node) in nodes.iter().enumerate() {
            let shares = (node.front && via.on(LayerId::Top, layers))
                || (node.back && via.on(LayerId::Bottom, layers))
                || (node.front && node.back);
            if shares && on_pad(node, via.at, via.diameter / 2.0, None) {
                out.push((ni, n + t + vi));
            }
        }
        for (ti, track) in tracks.iter().enumerate() {
            if !via.on(track.layer, layers) {
                continue;
            }
            if near(via.at, track.from)
                || near(via.at, track.to)
                || runs_into(
                    track.distance_to(via.at),
                    (track.width + via.diameter) / 2.0,
                )
            {
                out.push((n + t + vi, n + ti));
            }
        }
    }
    out
}

/// What the copper of a net joins to the pads `from` when the pad `cut` is taken away: a sense
/// pin's copper, without the pad it senses (issue #1148). Pours and planes are not counted: the
/// board file carves them round the sense copper (`crate::kelvin`, issue #1174).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Reach {
    /// The other pads of the net it joins, by index of `nodes`.
    pub pads: Vec<usize>,
    /// The tracks and the vias it holds, by index of the slices it was given.
    pub tracks: Vec<usize>,
    pub vias: Vec<usize>,
    /// Whether a track or a via of it touches the pad `cut`.
    pub touches_cut: bool,
}

/// [`Reach`] of the pads `from` of a net without its pad `cut`, by index of `nodes`.
pub(crate) fn reach_without(
    layers: u32,
    nodes: &[Node],
    (tracks, vias): (&[&Track], &[&Via]),
    from: &[usize],
    cut: usize,
) -> Reach {
    let (n, t) = (nodes.len(), tracks.len());
    let joins = copper_joins(layers, nodes, tracks, vias);
    let mut sets = Sets::new(n + t + vias.len());
    for &(a, b) in &joins {
        if a != cut && b != cut {
            sets.join(a, b);
        }
    }
    if let Some((&first, rest)) = from.split_first() {
        for &other in rest {
            sets.join(first, other);
        }
    }
    let Some(&first) = from.first() else {
        return Reach::default();
    };
    let root = sets.find(first);
    let mut held = vec![false; n + t + vias.len()];
    for (i, h) in held.iter_mut().enumerate() {
        *h = i != cut && sets.find(i) == root;
    }
    let touches_cut = joins
        .iter()
        .any(|&(a, b)| (a == cut && b >= n && held[b]) || (b == cut && a >= n && held[a]));
    Reach {
        pads: (0..n).filter(|&i| held[i] && !from.contains(&i)).collect(),
        tracks: (0..t).filter(|&i| held[n + i]).collect(),
        vias: (0..vias.len()).filter(|&i| held[n + t + i]).collect(),
        touches_cut,
    }
}

/// Kruskal's algorithm, starting with everything the routed copper already joins (`joined`:
/// pairs of items a zone joins, [`join_pieces`]). Of equal lines, the one between the pads listed
/// first wins.
///
/// A pad of a branch (`branch`, a pin that states the current of its branch, issue #1113) is a
/// leaf: the pads of no branch are joined first, then each branch's pad by its shortest line to
/// one of them, and only last the lines between two branches' pads, which a net with a pad of no
/// branch never needs. So no current but the branch's passes through its line, and the router
/// draws that line for it. A net with no branch is joined as it was.
#[allow(clippy::too_many_arguments)]
fn spanning_tree(
    layers: u32,
    net: &str,
    nodes: &[Node],
    (tracks, vias): (&[&Track], &[&Via]),
    (plane, reaches_plane): (bool, &[bool]),
    poured: &[(LayerId, bool)],
    (joined, by_copper): (&[(usize, usize)], bool),
    branch: &[bool],
    alone: &[bool],
) -> (Vec<Ratline>, Vec<usize>) {
    let (n, t) = (nodes.len(), tracks.len());
    // Items 0..n are pads, then tracks, then vias, then the net's plane, then its pours on the
    // front and the back.
    let plane_item = n + t + vias.len();
    let pour_item = |layer: LayerId| plane_item + 1 + usize::from(layer == LayerId::Bottom);
    let mut sets = Sets::new(plane_item + 3);
    for &(a, b) in joined {
        sets.join(a, b);
    }
    if by_copper {
        for (a, b) in copper_joins(layers, nodes, tracks, vias) {
            sets.join(a, b);
        }
    }
    for (ti, track) in tracks.iter().enumerate() {
        if !alone[n + ti] && poured.iter().any(|&(l, _)| l == track.layer) {
            sets.join(n + ti, pour_item(track.layer));
        }
    }
    for (vi, via) in vias
        .iter()
        .enumerate()
        .filter(|&(vi, _)| !alone[n + t + vi])
    {
        for &(layer, _) in poured.iter().filter(|&&(l, _)| via.on(l, layers)) {
            sets.join(n + t + vi, pour_item(layer));
        }
    }
    for (ni, node) in nodes.iter().enumerate().filter(|&(ni, _)| !alone[ni]) {
        for &(layer, pads) in poured {
            if pads && has_layer(node, layer) {
                sets.join(ni, pour_item(layer));
            }
        }
    }

    if plane {
        // A through-hole pad has copper on every layer, and so has a via.
        for (ni, node) in nodes.iter().enumerate() {
            if node.front && node.back && !alone[ni] {
                sets.join(ni, plane_item);
            }
        }
        for vi in (0..vias.len()).filter(|&vi| reaches_plane[vi] && !alone[n + t + vi]) {
            sets.join(n + t + vi, plane_item);
        }
        // The plane joins every pad that reaches it, so the pads that do not need a line
        // each, and none to one another.
        let piece = (0..n).map(|i| sets.find(i)).collect();
        let lines = nodes
            .iter()
            .enumerate()
            .filter(|&(i, _)| sets.join(i, plane_item))
            .map(|(_, node)| Ratline {
                net: net.to_string(),
                from: node.pad.clone(),
                to: node.pad.clone(),
                from_at: node.centre,
                to_at: node.centre,
                to_plane: true,
            })
            .collect();
        return (lines, piece);
    }

    let piece = (0..n).map(|i| sets.find(i)).collect();
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            pairs.push((nodes[i].centre.distance(nodes[j].centre), i, j));
        }
    }
    // Pads of no branch with each other first, then a branch's pad with one of them, then two
    // branches' pads.
    let rank = |i: usize, j: usize| usize::from(branch[i]) + usize::from(branch[j]);
    pairs.sort_by(|a, b| {
        rank(a.1, a.2)
            .cmp(&rank(b.1, b.2))
            .then(a.0.total_cmp(&b.0))
            .then(a.1.cmp(&b.1))
            .then(a.2.cmp(&b.2))
    });
    let mut lines = Vec::new();
    for (_, i, j) in pairs {
        if sets.join(i, j) {
            lines.push(Ratline {
                net: net.to_string(),
                from: nodes[i].pad.clone(),
                to: nodes[j].pad.clone(),
                from_at: nodes[i].centre,
                to_at: nodes[j].centre,
                to_plane: false,
            });
        }
    }
    (lines, piece)
}

/// A track end or a via of a net that runs into nothing of its net: [`Routed::open_ends`](crate::stage::Routed::open_ends).
#[derive(Debug, Clone, PartialEq)]
pub struct OpenEnd {
    /// The track or via, as the index of the list [`Routed::open_ends`](crate::stage::Routed::open_ends) was given.
    pub copper: OpenCopper,
    /// The track's end, or the via's centre, on the sheet.
    pub at: Pt,
    /// The pad of the net nearest to it: where the copper most likely ran before the pad moved.
    pub pad: Option<PadRef>,
}

/// What an [`OpenEnd`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenCopper {
    Track(usize),
    Via(usize),
}

impl crate::stage::Routed {
    /// The ends of `tracks` and the `vias` (indices into [`Routed::tracks`](crate::stage::Routed::tracks) and [`Routed::vias`](crate::stage::Routed::vias), all
    /// of `net`) that run into nothing of the net on the board: no pad, no other track or via, no
    /// pour, plane or zone of the net on their layer. A routes file's record whose pads moved keeps
    /// its copper, and these are where it is open (issue #1328): the copper that ran to a pad that
    /// is no longer there. Copper joins as the ratsnest joins it (the module's header); a pour or a
    /// plane of the net on the layer joins anything (its fill is not computed), a zone what its
    /// outline holds.
    pub fn open_ends(&self, net: &str, tracks: &[usize], vias: &[usize]) -> Vec<OpenEnd> {
        let layers = self.designed().copper_count();
        let Some(board_net) = self.placed.designed.nets.iter().find(|n| n.name == net) else {
            return Vec::new();
        };
        let nodes = nodes_of(&self.placed.designed.parts, board_net);
        let all_tracks: Vec<(usize, &Track)> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.net == net)
            .collect();
        let all_vias: Vec<(usize, &Via)> = self
            .vias
            .iter()
            .enumerate()
            .filter(|(_, v)| v.net == net)
            .collect();
        let poured = |layer: LayerId, at: Pt| {
            self.placed
                .designed
                .pours
                .iter()
                .any(|p| p.net == net && p.layer == layer)
                || self
                    .placed
                    .designed
                    .planes
                    .iter()
                    .any(|p| p.net == net && p.layer == layer)
                || self
                    .zones
                    .iter()
                    .any(|z| z.net == net && z.layers.contains(&layer) && inside(&z.outline, at))
        };
        let nearest = |at: Pt| {
            nodes
                .iter()
                .min_by(|a, b| a.centre.distance(at).total_cmp(&b.centre.distance(at)))
                .map(|n| n.pad.clone())
        };
        let mut out = Vec::new();
        for (k, &i) in tracks.iter().enumerate() {
            let track = &self.tracks[i];
            for end in [track.from, track.to] {
                let reach = track.width / 2.0;
                let joined = nodes
                    .iter()
                    .any(|n| on_pad(n, end, reach, Some(track.layer)))
                    || all_tracks.iter().any(|&(j, other)| {
                        j != i
                            && other.layer == track.layer
                            && (near(end, other.from)
                                || near(end, other.to)
                                || end_on_track(other, end, reach))
                    })
                    || all_vias.iter().any(|&(_, via)| {
                        via.on(track.layer, layers)
                            && (near(via.at, end)
                                || runs_into(via.at.distance(end), reach + via.diameter / 2.0))
                    })
                    || poured(track.layer, end);
                if !joined {
                    out.push(OpenEnd {
                        copper: OpenCopper::Track(k),
                        at: end,
                        pad: nearest(end),
                    });
                }
            }
        }
        for (k, &i) in vias.iter().enumerate() {
            let via = &self.vias[i];
            let reach = via.diameter / 2.0;
            let on_layers = |l: LayerId| via.on(l, layers);
            let joined = nodes.iter().any(|n| {
                let shares = (n.front && on_layers(LayerId::Top))
                    || (n.back && on_layers(LayerId::Bottom))
                    || (n.front && n.back);
                shares && on_pad(n, via.at, reach, None)
            }) || all_tracks.iter().any(|&(_, t)| {
                on_layers(t.layer)
                    && (near(via.at, t.from)
                        || near(via.at, t.to)
                        || runs_into(t.distance_to(via.at), reach + t.width / 2.0))
            }) || all_vias.iter().any(|&(j, other)| {
                j != i && runs_into(other.at.distance(via.at), reach + other.diameter / 2.0)
            }) || [LayerId::Top, LayerId::Bottom]
                .into_iter()
                .chain((1..layers.saturating_sub(1)).map(|n| LayerId::Inner(n as u8)))
                .any(|l| on_layers(l) && poured(l, via.at));
            if !joined {
                out.push(OpenEnd {
                    copper: OpenCopper::Via(k),
                    at: via.at,
                    pad: nearest(via.at),
                });
            }
        }
        // A piece of the copper that reaches one pad or none ran to a pad no longer there, even
        // where each of its ends lies on its own copper (a short track into a pad, beside the
        // track it leaves): it is open at its end farthest from the pad it reaches, named by the
        // nearest pad of the net that none of the copper reaches. A net a pour, a plane or a zone
        // joins is left to the ends above, as the fill may join the piece.
        if !crate::net_is_poured(self, net) && !nodes.is_empty() {
            let ts: Vec<&Track> = tracks.iter().map(|&i| &self.tracks[i]).collect();
            let vs: Vec<&Via> = vias.iter().map(|&i| &self.vias[i]).collect();
            let (n, t) = (nodes.len(), ts.len());
            let mut sets = Sets::new(n + t + vs.len());
            for (a, b) in copper_joins(layers, &nodes, &ts, &vs) {
                sets.join(a, b);
            }
            let roots: Vec<usize> = (0..n + t + vs.len()).map(|i| sets.find(i)).collect();
            let reached: Vec<bool> = (0..n).map(|i| roots[n..].contains(&roots[i])).collect();
            let mut done: Vec<usize> = Vec::new();
            for first in n..n + t + vs.len() {
                let root = roots[first];
                if done.contains(&root) {
                    continue;
                }
                done.push(root);
                let pads: Vec<usize> = (0..n).filter(|&i| roots[i] == root).collect();
                if pads.len() > 1 {
                    continue;
                }
                let ends: Vec<(OpenCopper, Pt)> = (n..n + t + vs.len())
                    .filter(|&i| roots[i] == root)
                    .flat_map(|i| {
                        if i < n + t {
                            let tr = ts[i - n];
                            vec![
                                (OpenCopper::Track(i - n), tr.from),
                                (OpenCopper::Track(i - n), tr.to),
                            ]
                        } else {
                            vec![(OpenCopper::Via(i - n - t), vs[i - n - t].at)]
                        }
                    })
                    .collect();
                if ends
                    .iter()
                    .any(|(c, _)| out.iter().any(|o: &OpenEnd| o.copper == *c))
                {
                    continue;
                }
                let from = pads.first().map(|&i| nodes[i].centre);
                let far = ends.iter().max_by(|a, b| {
                    let d = |p: Pt| from.map_or(0.0, |f| f.distance(p));
                    d(a.1).total_cmp(&d(b.1))
                });
                let Some(&(copper, at)) = far else { continue };
                let pad = nodes
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !reached[*i])
                    .min_by(|a, b| a.1.centre.distance(at).total_cmp(&b.1.centre.distance(at)))
                    .map(|(_, node)| node.pad.clone())
                    .or_else(|| nearest(at));
                out.push(OpenEnd { copper, at, pad });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use netsmith_core::{Design, Net, Part, PinRef};

    use crate::board::{LayerId, Track, Via};
    use crate::geometry::Pt;

    use super::*;

    #[test]
    fn the_led_board_has_one_line_per_two_pad_net() {
        let board = crate::board::tests::led_board();
        let rats = board.ratsnest();
        assert_eq!(rats.len(), 3);
        let nets: Vec<&str> = rats.lines.iter().map(|l| l.net.as_str()).collect();
        assert_eq!(nets, ["GND", "VCC", "net-led.anode"]);
        let direct: f64 = board
            .placed
            .designed
            .nets
            .iter()
            .map(|n| {
                let a = &n.pads[0];
                let b = &n.pads[1];
                let at = |p: &PadRef| {
                    let part = board.designed().part(&p.refdes).unwrap();
                    part.pad_centre(part.footprint.pads_numbered(&p.number).next().unwrap())
                };
                at(a).distance(at(b))
            })
            .sum();
        assert!((rats.total_length() - direct).abs() < 1e-9);
        assert!(rats.total_length() > 0.0);
    }

    #[test]
    fn a_track_whose_pad_moved_is_open_at_that_pad_and_one_on_its_pads_is_not() {
        // Issue #1328: a track from pad to pad of a net, then one part moved.
        let mut board = crate::board::tests::led_board();
        let net = board.placed.designed.nets[0].clone();
        let centre = |board: &crate::stage::Routed, p: &PadRef| {
            let part = board.designed().part(&p.refdes).unwrap();
            part.pad_centre(part.footprint.pads_numbered(&p.number).next().unwrap())
        };
        let (a, b) = (centre(&board, &net.pads[0]), centre(&board, &net.pads[1]));
        board.tracks.clear();
        board.vias.clear();
        board
            .tracks
            .push(Track::straight(&net.name, LayerId::Top, a, b, 0.25));
        assert_eq!(board.open_ends(&net.name, &[0], &[]), []);

        let moved = net.pads[1].clone();
        let part = board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == moved.refdes)
            .unwrap();
        // Across the track, so that the pad does not land on its line.
        let len = a.distance(b);
        part.at = part.at + Pt::new(-(b.y - a.y) / len * 3.0, (b.x - a.x) / len * 3.0);
        let open = board.open_ends(&net.name, &[0], &[]);
        assert_eq!(
            open,
            [OpenEnd {
                copper: OpenCopper::Track(0),
                at: b,
                pad: Some(moved),
            }]
        );

        // A via at the open end joins that end, but the piece of track and via still reaches
        // one pad only: it is open at its far end, the via, by the pad that moved.
        board.vias.push(Via {
            net: net.name.clone(),
            at: b,
            diameter: 0.6,
            drill: 0.3,
            span: None,
        });
        assert_eq!(
            board.open_ends(&net.name, &[0], &[0]),
            [OpenEnd {
                copper: OpenCopper::Via(0),
                at: b,
                pad: Some(net.pads[1].clone()),
            }]
        );
    }

    #[test]
    fn a_net_of_n_pads_needs_n_minus_one_lines_and_they_are_the_shortest() {
        // Four resistors in a row on one net: the tree is the chain of neighbours.
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::rules::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts: (1..=4)
                .map(|i| Part {
                    provides: Vec::new(),
                    declared_kind: netsmith_testkit::std_kind("Resistor")
                        .and_then(netsmith_core::PartKind::from_word),
                    refdes: format!("R{i}"),
                    kind: "Resistor".into(),
                    value: "1k".into(),
                    package: Some("0402".into()),
                    path: String::new(),
                    pins: Vec::new(),
                })
                .collect(),
            nets: vec![Net {
                name: "N".into(),
                pins: (1..=4)
                    .map(|i| PinRef {
                        refdes: format!("R{i}"),
                        pin: "1".into(),
                    })
                    .collect(),
            }],
        };
        let mut board = crate::board::tests::unplaced_board(&design);
        for (i, p) in board.placed.designed.parts.iter_mut().enumerate() {
            p.at = Pt::new(i as f64 * 10.0, 0.0);
            p.rotation = 0.0;
        }
        let rats = board.ratsnest();
        assert_eq!(rats.len(), 3);
        assert!((rats.total_length() - 30.0).abs() < 1e-9);

        // Issue #1113: R2's pad states the current of its branch. It is a leaf, joined by one
        // line to the nearest of the others, and R1 and R3 are joined past it.
        let net = board.placed.designed.nets[0].name.clone();
        board
            .placed
            .designed
            .intent_mut()
            .branch_currents
            .push(netsmith_core::BranchCurrent {
                net,
                path: "r2.a".into(),
                pins: vec![PinRef {
                    refdes: "R2".into(),
                    pin: "1".into(),
                }],
                current: 0.001,
                width: 0.1,
                least_width: 0.01,
                inner_least_width: None,
                vias: 1,
                rms: None,
            });
        let rats = board.ratsnest();
        assert_eq!(rats.len(), 3);
        let at_r2 = |l: &&Ratline| l.from.refdes == "R2" || l.to.refdes == "R2";
        let r2: Vec<&Ratline> = rats.lines.iter().filter(at_r2).collect();
        assert_eq!(r2.len(), 1, "{:?}", rats.lines);
        assert!(board.designed().line_branch(r2[0]).is_some());
        assert!(
            rats.lines
                .iter()
                .any(|l| [&l.from.refdes, &l.to.refdes] == [&"R1".to_string(), &"R3".to_string()]),
            "{:?}",
            rats.lines
        );
        assert!((rats.total_length() - 40.0).abs() < 1e-9);
        let others: Vec<&Ratline> = rats.lines.iter().filter(|l| !at_r2(l)).collect();
        assert!(
            others
                .iter()
                .all(|l| board.designed().line_branch(l).is_none())
        );
    }

    #[test]
    fn pads_that_share_a_number_are_each_a_node() {
        // The regulator's tab and pin 2 are both pad "2". KiCad leaves them unjoined, so a
        // net of that pad number and one resistor needs two lines: the resistor to the
        // nearer of the two, and that one to the other.
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::rules::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts: vec![
                Part {
                    provides: Vec::new(),
                    declared_kind: netsmith_testkit::std_kind("LinearRegulator")
                        .and_then(netsmith_core::PartKind::from_word),
                    refdes: "U1".into(),
                    kind: "LinearRegulator".into(),
                    value: "LDO".into(),
                    package: Some("SOT-223".into()),
                    path: String::new(),
                    pins: Vec::new(),
                },
                Part {
                    provides: Vec::new(),
                    declared_kind: netsmith_testkit::std_kind("Resistor")
                        .and_then(netsmith_core::PartKind::from_word),
                    refdes: "R1".into(),
                    kind: "Resistor".into(),
                    value: "1k".into(),
                    package: Some("0402".into()),
                    path: String::new(),
                    pins: Vec::new(),
                },
            ],
            nets: vec![Net {
                name: "N".into(),
                pins: vec![
                    PinRef {
                        refdes: "U1".into(),
                        pin: "2".into(),
                    },
                    PinRef {
                        refdes: "R1".into(),
                        pin: "1".into(),
                    },
                ],
            }],
        };
        let mut board = crate::board::tests::unplaced_board(&design);
        board.placed.designed.parts[0].at = Pt::new(0.0, 0.0);
        board.placed.designed.parts[1].at = Pt::new(10.0, 0.0);
        board.placed.designed.parts[0].rotation = 0.0;
        board.placed.designed.parts[1].rotation = 0.0;
        let rats = board.ratsnest();
        assert_eq!(rats.len(), 2);
        // The pad and the tab are 6.3 mm apart, and the tab is the nearer to R1.
        let expected = 6.3 + (10.0 - 0.51 - 3.15);
        assert!((rats.total_length() - expected).abs() < 1e-9);
    }

    #[test]
    fn copper_that_joins_two_pads_removes_their_line() {
        let mut board = crate::board::tests::led_board();
        assert_eq!(board.ratsnest().len(), 3);
        let ends = |board: &crate::stage::Routed, refdes: &str, pad: &str| {
            let part = board.designed().part(refdes).unwrap();
            part.pad_centre(part.footprint.pads_numbered(pad).next().unwrap())
        };
        // R1.1 to J1.1, on the front: the VCC net is done, the others are not.
        board.tracks.push(Track {
            net: "VCC".into(),
            layer: LayerId::Top,
            from: ends(&board, "R1", "1"),
            to: ends(&board, "J1", "1"),
            width: 0.2,
            mid: None,
        });
        let rats = board.ratsnest();
        assert_eq!(rats.len(), 2);
        assert!(rats.lines.iter().all(|l| l.net != "VCC"));
        // The same copper on the back misses the surface mount pad.
        board.tracks[0].layer = LayerId::Bottom;
        assert_eq!(board.ratsnest().len(), 3);
    }

    #[test]
    fn a_via_joins_copper_on_both_layers() {
        let mut board = crate::board::tests::led_board();
        let part = board.designed().part("J1").unwrap();
        let j1_1 = part.pad_centre(part.footprint.pads_numbered("1").next().unwrap());
        let part = board.designed().part("R1").unwrap();
        let r1_1 = part.pad_centre(part.footprint.pads_numbered("1").next().unwrap());
        let via_at = Pt::new(j1_1.x + 4.0, j1_1.y);
        let track = |layer, from, to| Track {
            net: "VCC".into(),
            layer,
            from,
            to,
            width: 0.2,
            mid: None,
        };
        // Back copper from the header's through-hole pad to a via, then front copper on to
        // the resistor.
        board.tracks.push(track(LayerId::Bottom, j1_1, via_at));
        board.tracks.push(track(LayerId::Top, via_at, r1_1));
        assert_eq!(board.ratsnest().len(), 3, "no via yet, so no join");
        board.vias.push(Via {
            net: "VCC".into(),
            at: via_at,
            diameter: 0.6,
            drill: 0.3,
            span: None,
        });
        assert_eq!(board.ratsnest().len(), 2);
    }

    fn pad_at(board: &crate::stage::Routed, refdes: &str, pad: &str) -> Pt {
        let part = board.designed().part(refdes).unwrap();
        part.pad_centre(part.footprint.pads_numbered(pad).next().unwrap())
    }

    #[test]
    fn a_plane_joins_its_nets_through_hole_pads_and_leaves_each_surface_mount_pad_a_line() {
        // GND is D1.1 (surface mount) and J1.2 (through hole); 3V3 is J1.1 and R1.1.
        let board = crate::board::tests::four_layer_board();
        let rats = board.ratsnest();
        let summary: Vec<(&str, String, bool)> = rats
            .lines
            .iter()
            .map(|l| (l.net.as_str(), l.from.to_string(), l.to_plane))
            .collect();
        assert_eq!(
            summary,
            [
                ("GND", "D1.1".into(), true),
                ("3V3", "R1.1".into(), true),
                ("net-led.anode", "D1.2".into(), false),
            ]
        );
        let plane_line = &rats.lines[0];
        assert_eq!(plane_line.from, plane_line.to);
        assert_eq!(plane_line.length(), 0.0);
        // The same nets on two layers want a line between pads.
        assert_eq!((crate::board::tests::led_board()).ratsnest().len(), 3);
    }

    #[test]
    fn a_via_beside_the_pad_with_a_track_to_it_joins_the_pad_to_the_plane() {
        let mut board = crate::board::tests::four_layer_board();
        let d1 = pad_at(&board, "D1", "1");
        let via_at = Pt::new(d1.x, d1.y + 1.5);
        let via = |net: &str, at| Via {
            net: net.into(),
            at,
            diameter: 0.45,
            drill: 0.15,
            span: None,
        };
        // A via of the net alone is on the plane but not on the pad.
        board.vias.push(via("GND", via_at));
        assert_eq!(board.ratsnest().len(), 3);
        board.tracks.push(Track {
            net: "GND".into(),
            layer: LayerId::Top,
            from: d1,
            to: via_at,
            width: 0.09,
            mid: None,
        });
        let rats = board.ratsnest();
        assert_eq!(rats.len(), 2);
        assert!(rats.lines.iter().all(|l| l.net != "GND"));
        // A via of another net does not reach this plane.
        board.tracks.clear();
        board.vias[0].net = "net-led.anode".into();
        assert_eq!(board.ratsnest().len(), 3);
    }

    /// A pad of R1's pad 1 (the VCC net) that stands in the pad: a plated hole drawn over the
    /// surface mount pad's copper, as a QFN's exposed pad has its vias.
    fn board_with_a_via_pad_in_r1_1() -> crate::stage::Routed {
        use crate::footprint::{Drill, Pad, PadKind, PadShape};
        let mut board = crate::board::tests::led_board();
        let part = board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == "R1")
            .unwrap();
        let pad = part.footprint.pads_numbered("1").next().unwrap().clone();
        part.footprint.pads.push(Pad {
            kind: PadKind::ThruHole,
            shape: PadShape::Circle,
            width: pad.height.min(pad.width) * 0.5,
            height: pad.height.min(pad.width) * 0.5,
            drill: Some(Drill::round(0.1)),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            corner_ratio: 0.0,
            ..pad
        });
        board
    }

    #[test]
    fn pads_of_one_net_whose_copper_overlaps_are_already_joined() {
        // The via pad lies on the surface mount pad's copper, on the front, and KiCad and the
        // design rules check count them as one piece (`drc::connect`): the router draws no
        // track between them, only the one line that the net needs.
        let board = board_with_a_via_pad_in_r1_1();
        let vcc: Vec<String> = board
            .ratsnest()
            .lines
            .iter()
            .filter(|l| l.net == "VCC")
            .map(|l| l.to_string())
            .collect();
        assert_eq!(vcc.len(), 1, "{vcc:?}");
    }

    #[test]
    fn pads_of_one_net_that_do_not_touch_still_need_a_line() {
        // The same pad moved clear of the surface mount pad: two pieces, so two lines.
        let mut board = board_with_a_via_pad_in_r1_1();
        let part = board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == "R1")
            .unwrap();
        part.footprint.pads.last_mut().unwrap().at.y += 3.0;
        let vcc = board
            .ratsnest()
            .lines
            .iter()
            .filter(|l| l.net == "VCC")
            .count();
        assert_eq!(vcc, 2);
    }

    #[test]
    fn a_line_says_what_it_joins() {
        let board = crate::board::tests::four_layer_board();
        let lines: Vec<String> = board
            .ratsnest()
            .lines
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            lines,
            [
                "net GND: D1.1 to the plane",
                "net 3V3: R1.1 to the plane",
                "net net-led.anode: D1.2 to R1.2"
            ]
        );
    }

    #[test]
    fn a_via_on_the_pad_joins_it_to_the_plane() {
        let mut board = crate::board::tests::four_layer_board();
        let r1 = pad_at(&board, "R1", "1");
        board.vias.push(Via {
            net: "3V3".into(),
            at: r1,
            diameter: 0.45,
            drill: 0.15,
            span: None,
        });
        assert!(board.ratsnest().lines.iter().all(|l| l.net != "3V3"));
    }

    #[test]
    fn a_net_of_one_pad_has_no_lines() {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::rules::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts: vec![Part {
                provides: Vec::new(),
                declared_kind: netsmith_testkit::std_kind("Resistor")
                    .and_then(netsmith_core::PartKind::from_word),
                refdes: "R1".into(),
                kind: "Resistor".into(),
                value: "1k".into(),
                package: Some("0402".into()),
                path: String::new(),
                pins: Vec::new(),
            }],
            nets: vec![Net {
                name: "N".into(),
                pins: vec![PinRef {
                    refdes: "R1".into(),
                    pin: "1".into(),
                }],
            }],
        };
        let board = crate::board::tests::unplaced_board(&design);
        assert!(board.ratsnest().is_empty());
    }

    #[test]
    fn the_ratsnest_is_the_same_every_time() {
        let board = crate::board::tests::led_board();
        assert_eq!(board.ratsnest(), board.ratsnest());
    }

    /// The two pads' centres of the LED board's net `net`.
    fn pad_centres(board: &crate::stage::Routed, net: &str) -> (Pt, Pt) {
        let n = board
            .placed
            .designed
            .nets
            .iter()
            .find(|n| n.name == net)
            .unwrap();
        let nodes = nodes_of(&board.placed.designed.parts, n);
        (nodes[0].centre, nodes[1].centre)
    }

    #[test]
    fn a_track_that_ends_on_the_middle_of_another_joins_it() {
        let mut board = crate::board::tests::led_board();
        let (a, b) = pad_centres(&board, "VCC");
        // From the first pad to a point beyond the second, off it, and from the second pad to
        // the middle of that track.
        let off = Pt::new(b.x, b.y + 3.0);
        board
            .tracks
            .push(Track::straight("VCC", LayerId::Top, a, off, 0.2));
        let middle = Pt::new((a.x + off.x) / 2.0, (a.y + off.y) / 2.0);
        board
            .tracks
            .push(Track::straight("VCC", LayerId::Top, b, middle, 0.2));
        assert!(board.ratsnest().lines.iter().all(|l| l.net != "VCC"));
        // On the other layer it does not.
        board.tracks[1].layer = LayerId::Bottom;
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "VCC"));
    }

    #[test]
    fn a_tee_of_two_widths_joins_while_the_round_end_runs_into_the_other_and_an_arcs_edge_counts() {
        // Issue #1542: KiCad 9 joins the end of one track to another's middle when it lies
        // nearer to the other's centre line than the two half widths together, whichever is
        // the wider; a straight track's edge does not count, an arc's does.
        let board = crate::board::tests::led_board();
        let (a, b) = pad_centres(&board, "VCC");
        let off = Pt::new(b.x, b.y + 3.0);
        let middle = Pt::new((a.x + off.x) / 2.0, (a.y + off.y) / 2.0);
        let len = a.distance(off);
        // The normal of the run, towards `b`.
        let mut n = Pt::new(-(off.y - a.y) / len, (off.x - a.x) / len);
        if (b.x - middle.x) * n.x + (b.y - middle.y) * n.y < 0.0 {
            n = Pt::new(-n.x, -n.y);
        }
        let open = |run: Track, at: Pt, towards: Pt, d: f64, end_w: f64| {
            let mut board = board.clone();
            board.tracks.push(run);
            let end = Pt::new(at.x + towards.x * d, at.y + towards.y * d);
            board
                .tracks
                .push(Track::straight("VCC", LayerId::Top, b, end, end_w));
            board.ratsnest().lines.iter().any(|l| l.net == "VCC")
        };
        for (run_w, end_w) in [(0.5, 0.2), (0.2, 0.5)] {
            let run = Track::straight("VCC", LayerId::Top, a, off, run_w);
            let reach: f64 = (run_w + end_w) / 2.0;
            for d in [0.0, run_w / 2.0, reach - 0.0005] {
                assert!(
                    !open(run.clone(), middle, n, d, end_w),
                    "{run_w}/{end_w} at {d}"
                );
            }
            // The board file holds places to a tenth of a micrometre, which the ratsnest joins
            // routed copper by (the connectivity model, as KiCad reads the file): an end
            // exactly at the reach is on either side of it by the rounding, so the touch is
            // tried just past it.
            for d in [reach + 0.0002, reach + 0.005] {
                assert!(
                    open(run.clone(), middle, n, d, end_w),
                    "{run_w}/{end_w} at {d}"
                );
            }
            // An arc that bows away from `b`: an end that only touches its edge is joined.
            let bow = Pt::new(middle.x - n.x * 0.5, middle.y - n.y * 0.5);
            let arc = Track {
                mid: Some(bow),
                ..Track::straight("VCC", LayerId::Top, a, off, run_w)
            };
            let geom = arc.arc().unwrap();
            let centre = Pt::new(geom.centre.x, geom.centre.y);
            assert!(
                b.distance(centre) < geom.radius,
                "`b` lies inside the arc's circle"
            );
            let inward = Pt::new(
                (centre.x - bow.x) / geom.radius,
                (centre.y - bow.y) / geom.radius,
            );
            assert!(
                !open(arc.clone(), bow, inward, reach, end_w),
                "{run_w}/{end_w} arc"
            );
            assert!(
                open(arc, bow, inward, reach + 0.0005, end_w),
                "{run_w}/{end_w} arc"
            );
        }
    }

    #[test]
    fn a_track_whose_end_is_on_a_pads_edge_joins_it_and_one_whose_copper_only_touches_does_not() {
        // Issue #1334: KiCad joins a track's end to a pad nearer than half the track's width.
        let board = crate::board::tests::led_board();
        let (a, b) = pad_centres(&board, "VCC");
        let n = board
            .placed
            .designed
            .nets
            .iter()
            .find(|n| n.name == "VCC")
            .unwrap();
        let far = nodes_of(&board.placed.designed.parts, n)
            .into_iter()
            .find(|node| node.centre == b)
            .unwrap()
            .bounds;
        // The end of a track from `a`, `beyond` past the edge of `b`'s pad that faces `a`.
        let end = |beyond: f64| {
            if a.x < b.x {
                Pt::new(far.min.x - beyond, b.y)
            } else {
                Pt::new(far.max.x + beyond, b.y)
            }
        };
        let width = 0.2;
        let open = |beyond: f64| {
            let mut board = board.clone();
            board
                .tracks
                .push(Track::straight("VCC", LayerId::Top, a, end(beyond), width));
            board.ratsnest().lines.iter().any(|l| l.net == "VCC")
        };
        assert!(!open(-0.3), "an end inside the pad");
        assert!(!open(0.0), "an end on the pad's edge");
        assert!(!open(width / 4.0), "a round end that runs into the pad");
        // KiCad does not join copper that only touches, nor copper that misses.
        assert!(open(width / 2.0), "a round end that only touches the edge");
        assert!(
            open(width / 2.0 + 0.005),
            "a round end 5 um short of the edge"
        );
    }

    #[test]
    fn a_track_that_runs_over_a_pad_of_its_net_joins_it() {
        let mut board = crate::board::tests::led_board();
        let (a, b) = pad_centres(&board, "VCC");
        // From beyond the first pad, through it, to the second: KiCad counts the pad joined,
        // as a hand-routed board has it.
        let before = Pt::new(a.x - (b.x - a.x), a.y - (b.y - a.y));
        board
            .tracks
            .push(Track::straight("VCC", LayerId::Top, before, b, 0.2));
        assert!(board.ratsnest().lines.iter().all(|l| l.net != "VCC"));
        // On the other layer it does not.
        board.tracks[0].layer = LayerId::Bottom;
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "VCC"));
    }

    #[test]
    fn a_pour_joins_the_pads_its_fill_reaches_and_a_locked_nets_pour_its_pads_on_its_layer() {
        let mut board = crate::board::tests::led_board();
        board.placed.designed.pours.push(BoardPour {
            layer: LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        // Not locked: its fill joins the pads it reaches (issue #1770), and the router starts
        // from the same list.
        assert!(board.ratsnest().lines.iter().all(|l| l.net != "GND"));
        assert_eq!(board.router_ratsnest(), board.ratsnest());
        assert!(
            board
                .ratsnest_without_pour_fills()
                .lines
                .iter()
                .any(|l| l.net == "GND")
        );
        // On the back its fill reaches the connector's through-hole pad, not the LED's surface
        // pad.
        board.placed.designed.pours[0].layer = LayerId::Bottom;
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "GND"));
        board.placed.designed.pours[0].layer = LayerId::Top;
        board.fixed.locked.insert("GND".into());
        assert!(board.ratsnest().lines.iter().all(|l| l.net != "GND"));
        // A pour on the back does not reach the pads on the front.
        board.placed.designed.pours[0].layer = LayerId::Bottom;
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "GND"));
    }

    #[test]
    fn a_pad_the_pours_fill_starves_keeps_its_line() {
        let mut board = crate::board::tests::led_board();
        board.placed.designed.pours.push(BoardPour {
            layer: LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        let mut pours = crate::copper::net_pour_fills(&board, &["GND"]).unwrap();
        assert!(!pours.fills.is_empty());
        assert_eq!(pours.starved, Vec::new());
        let gnd = |pours: &crate::copper::PourFills| {
            Ratsnest::with_fills(&board, Vec::new(), pours, true)
                .0
                .lines
                .into_iter()
                .filter(|l| l.net == "GND")
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(gnd(&pours), Vec::<String>::new());
        // Were the fill to join the LED's pad by one spoke (KiCad's `starved_thermal`), the pad
        // would keep its line: the router routes it a join of its own.
        let led = board.designed().part("D1").unwrap();
        let pad = led.footprint.pads_numbered("1").next().unwrap();
        let at = led.pad_centre(pad);
        pours
            .starved
            .push(("F.Cu".into(), "D1".into(), "1".into(), at));
        assert_eq!(gnd(&pours), ["net GND: D1.1 to J1.2"]);
    }

    fn whole_board_zone(
        board: &crate::stage::Routed,
        net: &str,
        layer: LayerId,
    ) -> crate::board::BoardZone {
        let r = board.placed.designed.outline.expanded(-0.3);
        crate::board::BoardZone {
            patch: false,
            net: net.into(),
            layers: vec![layer],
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
        }
    }

    #[test]
    fn a_zone_joins_the_pads_its_fill_reaches_on_its_layer_locked_or_not() {
        let mut board = crate::board::tests::led_board();
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "GND"));
        board
            .zones
            .push(whole_board_zone(&board, "GND", LayerId::Top));
        let lines = board.ratsnest().lines;
        assert!(lines.iter().all(|l| l.net != "GND"), "{lines:?}");
        assert!(lines.iter().any(|l| l.net == "VCC"));
        // On the back it reaches the connector's through-hole pad, not the LED's surface pad.
        board.zones[0].layers = vec![LayerId::Bottom];
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "GND"));
        // A zone that does not join pads keeps its clearance from them.
        board.zones[0].layers = vec![LayerId::Top];
        board.zones[0].pads = crate::board::ZonePads::None;
        assert!(board.ratsnest().lines.iter().any(|l| l.net == "GND"));
    }

    #[test]
    fn a_zoned_layer_takes_no_join_from_the_designs_pour() {
        let mut board = crate::board::tests::led_board();
        board.placed.designed.pours.push(BoardPour {
            layer: LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        board.fixed.locked.insert("GND".into());
        assert!(board.ratsnest().lines.iter().all(|l| l.net != "GND"));
        // A VCC zone of the whole front has all of it: the GND pour, drawn under it, has no
        // copper, and GND is left.
        board
            .zones
            .push(whole_board_zone(&board, "VCC", LayerId::Top));
        let lines = board.ratsnest().lines;
        assert!(lines.iter().any(|l| l.net == "GND"), "{lines:?}");
        assert!(lines.iter().all(|l| l.net != "VCC"), "{lines:?}");
    }

    #[test]
    fn a_zone_of_another_net_leaves_the_pour_to_join_its_net_round_it() {
        // Issue #1314: a small VCC zone in a corner of the front, away from every pad, leaves
        // the GND pour round it, and its fill joins GND's pads as it did with no zone.
        let mut board = crate::board::tests::led_board();
        board.placed.designed.pours.push(BoardPour {
            layer: LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        let o = board.placed.designed.outline;
        let corner = |x: f64, y: f64| o.min + Pt::new(x, y);
        let mut zone = whole_board_zone(&board, "VCC", LayerId::Top);
        zone.outline = vec![
            corner(0.5, 0.5),
            corner(2.0, 0.5),
            corner(2.0, 2.0),
            corner(0.5, 2.0),
        ];
        board.zones.push(zone);
        let fills = board.zone_fills().unwrap();
        let gnd: f64 = fills
            .iter()
            .filter(|f| f.net == "GND" && f.layer == "F.Cu")
            .flat_map(|f| f.areas.iter())
            .map(Area::size)
            .sum();
        assert!(
            gnd > 0.5 * o.width() * o.height(),
            "the GND pour: {gnd} mm²"
        );
        let lines = board.ratsnest().lines;
        assert!(lines.iter().all(|l| l.net != "GND"), "{lines:?}");
        // A GND zone there instead restates the pour: only the corner is GND's, and GND is left.
        board.zones[0].net = "GND".into();
        assert!(board.replaced(LayerId::Top, "GND"));
        let lines = board.ratsnest().lines;
        assert!(lines.iter().any(|l| l.net == "GND"), "{lines:?}");
    }

    /// The two GND pads of the LED board: its surface pad, then the connector's through-hole
    /// pad.
    fn gnd_pads(board: &crate::stage::Routed) -> (Node, Node) {
        let net = board
            .placed
            .designed
            .nets
            .iter()
            .find(|n| n.name == "GND")
            .unwrap();
        let mut nodes = nodes_of(&board.placed.designed.parts, net);
        assert_eq!(nodes.len(), 2);
        nodes.sort_by_key(|n| n.front && n.back);
        let th = nodes.pop().unwrap();
        let smd = nodes.pop().unwrap();
        assert!(!(smd.front && smd.back) && th.front && th.back);
        (smd, th)
    }

    #[test]
    fn a_pad_under_a_wider_track_of_its_net_is_joined() {
        // Issue #1769: a GND track wider than the LED's pad runs under and past it, its centre
        // line beside the pad's box, and on to the connector's pad. The design rules check
        // joins the pad, and so does the ratsnest.
        let mut board = crate::board::tests::led_board();
        board.tracks.clear();
        board.vias.clear();
        let (smd, th) = gnd_pads(&board);
        let b = smd.bounds;
        let half = b.height() + 0.2;
        let y = b.max.y + 0.1;
        let (x0, x1) = (b.min.x - half - 1.0, b.max.x + half + 1.0);
        let (a, z) = (Pt::new(x0, y), Pt::new(x1, y));
        board
            .tracks
            .push(Track::straight("GND", LayerId::Top, a, z, 2.0 * half));
        // On to the connector's pad from the end nearer to it, clear of the LED's pad.
        let near = if a.distance(th.centre) < z.distance(th.centre) {
            a
        } else {
            z
        };
        board
            .tracks
            .push(Track::straight("GND", LayerId::Top, near, th.centre, 0.25));
        let lines = board.ratsnest().lines;
        assert!(lines.iter().all(|l| l.net != "GND"), "{lines:?}");
    }

    #[test]
    fn a_zone_whose_fill_runs_into_a_pad_joins_it_though_it_misses_the_centre() {
        // Issue #1768: a GND zone over the connector's pad that runs onto the LED's GND pad
        // but stops short of its centre joins the two, as KiCad and the design rules check
        // join them.
        let mut board = crate::board::tests::led_board();
        board.tracks.clear();
        board.vias.clear();
        let (smd, th) = gnd_pads(&board);
        let d = smd.centre - th.centre;
        let len = (d.x * d.x + d.y * d.y).sqrt();
        let (u, n) = (
            Pt::new(d.x / len, d.y / len),
            Pt::new(-d.y / len, d.x / len),
        );
        let at = |p: Pt, a: f64, b: f64| p + Pt::new(u.x * a + n.x * b, u.y * a + n.y * b);
        let w = smd.bounds.width().max(smd.bounds.height()) / 2.0 + 0.3;
        let w = w.max(th.bounds.width().max(th.bounds.height()) / 2.0 + 0.5);
        let mut zone = whole_board_zone(&board, "GND", LayerId::Top);
        zone.pads = crate::board::ZonePads::Solid;
        zone.outline = vec![
            at(th.centre, -2.0, -w),
            at(smd.centre, -0.1, -w),
            at(smd.centre, -0.1, w),
            at(th.centre, -2.0, w),
        ];
        board.zones.push(zone);
        let lines = board.ratsnest().lines;
        assert!(lines.iter().all(|l| l.net != "GND"), "{lines:?}");
    }
}
