//! Connectivity: which copper of a board is joined to which, as one model that the design rules
//! check, `fab`'s list of open connections, `routes show` and the measures of current read
//! (the physical-model audit, `docs/research/physical-model-audit.md`, section 5.2).
//!
//! **Nodes.** Each pad, via, track, teardrop and drawing on a copper layer of the [`Artwork`]
//! (its exact shapes, as the design rules check draws them), and each piece of a zone's fill on
//! each layer.
//!
//! **One join rule.** Two nodes of one net are joined when they share a layer and their copper
//! runs into each other by more than [`JOIN`], as KiCad's connectivity joins them (issue #1334):
//! copper that only touches is not joined. Boxes only find the candidates. An arc track is the
//! exception KiCad makes (issue #1542): a track's end whose round end only touches an arc's
//! copper is joined to it.
//!
//! **Pours join through their fill.** A zone joins what its fill reaches, not what its outline
//! holds: the fill the board file holds, else the fill [`crate::fill`] works out, the one the
//! Gerbers hold. A pad whose spokes do not reach the fill is not joined by it, as in KiCad. A pad
//! joins a fill only where the pad's and the zone's connection allow it (`none` joins nothing).
//! Where a fill cannot be worked out (the board's outline is not closed, or zones of one layer
//! overlap with one priority), the zone's outline stands in for it, and the answer says so
//! ([`Connectivity::unmeasured`]): never silent.
//!
//! **Answers.** The pieces of each net ([`Connectivity::pieces`]); whether a pad reaches a pour
//! by its fill or by other copper ([`Connectivity::pad_reaches_pour`]); the dangling copper
//! ([`Connectivity::dangling`]); and the copper of a net as a nodal network for current
//! ([`Connectivity::network`]).

use crate::artwork::{Artwork, Connect, TrackShape};
use crate::drc::model::{Copper, Kind, Model};
use crate::drc::shape::{ARC_TOUCH, JOIN, Shape, gap, joined, near_pairs};
use crate::fill::Judged;
use crate::geom::{ARC_ERROR, Arc, Bounds, Pt};
use crate::leg::{LegPad, leg_length};
use crate::polygons::Area;

/// The fills of one copper layer, by its name, as [`crate::fill::judge_board`] judges them, or
/// why the layer cannot be filled.
pub(crate) type LayerFill = (String, Result<Vec<Judged>, String>);

/// What a node of the [`Connectivity`] is, by its index in the [`Artwork`]'s lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Pad(usize),
    Via(usize),
    Track(usize),
    /// A teardrop: an index into the artwork's zones.
    Teardrop(usize),
    /// A drawing on a copper layer, of no net: it joins nothing.
    Graphic(usize),
    /// A piece of a zone's fill on one layer: the zone (an index into the artwork's zones, or
    /// `None` for a fill the caller gave by net), and the layer (an index into the artwork's
    /// copper layers).
    Fill {
        zone: Option<usize>,
        layer: usize,
    },
}

/// One node: a piece of copper on some layers.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub net: Option<String>,
    /// Indices into the artwork's copper layers.
    pub layers: Vec<usize>,
    pub bounds: Bounds,
    /// A track's two ends; a pad's or via's centre; a fill piece's first corner.
    pub anchors: Vec<Pt>,
    /// A track's length and width, in mm; zero for anything else.
    pub length: f64,
    pub width: f64,
}

/// A zone whose copper on a layer is not its fill: why, and what stands in for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Unmeasured {
    pub zone: usize,
    pub layer: String,
    /// Why the fill is not known; the zone's outline stands in for it.
    pub why: String,
}

impl std::fmt::Display for Unmeasured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "zone {} on {}: fill not measured ({}); its outline stands in for it",
            self.zone, self.layer, self.why
        )
    }
}

/// Whether a pad reaches a pour of its net.
#[derive(Debug, Clone, PartialEq)]
pub enum PourReach {
    /// Its copper, or copper it is joined to, runs into a fill of its net.
    Joined,
    /// No fill of its net is joined to it.
    Apart,
    /// It reaches only zones whose fill is not measured ([`Unmeasured`]): their outlines say it
    /// is joined, the fill may not.
    NotMeasured(String),
}

/// What dangles: a track's end that runs into nothing of its net, or a via (with the vias its
/// copper touches) joined to copper of its net on fewer than two layers.
#[derive(Debug, Clone, PartialEq)]
pub enum Dangle {
    TrackEnd {
        node: usize,
        end: Pt,
    },
    Via {
        node: usize,
        /// How many other vias its copper touches, which change layer with it.
        cluster: usize,
        /// On how many layers the cluster is joined to copper of its net that is no via of it.
        layers: usize,
    },
}

/// One link of a node to another it is joined to.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Link {
    to: usize,
    /// Of a track, which of its two ends the other runs into (neither: they cross, or the
    /// other's end is on the track's middle).
    at: [bool; 2],
}

/// The copper of one net as a nodal network (issue #1767), the one model of a net's current
/// that the design rules check (`track_current`, `via_current`), `board resistance` and the
/// track drop read.
///
/// **Places.** A pad, a teardrop and a piece of fill is one place, of no resistance; a via is a
/// place on each copper layer it has; a track has a place at each end and at each point of its
/// middle where other copper joins it (an end of another track on it, a via or a pad it passes
/// through, a track that crosses it), so a branch leaves a trunk where it is drawn. Copper that
/// joins is one place.
///
/// **Conductors.** Each piece of a track between two of its places, its length measured to the
/// centres of the pads its ends are in (issue #1670, [`crate::leg_length`]), and each via's
/// barrel between two of its layers next to each other ([`ConductorKind`]).
///
/// **Joints.** A fill is one place of no resistance, though its resistance is not none: an
/// area's resistance is not measured, and [`Network::unmeasured`] says so of each. So that a
/// loop is known to pass through a fill only where it does, each end of a conductor also has its
/// joint: the copper it is joined to with the fills taken out. Two conductors that end at one
/// via in a fill share a joint; two that end at two vias in it do not, and the fill joins them.
#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    /// How many places the network has.
    pub places: usize,
    pub conductors: Vec<Conductor>,
    /// The place of each pad, teardrop and fill node of the net, by its node index.
    pub place_of: Vec<(usize, usize)>,
    /// The place of each via node of the net on each of its layers: the node, the layer (an
    /// index into the artwork's copper layers) and the place.
    pub via_places: Vec<(usize, usize, usize)>,
    /// What is taken as no resistance though it has some: each fill, as `not measured: zone`.
    pub unmeasured: Vec<String>,
    /// The place of each fill node of the net, by its node index: where a loop's share of the
    /// current is not measured ([`crate::current`]).
    pub fill_places: Vec<(usize, usize)>,
    /// The joint of each pad, teardrop and fill node, by its node index, as [`Conductor::joints`]
    /// numbers them.
    pub joint_of: Vec<(usize, usize)>,
}

/// A conductor of a [`Network`]: between two places, with what it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conductor {
    /// The track's or the via's node.
    pub node: usize,
    pub from: usize,
    pub to: usize,
    /// The joint of each end, `from` then `to`: the copper it is joined to, the fills apart
    /// ([`Network`]'s header).
    pub joints: [usize; 2],
    pub kind: ConductorKind,
}

/// What a [`Conductor`] is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConductorKind {
    /// A track, or the piece of one between two of its places: its length (to the centres of
    /// the pads its ends are in) and its drawn width, in mm, its layer (an index into the
    /// artwork's copper layers) and its ends, `from` then `to`.
    Track {
        length: f64,
        width: f64,
        layer: usize,
        ends: [Pt; 2],
    },
    /// The barrel of a via (an index into the artwork's vias) between two of its copper layers
    /// next to each other, `top` above `bottom`: `from` is its place on `top`.
    Barrel {
        via: usize,
        top: usize,
        bottom: usize,
    },
}

/// The resistivity of annealed copper at 20 °C, in ohm millimetres (1.72e-8 ohm metres: the
/// International Annealed Copper Standard, 100 % IACS): what [`Network::resistances`] measures
/// copper at, and the track drop and `board resistance` with it.
pub const COPPER_RESISTIVITY: f64 = 1.72e-5;

/// The thickness of a board's copper, in mm, as [`Network::resistances`] reads it: of its outer
/// layers, of its inner layers, and of the plating of its holes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CopperThickness {
    pub outer: f64,
    pub inner: f64,
    pub plating: f64,
}

/// The area of copper of a via's barrel with a finished hole of `drill` mm plated `plating` mm
/// thick, in mm².
pub fn barrel_area(drill: f64, plating: f64) -> f64 {
    let r = drill / 2.0;
    std::f64::consts::PI * ((r + plating).powi(2) - r * r)
}

impl Conductor {
    /// The conductor's resistance in ohms, its copper `copper` thick: a track's
    /// `rho * length / (width * thickness)`, in the outer copper on an outer layer and the inner
    /// on an inner one; a barrel's `rho * height / (pi * ((r + t)^2 - r^2))` for its finished
    /// hole of radius `r` plated `t` thick, the height between its two layers by `heights`
    /// ([`Artwork::copper_heights`]). Copper of no size is of no resistance.
    pub fn ohms(&self, art: &Artwork, heights: &[f64], copper: &CopperThickness) -> f64 {
        let ratio = |num: f64, den: f64| {
            if den > 0.0 && num.is_finite() {
                COPPER_RESISTIVITY * num / den
            } else {
                0.0
            }
        };
        match self.kind {
            ConductorKind::Track {
                length,
                width,
                layer,
                ..
            } => {
                let outer = layer == 0 || layer + 1 >= art.copper.len();
                let t = if outer { copper.outer } else { copper.inner };
                ratio(length, width * t)
            }
            ConductorKind::Barrel { via, top, bottom } => {
                let z = |l: usize| heights.get(l).copied().unwrap_or(0.0);
                let drill = art.vias.get(via).map_or(0.0, |v| v.drill);
                ratio(
                    (z(bottom) - z(top)).abs(),
                    barrel_area(drill, copper.plating),
                )
            }
        }
    }
}

impl Network {
    /// The resistance of each conductor, by its index ([`Conductor::ohms`]).
    pub fn resistances(&self, art: &Artwork, copper: &CopperThickness) -> Vec<f64> {
        let heights = art.copper_heights();
        self.conductors
            .iter()
            .map(|c| c.ohms(art, &heights, copper))
            .collect()
    }

    /// The place of the node `node` (a pad, teardrop or fill), if it is of the net.
    pub fn place(&self, node: usize) -> Option<usize> {
        self.place_of
            .iter()
            .find(|(n, _)| *n == node)
            .map(|&(_, p)| p)
    }
}

/// A fill piece, ready to be measured against: its area, the polygon of its outer ring, and
/// its holes with their boxes.
#[derive(Debug, Clone)]
pub(crate) struct FillPiece {
    pub zone: Option<usize>,
    pub layer: usize,
    pub net: Option<String>,
    pub area: Area,
    /// Whether the zone joins the pads of its net (`connect_pads` is not `no`).
    pub joins_pads: bool,
}

struct Prepared {
    outer: Shape,
    holes: Vec<(Bounds, Vec<Pt>, Shape)>,
}

impl Prepared {
    fn of(area: &Area) -> Option<Prepared> {
        if area.outer.len() < 3 {
            return None;
        }
        Some(Prepared {
            outer: Shape::polygon(area.outer.clone(), 0.0),
            holes: area
                .holes
                .iter()
                .filter(|h| h.len() >= 3)
                .filter_map(|h| {
                    Some((
                        Bounds::of(h.iter().copied())?,
                        h.clone(),
                        Shape::ring(h.clone(), 0.0),
                    ))
                })
                .collect(),
        })
    }

    /// Whether the copper of `s` runs into the area (its outer ring less its holes) by more
    /// than [`JOIN`]: it runs into the outer ring, and does not lie in a hole short of
    /// crossing its edge.
    fn joins(&self, s: &Shape) -> bool {
        if !self.outer.bounds.overlaps(&s.bounds) || !joined(s, &self.outer) {
            return false;
        }
        !self.holes.iter().any(|(b, pts, ring)| {
            b.overlaps(&s.bounds) && crate::geom::contains(pts, s.pts[0]) && !joined(s, ring)
        })
    }

    /// Whether two areas touch: their outer rings meet (two zones of a net that meet share an
    /// edge).
    fn touches(&self, o: &Prepared) -> bool {
        self.outer.bounds.overlaps(&o.outer.bounds) && gap(&self.outer, &o.outer).d == 0.0
    }
}

/// The connectivity of a board: [`Node`]s, which are joined, and the pieces they make.
#[derive(Debug, Clone)]
pub struct Connectivity {
    nodes: Vec<Node>,
    /// How many of the nodes are the design rules check's copper items, in its order; the rest
    /// are fill pieces.
    items: usize,
    links: Vec<Vec<Link>>,
    /// The piece of each node: the least node index of it.
    piece: Vec<usize>,
    unmeasured: Vec<Unmeasured>,
    /// Of each fill node, whether its zone's fill is not measured.
    outline_only: Vec<bool>,
    /// Of each track node, its centre line from its start to its end (an arc by its chords);
    /// empty for any other node.
    lines: Vec<Vec<Pt>>,
    /// Of each pad node, its copper; empty for any other node.
    pad_copper: Vec<Vec<Shape>>,
    /// The artwork's copper layers by name, in the order the nodes' layer indices count them.
    layer_names: Vec<String>,
}

/// Sets that merge.
struct Sets(Vec<usize>);

impl Sets {
    fn new(n: usize) -> Sets {
        Sets((0..n).collect())
    }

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
            self.0[a.max(b)] = a.min(b);
        }
    }
}

/// The item's arc and half width, when it is an arc track.
fn arc_of<'a>(m: &'a Model<'_>, c: &Copper) -> Option<(&'a Arc, f64)> {
    match c.kind {
        Kind::Track(t) => match &m.art.tracks[t].shape {
            TrackShape::Arc(arc) => Some((arc, m.art.tracks[t].width / 2.0)),
            TrackShape::Line(..) => None,
        },
        _ => None,
    }
}

/// Whether the round end of a track at `end`, of half width `half`, is joined to copper made of
/// `shapes`: it runs into them by more than [`JOIN`].
pub(crate) fn end_joins(end: Pt, half: f64, shapes: &[Shape]) -> bool {
    let at = Shape::disc(end, half);
    shapes.iter().any(|s| joined(s, &at))
}

/// Whether the round end of a track at `end`, of half width `h`, is joined to the item `o`.
pub(crate) fn end_on(m: &Model<'_>, o: &Copper, end: Pt, h: f64) -> bool {
    match arc_of(m, o) {
        Some((arc, r)) => arc.distance_to(end) <= h + r + ARC_TOUCH,
        None => end_joins(end, h, &o.shapes),
    }
}

/// Whether two items of the model are joined by the one rule.
fn touches(m: &Model<'_>, a: &Copper, b: &Copper) -> bool {
    let shapes = |depth: f64| {
        a.shapes.iter().any(|sa| {
            b.shapes.iter().any(|sb| {
                if depth <= JOIN {
                    return joined(sa, sb);
                }
                let g = gap(sa, sb);
                g.d == 0.0 && g.depth > depth
            })
        })
    };
    let track = |c: &Copper| matches!(c.kind, Kind::Track(_));
    if !(track(a) && track(b)) || (arc_of(m, a).is_none() && arc_of(m, b).is_none()) {
        return shapes(JOIN);
    }
    // A track and an arc: KiCad joins them where an end of either lies on the other (the arc's
    // edge included), and where their copper runs into each other further than the arc's
    // chords can be wrong (the paths cross, or overlap along their middles).
    let ends_on = |x: &Copper, y: &Copper| {
        let h = half(m, x);
        x.anchors.iter().any(|&e| end_on(m, y, e, h))
    };
    ends_on(a, b) || ends_on(b, a) || shapes(2.0 * ARC_ERROR)
}

fn half(m: &Model<'_>, c: &Copper) -> f64 {
    match c.kind {
        Kind::Track(t) => m.art.tracks[t].width / 2.0,
        _ => 0.0,
    }
}

/// Whether the pad, via or track `c` may be joined by the fill piece `f`: its net, a layer of
/// it, and for a pad the pad's and the zone's connection allow it.
fn fill_may_join(m: &Model<'_>, f: &FillPiece, c: &Copper) -> bool {
    if c.net.is_none() || c.net != f.net || !c.layers.contains(&f.layer) {
        return false;
    }
    if let Kind::Pad(i) = c.kind {
        return match m.art.pads[i].zone_connect {
            Some(Connect::None) => false,
            Some(_) => true,
            None => f.joins_pads,
        };
    }
    true
}

/// The fill pieces of the model's zones: of each layer that `judged` filled, the fill; of a
/// layer it could not fill, or with no `judged` (the outline is not closed), the outline, with
/// an [`Unmeasured`] that says why.
pub(crate) fn fills_of(
    m: &Model<'_>,
    judged: Option<&[LayerFill]>,
) -> (Vec<FillPiece>, Vec<Unmeasured>) {
    let mut pieces = Vec::new();
    let mut unmeasured = Vec::new();
    for (zi, z) in m.art.zones.iter().enumerate() {
        if z.keepout.is_some() || z.net.is_none() || z.teardrop {
            continue;
        }
        for l in &z.layers {
            let Some(layer) = m.layers.iter().position(|n| n == l) else {
                continue;
            };
            let filled = judged
                .ok_or_else(|| "the board's outline is not closed".to_string())
                .and_then(|j| match j.iter().find(|(name, _)| name == l) {
                    Some((_, Ok(js))) => Ok(js
                        .iter()
                        .find(|j| j.zone == zi)
                        .map(|j| j.fill.clone())
                        .unwrap_or_default()),
                    Some((_, Err(e))) => Err(e.clone()),
                    None => Err("the layer was not filled".to_string()),
                });
            let areas = match filled {
                Ok(areas) => areas,
                Err(why) => {
                    unmeasured.push(Unmeasured {
                        zone: zi,
                        layer: l.clone(),
                        why,
                    });
                    crate::fill::outline_area(z)
                }
            };
            for area in areas {
                pieces.push(FillPiece {
                    zone: Some(zi),
                    layer,
                    net: z.net.clone(),
                    area,
                    joins_pads: z.connect != Connect::None,
                });
            }
        }
    }
    (pieces, unmeasured)
}

impl Connectivity {
    /// The connectivity of `art`, its pours joined through the fill [`crate::fill`] works out
    /// with `rules` (or the fill the file holds).
    pub fn of(art: &Artwork, rules: &crate::plot::Rules) -> Connectivity {
        let (r, e) = (crate::drc::Rules::default(), crate::drc::Extras::default());
        let m = Model::new(art, &r, &e, false);
        let judged = judged_of(art, &m.layers, rules, None);
        let (pieces, unmeasured) = fills_of(&m, judged.as_deref());
        Connectivity::build(&m, pieces, unmeasured)
    }

    /// The connectivity of `art` with the fills `fills` (each a layer's name, a net and its
    /// pieces) and no other: a zone whose fill is not given joins nothing. What a caller that
    /// already holds the fills it trusts reads (the ratsnest, `netsmith_pcb`).
    pub fn with_fills(art: &Artwork, fills: &[(String, String, Vec<Area>)]) -> Connectivity {
        let (r, e) = (crate::drc::Rules::default(), crate::drc::Extras::default());
        let m = Model::new(art, &r, &e, false);
        let pieces = fills
            .iter()
            .filter_map(|(l, net, areas)| {
                let layer = m.layers.iter().position(|n| n == l)?;
                Some(areas.iter().map(move |a| FillPiece {
                    zone: None,
                    layer,
                    net: Some(net.clone()),
                    area: a.clone(),
                    joins_pads: true,
                }))
            })
            .flatten()
            .collect();
        Connectivity::build(&m, pieces, Vec::new())
    }

    /// The connectivity of the model's copper and the fill pieces.
    pub(crate) fn build(
        m: &Model<'_>,
        fills: Vec<FillPiece>,
        unmeasured: Vec<Unmeasured>,
    ) -> Connectivity {
        let n = m.items.len();
        let mut nodes: Vec<Node> = m
            .items
            .iter()
            .map(|c| {
                let (length, width) = match c.kind {
                    Kind::Track(t) => (c.length, m.art.tracks[t].width),
                    _ => (0.0, 0.0),
                };
                Node {
                    kind: match c.kind {
                        Kind::Pad(i) => NodeKind::Pad(i),
                        Kind::Via(i) => NodeKind::Via(i),
                        Kind::Track(i) => NodeKind::Track(i),
                        Kind::Teardrop(i) => NodeKind::Teardrop(i),
                        Kind::Graphic(i) => NodeKind::Graphic(i),
                    },
                    net: c.net.clone(),
                    layers: c.layers.clone(),
                    bounds: c.bounds,
                    anchors: c.anchors.clone(),
                    length,
                    width,
                }
            })
            .collect();
        let mut links: Vec<Vec<Link>> = vec![Vec::new(); n + fills.len()];
        let link = |links: &mut Vec<Vec<Link>>, a: usize, b: usize, at_a, at_b| {
            links[a].push(Link { to: b, at: at_a });
            links[b].push(Link { to: a, at: at_b });
        };
        // Which ends of the track `c` the copper `on` (an end of it) holds.
        let ends = |c: &Copper, on: &dyn Fn(Pt, f64) -> bool| -> [bool; 2] {
            match c.kind {
                Kind::Track(_) => {
                    let h = half(m, c);
                    [on(c.anchors[0], h), on(c.anchors[1], h)]
                }
                _ => [false, false],
            }
        };
        // Items of one net that touch on a layer they share. An arc's box is its chords',
        // which may fall short of the arc by the chords' error.
        let boxes: Vec<Bounds> = m.items.iter().map(|c| c.bounds).collect();
        for (i, j) in near_pairs(&boxes, 2.0 * ARC_ERROR) {
            let (a, b) = (&m.items[i], &m.items[j]);
            if a.net.is_none() || a.net != b.net || !a.layers.iter().any(|l| b.layers.contains(l)) {
                continue;
            }
            if touches(m, a, b) {
                let at_a = ends(a, &|e, h| {
                    b.layers.contains(&a.layers[0]) && end_on(m, b, e, h)
                });
                let at_b = ends(b, &|e, h| {
                    a.layers.contains(&b.layers[0]) && end_on(m, a, e, h)
                });
                link(&mut links, i, j, at_a, at_b);
            }
        }
        // Fills join what they reach.
        let prepared: Vec<Option<Prepared>> = fills.iter().map(|f| Prepared::of(&f.area)).collect();
        for (k, f) in fills.iter().enumerate() {
            let Some(p) = &prepared[k] else {
                continue;
            };
            let node = n + k;
            for (i, c) in m.items.iter().enumerate() {
                if !c.bounds.overlaps(&p.outer.bounds) || !fill_may_join(m, f, c) {
                    continue;
                }
                if c.shapes.iter().any(|s| p.joins(s)) {
                    let at = ends(c, &|e, h| p.joins(&Shape::disc(e, h)));
                    link(&mut links, i, node, at, [false, false]);
                }
            }
            for (q, g) in fills.iter().enumerate().skip(k + 1) {
                if g.net == f.net
                    && g.layer == f.layer
                    && g.zone != f.zone
                    && prepared[q].as_ref().is_some_and(|o| p.touches(o))
                {
                    link(&mut links, node, n + q, [false; 2], [false; 2]);
                }
            }
        }
        let mut outline_only = Vec::with_capacity(fills.len());
        for f in &fills {
            let b = Bounds::of(f.area.outer.iter().copied()).unwrap_or(Bounds {
                min: Pt::default(),
                max: Pt::default(),
            });
            outline_only.push(f.zone.is_some_and(|z| {
                unmeasured
                    .iter()
                    .any(|u| u.zone == z && m.layers.get(f.layer) == Some(&u.layer))
            }));
            nodes.push(Node {
                kind: NodeKind::Fill {
                    zone: f.zone,
                    layer: f.layer,
                },
                net: f.net.clone(),
                layers: vec![f.layer],
                bounds: b,
                anchors: f.area.outer.first().copied().into_iter().collect(),
                length: 0.0,
                width: 0.0,
            });
        }
        let mut sets = Sets::new(nodes.len());
        for (a, ls) in links.iter().enumerate() {
            for l in ls {
                sets.join(a, l.to);
            }
        }
        let piece = (0..nodes.len()).map(|i| sets.find(i)).collect();
        let mut lines: Vec<Vec<Pt>> = m
            .items
            .iter()
            .map(|c| match c.kind {
                Kind::Track(t) => match &m.art.tracks[t].shape {
                    TrackShape::Line(a, b) => vec![*a, *b],
                    TrackShape::Arc(arc) => arc.points(),
                },
                _ => Vec::new(),
            })
            .collect();
        lines.resize(nodes.len(), Vec::new());
        let mut pad_copper: Vec<Vec<Shape>> = m
            .items
            .iter()
            .map(|c| match c.kind {
                Kind::Pad(_) => c.shapes.clone(),
                _ => Vec::new(),
            })
            .collect();
        pad_copper.resize(nodes.len(), Vec::new());
        Connectivity {
            nodes,
            items: n,
            links,
            piece,
            unmeasured,
            outline_only,
            lines,
            pad_copper,
            layer_names: m.layers.clone(),
        }
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The zones whose fill is not measured, and why: their outlines stand in for them.
    pub fn unmeasured(&self) -> &[Unmeasured] {
        &self.unmeasured
    }

    /// The piece of a node: one number for every node joined to it, through any number of
    /// others.
    pub fn piece_of(&self, node: usize) -> usize {
        self.piece[node]
    }

    /// The nodes a node is joined to directly.
    pub fn neighbours(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        self.links[node].iter().map(|l| l.to)
    }

    /// The node of the artwork's pad `pad`, if it has copper on a layer.
    pub fn pad_node(&self, pad: usize) -> Option<usize> {
        self.nodes[..self.items]
            .iter()
            .position(|n| n.kind == NodeKind::Pad(pad))
    }

    fn is_fill(&self, node: usize) -> bool {
        node >= self.items
    }

    /// The pieces of `net`: its nodes, by piece, in the order of their first node. A net whose
    /// copper is all joined has one.
    pub fn pieces(&self, net: &str) -> Vec<Vec<usize>> {
        let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if n.net.as_deref() != Some(net) {
                continue;
            }
            match out.iter_mut().find(|(p, _)| *p == self.piece[i]) {
                Some((_, v)) => v.push(i),
                None => out.push((self.piece[i], vec![i])),
            }
        }
        out.into_iter().map(|(_, v)| v).collect()
    }

    /// Whether the pad `pad` (an index into the artwork's pads) reaches a fill of its net by
    /// its own copper or copper joined to it; `None` for a pad with no copper or no net.
    pub fn pad_reaches_pour(&self, pad: usize) -> Option<PourReach> {
        let start = self.pad_node(pad)?;
        self.nodes[start].net.as_ref()?;
        Some(self.reach_from(&[start], |_, _| true))
    }

    /// Whether the pad `pad` (an index into the artwork's pads) reaches a fill of its net other
    /// than through its own join to the pieces of zone `zone` on the layer named `layer` (a
    /// thermal relief's spokes): by a track, a teardrop, a via, another pad or another fill it
    /// is joined to, through any number of joins (issue #1771). A fill that is not measured
    /// does not count. False for a pad with no copper or no net, or a layer the artwork has no
    /// copper on.
    pub fn pad_joined_besides(&self, pad: usize, zone: usize, layer: &str) -> bool {
        let Some(layer) = self.layer_names.iter().position(|l| l == layer) else {
            return false;
        };
        let Some(start) = self.pad_node(pad) else {
            return false;
        };
        if self.nodes[start].net.is_none() {
            return false;
        }
        let relief = |j: usize| matches!(self.nodes[j].kind, NodeKind::Fill { zone: Some(z), layer: l } if z == zone && l == layer);
        self.reach_from(&[start], |from, to| !(from == start && relief(to))) == PourReach::Joined
    }

    /// Whether the nodes `from` reach a fill, following only the links `follow` allows (from a
    /// node to another).
    fn reach_from(&self, from: &[usize], follow: impl Fn(usize, usize) -> bool) -> PourReach {
        let mut seen = vec![false; self.nodes.len()];
        let mut stack: Vec<usize> = from.to_vec();
        let mut outline = None;
        while let Some(k) = stack.pop() {
            if std::mem::replace(&mut seen[k], true) {
                continue;
            }
            if self.is_fill(k) {
                if !self.outline_only[k - self.items] {
                    return PourReach::Joined;
                }
                if let NodeKind::Fill {
                    zone: Some(z),
                    layer,
                } = self.nodes[k].kind
                {
                    outline.get_or_insert((z, layer));
                }
            }
            stack.extend(
                self.links[k]
                    .iter()
                    .map(|l| l.to)
                    .filter(|&j| !seen[j] && follow(k, j)),
            );
        }
        match outline {
            Some((z, layer)) => PourReach::NotMeasured(
                self.unmeasured
                    .iter()
                    .find(|u| u.zone == z)
                    .map_or_else(|| format!("zone {z} on layer {layer}"), |u| u.to_string()),
            ),
            None => PourReach::Apart,
        }
    }

    /// The tracks with an end that runs into nothing of their net, and the vias joined to
    /// copper of their net on fewer than two layers.
    pub fn dangling(&self) -> Vec<Dangle> {
        let mut out = Vec::new();
        for (i, node) in self.nodes[..self.items].iter().enumerate() {
            if node.net.is_none() {
                continue;
            }
            match node.kind {
                NodeKind::Track(_) => {
                    for (k, &end) in node.anchors.iter().enumerate().take(2) {
                        if !self.links[i].iter().any(|l| l.at[k]) {
                            out.push(Dangle::TrackEnd { node: i, end });
                            break;
                        }
                    }
                }
                NodeKind::Via(_) => {
                    // The vias whose copper touches this one's, through others that touch,
                    // change layer together (a cluster side by side, issue #431): the cluster is
                    // joined on the layers where copper of the net that is no via of it touches
                    // one of them, a fill among it (issue #1185).
                    let is_via = |j: usize| matches!(self.nodes[j].kind, NodeKind::Via(_));
                    let mut group = vec![i];
                    let mut k = 0;
                    while k < group.len() {
                        for j in self.neighbours(group[k]) {
                            if is_via(j) && !group.contains(&j) {
                                group.push(j);
                            }
                        }
                        k += 1;
                    }
                    let mut layers: Vec<usize> = group
                        .iter()
                        .flat_map(|&g| {
                            self.neighbours(g)
                                .filter(|&j| !is_via(j))
                                .flat_map(|j| self.nodes[j].layers.iter().copied())
                        })
                        .collect();
                    layers.sort_unstable();
                    layers.dedup();
                    if layers.len() < 2 {
                        out.push(Dangle::Via {
                            node: i,
                            cluster: group.len() - 1,
                            layers: layers.len(),
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The copper of `net` as a nodal network ([`Network`]).
    pub fn network(&self, net: &str) -> Network {
        let mine: Vec<usize> = (0..self.nodes.len())
            .filter(|&i| self.nodes[i].net.as_deref() == Some(net))
            .collect();
        let mut b = Terminals::default();
        for &i in &mine {
            let n = &self.nodes[i];
            b.first.insert(i, b.count);
            b.count += match n.kind {
                NodeKind::Track(_) => 2,
                NodeKind::Via(_) => n.layers.len().max(1),
                _ => 1,
            };
        }
        // Each link joins a terminal of one node to a terminal of the other; a link to a fill
        // is no join of the joints.
        let mut joins: Vec<(usize, usize, bool)> = Vec::new();
        for &i in &mine {
            for l in &self.links[i] {
                let j = l.to;
                if j <= i || !b.first.contains_key(&j) {
                    continue;
                }
                let back = self.links[j]
                    .iter()
                    .find(|k| k.to == i)
                    .map_or([false; 2], |k| k.at);
                let ours = self.terminals(&mut b, i, j, l.at, back);
                let theirs = self.terminals(&mut b, j, i, back, l.at);
                let solid = !self.is_fill(i) && !self.is_fill(j);
                for &x in &ours {
                    for &y in &theirs {
                        joins.push((x, y, solid));
                    }
                }
            }
        }
        let mut sets = Sets::new(b.count);
        let mut solid = Sets::new(b.count);
        for &(x, y, s) in &joins {
            sets.join(x, y);
            if s {
                solid.join(x, y);
            }
        }
        let compact = |sets: &mut Sets| -> (Vec<usize>, usize) {
            let mut roots: Vec<usize> = (0..b.count).map(|p| sets.find(p)).collect();
            let mut ids = roots.clone();
            ids.sort_unstable();
            ids.dedup();
            for r in &mut roots {
                *r = ids.binary_search(r).expect("a root of the terminals");
            }
            (roots, ids.len())
        };
        let (place, places) = compact(&mut sets);
        let (joint, _) = compact(&mut solid);
        // The pads of each joint, for the legs into them.
        let mut pads_at: std::collections::HashMap<usize, Vec<usize>> = Default::default();
        for &i in &mine {
            if matches!(self.nodes[i].kind, NodeKind::Pad(_)) {
                pads_at.entry(joint[b.first[&i]]).or_default().push(i);
            }
        }
        let leg_pad = |t: usize, p: Pt| -> Option<LegPad<'_>> {
            let here = pads_at.get(&joint[t])?;
            let leg = |d: usize| LegPad {
                copper: &self.pad_copper[d],
                centre: self.nodes[d].anchors[0],
            };
            here.iter()
                .copied()
                .find(|&d| leg(d).holds(p))
                .or_else(|| {
                    here.iter().copied().min_by(|&x, &y| {
                        let d = |n: usize| self.nodes[n].anchors[0].dist(p);
                        d(x).total_cmp(&d(y))
                    })
                })
                .map(leg)
        };
        let mut conductors = Vec::new();
        let mut place_of = Vec::new();
        let mut via_places = Vec::new();
        let mut joint_of = Vec::new();
        let mut unmeasured = Vec::new();
        let mut fill_places = Vec::new();
        for &i in &mine {
            let n = &self.nodes[i];
            let first = b.first[&i];
            match n.kind {
                NodeKind::Track(_) => {
                    let line = &self.lines[i];
                    let total = line_length(line);
                    let scale = if total > 0.0 { n.length / total } else { 1.0 };
                    let mut stops: Vec<(f64, usize)> = vec![(0.0, first), (total, first + 1)];
                    stops.extend(b.stops.get(&i).into_iter().flatten().copied());
                    stops.sort_by(|x, y| x.0.total_cmp(&y.0));
                    for w in stops.windows(2) {
                        let ((s0, t0), (s1, t1)) = (w[0], w[1]);
                        let piece = sub_line(line, s0, s1);
                        let (p0, p1) = (piece[0], piece[piece.len() - 1]);
                        let length = leg_length(&piece, leg_pad(t0, p0), leg_pad(t1, p1)) * scale;
                        conductors.push(Conductor {
                            node: i,
                            from: place[t0],
                            to: place[t1],
                            joints: [joint[t0], joint[t1]],
                            kind: ConductorKind::Track {
                                length,
                                width: n.width,
                                layer: n.layers[0],
                                ends: [p0, p1],
                            },
                        });
                    }
                }
                NodeKind::Via(v) => {
                    for (k, &layer) in n.layers.iter().enumerate() {
                        via_places.push((i, layer, place[first + k]));
                    }
                    for k in 1..n.layers.len() {
                        let (t0, t1) = (first + k - 1, first + k);
                        conductors.push(Conductor {
                            node: i,
                            from: place[t0],
                            to: place[t1],
                            joints: [joint[t0], joint[t1]],
                            kind: ConductorKind::Barrel {
                                via: v,
                                top: n.layers[k - 1],
                                bottom: n.layers[k],
                            },
                        });
                    }
                }
                NodeKind::Fill { zone, layer } => {
                    place_of.push((i, place[first]));
                    joint_of.push((i, joint[first]));
                    fill_places.push((i, place[first]));
                    let what = zone.map_or_else(|| "a fill".to_string(), |z| format!("zone {z}"));
                    let text =
                        format!("not measured: {what} on layer {layer}, taken as no resistance");
                    if !unmeasured.contains(&text) {
                        unmeasured.push(text);
                    }
                }
                _ => {
                    place_of.push((i, place[first]));
                    joint_of.push((i, joint[first]));
                }
            }
        }
        Network {
            places,
            conductors,
            place_of,
            via_places,
            unmeasured,
            fill_places,
            joint_of,
        }
    }

    /// The terminals of the node `n` that its link to the node `o` joins: `at_n` the ends of `n`
    /// that `o` holds, `at_o` the ends of `o` that `n` holds ([`Network`]'s header). A track
    /// joined on its middle gets a terminal there; one that a fill joins on its middle only is
    /// taken at its nearer end, as is one a teardrop or a drawing joins there.
    fn terminals(
        &self,
        b: &mut Terminals,
        n: usize,
        o: usize,
        at_n: [bool; 2],
        at_o: [bool; 2],
    ) -> Vec<usize> {
        let first = b.first[&n];
        let (node, other) = (&self.nodes[n], &self.nodes[o]);
        match node.kind {
            NodeKind::Track(_) => {
                let held: Vec<usize> = (0..2).filter(|&k| at_n[k]).map(|k| first + k).collect();
                if !held.is_empty() {
                    return held;
                }
                let line = &self.lines[n];
                let along: Vec<f64> = match other.kind {
                    NodeKind::Track(_) => {
                        let ends: Vec<f64> = (0..2)
                            .filter(|&k| at_o[k])
                            .map(|k| project(line, other.anchors[k]).0)
                            .collect();
                        if ends.is_empty() {
                            vec![nearest_along(line, &self.lines[o])]
                        } else {
                            ends
                        }
                    }
                    NodeKind::Via(_) | NodeKind::Pad(_) => {
                        vec![project(line, other.anchors[0]).0]
                    }
                    _ => {
                        let near = self.nearer(n, o);
                        return vec![first + near];
                    }
                };
                along.into_iter().map(|s| b.stop(n, line, s)).collect()
            }
            NodeKind::Via(_) => {
                let shared: Vec<usize> = (0..node.layers.len())
                    .filter(|&k| other.layers.contains(&node.layers[k]))
                    .map(|k| first + k)
                    .collect();
                if shared.is_empty() {
                    (0..node.layers.len().max(1)).map(|k| first + k).collect()
                } else {
                    shared
                }
            }
            _ => vec![first],
        }
    }

    /// Which end of the track `track` is nearer the node `other`: 0 or 1.
    fn nearer(&self, track: usize, other: usize) -> usize {
        let a = &self.nodes[track].anchors;
        let d = |p: Pt| {
            self.nodes[other]
                .anchors
                .iter()
                .map(|q| q.dist(p))
                .fold(f64::MAX, f64::min)
        };
        usize::from(d(a[1]) < d(a[0]))
    }
}

/// Points along a track nearer each other than this are one place, in mm.
const SAME_STOP: f64 = 1e-3;

/// The terminals of a [`Network`] as it is built: the first of each node (a track's two ends,
/// a via's one on each layer, else one), and the terminals on the middles of tracks.
#[derive(Default)]
struct Terminals {
    count: usize,
    first: std::collections::HashMap<usize, usize>,
    /// Of each track node, its terminals on its middle, by their distance along it.
    stops: std::collections::HashMap<usize, Vec<(f64, usize)>>,
}

impl Terminals {
    /// The terminal of the track `n` (its centre line `line`) at `s` mm along it: an end within
    /// [`SAME_STOP`] of it, else a terminal of its middle there, made once.
    fn stop(&mut self, n: usize, line: &[Pt], s: f64) -> usize {
        let first = self.first[&n];
        if s <= SAME_STOP {
            return first;
        }
        if s >= line_length(line) - SAME_STOP {
            return first + 1;
        }
        let list = self.stops.entry(n).or_default();
        if let Some(&(_, t)) = list.iter().find(|(x, _)| (x - s).abs() <= SAME_STOP) {
            return t;
        }
        let t = self.count;
        self.count += 1;
        list.push((s, t));
        t
    }
}

/// The length of a line of points.
fn line_length(line: &[Pt]) -> f64 {
    line.windows(2).map(|w| w[0].dist(w[1])).sum()
}

/// The point of `line` nearest `p`: its distance along the line, and the point.
fn project(line: &[Pt], p: Pt) -> (f64, Pt) {
    let mut best = (f64::MAX, 0.0, line.first().copied().unwrap_or(p));
    let mut s = 0.0;
    for w in line.windows(2) {
        let (a, q) = (w[0], w[1]);
        let (dx, dy) = (q.x - a.x, q.y - a.y);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let at = Pt::new(a.x + dx * t, a.y + dy * t);
        let d = at.dist(p);
        let len = len2.sqrt();
        if d < best.0 {
            best = (d, s + t * len, at);
        }
        s += len;
    }
    (best.1, best.2)
}

/// The distance along `line` of its point nearest the line `other`: where two lines cross, the
/// crossing.
fn nearest_along(line: &[Pt], other: &[Pt]) -> f64 {
    let mut best = (f64::MAX, 0.0);
    let mut s = 0.0;
    for w in line.windows(2) {
        let (a, q) = (w[0], w[1]);
        let len = a.dist(q);
        for v in other.windows(2) {
            let (c, d) = (v[0], v[1]);
            // Where the two pieces cross, if they do.
            let (rx, ry, sx, sy) = (q.x - a.x, q.y - a.y, d.x - c.x, d.y - c.y);
            let den = rx * sy - ry * sx;
            if den.abs() > f64::EPSILON {
                let t = ((c.x - a.x) * sy - (c.y - a.y) * sx) / den;
                let u = ((c.x - a.x) * ry - (c.y - a.y) * rx) / den;
                if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                    return s + t * len;
                }
            }
            for p in [c, d] {
                let (t, at) = project(&[a, q], p);
                let gap = at.dist(p);
                if gap < best.0 {
                    best = (gap, s + t);
                }
            }
        }
        for p in [a, q] {
            let (_, at) = project(other, p);
            let gap = at.dist(p);
            if gap < best.0 {
                best = (gap, s + if p == a { 0.0 } else { len });
            }
        }
        s += len;
    }
    best.1
}

/// The point at `s` mm along `line`.
fn point_along(line: &[Pt], s: f64) -> Pt {
    let mut left = s;
    for w in line.windows(2) {
        let len = w[0].dist(w[1]);
        if left <= len {
            let t = if len > 0.0 { left / len } else { 0.0 };
            return Pt::new(
                w[0].x + (w[1].x - w[0].x) * t,
                w[0].y + (w[1].y - w[0].y) * t,
            );
        }
        left -= len;
    }
    line.last().copied().unwrap_or_default()
}

/// The part of `line` from `s0` to `s1` mm along it, as points: its ends and the corners
/// between.
fn sub_line(line: &[Pt], s0: f64, s1: f64) -> Vec<Pt> {
    let mut out = vec![point_along(line, s0)];
    let mut at = 0.0;
    for w in line.windows(2) {
        at += w[0].dist(w[1]);
        if at > s0 + SAME_STOP && at < s1 - SAME_STOP {
            out.push(w[1]);
        }
    }
    out.push(point_along(line, s1));
    out
}

/// The fills of every layer of `layers` as [`crate::fill::judge_board`] judges them, owned; `None`
/// when the board's outline is not closed, so that no fill can be worked out.
pub(crate) fn judged_of(
    art: &Artwork,
    layers: &[String],
    rules: &crate::plot::Rules,
    sliver_width: Option<f64>,
) -> Option<Vec<LayerFill>> {
    let edge = crate::edge::outline(art).ok()?;
    Some(
        crate::fill::judge_board(art, layers, &edge, rules, sliver_width)
            .into_iter()
            .map(|(l, j)| (l.to_string(), j))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 20 mm board (with no outline when `edge` is false), a GND pour on F.Cu (gap and
    /// spokes 0.5 mm, clearance 0.3 mm), a GND via in a corner, a 1 mm GND pad R1 at (10, 10),
    /// a GND pad R2 at (17, 17), and `items`.
    fn board(edge: bool, items: &str) -> Artwork {
        let edge = if edge {
            r#"(gr_rect (start 0 0) (end 20 20) (stroke (width 0.05) (type default)) (fill no) (layer "Edge.Cuts"))"#
        } else {
            ""
        };
        Artwork::parse(&format!(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (net 0 "") (net 1 "GND") (net 2 "SIG")
            {edge}
            (zone (net 1) (net_name "GND") (layer "F.Cu") (connect_pads (clearance 0.3)) (min_thickness 0.25)
              (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
              (polygon (pts (xy 0.2 0.2) (xy 19.8 0.2) (xy 19.8 19.8) (xy 0.2 19.8))))
            (via (at 2 2) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
            (footprint "L:R" (layer "F.Cu") (at 10 10)
              (property "Reference" "R1")
              (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "GND")))
            (footprint "L:R" (layer "F.Cu") (at 17 17)
              (property "Reference" "R2")
              (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "GND")))
            {items})"#
        ))
        .unwrap()
    }

    /// SIG tracks that clear the pour over the ends of all four of R1's spokes.
    const WALLED: &str = r#"
        (segment (start 11.3 9) (end 11.3 11) (width 0.2) (layer "F.Cu") (net 2))
        (segment (start 8.7 9) (end 8.7 11) (width 0.2) (layer "F.Cu") (net 2))
        (segment (start 9 11.3) (end 11 11.3) (width 0.2) (layer "F.Cu") (net 2))
        (segment (start 9 8.7) (end 11 8.7) (width 0.2) (layer "F.Cu") (net 2))"#;

    fn pad(art: &Artwork, part: &str) -> usize {
        art.pads.iter().position(|p| p.part == part).unwrap()
    }

    #[test]
    fn a_pour_joins_what_its_fill_runs_into_and_not_what_its_outline_only_holds() {
        let art = board(true, "");
        let c = Connectivity::of(&art, &crate::plot::Rules::default());
        assert_eq!(c.unmeasured(), &[]);
        assert_eq!(c.pad_reaches_pour(pad(&art, "R1")), Some(PourReach::Joined));
        assert_eq!(c.pieces("GND").len(), 1);
        // The SIG tracks keep the fill off every spoke of R1: the outline holds the pad, the
        // fill does not join it, as in KiCad.
        let art = board(true, WALLED);
        let c = Connectivity::of(&art, &crate::plot::Rules::default());
        assert_eq!(c.pad_reaches_pour(pad(&art, "R1")), Some(PourReach::Apart));
        assert_eq!(c.pad_reaches_pour(pad(&art, "R2")), Some(PourReach::Joined));
        assert_eq!(c.pieces("GND").len(), 2);
        // A GND track from R1 to R2 joins it by other copper.
        let joined = format!(
            r#"{WALLED} (segment (start 10 10) (end 17 17) (width 0.25) (layer "F.Cu") (net 1))"#
        );
        let art = board(true, &joined);
        let c = Connectivity::of(&art, &crate::plot::Rules::default());
        assert_eq!(c.pad_reaches_pour(pad(&art, "R1")), Some(PourReach::Joined));
    }

    #[test]
    fn a_pour_with_no_closed_outline_is_said_to_be_not_measured() {
        let art = board(false, WALLED);
        let c = Connectivity::of(&art, &crate::plot::Rules::default());
        assert_eq!(c.unmeasured().len(), 1, "{:?}", c.unmeasured());
        assert!(c.unmeasured()[0].to_string().contains("fill not measured"));
        assert!(matches!(
            c.pad_reaches_pour(pad(&art, "R1")),
            Some(PourReach::NotMeasured(why)) if why.contains("outline is not closed")
        ));
    }

    #[test]
    fn a_pad_under_a_wider_track_of_its_net_is_joined_to_it() {
        // Issue #1769: a 2 mm GND track whose centre line runs beside R1's pad covers it.
        let art = board(
            false,
            r#"(segment (start 7 10.7) (end 13 10.7) (width 2) (layer "B.Cu") (net 1))
               (segment (start 7 10.7) (end 13 10.7) (width 2) (layer "F.Cu") (net 1))"#,
        );
        let c = Connectivity::of(&art, &crate::plot::Rules::default());
        let r1 = c.pad_node(pad(&art, "R1")).unwrap();
        let front = c
            .nodes()
            .iter()
            .position(|n| n.kind == NodeKind::Track(1))
            .unwrap();
        let back = c
            .nodes()
            .iter()
            .position(|n| n.kind == NodeKind::Track(0))
            .unwrap();
        assert_eq!(c.piece_of(r1), c.piece_of(front));
        // On the other layer it is not.
        assert_ne!(c.piece_of(r1), c.piece_of(back));
    }

    #[test]
    fn a_net_is_a_network_of_its_tracks_between_the_places_they_join() {
        // A 1 mm trunk from R1 to R2's row, a 0.2 mm branch from its middle to R2.
        let art = board(
            true,
            r#"(segment (start 10 10) (end 10 17) (width 1) (layer "F.Cu") (net 1))
               (segment (start 10 17) (end 17 17) (width 0.2) (layer "F.Cu") (net 1))"#,
        );
        let c = Connectivity::of(&art, &crate::plot::Rules::default());
        let net = c.network("GND");
        // The corner via's barrel, and the two tracks.
        assert_eq!(net.conductors.len(), 3, "{net:?}");
        let place = |node: usize| {
            net.place_of
                .iter()
                .find(|(n, _)| *n == node)
                .map(|&(_, p)| p)
                .unwrap()
        };
        let (r1, r2) = (
            c.pad_node(pad(&art, "R1")).unwrap(),
            c.pad_node(pad(&art, "R2")).unwrap(),
        );
        let (trunk, branch) = (net.conductors[1], net.conductors[2]);
        let ConductorKind::Track { length, width, .. } = trunk.kind else {
            panic!("{trunk:?}")
        };
        assert!((length - 7.0).abs() < 1e-9 && (width - 1.0).abs() < 1e-9);
        assert!(trunk.from == place(r1) || trunk.to == place(r1), "{net:?}");
        assert!(
            branch.from == place(r2) || branch.to == place(r2),
            "{net:?}"
        );
        // The two tracks meet at one place.
        let ends = |k: &Conductor| [k.from, k.to];
        assert!(ends(&trunk).iter().any(|p| ends(&branch).contains(p)));
        // The pour joins it all at no resistance, and says so.
        assert!(
            net.unmeasured
                .iter()
                .all(|u| u.starts_with("not measured: zone")),
            "{:?}",
            net.unmeasured
        );
        assert!(!net.unmeasured.is_empty());
    }

    #[test]
    fn a_via_is_a_place_on_each_layer_joined_by_its_barrel() {
        // R1 on F.Cu, a 0.3 mm track to a via at (10, 15), and on B.Cu a track on to a back pad
        // at (15, 15): the via's barrel is a conductor of 1.6 mm through the board's 0.3 mm
        // hole, between its place on each layer.
        let art = Artwork::parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (net 0 "") (net 1 "P")
            (footprint "L:R" (layer "F.Cu") (at 10 10)
              (property "Reference" "R1")
              (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "P")))
            (footprint "L:R" (layer "B.Cu") (at 15 15)
              (property "Reference" "R2")
              (pad "1" smd rect (at 0 0) (size 1 1) (layers "B.Cu") (net 1 "P")))
            (segment (start 10 10) (end 10 15) (width 0.3) (layer "F.Cu") (net 1))
            (via (at 10 15) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
            (segment (start 10 15) (end 15 15) (width 0.3) (layer "B.Cu") (net 1)))"#,
        )
        .unwrap();
        let c = Connectivity::with_fills(&art, &[]);
        let net = c.network("P");
        assert_eq!(net.conductors.len(), 3, "{net:?}");
        let barrel = net
            .conductors
            .iter()
            .find(|k| matches!(k.kind, ConductorKind::Barrel { .. }))
            .expect("a barrel");
        assert_ne!(barrel.from, barrel.to);
        let copper = CopperThickness {
            outer: 0.035,
            inner: 0.035,
            plating: 0.018,
        };
        let heights = art.copper_heights();
        let by_hand = COPPER_RESISTIVITY * 1.6 / barrel_area(0.3, 0.018);
        assert!((barrel.ohms(&art, &heights, &copper) - by_hand).abs() < 1e-12);
        // The tracks meet the via on their own layers, one at each end of the barrel.
        let via = net
            .via_places
            .iter()
            .map(|&(_, _, p)| p)
            .collect::<Vec<_>>();
        assert_eq!(via.len(), 2);
        for k in net.conductors.iter().filter(|k| k.node != barrel.node) {
            assert!(via.contains(&k.from) || via.contains(&k.to), "{k:?}");
        }
        let (front, back) = (net.conductors[1], net.conductors[2]);
        assert_eq!((front.to, back.from), (barrel.from, barrel.to), "{net:?}");
    }

    #[test]
    fn a_branch_that_leaves_a_track_part_way_splits_it_there() {
        // A 10 mm trunk from R1 and a branch from its middle at (10, 14) to R2: the trunk is two
        // conductors of 4 mm and 6 mm, and the branch meets them where they meet.
        let art = board(
            false,
            r#"(segment (start 10 10) (end 10 20) (width 0.5) (layer "B.Cu") (net 1))
               (segment (start 10 14) (end 14 14) (width 0.2) (layer "B.Cu") (net 1))"#,
        );
        let c = Connectivity::with_fills(&art, &[]);
        let net = c.network("GND");
        let tracks: Vec<(Conductor, f64)> = net
            .conductors
            .iter()
            .filter_map(|k| match k.kind {
                ConductorKind::Track { length, .. } => Some((*k, length)),
                ConductorKind::Barrel { .. } => None,
            })
            .collect();
        assert_eq!(tracks.len(), 3, "{net:?}");
        assert!((tracks[0].1 - 4.0).abs() < 1e-9 && (tracks[1].1 - 6.0).abs() < 1e-9);
        let (a, b, branch) = (tracks[0].0, tracks[1].0, tracks[2].0);
        assert_eq!(a.to, b.from);
        assert_eq!(branch.from, a.to);
    }
}
