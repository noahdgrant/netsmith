//! What a board looks like, read from its `.kicad_pcb`: the pads, vias, tracks, zones,
//! drawings and text on every layer, all in board coordinates, ready for the Gerber and
//! drill writers. Nothing here depends on KiCad or on the other netsmith crates; the file
//! is the whole truth about the board.
//!
//! A footprint on the back of the board is stored by KiCad already mirrored and on the
//! other face's layers, so a point of a footprint is `at + turn(local)` whichever face it
//! is on. Angles of pads and of text are absolute (the footprint's turn is in them).
//!
//! It is the only reader of the board for plotting (ADR 0034), so a board ported from KiCad plots
//! as well as one netsmith wrote. It reads every pad shape KiCad has, with the footprint's turn,
//! drill, margins, zone connection and clearance, vias, tracks and arcs, zones with their rule
//! areas and teardrops, drawings and text, the origin and the mask settings. What it cannot make it refuses
//! with the pad, via or zone named: a pad with a `padstack`, a via whose layers are not copper layers of
//! the board, a zone filled in hatch mode. A blind or a buried via (KiCad's `blind` and `micro`,
//! issue #1015) is read with the layers it ends on, and is copper on those and the layers between. A custom pad's curve is drawn as straight pieces, and the box and direction KiCad
//! keeps for the pad's number are not copper.

use crate::geom::{Arc, Pt};
use netsmith_sexp::Sexp;

#[derive(Debug, PartialEq)]
pub enum ArtworkError {
    Parse(String),
    NotABoard,
    /// Something the file says that the writers cannot make; names what and where.
    Unsupported(String),
    /// A number or list the file should hold and does not.
    Malformed(String),
}

impl std::fmt::Display for ArtworkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(m) => write!(f, "cannot read the .kicad_pcb file: {m}"),
            Self::NotABoard => write!(
                f,
                "the file is not a KiCad board: it has no `(kicad_pcb` list"
            ),
            Self::Unsupported(m) => write!(f, "{m}"),
            Self::Malformed(m) => write!(f, "the board file is malformed: {m}"),
        }
    }
}

impl std::error::Error for ArtworkError {}

/// The shape of a pad as the file names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadShape {
    Circle,
    Rect,
    Oval,
    RoundRect,
    Trapezoid,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadKind {
    Smd,
    /// A plated hole with a pad round it.
    Thru,
    /// A hole with no plating.
    Npth,
    /// An edge connector pad (no hole, no mask by default, copper only).
    Connect,
}

/// How a zone or a pad says the pad joins a zone of its net.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connect {
    /// Thermal relief: spokes through a gap.
    Thermal,
    /// Solid copper.
    Solid,
    /// No connection: the pad keeps the clearance like any other net.
    None,
    /// Thermal relief for through-hole pads, solid for surface-mount.
    ThruHoleOnly,
}

/// One drawing primitive of a custom pad, in the pad's own frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    Line {
        a: Pt,
        b: Pt,
        width: f64,
    },
    Arc {
        arc: Arc,
        width: f64,
    },
    Circle {
        centre: Pt,
        radius: f64,
        width: f64,
        fill: bool,
    },
    Poly {
        points: Vec<Pt>,
        width: f64,
        fill: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    /// The footprint's designator.
    pub part: String,
    pub number: String,
    /// What the pad's function is called in the footprint (`pinfunction`), if it is.
    pub function: Option<String>,
    pub net: Option<String>,
    pub kind: PadKind,
    pub shape: PadShape,
    /// Centre on the board.
    pub at: Pt,
    /// Turn on the board in degrees (the footprint's turn is in it).
    pub angle: f64,
    /// Width and height in the pad's own frame, before the turn.
    pub size: (f64, f64),
    /// Corner radius over the shorter side, for a rounded rectangle.
    pub roundrect_ratio: f64,
    /// A trapezoid's `rect_delta`: how far the ends of each side are moved.
    pub rect_delta: (f64, f64),
    /// Chamfered corners of a rectangle or rounded rectangle: the ratio of the shorter side
    /// and the corners (`top_left`, `top_right`, `bottom_left`, `bottom_right`).
    pub chamfer_ratio: f64,
    pub chamfer: [bool; 4],
    pub primitives: Vec<Primitive>,
    /// The anchor of a custom pad: `Circle` or `Rect`.
    pub anchor_rect: bool,
    pub drill: Option<Drill>,
    /// Layers the pad is on, expanded (`*.Cu` is every copper layer of the board).
    pub layers: Vec<String>,
    /// The mask margin that holds for the pad: its own `solder_mask_margin`, else its
    /// footprint's.
    pub mask_margin: Option<f64>,
    /// Whether `mask_margin` is the pad's own (not its footprint's), and the footprint's
    /// margin, which the pad falls back to. The cross-check needs the difference (ADR 0034).
    pub own_mask_margin: bool,
    pub footprint_mask_margin: Option<f64>,
    pub paste_margin: Option<f64>,
    pub paste_ratio: Option<f64>,
    pub zone_connect: Option<Connect>,
    /// `thermal_bridge_angle` of the pad: the turn of its thermal spokes, in degrees, from the
    /// pad's own axes. `None` when the file says nothing, which KiCad reads as 45 for a circle
    /// and 90 (along the axes) for any other shape ([`Pad::spoke_angle`]).
    pub thermal_angle: Option<f64>,
    /// `thermal_bridge_width` of the pad: the width of its thermal spokes, in mm, which KiCad's
    /// filler takes over the zone's (issue #1276, a pin's `.spoke_width`). `None` when the file
    /// says nothing: the zone's.
    pub thermal_bridge: Option<f64>,
    pub remove_unused_layers: bool,
    /// The pad's own clearance, which a zone keeps if it is larger than its own.
    pub clearance: Option<f64>,
}

/// Whether a pad on `layers` (KiCad's names: `F.Cu`, `In1.Cu`, `*.Cu`, `F&B.Cu`) is a
/// **terminal pad**: one on a copper layer. A paste aperture drawn as a pad (paste and no
/// copper: the windows of an exposed pad) is none, nor is an opening of the mask alone.
///
/// What counts or measures the terminals of a part asks this: a count of pads, a pitch, an
/// escape, a distance to a pad. What makes the board's files and pictures keeps every pad: the
/// paste and mask layers and their Gerbers, the paste openings over an exposed pad, the board
/// file, the drawings. A hole with no plating may list copper layers: a caller that means a
/// connection leaves it out by its kind.
pub fn is_terminal_pad<S: AsRef<str>>(layers: &[S]) -> bool {
    layers.iter().any(|l| l.as_ref().ends_with(".Cu"))
}

impl Pad {
    /// Whether the pad is a terminal pad ([`is_terminal_pad`]): not a paste aperture.
    pub fn is_terminal(&self) -> bool {
        is_terminal_pad(&self.layers)
    }

    /// The centre of the pad's hole on the board: the copper's centre less the drill's
    /// offset, turned with the pad. `None` for a pad with no hole.
    pub fn hole_at(&self) -> Option<Pt> {
        let d = self.drill.as_ref()?;
        Some(self.at - d.offset.rotate(self.angle))
    }

    /// The turn of the pad's thermal spokes from its own axes, in degrees, as KiCad has it:
    /// the pad's `thermal_bridge_angle`, else 45 for a circle (and for a custom pad with a
    /// circular anchor) and 90 for every other shape, so that the spokes of a round pad run
    /// diagonally and those of any other pad along its axes (KiCad 9, `parsePAD`).
    pub fn spoke_angle(&self) -> f64 {
        self.thermal_angle.unwrap_or(match self.shape {
            PadShape::Circle => 45.0,
            PadShape::Custom if !self.anchor_rect => 45.0,
            _ => 90.0,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drill {
    /// Diameter of a round hole, or width and length of a slot.
    pub width: f64,
    pub length: f64,
    /// How far the pad's copper lies from its hole, in the pad's frame before its turn: the
    /// file's `(offset x y)`. The file's pad `(at ...)` is the hole and the copper is there
    /// plus this, turned with the pad (KiCad's `PAD::ShapePos`); [`Pad::at`] is the copper's
    /// centre and [`Pad::hole_at`] the hole's.
    pub offset: Pt,
}

impl Drill {
    pub fn is_slot(&self) -> bool {
        (self.length - self.width).abs() > 1e-9
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Via {
    pub at: Pt,
    pub diameter: f64,
    pub drill: f64,
    pub net: Option<String>,
    /// Whether solder mask covers the via on the front and on the back.
    pub tented: (bool, bool),
    /// A blind or a buried via's first and last layer, as places in [`Artwork::copper`] (the upper
    /// first); `None` for a through via (issue #1015).
    pub span: Option<(usize, usize)>,
    /// Whether it is KiCad's `micro` via, which an HDI process drills by laser.
    pub micro: bool,
}

impl Via {
    /// Whether its copper is on the copper layer at place `layer` of [`Artwork::copper`].
    pub fn on(&self, layer: usize) -> bool {
        self.span.is_none_or(|(a, b)| a <= layer && layer <= b)
    }

    /// Whether it and `other` share a copper layer, so that their holes meet in the board.
    pub fn meets(&self, other: &Via) -> bool {
        match (self.span, other.span) {
            (Some((a0, a1)), Some((b0, b1))) => a0 <= b1 && b0 <= a1,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TrackShape {
    Line(Pt, Pt),
    Arc(Arc),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub shape: TrackShape,
    pub width: f64,
    pub layer: String,
    pub net: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keepout {
    pub tracks: bool,
    pub vias: bool,
    pub pads: bool,
    pub copperpour: bool,
    pub footprints: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub net: Option<String>,
    pub layers: Vec<String>,
    /// The zone's outline: its first `(polygon`, which KiCad writes as the outline (none for a
    /// zone with no polygon).
    pub outlines: Vec<Vec<Pt>>,
    /// Its holes: each further `(polygon`, which KiCad writes as a cutout of the outline.
    pub holes: Vec<Vec<Pt>>,
    /// Its priority (`(priority N)`, 0 when the file gives none): where two zones of one layer
    /// overlap, the higher one has the area (see `crate::fill`).
    pub priority: u32,
    /// The fill the file already holds: `(layer, polygon)`. Of a zone of the board in a file
    /// netsmith wrote (`(generator "netsmith")`), only a teardrop's: the fill netsmith writes into
    /// its pours and planes (issue #1184) is the one [`crate::fill`] makes again from the zone,
    /// so a board `fab` wrote is read as the board it was written from. A file KiCad saved says
    /// `pcbnew`, and its fill, netsmith's or KiCad's refill, is the copper as it is.
    pub filled: Vec<(String, Vec<Pt>)>,
    /// A rule area, not a pour.
    pub keepout: Option<Keepout>,
    /// The designator of the footprint that carries it, empty for a zone of the board.
    pub owner: String,
    pub clearance: f64,
    pub min_thickness: f64,
    pub connect: Connect,
    pub thermal_gap: f64,
    pub thermal_bridge: f64,
    /// What the fill does with a piece that touches no copper of the zone's net.
    pub islands: Islands,
    pub name: String,
    /// A teardrop (`(attr (teardrop ...))`, KiCad 9's own mark): copper that widens a track
    /// where it meets a pad or a via. Its fill is the copper; the check sees it as copper of its
    /// net, and pours of other nets keep their clearance from it.
    pub teardrop: bool,
}

/// What a zone's fill does with a copper island, a piece of its fill that touches no copper of its net
/// (KiCad's `island_removal_mode` and `island_area_min`, in the zone's `(fill`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Islands {
    /// Removed (mode 0, KiCad's default).
    Remove,
    /// Kept (mode 1).
    Keep,
    /// Removed when smaller than this many mm² (mode 2).
    RemoveBelow(f64),
}

/// A line, arc, circle or polygon drawn on a layer.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Line(Pt, Pt),
    Arc(Arc),
    Circle { centre: Pt, radius: f64 },
    Poly(Vec<Pt>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Graphic {
    pub layer: String,
    /// The designator of the footprint that draws it, empty for a drawing of the board.
    pub owner: String,
    pub shape: Shape,
    pub width: f64,
    pub fill: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Centre,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Centre,
    Bottom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub layer: String,
    /// With the variables of its footprint (`${REFERENCE}`) already put in.
    pub text: String,
    pub at: Pt,
    /// Absolute turn in degrees.
    pub angle: f64,
    /// Width and height of a character (the file writes the height first).
    pub size: (f64, f64),
    pub thickness: f64,
    pub mirror: bool,
    pub italic: bool,
    pub h: HAlign,
    pub v: VAlign,
    /// Where it was found, for messages: `R1` or `the board`.
    pub owner: String,
}

/// Where a footprint sits, and what the bill of materials and the placement file read of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Footprint {
    pub part: String,
    /// `Library:Name`, as the file writes the footprint.
    pub footprint: String,
    pub at: Pt,
    /// The orientation as the file writes it, which turns the footprint's frame.
    pub angle: f64,
    /// On the back of the board.
    pub back: bool,
    /// Not fitted: the footprint's `attr` says `dnp` (what a part that is not fitted is
    /// written as, issue #1273), so its pads are not soldered.
    pub not_fitted: bool,
    /// Each property the file gives a text, by name (`Reference`, `Value`, `LCSC Part #`...),
    /// the last of a name that is given twice.
    pub properties: std::collections::BTreeMap<String, String>,
    /// The footprint's `attr` says `exclude_from_bom`.
    pub exclude_from_bom: bool,
    /// The footprint's `attr` says `board_only`.
    pub board_only: bool,
    /// The footprint's `attr` says `smd`.
    pub smd: bool,
    /// The footprint's `attr` says `through_hole`.
    pub through_hole: bool,
}

impl Footprint {
    /// The turn as `.place.rotation` says it, in degrees from 0 to 360. On the front it is the
    /// file's orientation. On the back it is that less a half turn: netsmith mirrors a back part
    /// in x in its own frame and then turns it, where KiCad's flip mirrors it in y, which is a
    /// mirror in x and a half turn (#553).
    pub fn turn(&self) -> f64 {
        let half = if self.back { 180.0 } else { 0.0 };
        (self.angle - half).rem_euclid(360.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Artwork {
    /// Copper layers from the front to the back, in the file's stack order.
    pub copper: Vec<String>,
    /// The drill/place origin if the board sets one, else (0, 0).
    pub origin: Pt,
    /// Whether the board sets the drill/place origin (`aux_axis_origin`).
    pub origin_set: bool,
    pub mask_margin: f64,
    pub paste_margin: f64,
    pub paste_ratio: f64,
    pub tent_front: bool,
    pub tent_back: bool,
    pub pads: Vec<Pad>,
    pub vias: Vec<Via>,
    pub tracks: Vec<Track>,
    pub zones: Vec<Zone>,
    pub graphics: Vec<Graphic>,
    pub texts: Vec<Text>,
    pub footprints: Vec<Footprint>,
    /// The board's thickness in mm (`(general (thickness ...))`), if the file gives it.
    pub thickness: Option<f64>,
    /// The layers of the board setup's stackup (`(setup (stackup ...))`), top to bottom, each
    /// with its type (`copper`, `core`, `prepreg`, `Top Solder Mask`...) and its thickness in
    /// mm (the sum of its sublayers; 0 for a layer with none, as the silkscreen and the
    /// paste). Empty when the file has no stackup.
    pub stackup: Vec<StackupLayer>,
    /// Things in the file the writers leave out, said in the notes.
    pub skipped: Vec<String>,
}

/// A layer of the stackup a board file states.
#[derive(Debug, Clone, PartialEq)]
pub struct StackupLayer {
    pub name: String,
    pub kind: String,
    pub thickness: f64,
}

impl Artwork {
    /// The height of each copper layer in the board, in mm from its top: from its stackup, or
    /// its thickness (1.6 mm when the file gives none) shared evenly between the layers. What a
    /// via's barrel is measured by (`board resistance`, the track drop, `via_current`).
    pub fn copper_heights(&self) -> Vec<f64> {
        let n = self.copper.len();
        let mut at = Vec::new();
        let mut z = 0.0;
        for l in &self.stackup {
            if l.kind == "copper" {
                at.push(z + l.thickness / 2.0);
            }
            z += l.thickness;
        }
        if at.len() == n && n > 1 {
            return at;
        }
        let thickness = self.thickness.unwrap_or(1.6);
        (0..n)
            .map(|l| thickness * l as f64 / (n.max(2) - 1) as f64)
            .collect()
    }

    /// How far the solder mask opening over `pad` reaches past its copper: the pad's own
    /// margin, else its footprint's, else the board's.
    pub fn pad_mask_margin(&self, pad: &Pad) -> f64 {
        pad.mask_margin.unwrap_or(self.mask_margin)
    }

    pub fn parse(src: &str) -> Result<Artwork, ArtworkError> {
        let root = Sexp::parse(src).map_err(|e| ArtworkError::Parse(e.to_string()))?;
        Self::from_sexp(&root)
    }

    /// [`Artwork::parse`] of a board file already read into its tree, or built as one in
    /// memory (`netsmith_pcb::copper_of` does, with no file and no text in between).
    pub fn from_sexp(root: &Sexp) -> Result<Artwork, ArtworkError> {
        if root.head() != Some("kicad_pcb") {
            return Err(ArtworkError::NotABoard);
        }
        Reader::new(root)?.read()
    }

    /// Whether `pad` has copper on `layer`: it is on the layer, unless it is a hole with no
    /// copper round it (a mounting hole whose pad is no larger than its drill), or it
    /// removes its unused inner layers and nothing of its net reaches it on this one
    /// (a track ending on the pad or a zone of the net over its centre).
    /// Whether a via has copper on the copper layer named `layer`: a through via on every one,
    /// a blind or buried via on its own (issue #1015).
    pub fn via_on(&self, via: &Via, layer: &str) -> bool {
        match self.copper.iter().position(|c| c == layer) {
            Some(at) => via.on(at),
            None => via.span.is_none(),
        }
    }

    pub fn pad_copper_on(&self, pad: &Pad, layer: &str) -> bool {
        if !pad.layers.iter().any(|l| l == layer) {
            return false;
        }
        if pad.size.0 <= 0.0 || pad.size.1 <= 0.0 {
            return false;
        }
        if pad.kind == PadKind::Npth
            && let Some(d) = &pad.drill
            && d.width >= pad.size.0 - 1e-9
            && d.length >= pad.size.1 - 1e-9
        {
            return false;
        }
        let inner = self.copper.first().map(String::as_str) != Some(layer)
            && self.copper.last().map(String::as_str) != Some(layer);
        if pad.remove_unused_layers && inner && pad.kind != PadKind::Npth {
            let reach = pad.size.0.max(pad.size.1) / 2.0;
            let by_track = self.tracks.iter().any(|t| {
                t.layer == layer
                    && t.net == pad.net
                    && match &t.shape {
                        TrackShape::Line(a, b) => {
                            a.dist(pad.at) <= reach || b.dist(pad.at) <= reach
                        }
                        TrackShape::Arc(a) => {
                            a.start.dist(pad.at) <= reach || a.end.dist(pad.at) <= reach
                        }
                    }
            });
            let by_zone = self.zones.iter().any(|z| {
                z.keepout.is_none()
                    && !z.teardrop
                    && z.net == pad.net
                    && z.layers.iter().any(|l| l == layer)
                    && z.outlines.iter().any(|o| crate::geom::contains(o, pad.at))
            });
            return by_track || by_zone;
        }
        true
    }
}

fn num(s: Option<&Sexp>, what: &str) -> Result<f64, ArtworkError> {
    s.and_then(Sexp::text)
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| ArtworkError::Malformed(format!("{what} is not a number")))
}

/// `(head x y)` as a point.
fn point(node: &Sexp, what: &str) -> Result<Pt, ArtworkError> {
    Ok(Pt::new(
        num(node.items().get(1), what)?,
        num(node.items().get(2), what)?,
    ))
}

fn child_point(node: &Sexp, name: &str, what: &str) -> Result<Option<Pt>, ArtworkError> {
    node.find(name).map(|c| point(c, what)).transpose()
}

fn child_num(node: &Sexp, name: &str) -> Option<f64> {
    node.find(name)?.items().get(1)?.text()?.parse().ok()
}

/// A flag written `(name yes)`, `(name no)` or just `(name)`.
fn flag(node: &Sexp, name: &str) -> Option<bool> {
    let c = node.find(name)?;
    Some(!matches!(c.items().get(1).and_then(Sexp::text), Some("no")))
}

/// The stroke width of a drawing: `(stroke (width w))` or the older `(width w)`.
fn stroke_width(node: &Sexp) -> f64 {
    node.find("stroke")
        .and_then(|s| child_num(s, "width"))
        .or_else(|| child_num(node, "width"))
        .unwrap_or(0.0)
}

/// Whether a drawing is filled: `(fill yes)`, `(fill solid)`, or the older `(fill solid)`.
fn is_filled(node: &Sexp) -> bool {
    matches!(
        node.find("fill")
            .and_then(|f| f.items().get(1))
            .and_then(Sexp::text),
        Some("yes" | "solid")
    )
}

/// `(zone_connect n)` of a pad or a footprint: 0 none, 1 thermal, 2 solid, 3 thermal for
/// through-hole pads only.
fn zone_connect_of(node: &Sexp) -> Option<Connect> {
    match child_num(node, "zone_connect") {
        Some(0.0) => Some(Connect::None),
        Some(1.0) => Some(Connect::Thermal),
        Some(2.0) => Some(Connect::Solid),
        Some(3.0) => Some(Connect::ThruHoleOnly),
        _ => None,
    }
}

fn layer_of(node: &Sexp) -> String {
    node.find("layer")
        .and_then(|l| l.items().get(1)?.text())
        .unwrap_or("")
        .to_string()
}

fn points_of(node: &Sexp, what: &str) -> Result<Vec<Pt>, ArtworkError> {
    let Some(pts) = node.find("pts") else {
        return Err(ArtworkError::Malformed(format!("{what} has no (pts")));
    };
    outline_in_order(pts, what)
}

/// The points of a `(pts ...)` list in the order the file has them, where an
/// `(arc (start ..) (mid ..) (end ..))` among the `(xy ..)` is read as points no further than
/// [`crate::geom::ARC_ERROR`] from it, from its start to its end (a zone's outline can hold
/// arcs, issue #1299). An arc whose three points lie on a line is its two ends. An arc starting
/// where the point before it ended does not repeat that point.
fn outline_in_order(pts: &Sexp, what: &str) -> Result<Vec<Pt>, ArtworkError> {
    let mut out: Vec<Pt> = Vec::new();
    for item in pts.args() {
        match item.head() {
            Some("xy") => out.push(point(item, what)?),
            Some("arc") => {
                let at = |name: &str| {
                    child_point(item, name, what)?.ok_or_else(|| {
                        ArtworkError::Malformed(format!("an arc of {what} has no ({name}"))
                    })
                };
                let (s, m, e) = (at("start")?, at("mid")?, at("end")?);
                // A circle is drawn as one arc whose start is its end and whose `mid` is
                // opposite: the circle on that diameter (a full turn, as `Arc::sweep` has it).
                let arc = if s.dist(e) < 1e-9 && s.dist(m) > 1e-9 {
                    Some(Arc {
                        start: s,
                        end: s,
                        centre: Pt::new((s.x + m.x) / 2.0, (s.y + m.y) / 2.0),
                        radius: s.dist(m) / 2.0,
                        ccw: true,
                    })
                } else {
                    Arc::through(s, m, e)
                };
                let flat = arc.map_or_else(|| vec![s, e], |arc| arc.points());
                let skip = usize::from(out.last().is_some_and(|p| p.dist(s) < 1e-6));
                out.extend(flat.into_iter().skip(skip));
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The points of a KiCad `(pts ...)` list that may hold arcs, as [`Artwork`] reads a zone's
/// outline: `None` when a point or an arc of it has no numbers. Public for the footprint
/// reader of the board model, which reads a library's keepout the same way (issue #1299).
pub fn outline_points(pts: &Sexp) -> Option<Vec<Pt>> {
    outline_in_order(pts, "an outline").ok()
}

/// How a text is written: what the `(effects ...)` of a text or text box say.
struct FontStyle {
    size: (f64, f64),
    thickness: f64,
    mirror: bool,
    italic: bool,
    h: HAlign,
    v: VAlign,
}

fn font_style(effects: Option<&Sexp>) -> Result<FontStyle, ArtworkError> {
    let font = effects.and_then(|e| e.find("font"));
    // KiCad writes `(size HEIGHT WIDTH)`; a text's size here is (width, height). A text whose
    // two numbers differ is drawn so (measured with KiCad 9's Gerbers, issue #1186).
    let size = font
        .and_then(|f| f.find("size"))
        .map(|s| -> Result<(f64, f64), ArtworkError> {
            let height = num(s.items().get(1), "a text's size")?;
            let width = match s.items().get(2) {
                Some(_) => num(s.items().get(2), "a text's size")?,
                None => height,
            };
            Ok((width, height))
        })
        .transpose()?
        .unwrap_or((1.0, 1.0));
    let thickness = font
        .and_then(|f| child_num(f, "thickness"))
        .unwrap_or(size.1 * 0.15);
    let justify: Vec<&str> = effects
        .and_then(|e| e.find("justify"))
        .map(|j| j.items().iter().skip(1).filter_map(Sexp::text).collect())
        .unwrap_or_default();
    Ok(FontStyle {
        size,
        thickness,
        mirror: justify.contains(&"mirror"),
        italic: font.is_some_and(|f| {
            f.items().iter().any(|i| i.text() == Some("italic")) || flag(f, "italic") == Some(true)
        }),
        h: if justify.contains(&"left") {
            HAlign::Left
        } else if justify.contains(&"right") {
            HAlign::Right
        } else {
            HAlign::Centre
        },
        v: if justify.contains(&"top") {
            VAlign::Top
        } else if justify.contains(&"bottom") {
            VAlign::Bottom
        } else {
            VAlign::Centre
        },
    })
}

struct Reader<'a> {
    root: &'a Sexp,
    copper: Vec<String>,
    nets: std::collections::BTreeMap<i64, String>,
    out: Artwork,
    /// Whether netsmith wrote the file (its `generator`), whose fill of a zone of the board
    /// is read as none ([`Zone::filled`]).
    ours: bool,
}

/// A footprint's place on the board.
struct Frame {
    at: Pt,
    angle: f64,
    part: String,
    value: String,
    footprint: String,
    /// What the footprint says for all its pads that a pad does not say itself.
    mask_margin: Option<f64>,
    paste_margin: Option<f64>,
    paste_ratio: Option<f64>,
    clearance: Option<f64>,
    zone_connect: Option<Connect>,
}

impl Frame {
    fn world(&self, local: Pt) -> Pt {
        self.at + local.rotate(self.angle)
    }
}

impl<'a> Reader<'a> {
    fn new(root: &'a Sexp) -> Result<Self, ArtworkError> {
        let copper: Vec<String> = root
            .find("layers")
            .map(|l| {
                l.items()
                    .iter()
                    .filter_map(|e| e.items().get(1)?.text())
                    .filter(|n| n.ends_with(".Cu"))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let mut nets = std::collections::BTreeMap::new();
        for n in root.find_all("net") {
            if let (Some(i), Some(name)) = (
                n.items()
                    .get(1)
                    .and_then(Sexp::text)
                    .and_then(|t| t.parse().ok()),
                n.items().get(2).and_then(Sexp::text),
            ) {
                nets.insert(i, name.to_string());
            }
        }
        let setup = root.find("setup");
        let origin_node = setup.and_then(|s| s.find("aux_axis_origin"));
        let origin = origin_node
            .map(|o| point(o, "aux_axis_origin"))
            .transpose()?
            .unwrap_or_default();
        let tenting: Vec<&str> = setup
            .and_then(|s| s.find("tenting"))
            .map(|t| t.items().iter().skip(1).filter_map(Sexp::text).collect())
            .unwrap_or_default();
        let out = Artwork {
            copper: copper.clone(),
            origin,
            origin_set: origin_node.is_some(),
            mask_margin: setup
                .and_then(|s| child_num(s, "pad_to_mask_clearance"))
                .unwrap_or(0.0),
            paste_margin: setup
                .and_then(|s| child_num(s, "pad_to_paste_clearance"))
                .unwrap_or(0.0),
            paste_ratio: setup
                .and_then(|s| child_num(s, "pad_to_paste_clearance_ratio"))
                .unwrap_or(0.0),
            tent_front: tenting.contains(&"front"),
            tent_back: tenting.contains(&"back"),
            pads: Vec::new(),
            vias: Vec::new(),
            tracks: Vec::new(),
            zones: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            footprints: Vec::new(),
            thickness: root.find("general").and_then(|g| child_num(g, "thickness")),
            stackup: setup
                .and_then(|s| s.find("stackup"))
                .map(|st| {
                    st.find_all("layer")
                        .map(|l| StackupLayer {
                            name: l
                                .items()
                                .get(1)
                                .and_then(Sexp::text)
                                .unwrap_or_default()
                                .to_string(),
                            kind: l
                                .find("type")
                                .and_then(|t| t.items().get(1)?.text())
                                .unwrap_or_default()
                                .to_string(),
                            thickness: l
                                .find_all("thickness")
                                .filter_map(|t| t.items().get(1)?.text()?.parse::<f64>().ok())
                                .sum(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            skipped: Vec::new(),
        };
        let ours = root
            .find("generator")
            .and_then(|g| g.items().get(1)?.text())
            == Some("netsmith");
        Ok(Self {
            root,
            copper,
            nets,
            out,
            ours,
        })
    }

    fn net_name(&self, node: &Sexp) -> Option<String> {
        let n = node.find("net")?;
        if let Some(name) = n.items().get(2).and_then(Sexp::text) {
            return Some(name).filter(|n| !n.is_empty()).map(str::to_string);
        }
        // KiCad 10 writes the name alone, `(net "GND")`, and has no table of numbered nets;
        // KiCad 9 and older write the number alone on tracks and vias, `(net 3)`.
        let first = n.items().get(1)?.text()?;
        match first.parse::<i64>().ok().and_then(|i| self.nets.get(&i)) {
            Some(name) => Some(name).filter(|n| !n.is_empty()).cloned(),
            None if self.nets.is_empty() => {
                Some(first).filter(|n| !n.is_empty()).map(str::to_string)
            }
            None => None,
        }
    }

    fn read(mut self) -> Result<Artwork, ArtworkError> {
        let root = self.root;
        for item in root.items().iter().skip(1) {
            match item.head() {
                Some("footprint") => self.footprint(item)?,
                Some("segment") => {
                    let track = Track {
                        shape: TrackShape::Line(
                            child_point(item, "start", "a segment's start")?.unwrap_or_default(),
                            child_point(item, "end", "a segment's end")?.unwrap_or_default(),
                        ),
                        width: child_num(item, "width").unwrap_or(0.0),
                        layer: layer_of(item),
                        net: self.net_name(item),
                    };
                    self.out.tracks.push(track);
                }
                Some("arc") => {
                    let at = |name: &str| child_point(item, name, "a track arc");
                    let (s, m, e) = (
                        at("start")?.unwrap_or_default(),
                        at("mid")?.unwrap_or_default(),
                        at("end")?.unwrap_or_default(),
                    );
                    let shape = match Arc::through(s, m, e) {
                        Some(arc) => TrackShape::Arc(arc),
                        None => TrackShape::Line(s, e),
                    };
                    let track = Track {
                        shape,
                        width: child_num(item, "width").unwrap_or(0.0),
                        layer: layer_of(item),
                        net: self.net_name(item),
                    };
                    self.out.tracks.push(track);
                }
                Some("via") => self.via(item)?,
                Some("zone") => {
                    self.zone(item)?;
                    if self.ours
                        && let Some(z) = self.out.zones.last_mut().filter(|z| !z.teardrop)
                    {
                        z.filled.clear();
                    }
                }
                Some(h) if h.starts_with("gr_") => self.drawing(item, None)?,
                _ => {}
            }
        }
        Ok(self.out)
    }

    fn via(&mut self, item: &Sexp) -> Result<(), ArtworkError> {
        let at = child_point(item, "at", "a via")?.unwrap_or_default();
        let diameter = child_num(item, "size").unwrap_or(0.0);
        let layers: Vec<&str> = item
            .find("layers")
            .map(|l| l.items().iter().skip(1).filter_map(Sexp::text).collect())
            .unwrap_or_default();
        let kind = item.items().get(1).and_then(Sexp::text);
        let place = |l: &str| self.copper.iter().position(|c| c == l);
        let ends = match layers.as_slice() {
            [a, b] => place(a).zip(place(b)).filter(|(a, b)| a != b),
            _ => None,
        };
        let Some((a, b)) = ends else {
            return Err(ArtworkError::Unsupported(format!(
                "the via at ({}, {}) runs {}, which are not two copper layers of the board",
                at.x,
                at.y,
                layers.join(" to ")
            )));
        };
        let (a, b) = (a.min(b), a.max(b));
        let through = a == 0 && b + 1 == self.copper.len();
        let span = (!through).then_some((a, b));
        // A via's own `(tenting front back)` (or `none`) replaces the board's.
        let tent = |name: &str, board: bool| match item.find("tenting") {
            Some(t) => t.items().iter().skip(1).any(|a| a.text() == Some(name)),
            None => board,
        };
        let via = Via {
            at,
            diameter,
            drill: child_num(item, "drill").unwrap_or(0.0),
            net: self.net_name(item),
            tented: (
                tent("front", self.out.tent_front),
                tent("back", self.out.tent_back),
            ),
            span,
            micro: kind == Some("micro"),
        };
        self.out.vias.push(via);
        Ok(())
    }

    fn zone(&mut self, item: &Sexp) -> Result<(), ArtworkError> {
        let named: Vec<String> = match item.find("layers") {
            Some(l) => l
                .items()
                .iter()
                .skip(1)
                .filter_map(Sexp::text)
                .map(str::to_string)
                .collect(),
            None => vec![layer_of(item)],
        };
        // KiCad's shorthands for copper layers: `F&B.Cu` is both outer ones, `*.Cu` every one.
        let mut layers = Vec::new();
        for l in named {
            match l.as_str() {
                "F&B.Cu" => layers.extend(["F.Cu".to_string(), "B.Cu".to_string()]),
                "*.Cu" => layers.extend(self.copper.iter().cloned()),
                _ => layers.push(l),
            }
        }
        let keepout = item.find("keepout").map(|k| {
            let not_allowed = |name: &str| {
                k.find(name).and_then(|c| c.items().get(1)?.text()) == Some("not_allowed")
            };
            Keepout {
                tracks: not_allowed("tracks"),
                vias: not_allowed("vias"),
                pads: not_allowed("pads"),
                copperpour: not_allowed("copperpour"),
                footprints: not_allowed("footprints"),
            }
        });
        let name = item
            .find("name")
            .and_then(|n| n.items().get(1)?.text())
            .unwrap_or("")
            .to_string();
        let connect_pads = item.find("connect_pads");
        let connect = match connect_pads
            .and_then(|c| c.items().get(1))
            .and_then(Sexp::text)
        {
            None => Connect::Thermal,
            Some("yes") => Connect::Solid,
            Some("no") => Connect::None,
            Some("thru_hole_only") => Connect::ThruHoleOnly,
            Some(_) => Connect::Thermal,
        };
        let fill = item.find("fill");
        if let Some(mode) = fill
            .and_then(|f| f.find("mode"))
            .and_then(|m| m.items().get(1)?.text())
            && mode != "solid"
        {
            return Err(ArtworkError::Unsupported(format!(
                "the zone {} on {} is filled in `{mode}` mode; only solid fills are supported",
                if name.is_empty() { "(unnamed)" } else { &name },
                layers.join(", ")
            )));
        }
        let mut outlines = item
            .find_all("polygon")
            .map(|p| points_of(p, "a zone's polygon"))
            .collect::<Result<Vec<_>, _>>()?;
        let holes = if outlines.len() > 1 {
            outlines.split_off(1)
        } else {
            Vec::new()
        };
        let mut filled = Vec::new();
        for f in item.find_all("filled_polygon") {
            filled.push((layer_of(f), points_of(f, "a zone's filled polygon")?));
        }
        let zone = Zone {
            net: self.net_name(item),
            layers,
            outlines,
            holes,
            priority: child_num(item, "priority").map_or(0, |p| p.max(0.0) as u32),
            filled,
            keepout,
            owner: String::new(),
            clearance: connect_pads
                .and_then(|c| child_num(c, "clearance"))
                .unwrap_or(0.0),
            min_thickness: child_num(item, "min_thickness").unwrap_or(0.0),
            connect,
            thermal_gap: fill
                .and_then(|f| child_num(f, "thermal_gap"))
                .unwrap_or(0.5),
            thermal_bridge: fill
                .and_then(|f| child_num(f, "thermal_bridge_width"))
                .unwrap_or(0.5),
            islands: match fill.and_then(|f| child_num(f, "island_removal_mode")) {
                Some(1.0) => Islands::Keep,
                Some(2.0) => Islands::RemoveBelow(
                    fill.and_then(|f| child_num(f, "island_area_min"))
                        .unwrap_or(0.0),
                ),
                _ => Islands::Remove,
            },
            name,
            teardrop: item
                .find("attr")
                .is_some_and(|a| a.find("teardrop").is_some()),
        };
        self.out.zones.push(zone);
        Ok(())
    }

    /// A `gr_*` or `fp_*` drawing or text.
    fn drawing(&mut self, item: &Sexp, frame: Option<&Frame>) -> Result<(), ArtworkError> {
        let world = |p: Pt| frame.map_or(p, |f| f.world(p));
        let head = item.head().unwrap_or("");
        let kind = head.split_once('_').map_or(head, |(_, k)| k);
        let width = stroke_width(item);
        let fill = is_filled(item);
        let layer = layer_of(item);
        let pt = |name: &str| -> Result<Pt, ArtworkError> {
            Ok(world(
                child_point(item, name, &format!("a {head}'s {name}"))?.ok_or_else(|| {
                    ArtworkError::Malformed(format!("a {head} on {layer} has no ({name}"))
                })?,
            ))
        };
        let shape = match kind {
            "line" => Shape::Line(pt("start")?, pt("end")?),
            "rect" => {
                // Corners in the drawing's own frame, then put on the board, so that a
                // rectangle in a turned footprint is four corners of a turned shape.
                let local = |name: &str| -> Result<Pt, ArtworkError> {
                    child_point(item, name, &format!("a {head}'s {name}"))?.ok_or_else(|| {
                        ArtworkError::Malformed(format!("a {head} on {layer} has no ({name}"))
                    })
                };
                let (s, e) = (local("start")?, local("end")?);
                Shape::Poly(
                    [s, Pt::new(e.x, s.y), e, Pt::new(s.x, e.y)]
                        .map(world)
                        .to_vec(),
                )
            }
            "circle" => {
                let c = pt("center")?;
                let e = pt("end")?;
                Shape::Circle {
                    centre: c,
                    radius: c.dist(e),
                }
            }
            "arc" => {
                let (s, m, e) = (pt("start")?, pt("mid").or_else(|_| pt("end"))?, pt("end")?);
                match Arc::through(s, m, e) {
                    Some(a) => Shape::Arc(a),
                    None => Shape::Line(s, e),
                }
            }
            "poly" => {
                let points = points_of(item, &format!("a {head}"))?;
                Shape::Poly(points.into_iter().map(world).collect())
            }
            "text" => return self.text(item, frame),
            "text_box" => return self.text_box(item, frame),
            // A cubic Bézier stroked with its width, as straight pieces: each is a line of its
            // own, so the checks and the outline treat a curve as they treat lines.
            "curve" => {
                let pts = points_of(item, &format!("a {head} on {layer}"))?;
                let [a, b, c, d] = pts[..] else {
                    return Err(ArtworkError::Malformed(format!(
                        "a {head} on {layer} has {} points, not 4",
                        pts.len()
                    )));
                };
                let line = bezier_points(world(a), world(b), world(c), world(d));
                let owner = frame.map(|f| f.part.clone()).unwrap_or_default();
                for w in line.windows(2).filter(|w| w[0] != w[1]) {
                    self.out.graphics.push(Graphic {
                        layer: layer.clone(),
                        owner: owner.clone(),
                        shape: Shape::Line(w[0], w[1]),
                        width,
                        fill: false,
                    });
                }
                return Ok(());
            }
            other => {
                self.out
                    .skipped
                    .push(format!("a {head} on {layer} ({other}) is not plotted",));
                return Ok(());
            }
        };
        self.out.graphics.push(Graphic {
            layer,
            owner: frame.map(|f| f.part.clone()).unwrap_or_default(),
            shape,
            width,
            fill,
        });
        Ok(())
    }

    fn text(&mut self, item: &Sexp, frame: Option<&Frame>) -> Result<(), ArtworkError> {
        let head = item.head().unwrap_or("");
        // `(fp_text user "x" ...)` has a kind before the text; `property` has the name.
        let first = if matches!(head, "fp_text" | "property") {
            2
        } else {
            1
        };
        let raw = item.items().get(first).and_then(Sexp::text).unwrap_or("");
        let effects = item.find("effects");
        let hidden = flag(item, "hide").unwrap_or(false)
            || effects.is_some_and(|e| flag(e, "hide").unwrap_or(false));
        if hidden || raw.is_empty() {
            return Ok(());
        }
        let layer = layer_of(item);
        let at_node = item.find("at");
        let local = match at_node {
            Some(a) => point(a, "a text's position")?,
            None => Pt::default(),
        };
        let angle = at_node
            .and_then(|a| a.items().get(3)?.text()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let style = font_style(effects)?;
        let owner = frame.map_or("the board".to_string(), |f| f.part.clone());
        let text = match frame {
            Some(f) => expand(raw, f),
            None => raw.to_string(),
        };
        self.out.texts.push(Text {
            layer,
            text,
            at: frame.map_or(local, |f| f.world(local)),
            angle,
            size: style.size,
            thickness: style.thickness,
            mirror: style.mirror,
            italic: style.italic,
            h: style.h,
            v: style.v,
            owner,
        });
        Ok(())
    }

    /// A `gr_text_box` or `fp_text_box`: its text, broken into lines that fit the box (at the
    /// words, as KiCad does) and justified in it, and its border when it has one.
    fn text_box(&mut self, item: &Sexp, frame: Option<&Frame>) -> Result<(), ArtworkError> {
        let head = item.head().unwrap_or("");
        let world = |p: Pt| frame.map_or(p, |f| f.world(p));
        let layer = layer_of(item);
        let raw = item.items().get(1).and_then(Sexp::text).unwrap_or("");
        // The corners, in the footprint's frame: four of `(pts ...)` for a box that is turned,
        // else the two of `(start ...) (end ...)`.
        let corners: [Pt; 4] = if item.find("pts").is_some() {
            let pts = points_of(item, &format!("a {head} on {layer}"))?;
            let [a, b, c, d] = pts[..] else {
                return Err(ArtworkError::Malformed(format!(
                    "a {head} on {layer} has {} corners, not 4",
                    pts.len()
                )));
            };
            [a, b, c, d]
        } else {
            let need = |name: &str| {
                child_point(item, name, &format!("a {head}'s {name}"))?.ok_or_else(|| {
                    ArtworkError::Malformed(format!("a {head} on {layer} has no ({name}"))
                })
            };
            let (s, e) = (need("start")?, need("end")?);
            [s, Pt::new(e.x, s.y), e, Pt::new(s.x, e.y)]
        };
        let border = match item.find("border") {
            Some(_) => flag(item, "border") == Some(true),
            // A file that says nothing of it (KiCad 8) has a border when it has a stroke.
            None => item.find("stroke").is_some_and(|s| {
                child_num(s, "width").unwrap_or(0.0) > 0.0
                    && s.find("type").and_then(|t| t.items().get(1)?.text()) != Some("none")
            }),
        };
        let width = stroke_width(item);
        let owner = frame.map_or("the board".to_string(), |f| f.part.clone());
        if border {
            self.out.graphics.push(Graphic {
                layer: layer.clone(),
                owner: frame.map(|f| f.part.clone()).unwrap_or_default(),
                shape: Shape::Poly(corners.map(world).to_vec()),
                width,
                fill: false,
            });
        }
        let effects = item.find("effects");
        let hidden = effects.is_some_and(|e| flag(e, "hide").unwrap_or(false));
        let text = match frame {
            Some(f) => expand(raw, f),
            None => raw.to_string(),
        };
        if hidden || text.is_empty() {
            return Ok(());
        }
        let style = font_style(effects)?;
        // A text box's angle is its own turn on a board; in a footprint it is written less the
        // footprint's orientation (unlike a text's).
        let own = child_num(item, "angle").unwrap_or(0.0);
        let angle = own + frame.map_or(0.0, |f| f.angle);
        // The box in the text's own axes: its first side is the text's direction.
        let (w, h) = (corners[0].dist(corners[1]), corners[1].dist(corners[2]));
        let centre = world(Pt::new(
            corners.iter().map(|c| c.x).sum::<f64>() / 4.0,
            corners.iter().map(|c| c.y).sum::<f64>() / 4.0,
        ));
        // The margins left, top, right, bottom; KiCad's own when the file has none is not known
        // here, so a quarter of the text's height stands for it (and the border's half width).
        let default_margin = width / 2.0 + style.size.1 / 4.0;
        let [ml, mt, mr, mb] = match item.find("margins") {
            Some(m) => {
                let n = |i: usize| num(m.items().get(i), "a text box's margins");
                [n(1)?, n(2)?, n(3)?, n(4)?]
            }
            None => [default_margin; 4],
        };
        let inner = (w - ml - mr).max(0.0);
        let wrapped = crate::font::wrap(&text, style.size.0, inner);
        let dx = match style.h {
            HAlign::Left => -w / 2.0 + ml,
            HAlign::Centre => (ml - mr) / 2.0,
            HAlign::Right => w / 2.0 - mr,
        };
        let dy = match style.v {
            VAlign::Top => -h / 2.0 + mt,
            VAlign::Centre => (mt - mb) / 2.0,
            VAlign::Bottom => h / 2.0 - mb,
        };
        self.out.texts.push(Text {
            layer,
            text: wrapped,
            at: centre + Pt::new(dx, dy).rotate(angle),
            angle,
            size: style.size,
            thickness: style.thickness,
            mirror: style.mirror,
            italic: style.italic,
            h: style.h,
            v: style.v,
            owner,
        });
        Ok(())
    }

    fn footprint(&mut self, fp: &Sexp) -> Result<(), ArtworkError> {
        let at_node = fp.find("at");
        let at = at_node
            .map(|a| point(a, "a footprint's position"))
            .transpose()?
            .unwrap_or_default();
        let angle = at_node
            .and_then(|a| a.items().get(3)?.text()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let property = |name: &str| -> String {
            fp.find_all("property")
                .find(|p| p.items().get(1).and_then(Sexp::text) == Some(name))
                .and_then(|p| p.items().get(2)?.text())
                .unwrap_or("")
                .to_string()
        };
        let frame = Frame {
            at,
            angle,
            part: property("Reference"),
            value: property("Value"),
            footprint: fp
                .items()
                .get(1)
                .and_then(Sexp::text)
                .unwrap_or("")
                .to_string(),
            mask_margin: child_num(fp, "solder_mask_margin"),
            paste_margin: child_num(fp, "solder_paste_margin"),
            paste_ratio: child_num(fp, "solder_paste_ratio"),
            clearance: child_num(fp, "clearance"),
            zone_connect: zone_connect_of(fp),
        };
        let attr: Vec<&str> = fp
            .find("attr")
            .map(|a| a.items().iter().skip(1).filter_map(Sexp::text).collect())
            .unwrap_or_default();
        let has = |name: &str| attr.contains(&name);
        self.out.footprints.push(Footprint {
            part: frame.part.clone(),
            footprint: frame.footprint.clone(),
            at,
            angle,
            back: fp.find("layer").and_then(|l| l.items().get(1)?.text()) == Some("B.Cu"),
            not_fitted: has("dnp"),
            properties: fp
                .find_all("property")
                .filter_map(|p| {
                    let name = p.items().get(1)?.text()?;
                    let text = p.items().get(2)?.text()?;
                    Some((name.to_string(), text.to_string()))
                })
                .collect(),
            exclude_from_bom: has("exclude_from_bom"),
            board_only: has("board_only"),
            smd: has("smd"),
            through_hole: has("through_hole"),
        });
        for item in fp.items().iter().skip(2) {
            match item.head() {
                Some("pad") => self.pad(item, &frame)?,
                Some("property") => self.text(item, Some(&frame))?,
                Some(h) if h.starts_with("fp_") => self.drawing(item, Some(&frame))?,
                // A zone inside a footprint (a keepout of the library): a `.kicad_pcb` holds its
                // points in board coordinates, as KiCad saves them (issue #1237), so they are
                // read as they are, not turned and moved with the footprint again.
                Some("zone") => {
                    self.zone(item)?;
                    if let Some(z) = self.out.zones.last_mut() {
                        z.owner = frame.part.clone();
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn pad(&mut self, item: &Sexp, frame: &Frame) -> Result<(), ArtworkError> {
        let items = item.items();
        let number = items.get(1).and_then(Sexp::text).unwrap_or("").to_string();
        let where_ = format!("pad {}.{}", frame.part, number);
        let kind = match items.get(2).and_then(Sexp::text) {
            Some("smd") => PadKind::Smd,
            Some("thru_hole") => PadKind::Thru,
            Some("np_thru_hole") => PadKind::Npth,
            Some("connect") => PadKind::Connect,
            other => {
                return Err(ArtworkError::Unsupported(format!(
                    "{where_} has the type `{}`",
                    other.unwrap_or("")
                )));
            }
        };
        let shape = match items.get(3).and_then(Sexp::text) {
            Some("circle") => PadShape::Circle,
            Some("rect") => PadShape::Rect,
            Some("oval") => PadShape::Oval,
            Some("roundrect") => PadShape::RoundRect,
            Some("trapezoid") => PadShape::Trapezoid,
            Some("custom") => PadShape::Custom,
            other => {
                return Err(ArtworkError::Unsupported(format!(
                    "{where_} has the shape `{}`",
                    other.unwrap_or("")
                )));
            }
        };
        if item.find("padstack").is_some() {
            return Err(ArtworkError::Unsupported(format!(
                "{where_} has a padstack (a different shape on different layers), which is not supported"
            )));
        }
        let at_node = item.find("at");
        let local = at_node
            .map(|a| point(a, &format!("{where_}'s position")))
            .transpose()?
            .unwrap_or_default();
        let angle = at_node
            .and_then(|a| a.items().get(3)?.text()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let size = item
            .find("size")
            .map(|s| -> Result<(f64, f64), ArtworkError> {
                let w = num(s.items().get(1), &format!("{where_}'s size"))?;
                let h = s.items().get(2).map_or(Ok(w), |_| {
                    num(s.items().get(2), &format!("{where_}'s size"))
                })?;
                Ok((w, h))
            })
            .transpose()?
            .unwrap_or((0.0, 0.0));
        let drill = item
            .find("drill")
            .map(|d| -> Result<Drill, ArtworkError> {
                let args: Vec<&Sexp> = d
                    .items()
                    .iter()
                    .skip(1)
                    .filter(|a| a.head().is_none())
                    .collect();
                let (w, l) = if args.is_empty() {
                    // `(drill (offset x y))`: a pad with no hole.
                    (0.0, 0.0)
                } else if args.first().and_then(|a| a.text()) == Some("oval") {
                    (
                        num(args.get(1).copied(), &format!("{where_}'s drill"))?,
                        num(args.get(2).copied(), &format!("{where_}'s drill"))?,
                    )
                } else {
                    let w = num(args.first().copied(), &format!("{where_}'s drill"))?;
                    let l = match args.get(1) {
                        Some(a) => num(Some(a), &format!("{where_}'s drill"))?,
                        None => w,
                    };
                    (w, l)
                };
                Ok(Drill {
                    width: w,
                    length: l,
                    offset: child_point(d, "offset", &format!("{where_}'s drill offset"))?
                        .unwrap_or_default(),
                })
            })
            .transpose()?;
        // The offset moves the copper of a pad with no hole as well: KiCad writes
        // `(drill (offset x y))` for it (issue 1322).
        let offset = drill.map_or(Pt::default(), |d| d.offset);
        let drill = drill.filter(|d| d.width > 0.0);
        let layers = self.expand_layers(
            item.find("layers")
                .map(|l| {
                    l.items()
                        .iter()
                        .skip(1)
                        .filter_map(Sexp::text)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
        );
        let mut chamfer = [false; 4];
        if let Some(c) = item.find("chamfer") {
            for corner in c.items().iter().skip(1).filter_map(Sexp::text) {
                match corner {
                    "top_left" => chamfer[0] = true,
                    "top_right" => chamfer[1] = true,
                    "bottom_left" => chamfer[2] = true,
                    "bottom_right" => chamfer[3] = true,
                    _ => {}
                }
            }
        }
        let primitives = match item.find("primitives") {
            Some(p) => self.primitives(p, &where_)?,
            None => Vec::new(),
        };
        let anchor_rect = item
            .find("options")
            .and_then(|o| o.find("anchor")?.items().get(1)?.text())
            == Some("rect");
        let connect = zone_connect_of(item).or(frame.zone_connect);
        let pad = Pad {
            part: frame.part.clone(),
            number,
            function: item
                .find("pinfunction")
                .and_then(|f| f.items().get(1)?.text())
                .map(str::to_string),
            net: self.net_name(item),
            kind,
            shape,
            // The file's `at` is the hole; the copper is off it by the drill's offset.
            at: frame.world(local) + offset.rotate(angle),
            angle,
            size,
            // KiCad reads a rounded rectangle with no ratio as 0.25.
            roundrect_ratio: child_num(item, "roundrect_rratio").unwrap_or(0.25),
            rect_delta: item
                .find("rect_delta")
                .map(|d| {
                    (
                        num(d.items().get(1), "rect_delta").unwrap_or(0.0),
                        num(d.items().get(2), "rect_delta").unwrap_or(0.0),
                    )
                })
                .unwrap_or((0.0, 0.0)),
            chamfer_ratio: child_num(item, "chamfer_ratio").unwrap_or(0.0),
            chamfer,
            primitives,
            anchor_rect,
            drill,
            layers,
            mask_margin: child_num(item, "solder_mask_margin").or(frame.mask_margin),
            own_mask_margin: child_num(item, "solder_mask_margin").is_some(),
            footprint_mask_margin: frame.mask_margin,
            paste_margin: child_num(item, "solder_paste_margin").or(frame.paste_margin),
            paste_ratio: child_num(item, "solder_paste_margin_ratio").or(frame.paste_ratio),
            zone_connect: connect,
            thermal_angle: child_num(item, "thermal_bridge_angle"),
            thermal_bridge: child_num(item, "thermal_bridge_width").filter(|w| *w > 0.0),
            remove_unused_layers: flag(item, "remove_unused_layers").unwrap_or(false),
            clearance: child_num(item, "clearance").or(frame.clearance),
        };
        let _ = (&frame.value, &frame.footprint);
        self.out.pads.push(pad);
        Ok(())
    }

    fn primitives(&mut self, node: &Sexp, where_: &str) -> Result<Vec<Primitive>, ArtworkError> {
        let mut out = Vec::new();
        for p in node.items().iter().skip(1) {
            let head = p.head().unwrap_or("");
            let width = stroke_width(p);
            let pt = |name: &str| -> Result<Pt, ArtworkError> {
                child_point(p, name, &format!("a {head} in {where_}"))?.ok_or_else(|| {
                    ArtworkError::Malformed(format!("a {head} in {where_} has no ({name}"))
                })
            };
            match head {
                // KiCad's pad editor keeps the box and the direction of the pad's number
                // among the primitives; they are not copper (KiCad skips them too).
                "gr_bbox" | "gr_vector" => continue,
                // A cubic Bézier stroked with its width, as straight pieces.
                "gr_curve" => {
                    let pts = points_of(p, &format!("a gr_curve in {where_}"))?;
                    let [a, b, c, d] = pts[..] else {
                        return Err(ArtworkError::Malformed(format!(
                            "a gr_curve in {where_} has {} points, not 4",
                            pts.len()
                        )));
                    };
                    let line = bezier_points(a, b, c, d);
                    out.extend(line.windows(2).map(|w| Primitive::Line {
                        a: w[0],
                        b: w[1],
                        width,
                    }));
                    continue;
                }
                _ => {}
            }
            out.push(match head {
                "gr_line" => Primitive::Line {
                    a: pt("start")?,
                    b: pt("end")?,
                    width,
                },
                "gr_arc" => {
                    let (s, m, e) = (pt("start")?, pt("mid")?, pt("end")?);
                    match Arc::through(s, m, e) {
                        Some(arc) => Primitive::Arc { arc, width },
                        None => Primitive::Line { a: s, b: e, width },
                    }
                }
                "gr_circle" => {
                    let c = pt("center")?;
                    Primitive::Circle {
                        centre: c,
                        radius: c.dist(pt("end")?),
                        width,
                        fill: is_filled(p),
                    }
                }
                "gr_rect" => {
                    let (a, b) = (pt("start")?, pt("end")?);
                    Primitive::Poly {
                        points: vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)],
                        width,
                        fill: is_filled(p),
                    }
                }
                "gr_poly" => Primitive::Poly {
                    points: points_of(p, &format!("a gr_poly in {where_}"))?,
                    width,
                    fill: is_filled(p),
                },
                other => {
                    return Err(ArtworkError::Unsupported(format!(
                        "{where_} is a custom pad with a `{other}` primitive, which is not supported"
                    )));
                }
            });
        }
        Ok(out)
    }

    /// `*.Cu` is every copper layer of the board, `*.Mask` both masks, `F&B.Cu` the outer
    /// two; named layers stay.
    fn expand_layers(&self, names: Vec<&str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut push = |l: String| {
            if !out.contains(&l) {
                out.push(l);
            }
        };
        for n in names {
            match n {
                "*.Cu" => self.copper.iter().cloned().for_each(&mut push),
                "F&B.Cu" => {
                    if let Some(f) = self.copper.first() {
                        push(f.clone());
                    }
                    if let Some(b) = self.copper.last() {
                        push(b.clone());
                    }
                }
                other if other.starts_with("*.") => {
                    push(format!("F.{}", &other[2..]));
                    push(format!("B.{}", &other[2..]));
                }
                other => push(other.to_string()),
            }
        }
        out
    }
}

/// A footprint's text variables put in: `${REFERENCE}`, `${VALUE}`, `${FOOTPRINT_NAME}`.
fn expand(text: &str, f: &Frame) -> String {
    text.replace("${REFERENCE}", &f.part)
        .replace("${VALUE}", &f.value)
        .replace(
            "${FOOTPRINT_NAME}",
            f.footprint.rsplit(':').next().unwrap_or(&f.footprint),
        )
}

/// Points along the cubic Bézier curve with control points `a`, `b`, `c` and `d`, from `a`
/// to `d`: at least eight pieces, and one for each twentieth of a millimetre of the control
/// polygon, which bounds the curve's length. Public for the board model's builder of the
/// artwork (`netsmith_pcb`'s `Routed::artwork`), which draws a footprint's curves so.
pub fn bezier_points(a: Pt, b: Pt, c: Pt, d: Pt) -> Vec<Pt> {
    let polygon = a.dist(b) + b.dist(c) + c.dist(d);
    let n = ((polygon / 0.05).ceil() as usize).clamp(8, 1024);
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            Pt::new(
                k0 * a.x + k1 * b.x + k2 * c.x + k3 * d.x,
                k0 * a.y + k1 * b.y + k2 * c.y + k3 * d.y,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = r#"(kicad_pcb
	(layers (0 "F.Cu" signal) (31 "B.Cu" signal) (25 "Edge.Cuts" user))
	(setup (aux_axis_origin 100 200) (pad_to_mask_clearance 0.05) (tenting front back))
	(net 0 "") (net 1 "GND")
	(footprint "L:R" (layer "F.Cu") (at 110 190 90)
		(property "Reference" "R1" (at 0 -2 0) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
		(property "Value" "10k" (at 0 2 0) (layer "F.Fab") (effects (font (size 1 1))))
		(fp_line (start -1 0) (end 1 0) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
		(fp_text user "${REFERENCE}" (at 0 0 90) (layer "F.Fab") (effects (font (size 0.4 0.4) (thickness 0.06))))
		(pad "1" smd roundrect (at -1 0 90) (size 1 2) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25) (net 1 "GND"))
		(pad "2" thru_hole oval (at 1 0 90) (size 1.5 2) (drill oval 0.8 1.4) (layers "*.Cu" "*.Mask")))
	(segment (start 1 2) (end 3 4) (width 0.2) (layer "B.Cu") (net 1))
	(via (at 5 6) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
	(gr_rect (start 0 0) (end 10 5) (stroke (width 0.05) (type default)) (fill no) (layer "Edge.Cuts"))
)"#;

    /// A slot turned with its pad, off its pad's centre: the file's `at` is the hole, and
    /// the copper is off it by the drill's offset turned with the pad.
    const OFFSET_SLOT: &str = r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
        (footprint "L:S" (layer "F.Cu") (at 10 0)
          (property "Reference" "J1" (at 0 0 0) (layer "F.Fab"))
          (pad "1" thru_hole oval (at 1 0 30) (size 2.4 1.2)
            (drill oval 1.6 0.6 (offset 0.3 0)) (layers "*.Cu" "*.Mask"))))"#;

    #[test]
    fn a_keepout_a_footprint_carries_is_read_in_board_coordinates_as_kicad_saves_it() {
        // Issue #1237: a zone inside a footprint of a `.kicad_pcb` has its points in board
        // coordinates (this footprint is at (20, 30) turned 90 degrees, and its zone covers the
        // two pads), so they are not turned and moved with the footprint again.
        let src = r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:K" (layer "F.Cu") (at 20 30 90)
              (property "Reference" "J1" (at 0 0 0) (layer "F.Fab"))
              (pad "1" smd rect (at 0 -1) (size 1 1) (layers "F.Cu" "F.Mask"))
              (pad "2" smd rect (at 0 1) (size 1 1) (layers "F.Cu" "F.Mask"))
              (zone (net 0) (net_name "") (layers "F.Cu")
                (keepout (tracks allowed) (vias not_allowed) (pads allowed)
                  (copperpour not_allowed) (footprints allowed))
                (polygon (pts (xy 19 29) (xy 21 29) (xy 21 31) (xy 19 31))))))"#;
        let a = Artwork::parse(src).unwrap();
        let zone = a.zones.iter().find(|z| z.owner == "J1").unwrap();
        assert_eq!(
            zone.outlines,
            [vec![
                Pt::new(19.0, 29.0),
                Pt::new(21.0, 29.0),
                Pt::new(21.0, 31.0),
                Pt::new(19.0, 31.0)
            ]]
        );
        // And it covers the pads, which are at (21, 30) turned: (20 + y, 30 - x) for (x, y).
        assert!(
            a.pads
                .iter()
                .all(|p| { (19.0..=21.0).contains(&p.at.x) && (29.0..=31.0).contains(&p.at.y) })
        );
    }

    #[test]
    fn a_drill_offset_puts_the_hole_where_the_file_puts_the_pad_and_the_copper_off_it() {
        let a = Artwork::parse(OFFSET_SLOT).unwrap();
        let p = &a.pads[0];
        let hole = Pt::new(11.0, 0.0);
        assert!(
            p.at.dist(hole + Pt::new(0.3, 0.0).rotate(30.0)) < 1e-9,
            "{:?}",
            p.at
        );
        assert!(p.hole_at().unwrap().dist(hole) < 1e-9);
        // The drill file routes the slot along the pad's x axis, turned 30 degrees, through
        // the hole's centre.
        let h = &crate::drill::holes(&a)[0];
        let axis = Pt::new(0.5, 0.0).rotate(30.0);
        assert!((h.diameter - 0.6).abs() < 1e-9);
        assert!(h.at.dist(hole - axis) < 1e-9, "{:?}", h.at);
        assert!(
            h.slot_to.unwrap().dist(hole + axis) < 1e-9,
            "{:?}",
            h.slot_to
        );
    }

    #[test]
    fn a_surface_pads_offset_puts_the_copper_off_the_files_place_and_no_hole_there() {
        // Issue 1322: `(drill (offset x y))` with no size is a pad with no hole.
        let a = Artwork::parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:S" (layer "F.Cu") (at 10 0)
              (property "Reference" "U1" (at 0 0 0) (layer "F.Fab"))
              (pad "1" smd rect (at 1 0 30) (size 1 1) (drill (offset 0.5 0)) (layers "F.Cu" "F.Mask"))))"#,
        )
        .unwrap();
        let p = &a.pads[0];
        assert!(
            p.at.dist(Pt::new(11.0, 0.0) + Pt::new(0.5, 0.0).rotate(30.0)) < 1e-9,
            "{:?}",
            p.at
        );
        assert!(p.drill.is_none() && p.hole_at().is_none());
        assert!(crate::drill::holes(&a).is_empty());
    }

    #[test]
    fn a_custom_pads_curve_is_straight_pieces_and_its_number_box_is_not_copper() {
        let a = Artwork::parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:C" (layer "F.Cu") (at 0 0)
              (property "Reference" "U1" (at 0 0 0) (layer "F.Fab"))
              (pad "1" smd custom (at 0 0) (size 1 1) (layers "F.Cu")
                (primitives
                  (gr_bbox (start -5 -5) (end 5 5))
                  (gr_vector (start 0 0) (end 9 0))
                  (gr_curve (pts (xy 0 0) (xy 1 -1) (xy 2 1) (xy 3 0)) (width 0.2))))))"#,
        )
        .unwrap();
        let prims = &a.pads[0].primitives;
        assert!(prims.len() >= 8, "{prims:?}");
        let lines: Vec<(Pt, Pt)> = prims
            .iter()
            .map(|p| match p {
                Primitive::Line { a, b, width } => {
                    assert_eq!(*width, 0.2);
                    (*a, *b)
                }
                other => panic!("{other:?}"),
            })
            .collect();
        // The pieces run from the first control point to the last, end to end, through the
        // curve's middle (at t = 1/2: (1.5, 0)).
        assert_eq!(lines[0].0, Pt::new(0.0, 0.0));
        assert!(lines.last().unwrap().1.dist(Pt::new(3.0, 0.0)) < 1e-12);
        assert!(lines.windows(2).all(|w| w[0].1 == w[1].0));
        assert!(lines.iter().any(|(a, _)| a.dist(Pt::new(1.5, 0.0)) < 1e-9));
    }

    #[test]
    fn a_kicad_10_board_names_its_nets_with_no_numbers() {
        let a = Artwork::parse(
            r#"(kicad_pcb (version 20260206) (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:R" (layer "F.Cu") (at 0 0)
              (property "Reference" "R1" (at 0 0 0) (layer "F.Fab"))
              (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "GND")))
            (segment (start 0 0) (end 2 0) (width 0.2) (layer "F.Cu") (net "GND"))
            (via (at 2 0) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "+3V3")))"#,
        )
        .unwrap();
        assert_eq!(a.pads[0].net.as_deref(), Some("GND"));
        assert_eq!(a.tracks[0].net.as_deref(), Some("GND"));
        assert_eq!(a.vias[0].net.as_deref(), Some("+3V3"));
    }

    #[test]
    fn a_footprints_own_margins_and_clearance_are_its_pads_unless_a_pad_says_its_own() {
        let a = Artwork::parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:F" (layer "F.Cu") (at 0 0)
              (property "Reference" "U1" (at 0 0 0) (layer "F.Fab"))
              (solder_mask_margin 0.08) (solder_paste_ratio -0.1) (clearance 0.1) (zone_connect 2)
              (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste"))
              (pad "2" smd rect (at 2 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")
                (solder_mask_margin 0.02) (clearance 0.3) (zone_connect 0))))"#,
        )
        .unwrap();
        let (p1, p2) = (&a.pads[0], &a.pads[1]);
        assert_eq!(
            (
                p1.mask_margin,
                p1.paste_ratio,
                p1.clearance,
                p1.zone_connect
            ),
            (Some(0.08), Some(-0.1), Some(0.1), Some(Connect::Solid))
        );
        assert_eq!(
            (
                p2.mask_margin,
                p2.paste_ratio,
                p2.clearance,
                p2.zone_connect
            ),
            (Some(0.02), Some(-0.1), Some(0.3), Some(Connect::None))
        );
    }

    #[test]
    fn a_pad_with_no_turn_is_not_turned_whatever_its_footprint_is() {
        let a = Artwork::parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:F" (layer "F.Cu") (at 10 10 90)
              (property "Reference" "U1" (at 0 0 0) (layer "F.Fab"))
              (pad "1" smd rect (at 0 0) (size 1 2) (layers "F.Cu"))
              (pad "2" smd rect (at 3 0 90) (size 1 2) (layers "F.Cu"))))"#,
        )
        .unwrap();
        assert_eq!((a.pads[0].angle, a.pads[1].angle), (0.0, 90.0));
    }

    #[test]
    fn a_footprint_is_placed_by_its_position_and_turn() {
        let a = Artwork::parse(BOARD).unwrap();
        assert_eq!(a.copper, ["F.Cu", "B.Cu"]);
        assert_eq!(a.origin, Pt::new(100.0, 200.0));
        assert_eq!(a.mask_margin, 0.05);
        assert!(a.tent_front && a.tent_back);
        // The footprint is at (110, 190) turned 90: its local (-1, 0) is 1 mm below.
        let p1 = &a.pads[0];
        assert_eq!((p1.at.x, p1.at.y), (110.0, 191.0));
        assert_eq!(p1.angle, 90.0);
        assert_eq!(p1.net.as_deref(), Some("GND"));
        assert_eq!(p1.layers, ["F.Cu", "F.Mask", "F.Paste"]);
        let p2 = &a.pads[1];
        assert_eq!((p2.at.x, p2.at.y), (110.0, 189.0));
        assert_eq!(p2.layers, ["F.Cu", "B.Cu", "F.Mask", "B.Mask"]);
        let drill = p2.drill.unwrap();
        assert!(drill.is_slot());
        assert_eq!((drill.width, drill.length), (0.8, 1.4));
    }

    #[test]
    fn text_and_drawings_come_with_their_footprint_variables_and_places() {
        let a = Artwork::parse(BOARD).unwrap();
        let texts: Vec<_> = a
            .texts
            .iter()
            .map(|t| (t.layer.as_str(), t.text.as_str()))
            .collect();
        assert_eq!(
            texts,
            [("F.SilkS", "R1"), ("F.Fab", "10k"), ("F.Fab", "R1")]
        );
        let line = a.graphics.iter().find(|g| g.layer == "F.SilkS").unwrap();
        assert_eq!(
            line.shape,
            Shape::Line(Pt::new(110.0, 191.0), Pt::new(110.0, 189.0))
        );
        assert_eq!(line.width, 0.12);
        assert!(a.graphics.iter().any(|g| g.layer == "Edge.Cuts"));
        assert_eq!(a.tracks.len(), 1);
        assert_eq!(a.vias[0].net.as_deref(), Some("GND"));
        assert_eq!(a.vias[0].tented, (true, true));
    }

    fn silk_board(extra: &str) -> Artwork {
        Artwork::parse(&format!(
            "(kicad_pcb (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal)) (net 0 \"\") {extra})"
        ))
        .unwrap()
    }

    #[test]
    fn a_curve_is_straight_pieces_from_end_to_end_and_a_footprints_is_put_on_the_board() {
        let a = silk_board(
            "(gr_curve (pts (xy 0 0) (xy 1 -1) (xy 2 1) (xy 3 0)) (stroke (width 0.2) (type solid)) (layer \"F.SilkS\"))
             (footprint \"L:F\" (layer \"F.Cu\") (at 10 20 90)
               (property \"Reference\" \"U1\" (at 0 0 0) (layer \"F.SilkS\") (effects (font (size 1 1)) (hide yes)))
               (fp_curve (pts (xy 0 0) (xy 1 -1) (xy 2 1) (xy 3 0)) (stroke (width 0.1) (type solid)) (layer \"F.SilkS\")))",
        );
        assert!(a.skipped.is_empty(), "{:?}", a.skipped);
        let lines = |owner: &str| -> Vec<(Pt, Pt)> {
            a.graphics
                .iter()
                .filter(|g| g.owner == owner)
                .map(|g| match g.shape {
                    Shape::Line(p, q) => (p, q),
                    ref other => panic!("{other:?}"),
                })
                .collect()
        };
        let (board, part) = (lines(""), lines("U1"));
        assert!(board.len() >= 8 && board.len() == part.len());
        assert_eq!(board[0].0, Pt::new(0.0, 0.0));
        assert_eq!(board.last().unwrap().1, Pt::new(3.0, 0.0));
        // The pieces are joined end to end.
        assert!(board.windows(2).all(|w| w[0].1 == w[1].0));
        // The footprint's curve starts at its origin and ends where (3, 0) turned a quarter (counter-clockwise on screen) is.
        assert_eq!(part[0].0, Pt::new(10.0, 20.0));
        let end = part.last().unwrap().1;
        assert!(
            (end.x - 10.0).abs() < 1e-9 && (end.y - 17.0).abs() < 1e-9,
            "{end:?}"
        );
        assert!(
            a.graphics
                .iter()
                .filter(|g| g.owner == "U1")
                .all(|g| g.width == 0.1)
        );
    }

    #[test]
    fn a_curve_with_the_wrong_number_of_points_is_refused() {
        let err = Artwork::parse(
            "(kicad_pcb (layers (0 \"F.Cu\" signal)) (gr_curve (pts (xy 0 0) (xy 1 1)) (layer \"F.SilkS\")))",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("2 points, not 4"), "{err}");
    }

    #[test]
    fn a_text_box_is_a_border_and_text_broken_at_its_words_and_justified_in_it() {
        let a = silk_board(
            "(gr_text_box \"AB CD EF\" (start 10 20) (end 16 26) (layer \"F.SilkS\")
               (effects (font (size 1 1) (thickness 0.15)) (justify left top))
               (margins 0.5 0.5 0.5 0.5) (stroke (width 0.1) (type solid)) (border yes))",
        );
        assert!(a.skipped.is_empty(), "{:?}", a.skipped);
        let [border] = &a.graphics[..] else {
            panic!("{:?}", a.graphics)
        };
        assert_eq!(
            border.shape,
            Shape::Poly(vec![
                Pt::new(10.0, 20.0),
                Pt::new(16.0, 20.0),
                Pt::new(16.0, 26.0),
                Pt::new(10.0, 26.0)
            ])
        );
        assert_eq!(border.width, 0.1);
        let [t] = &a.texts[..] else { panic!() };
        // 5 mm wide inside the margins: `AB CD` is 3.95 mm wide at this size, `AB CD EF` 7.25.
        assert_eq!(t.text, "AB CD\nEF");
        // Left and top justified: the anchor is the inner top left corner.
        assert_eq!((t.h, t.v), (HAlign::Left, VAlign::Top));
        assert!(
            (t.at.x - 10.5).abs() < 1e-9 && (t.at.y - 20.5).abs() < 1e-9,
            "{:?}",
            t.at
        );
    }

    #[test]
    fn a_text_box_has_a_border_by_its_border_flag_or_else_by_its_stroke() {
        let boxed = |tail: &str| {
            silk_board(&format!(
                "(gr_text_box \"X\" (start 0 0) (end 4 2) (layer \"F.SilkS\") (effects (font (size 1 1))) {tail})"
            ))
        };
        assert_eq!(
            boxed("(border no) (stroke (width 0.1) (type solid))")
                .graphics
                .len(),
            0
        );
        assert_eq!(
            boxed("(border yes) (stroke (width 0.1) (type solid))")
                .graphics
                .len(),
            1
        );
        assert_eq!(boxed("(stroke (width 0.1) (type solid))").graphics.len(), 1);
        assert_eq!(boxed("").graphics.len(), 0);
        assert_eq!(boxed("(stroke (width 0.1) (type none))").graphics.len(), 0);
    }

    #[test]
    fn a_footprints_text_box_is_turned_with_its_footprint_and_a_turned_box_uses_its_corners() {
        let a = silk_board(
            "(footprint \"L:F\" (layer \"F.Cu\") (at 10 20 90)
               (property \"Reference\" \"U1\" (at 0 0 0) (layer \"F.SilkS\") (effects (font (size 1 1)) (hide yes)))
               (fp_text_box \"${REFERENCE}\" (start 0 0) (end 4 2) (angle 0) (layer \"F.SilkS\")
                 (effects (font (size 1 1)) (justify left top)) (margins 0 0 0 0) (border no)))
             (gr_text_box \"T\" (pts (xy 0 0) (xy 0 4) (xy -2 4) (xy -2 0)) (angle 90) (layer \"F.SilkS\")
               (effects (font (size 1 1)) (justify left top)) (margins 0 0 0 0) (border yes) (stroke (width 0.1) (type solid)))",
        );
        let fp = a.texts.iter().find(|t| t.owner == "U1").unwrap();
        assert_eq!(fp.text, "U1");
        // The footprint turned a quarter: the text is turned with it, and the box's top left
        // corner (its origin) is the footprint's origin.
        assert_eq!(fp.angle, 90.0);
        assert!(
            (fp.at.x - 10.0).abs() < 1e-9 && (fp.at.y - 20.0).abs() < 1e-9,
            "{:?}",
            fp.at
        );
        let turned = a.texts.iter().find(|t| t.owner == "the board").unwrap();
        assert_eq!(turned.angle, 90.0);
        // Four corners were given, and the border follows them.
        let [g] = &a.graphics[..] else {
            panic!("{:?}", a.graphics)
        };
        assert!(matches!(&g.shape, Shape::Poly(p) if p.len() == 4 && p[2] == Pt::new(-2.0, 4.0)));
    }

    #[test]
    fn a_blind_via_is_read_with_its_layers_and_one_on_no_layer_is_refused() {
        // Issue #1015: a blind or buried via is copper on its own layers only.
        let src = BOARD.replace(
            "(via (at 5 6) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\")",
            "(via micro (at 5 6) (size 0.6) (drill 0.3) (layers \"B.Cu\" \"F.Cu\")",
        );
        let a = Artwork::parse(&src).unwrap();
        // Between the outer layers it is a through via, whatever its type says.
        assert_eq!((a.vias[0].span, a.vias[0].micro), (None, true));
        let src = BOARD.replace(
            "(via (at 5 6) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\")",
            "(via blind (at 5 6) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"In7.Cu\")",
        );
        let err = Artwork::parse(&src).unwrap_err().to_string();
        assert!(
            err.contains("via at (5, 6)") && err.contains("F.Cu to In7.Cu"),
            "{err}"
        );
    }

    #[test]
    fn a_pad_with_a_shape_that_is_not_known_is_named() {
        let src = BOARD.replace("smd roundrect", "smd hexagon");
        let err = Artwork::parse(&src).unwrap_err().to_string();
        assert!(err.contains("pad R1.1") && err.contains("hexagon"), "{err}");
    }

    #[test]
    fn a_padstack_and_a_hatched_zone_are_refused_with_their_names() {
        let src = BOARD.replace("(roundrect_rratio 0.25)", "(padstack (mode custom))");
        let err = Artwork::parse(&src).unwrap_err().to_string();
        assert!(err.contains("pad R1.1 has a padstack"), "{err}");
        let src = BOARD.replace(
            "(via (at 5 6)",
            "(zone (net 1) (net_name \"GND\") (layer \"F.Cu\") (name \"gnd\") (fill yes (mode hatch)) (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1))))\n\t(via (at 5 6)",
        );
        let err = Artwork::parse(&src).unwrap_err().to_string();
        assert!(
            err.contains("zone gnd on F.Cu is filled in `hatch` mode"),
            "{err}"
        );
    }

    #[test]
    fn a_zone_outline_with_arcs_is_read_as_points_within_arc_error_of_them() {
        // Issue #1299: a circle drawn as one arc (its start is its end, its `mid` opposite),
        // and an arc between two points, each no further than `ARC_ERROR` from the drawn one.
        let outline = |pts: &str| -> Vec<Pt> {
            let zone = format!(
                "(zone (net 1) (net_name \"GND\") (layer \"F.Cu\") (fill yes) (polygon (pts {pts})))\n\t(via (at 5 6)"
            );
            let src = BOARD.replace("(via (at 5 6)", &zone);
            let art = Artwork::parse(&src).unwrap();
            art.zones.last().unwrap().outlines[0].clone()
        };
        let circle = outline("(arc (start 12 5) (mid 8 5) (end 12 5))");
        let (centre, radius) = (Pt::new(10.0, 5.0), 2.0);
        assert!(circle.len() >= 16, "{} points", circle.len());
        for p in &circle {
            assert!((p.dist(centre) - radius).abs() < 1e-9, "{p:?}");
        }
        // The chords between neighbours stay within the error of the circle.
        for (a, b) in circle.iter().zip(circle.iter().cycle().skip(1)) {
            let mid = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            assert!(radius - mid.dist(centre) <= crate::geom::ARC_ERROR + 1e-9);
        }
        // A half round between two points on a line, joined to the points before and after it:
        // the arc's start is not repeated.
        let slot = outline("(xy 0 0) (xy 4 0) (arc (start 4 0) (mid 5 1) (end 4 2)) (xy 0 2)");
        assert_eq!(slot.first(), Some(&Pt::new(0.0, 0.0)));
        assert_eq!(slot.last(), Some(&Pt::new(0.0, 2.0)));
        assert_eq!(slot.iter().filter(|p| **p == Pt::new(4.0, 0.0)).count(), 1);
        assert!(slot.len() > 8, "{} points", slot.len());
        for p in &slot[2..slot.len() - 1] {
            assert!((p.dist(Pt::new(4.0, 1.0)) - 1.0).abs() < 1e-9, "{p:?}");
        }
        // Three points on a line are the two ends.
        let flat = outline("(xy 0 0) (arc (start 1 0) (mid 2 0) (end 3 0)) (xy 3 3)");
        assert_eq!(flat.len(), 4);
    }

    #[test]
    fn the_fill_netsmith_wrote_into_a_pour_is_read_as_none_and_a_teardrops_and_kicads_are_kept() {
        let fill = "(filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 1 0) (xy 1 1)))";
        let zones = format!(
            "(zone (net 1) (net_name \"GND\") (layer \"F.Cu\") (fill yes) (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1))) {fill})\n\t\
             (zone (net 1) (net_name \"GND\") (layer \"F.Cu\") (attr (teardrop (type padvia))) (fill yes) (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1))) {fill})\n\t(via (at 5 6)"
        );
        let held = |generator: &str| -> Vec<usize> {
            let src = BOARD.replace("(via (at 5 6)", &zones).replacen(
                "(kicad_pcb",
                &format!("(kicad_pcb (generator \"{generator}\")"),
                1,
            );
            Artwork::parse(&src)
                .unwrap()
                .zones
                .iter()
                .map(|z| z.filled.len())
                .collect()
        };
        assert_eq!(held("netsmith"), [0, 1]);
        assert_eq!(held("pcbnew"), [1, 1]);
    }

    #[test]
    fn a_roundrect_with_no_ratio_is_read_as_kicad_reads_it() {
        let src = BOARD.replace(" (roundrect_rratio 0.25)", "");
        assert_eq!(Artwork::parse(&src).unwrap().pads[0].roundrect_ratio, 0.25);
    }

    #[test]
    fn a_hole_with_no_copper_round_it_has_no_copper_on_any_layer() {
        let src = BOARD.replace(
            "(pad \"2\" thru_hole oval",
            "(pad \"\" np_thru_hole circle (at 3 0) (size 1 1) (drill 1) (layers \"*.Cu\" \"*.Mask\"))\n\t\t(pad \"2\" thru_hole oval",
        );
        let a = Artwork::parse(&src).unwrap();
        let hole = a.pads.iter().find(|p| p.kind == PadKind::Npth).unwrap();
        assert!(!a.pad_copper_on(hole, "F.Cu") && !a.pad_copper_on(hole, "B.Cu"));
        assert!(a.pad_copper_on(&a.pads[0], "F.Cu"));
        assert!(!a.pad_copper_on(&a.pads[0], "B.Cu"));
    }
}
