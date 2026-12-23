//! The board as the check sees it: copper items with their shapes, nets and layers, the
//! holes, the zones, the outline.

use super::shape::Shape;
use super::{Extras, Item, Rules};
use crate::artwork::{Artwork, Pad, PadKind, PadShape, Shape as Drawn, TrackShape};
use crate::drill;
use crate::geom::{self, Bounds, Pt, circle_polygon};
use crate::pads::{self, Outline, Prim};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Pad(usize),
    Via(usize),
    Track(usize),
    /// A teardrop: an index into the artwork's zones.
    Teardrop(usize),
    /// A drawing on a copper layer, of no net (a logo): an index into the artwork's graphics.
    Graphic(usize),
}

impl Kind {
    /// A track or a teardrop, the copper the router draws between pads and vias: the rules of
    /// the process that are "to a track" hold for both.
    pub(crate) fn is_track_like(self) -> bool {
        matches!(self, Kind::Track(_) | Kind::Teardrop(_))
    }
}

/// A pad, via or track: copper that exists on some layers.
#[derive(Debug, Clone)]
pub(crate) struct Copper {
    pub kind: Kind,
    pub net: Option<String>,
    /// Indices into [`Model::layers`].
    pub layers: Vec<usize>,
    pub shapes: Vec<Shape>,
    pub bounds: Bounds,
    pub item: Item,
    /// The pad's own clearance, which counts if it is larger than the class's.
    pub own_clearance: f64,
    /// Points where a track joins other copper, or the centre of a pad or via.
    pub anchors: Vec<Pt>,
    /// A track's length, else zero.
    pub length: f64,
}

/// A pour: the copper of a zone on one layer, as its outline (no fill is computed).
#[derive(Debug, Clone)]
pub(crate) struct Pour {
    pub layer: usize,
    pub net: Option<String>,
    pub polygons: Vec<Vec<Pt>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Hole {
    pub shape: Shape,
    pub diameter: f64,
    pub plated: bool,
    /// The pad or via that has the hole: an index into [`Model::items`].
    pub owner: Option<usize>,
    pub item: Item,
    pub at: Pt,
    /// A blind or a buried via's first and last layer, as indices into [`Model::layers`];
    /// `None` for a hole through the board (issue #1015).
    pub span: Option<(usize, usize)>,
}

pub(crate) struct Model<'a> {
    pub art: &'a Artwork,
    pub rules: &'a Rules,
    pub extras: &'a Extras,
    pub bridges_in_footprints: bool,
    pub layers: Vec<String>,
    pub items: Vec<Copper>,
    pub pours: Vec<Pour>,
    pub holes: Vec<Hole>,
    /// The board's edge as KiCad's check measures against it ([`edge_of`]).
    pub edge: Vec<(Shape, Item)>,
    pub via_item: Vec<usize>,
    /// The fills of the zones, worked out once when a check first asks ([`Model::judged`]).
    judged: std::cell::OnceCell<Option<Vec<crate::connectivity::LayerFill>>>,
    /// The connectivity of the copper, built once when a check first asks
    /// ([`Model::connectivity`]).
    connectivity: std::cell::OnceCell<crate::connectivity::Connectivity>,
}

fn net_text(net: &Option<String>) -> String {
    net.as_ref().map(|n| format!(" [{n}]")).unwrap_or_default()
}

/// The shapes that make a pad's outline.
pub fn outline_shapes(outline: &Outline) -> Vec<Shape> {
    match outline {
        Outline::Circle { c, r } => vec![Shape::disc(*c, *r)],
        Outline::Oval { c, w, h, angle } => {
            let (long, short) = (w.max(*h), w.min(*h));
            let half = (long - short) / 2.0;
            let axis = if w >= h {
                Pt::new(half, 0.0)
            } else {
                Pt::new(0.0, half)
            }
            .rotate(*angle);
            vec![Shape::capsule(*c - axis, *c + axis, short / 2.0)]
        }
        Outline::Custom { anchor, prims } => {
            let mut shapes = outline_shapes(anchor);
            for p in prims {
                match p {
                    Prim::Line { a, b, width } => shapes.push(Shape::capsule(*a, *b, width / 2.0)),
                    Prim::Arc { arc, width } => {
                        shapes.push(Shape::stroke(arc.points(), width / 2.0))
                    }
                    Prim::Circle { c, r, width, fill } => {
                        if *fill {
                            shapes.push(Shape::disc(*c, r + width / 2.0));
                        } else {
                            shapes.push(Shape::ring(circle_polygon(*c, *r), width / 2.0));
                        }
                    }
                    Prim::Poly {
                        points,
                        width,
                        fill,
                    } => {
                        if *fill {
                            shapes.push(Shape::polygon(points.clone(), width / 2.0));
                        } else {
                            shapes.push(Shape::ring(points.clone(), width / 2.0));
                        }
                    }
                }
            }
            shapes
        }
        other => match other.polygon() {
            Some(p) => vec![Shape::polygon(p, 0.0)],
            None => Vec::new(),
        },
    }
}

fn bounds_of(shapes: &[Shape]) -> Bounds {
    let mut it = shapes.iter();
    let mut b = it.next().map(|s| s.bounds).unwrap_or(Bounds {
        min: Pt::default(),
        max: Pt::default(),
    });
    for s in it {
        b.add(s.bounds.min);
        b.add(s.bounds.max);
    }
    b
}

/// A drawn line, arc, circle or polygon as the shape it inks, `r` being half its width.
pub(crate) fn drawn_shape(shape: &Drawn, width: f64, filled: bool) -> Shape {
    let r = width / 2.0;
    match shape {
        Drawn::Line(a, b) => Shape::capsule(*a, *b, r),
        Drawn::Arc(arc) => Shape::stroke(arc.points(), r),
        Drawn::Circle { centre, radius } => {
            if filled {
                Shape::disc(*centre, radius + r)
            } else {
                Shape::ring(circle_polygon(*centre, *radius), r)
            }
        }
        Drawn::Poly(points) => {
            if filled {
                Shape::polygon(points.clone(), r)
            } else {
                Shape::ring(points.clone(), r)
            }
        }
    }
}

/// Where KiCad says a drawing is: the start of a line, the centre of an arc or a circle, the
/// first point of a polygon (KiCad 9's report gives an arc's centre, issue #1186).
pub(crate) fn drawn_at(shape: &Drawn) -> Pt {
    match shape {
        Drawn::Line(a, _) => *a,
        Drawn::Arc(a) => a.centre,
        Drawn::Circle { centre, .. } => *centre,
        Drawn::Poly(p) => p.first().copied().unwrap_or_default(),
    }
}

/// KiCad's word for a drawing in its report: `Segment`, `Arc`, `Circle`, `Polygon`.
pub(crate) fn drawn_kind(shape: &Drawn) -> &'static str {
    match shape {
        Drawn::Line(..) => "Segment",
        Drawn::Arc(_) => "Arc",
        Drawn::Circle { .. } => "Circle",
        Drawn::Poly(_) => "Polygon",
    }
}

/// The board's edge as KiCad 9's check measures copper and silkscreen against it (measured,
/// issue #1186): each drawing on `Edge.Cuts` along its path, with no stroke (a track 0.31 mm
/// from the centre of a line drawn 0.05 mm wide keeps a least of 0.3 mm), a rectangle or a
/// polygon that is not filled as its sides, a segment from each corner to the next (so a side is
/// at its first corner, as KiCad reports it), and each drawing on `Margin`, the layer of a keepout
/// from the edge, with its stroke.
fn edge_of(art: &Artwork) -> Vec<(Shape, Item)> {
    let item = |what: String, at: Pt| Item {
        what,
        at,
        part: None,
        pad: None,
        net: None,
    };
    let mut edge = Vec::new();
    for g in art
        .graphics
        .iter()
        .filter(|g| g.layer == "Edge.Cuts" || g.layer == "Margin")
    {
        let width = if g.layer == "Edge.Cuts" { 0.0 } else { g.width };
        match &g.shape {
            Drawn::Poly(points) if !g.fill && points.len() > 1 => {
                for (k, a) in points.iter().enumerate() {
                    let b = points[(k + 1) % points.len()];
                    edge.push((
                        Shape::capsule(*a, b, width / 2.0),
                        item(format!("Segment on {}", g.layer), *a),
                    ));
                }
            }
            shape => edge.push((
                drawn_shape(shape, width, g.fill),
                item(
                    format!("{} on {}", drawn_kind(shape), g.layer),
                    drawn_at(shape),
                ),
            )),
        }
    }
    edge
}

impl<'a> Model<'a> {
    pub(crate) fn new(
        art: &'a Artwork,
        rules: &'a Rules,
        extras: &'a Extras,
        bridges_in_footprints: bool,
    ) -> Model<'a> {
        let layers = art.copper.clone();
        let layer_index = |name: &str| layers.iter().position(|l| l == name);
        let mut items = Vec::new();
        let mut pad_item = Vec::new();
        let mut via_item = Vec::new();

        for (i, pad) in art.pads.iter().enumerate() {
            let on: Vec<usize> = layers
                .iter()
                .enumerate()
                .filter(|(_, l)| art.pad_copper_on(pad, l))
                .map(|(k, _)| k)
                .collect();
            if on.is_empty() {
                pad_item.push(None);
                continue;
            }
            let shapes = super::connect::pad_copper(pad);
            let kind = match pad.kind {
                PadKind::Smd | PadKind::Connect => "SMD pad",
                PadKind::Thru => "PTH pad",
                PadKind::Npth => "NPTH pad",
            };
            let item = Item {
                what: format!(
                    "{kind} {}{} of {}",
                    pad.number,
                    net_text(&pad.net),
                    pad.part
                ),
                at: pad.at,
                part: Some(pad.part.clone()),
                pad: Some(pad.number.clone()),
                net: pad.net.clone(),
            };
            pad_item.push(Some(items.len()));
            items.push(Copper {
                kind: Kind::Pad(i),
                net: pad.net.clone(),
                layers: on,
                bounds: bounds_of(&shapes),
                shapes,
                item,
                own_clearance: pad.clearance.unwrap_or(0.0),
                anchors: vec![pad.at],
                length: 0.0,
            });
        }
        for (i, via) in art.vias.iter().enumerate() {
            let shapes = vec![Shape::disc(via.at, via.diameter / 2.0)];
            via_item.push(items.len());
            // A blind or a buried via is copper on its own layers only (issue #1015).
            let (first, last) = via.span.unwrap_or((0, layers.len().saturating_sub(1)));
            let name = |k: usize, or: &'static str| layers.get(k).map_or(or, String::as_str);
            items.push(Copper {
                kind: Kind::Via(i),
                net: via.net.clone(),
                layers: (0..layers.len()).filter(|&k| via.on(k)).collect(),
                bounds: bounds_of(&shapes),
                shapes,
                item: Item {
                    what: format!(
                        "Via{} on {} - {}",
                        net_text(&via.net),
                        name(first, "F.Cu"),
                        name(last, "B.Cu")
                    ),
                    at: via.at,
                    part: None,
                    pad: None,
                    net: via.net.clone(),
                },
                own_clearance: 0.0,
                anchors: vec![via.at],
                length: 0.0,
            });
        }
        for (i, t) in art.tracks.iter().enumerate() {
            let Some(layer) = layer_index(&t.layer) else {
                continue;
            };
            // Where KiCad says a track is: a line's start, an arc's centre.
            let (shape, start, end, length, at, kind) = match &t.shape {
                TrackShape::Line(a, b) => (
                    Shape::capsule(*a, *b, t.width / 2.0),
                    *a,
                    *b,
                    a.dist(*b),
                    *a,
                    "Track",
                ),
                TrackShape::Arc(arc) => (
                    Shape::stroke(arc.points(), t.width / 2.0),
                    arc.start,
                    arc.end,
                    arc.radius * arc.sweep().abs(),
                    arc.centre,
                    "Track (arc)",
                ),
            };
            items.push(Copper {
                kind: Kind::Track(i),
                net: t.net.clone(),
                layers: vec![layer],
                bounds: shape.bounds,
                shapes: vec![shape],
                item: Item {
                    what: format!(
                        "{kind}{} on {}, length {:.4} mm",
                        net_text(&t.net),
                        t.layer,
                        length
                    ),
                    at,
                    part: None,
                    pad: None,
                    net: t.net.clone(),
                },
                own_clearance: 0.0,
                anchors: vec![start, end],
                length,
            });
        }

        // A line, arc, circle or polygon drawn on a copper layer is copper of no net, as KiCad has
        // it: checked against everything else, like a pad of no net.
        for (i, g) in art.graphics.iter().enumerate() {
            let Some(layer) = layer_index(&g.layer) else {
                continue;
            };
            let shape = drawn_shape(&g.shape, g.width, g.fill);
            let what = drawn_kind(&g.shape);
            let at = drawn_at(&g.shape);
            let owner = if g.owner.is_empty() {
                String::new()
            } else {
                format!(" of {}", g.owner)
            };
            items.push(Copper {
                kind: Kind::Graphic(i),
                net: None,
                layers: vec![layer],
                bounds: shape.bounds,
                shapes: vec![shape],
                item: Item {
                    what: format!("{what} on {}{owner}", g.layer),
                    at,
                    part: (!g.owner.is_empty()).then(|| g.owner.clone()),
                    pad: None,
                    net: None,
                },
                own_clearance: 0.0,
                anchors: vec![at],
                length: 0.0,
            });
        }

        // A teardrop's fill is copper like a track's, checked against everything else.
        for (i, z) in art.zones.iter().enumerate() {
            if !z.teardrop || z.keepout.is_some() {
                continue;
            }
            for l in &z.layers {
                let Some(layer) = layer_index(l) else {
                    continue;
                };
                let shapes: Vec<Shape> = z
                    .filled
                    .iter()
                    .filter(|(fl, p)| fl == l && p.len() >= 3)
                    .map(|(_, p)| Shape::polygon(p.clone(), 0.0))
                    .collect();
                let Some(at) = shapes.first().map(|s| s.pts[0]) else {
                    continue;
                };
                items.push(Copper {
                    kind: Kind::Teardrop(i),
                    net: z.net.clone(),
                    layers: vec![layer],
                    bounds: bounds_of(&shapes),
                    shapes,
                    item: Item {
                        what: format!("Teardrop{} on {l}", net_text(&z.net)),
                        at,
                        part: None,
                        pad: None,
                        net: z.net.clone(),
                    },
                    own_clearance: 0.0,
                    anchors: vec![at],
                    length: 0.0,
                });
            }
        }

        let mut pours = Vec::new();
        for z in &art.zones {
            if z.keepout.is_some() || z.net.is_none() || z.teardrop {
                continue;
            }
            for l in &z.layers {
                let Some(layer) = layer_index(l) else {
                    continue;
                };
                // The fill the file holds, else the outline the fill would stay inside.
                let filled: Vec<Vec<Pt>> = z
                    .filled
                    .iter()
                    .filter(|(fl, _)| fl == l)
                    .map(|(_, p)| p.clone())
                    .collect();
                let polygons = if filled.is_empty() {
                    z.outlines.clone()
                } else {
                    filled
                };
                pours.push(Pour {
                    layer,
                    net: z.net.clone(),
                    polygons,
                });
            }
        }

        let mut holes = Vec::new();
        for h in drill::holes(art) {
            let (owner, item, label) = if h.via {
                let it = via_item[h.index];
                (Some(it), items[it].item.clone(), "Via")
            } else {
                let pad = &art.pads[h.index];
                let label = if pad.kind == PadKind::Npth {
                    "NPTH pad"
                } else {
                    "PTH pad"
                };
                let item = Item {
                    what: format!("{label} {} of {}", pad.number, pad.part),
                    at: pad.at,
                    part: Some(pad.part.clone()),
                    pad: Some(pad.number.clone()),
                    net: pad.net.clone(),
                };
                (pad_item[h.index], item, label)
            };
            let _ = label;
            let shape = match h.slot_to {
                Some(to) => Shape::capsule(h.at, to, h.diameter / 2.0),
                None => Shape::disc(h.at, h.diameter / 2.0),
            };
            holes.push(Hole {
                shape,
                diameter: h.diameter,
                plated: h.plated,
                owner,
                item,
                at: h.at,
                span: h.span,
            });
        }

        let edge = edge_of(art);

        Model {
            art,
            rules,
            extras,
            bridges_in_footprints,
            layers,
            items,
            pours,
            holes,
            edge,
            via_item,
            judged: std::cell::OnceCell::new(),
            connectivity: std::cell::OnceCell::new(),
        }
    }

    /// The rules a pour is filled with: the check's clearances.
    pub(crate) fn fill_rules(&self) -> crate::plot::Rules {
        crate::plot::Rules {
            edge_clearance: self.rules.copper_edge,
            hole_clearance: Some(self.rules.hole_clearance),
            classes: self
                .rules
                .classes
                .iter()
                .filter(|c| c.clearance.is_some())
                .cloned()
                .collect(),
        }
    }

    /// The fill of every zone of a net on every copper layer, with the copper slivers when the
    /// check judges them; `None` when the board's outline is not closed (`invalid_outline`), so
    /// that no fill can be worked out. Worked out once, for the pour rules and the
    /// connectivity alike.
    pub(crate) fn judged(&self) -> Option<&[crate::connectivity::LayerFill]> {
        self.judged
            .get_or_init(|| {
                if !self
                    .art
                    .zones
                    .iter()
                    .any(|z| z.keepout.is_none() && z.net.is_some() && !z.teardrop)
                {
                    return Some(Vec::new());
                }
                let slivers = self
                    .rules
                    .severity(super::Rule::CopperSliver)
                    .is_some()
                    .then_some(self.rules.track_width);
                crate::connectivity::judged_of(self.art, &self.layers, &self.fill_rules(), slivers)
            })
            .as_deref()
    }

    /// The connectivity of the board's copper, its pours joined through their fill
    /// ([`crate::connectivity`]).
    pub(crate) fn connectivity(&self) -> &crate::connectivity::Connectivity {
        self.connectivity.get_or_init(|| {
            let (pieces, unmeasured) = crate::connectivity::fills_of(self, self.judged());
            crate::connectivity::Connectivity::build(self, pieces, unmeasured)
        })
    }

    pub(crate) fn layer_name(&self, i: usize) -> &str {
        &self.layers[i]
    }

    /// The shape of the opening in the solder mask over a pad on the front (`front`) or the
    /// back, or `None` if the mask covers it.
    pub(crate) fn mask_opening(&self, pad: &Pad, front: bool) -> Vec<Shape> {
        let layer = if front { "F.Mask" } else { "B.Mask" };
        if !pad.layers.iter().any(|l| l == layer) {
            return Vec::new();
        }
        let margin = self.art.pad_mask_margin(pad);
        let mut outline = pads::outline(pad);
        if pad.shape == PadShape::Custom && margin < 0.0 {
            return Vec::new();
        }
        if margin != 0.0 {
            match outline.grow(margin) {
                Ok(Some(o)) => outline = o,
                _ => return Vec::new(),
            }
        }
        outline_shapes(&outline)
    }

    /// The box round every shape of a copper item.
    pub(crate) fn bounds_of(shapes: &[Shape]) -> Bounds {
        bounds_of(shapes)
    }
}

/// A closed path's points with the repeated end dropped.
pub(crate) fn open_ring(mut pts: Vec<Pt>) -> Vec<Pt> {
    if pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 1e-9 {
        pts.pop();
    }
    pts
}

/// Whether the polygons `a` and `b` share area (touching along an edge does not count).
pub(crate) fn overlap_area(a: &[Pt], b: &[Pt]) -> bool {
    const EPS: f64 = 1e-6;
    let strictly_inside = |poly: &[Pt], p: Pt| {
        geom::contains(poly, p) && {
            let s = Shape::ring(poly.to_vec(), 0.0);
            super::shape::gap(&s, &Shape::disc(p, 0.0)).d > EPS
        }
    };
    let samples = |poly: &[Pt]| -> Vec<Pt> {
        let n = poly.len();
        let mut out: Vec<Pt> = poly.to_vec();
        for i in 0..n {
            let (p, q) = (poly[i], poly[(i + 1) % n]);
            out.push(Pt::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0));
        }
        let (sx, sy) = poly.iter().fold((0.0, 0.0), |s, p| (s.0 + p.x, s.1 + p.y));
        out.push(Pt::new(sx / n as f64, sy / n as f64));
        out
    };
    if samples(a).into_iter().any(|p| strictly_inside(b, p))
        || samples(b).into_iter().any(|p| strictly_inside(a, p))
    {
        return true;
    }
    // Edges that cross each other properly.
    let (na, nb) = (a.len(), b.len());
    for i in 0..na {
        let (p0, p1) = (a[i], a[(i + 1) % na]);
        for j in 0..nb {
            let (q0, q1) = (b[j], b[(j + 1) % nb]);
            let (r, s) = (p1 - p0, q1 - q0);
            let denom = r.x * s.y - r.y * s.x;
            if denom.abs() < 1e-12 {
                continue;
            }
            let qp = q0 - p0;
            let t = (qp.x * s.y - qp.y * s.x) / denom;
            let u = (qp.x * r.y - qp.y * r.x) / denom;
            if t > EPS && t < 1.0 - EPS && u > EPS && u < 1.0 - EPS {
                return true;
            }
        }
    }
    false
}
