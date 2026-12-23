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

/// The copper of one net as a nodal network (issue #1767): each track is a conductor between
/// the two places its ends are joined at, and a pad, a via and a piece of fill is one place.
/// Where a track's middle is joined (an end of another track on it), the join is taken at the
/// track's nearer end. A fill is one place, of no resistance: an area's resistance is not
/// measured, and [`Network::unmeasured`] says so of each.
#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    /// How many places the network has.
    pub places: usize,
    pub conductors: Vec<Conductor>,
    /// The place of each pad, via and fill node of the net, by its node index.
    pub place_of: Vec<(usize, usize)>,
    /// What is taken as no resistance though it has some: each fill, as `not measured: zone`.
    pub unmeasured: Vec<String>,
}

/// A track of a [`Network`]: between two places, with its length and width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conductor {
    /// The track's node.
    pub node: usize,
    pub from: usize,
    pub to: usize,
    pub length: f64,
    pub width: f64,
    /// The track's layer, an index into the artwork's copper layers.
    pub layer: usize,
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
        Connectivity {
            nodes,
            items: n,
            links,
            piece,
            unmeasured,
            outline_only,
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

    /// Whether the pad `pad` reaches a fill of its net other than through its own join to the
    /// pieces of zone `zone` on `layer` (a thermal relief's spokes): by a track, a via, another
    /// pad or another fill it is joined to (issue #1771).
    pub fn pad_joined_besides(&self, pad: usize, zone: usize, layer: usize) -> bool {
        let Some(start) = self.pad_node(pad) else {
            return false;
        };
        let relief = |j: usize| matches!(self.nodes[j].kind, NodeKind::Fill { zone: Some(z), layer: l } if z == zone && l == layer);
        self.reach_from(&[start], |from, to| !(from == start && relief(to))) == PourReach::Joined
    }

    /// [`Connectivity::pad_joined_besides`] with the layer by its name (`F.Cu`): false for a
    /// layer the artwork has no copper on.
    pub fn pad_joined_besides_on(&self, pad: usize, zone: usize, layer: &str) -> bool {
        self.layer_names
            .iter()
            .position(|l| l == layer)
            .is_some_and(|l| self.pad_joined_besides(pad, zone, l))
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
        // A place for each pad, via, teardrop and fill, and for each end of each track.
        let mut place: std::collections::HashMap<(usize, usize), usize> = Default::default();
        let mut count = 0;
        for &i in &mine {
            let ends = if matches!(self.nodes[i].kind, NodeKind::Track(_)) {
                2
            } else {
                1
            };
            for e in 0..ends {
                place.insert((i, e), count);
                count += 1;
            }
        }
        let mut sets = Sets::new(count);
        let nearer = |track: usize, other: usize| -> usize {
            let a = &self.nodes[track].anchors;
            let d = |p: Pt| {
                self.nodes[other]
                    .anchors
                    .iter()
                    .map(|q| q.dist(p))
                    .fold(f64::MAX, f64::min)
            };
            usize::from(d(a[1]) < d(a[0]))
        };
        for &i in &mine {
            for l in &self.links[i] {
                let track = |n: usize| matches!(self.nodes[n].kind, NodeKind::Track(_));
                let at = |n: usize, at: [bool; 2], other: usize| -> Vec<usize> {
                    if !track(n) {
                        return vec![place[&(n, 0)]];
                    }
                    let held: Vec<usize> = (0..2).filter(|&k| at[k]).collect();
                    let ends = if held.is_empty() {
                        vec![nearer(n, other)]
                    } else {
                        held
                    };
                    ends.into_iter().map(|e| place[&(n, e)]).collect()
                };
                let back = self.links[l.to]
                    .iter()
                    .find(|b| b.to == i)
                    .map_or([false; 2], |b| b.at);
                for a in at(i, l.at, l.to) {
                    for b in at(l.to, back, i) {
                        sets.join(a, b);
                    }
                }
            }
        }
        let mut roots: Vec<usize> = (0..count).map(|p| sets.find(p)).collect();
        let mut ids: Vec<usize> = roots.clone();
        ids.sort_unstable();
        ids.dedup();
        for r in &mut roots {
            *r = ids.binary_search(r).expect("a root of the places");
        }
        let mut conductors = Vec::new();
        let mut place_of = Vec::new();
        let mut unmeasured = Vec::new();
        for &i in &mine {
            let n = &self.nodes[i];
            match n.kind {
                NodeKind::Track(_) => conductors.push(Conductor {
                    node: i,
                    from: roots[place[&(i, 0)]],
                    to: roots[place[&(i, 1)]],
                    length: n.length,
                    width: n.width,
                    layer: n.layers[0],
                }),
                NodeKind::Fill { zone, layer } => {
                    place_of.push((i, roots[place[&(i, 0)]]));
                    let what = zone.map_or_else(|| "a fill".to_string(), |z| format!("zone {z}"));
                    let text =
                        format!("not measured: {what} on layer {layer}, taken as no resistance");
                    if !unmeasured.contains(&text) {
                        unmeasured.push(text);
                    }
                }
                _ => place_of.push((i, roots[place[&(i, 0)]])),
            }
        }
        Network {
            places: ids.len(),
            conductors,
            place_of,
            unmeasured,
        }
    }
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
        assert_eq!(net.conductors.len(), 2, "{net:?}");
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
        let (trunk, branch) = (net.conductors[0], net.conductors[1]);
        assert!((trunk.length - 7.0).abs() < 1e-9 && (trunk.width - 1.0).abs() < 1e-9);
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
}
