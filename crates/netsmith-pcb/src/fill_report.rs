//! What the fill of a board's pours and planes does with its pads (issue #1187): for each pour,
//! plane or zone of the routes file on each copper layer, how it joins each pad of its net
//! (solid copper, a thermal relief with the spokes that reach the fill, or not at all), the pads
//! of other nets it keeps clear of, the pads it starves (`starved_thermal`: one or more spokes
//! but fewer than two, with the tracks of the pad's net onto the fill, as KiCad counts them, and
//! no other copper of the net that joins the pad to a fill, issue #1771), the pads it joins
//! by nothing and why (`unjoinable_thermal`, issue #1222), and the copper islands it keeps
//! and the ones it took out, with their places and areas. `netsmith board fill` prints it and
//! the editor's PCB summary tab shows it, both from [`Routed::fill_report`](crate::stage::Routed::fill_report), so the two cannot
//! differ.
//!
//! The fill is the one the Gerbers hold and the design rules check judges
//! (`netsmith_geom::pad_joins`, from the board file in memory as [`Routed::copper`](crate::stage::Routed::copper) fills it),
//! so the starved pads here are the `starved_thermal` findings of `board drc` on the same board,
//! and no KiCad refill is needed to learn which pads hang on one spoke. The places are in the
//! frame of the board file, y down, as the design rules check's are; [`FillReport::outline_at`]
//! is the outline's top left corner there, so a place less it is in the frame of the layout and
//! routes files.
//!
//! The kinds counted ([`JoinCounts`]): a thermal relief by how many of its spokes reach the fill
//! (none, one, two or more; the tracks onto the fill are counted apart and make a relief with one
//! spoke enough), solid, and none. The data types are meant to be read again: the 2D view's
//! markers and the zones `layout export` writes take the same report.

use serde::{Deserialize, Serialize};

use crate::LayerId;
use crate::copper::CopperError;
use crate::geometry::Pt;

/// How far a point of a removed island's outline may move when it is simplified, in mm: the 2
/// µm the 2D views simplify a pour within.
const ISLAND_SIMPLIFY: f64 = 0.002;

/// What the copper area on a layer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillSource {
    /// An inner layer that is one sheet on a net.
    Plane,
    /// An outer layer poured on a net by the process.
    Pour,
    /// A zone of the routes file: the layer takes its zones from the file alone.
    Zone,
}

impl FillSource {
    /// The word of the text and of JSON.
    pub fn word(self) -> &'static str {
        match self {
            FillSource::Plane => "plane",
            FillSource::Pour => "pour",
            FillSource::Zone => "zone",
        }
    }
}

/// How the fill joins a pad of its net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinKind {
    /// Solid copper up to the pad.
    Solid,
    /// A thermal relief: a gap round the pad, crossed by spokes.
    Thermal,
    /// Not at all: the pad connection is `none`, and the fill keeps its clearance round it.
    None,
}

impl JoinKind {
    pub fn word(self) -> &'static str {
        match self {
            JoinKind::Solid => "solid",
            JoinKind::Thermal => "thermal",
            JoinKind::None => "none",
        }
    }
}

/// A pad of the fill's net, and how the fill joins it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillPad {
    /// The designator of its part and its number.
    pub part: String,
    pub pad: String,
    /// Its centre, in the frame of the board file.
    pub at: Pt,
    pub join: JoinKind,
    /// Of a thermal relief: how many spokes it has (none where the pad is narrower than the
    /// fill's minimum width), and how many of them reach the fill. `None` otherwise.
    pub spokes: Option<u32>,
    pub joined_spokes: Option<u32>,
    /// How many tracks of the pad's net on the layer run from it onto the fill (of a thermal
    /// relief; 0 otherwise): each joins it as a spoke does.
    pub tracks: u32,
    /// Whether the fill reaches the pad at all: by a spoke or a track, or solid copper that
    /// touches it.
    pub joined: bool,
    /// Whether the fill starves it (the design rules check's `starved_thermal`): a thermal relief
    /// that one or more spokes, but fewer than two spokes and tracks, join to the fill, as KiCad
    /// counts them, and that no other copper of its net (a track, a teardrop, a patch, a via to
    /// a plane, a fill on another layer of a pad with a hole) joins to a fill of the net (issue
    /// #1771).
    pub starved: bool,
    /// Of a thermal relief that no spoke and no track joins to the fill (the design rules
    /// check's `unjoinable_thermal`, issue #1222): why the fill makes none of its spokes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unjoinable: Option<String>,
    /// Of a thermal relief that no spoke and no track joins to this fill: whether another fill
    /// of its net joins the pad (a zone of the net of a higher priority over it, or a fill on
    /// another layer of a pad with a hole), which makes it not unjoinable (issue #1292).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined_elsewhere: bool,
    /// The pin whose own setting joins the pad (issue #1276), by its path in the design: its
    /// `.pour_connection`, `.spoke_width` or both, which the fill takes over the pour's. `None`
    /// for a pad joined as the pour says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stated_by: Option<String>,
    /// The width of the spokes the pad's pin states, in mm (`.spoke_width`), if it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoke_width: Option<f64>,
}

/// A pad of another net (or of none) in the fill's outline, which the fill keeps clear of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClearedPad {
    pub part: String,
    pub pad: String,
    pub net: Option<String>,
    pub at: Pt,
}

/// A copper island of the fill: a piece that touches no copper of its net on the layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillIsland {
    /// A corner of it, in the frame of the board file (the place the design rules check gives
    /// an `isolated_copper` finding).
    pub at: Pt,
    /// Its area, in mm².
    pub area: f64,
    /// Of an island the fill took out: its rings, the outline first and then its holes, each
    /// simplified within 2 µm, in the frame of the board file. `view pcb --islands` and the
    /// editor's 2D view outline it there (issue #1188). Empty for an island kept: it is copper of
    /// the fill and drawn with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<Vec<Pt>>,
}

/// One piece of a fill: a polygon and its holes (issue #1293).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillPolygon {
    /// Its outline, simplified within 2 µm, in the frame of the board file.
    pub outer: Vec<Pt>,
    /// Its holes (round the pads, vias and tracks of other nets, the gaps of thermal reliefs),
    /// simplified so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Pt>>,
}

impl FillPolygon {
    /// Whether `p` is on the copper of the piece: in its outline and in none of its holes.
    pub fn contains(&self, p: Pt) -> bool {
        in_ring(&self.outer, p) && !self.holes.iter().any(|h| in_ring(h, p))
    }

    /// The least distance from `p` to an edge of the piece, its outline's or a hole's.
    pub fn distance_to_edge(&self, p: Pt) -> f64 {
        std::iter::once(&self.outer)
            .chain(&self.holes)
            .flat_map(|ring| {
                ring.iter()
                    .zip(ring.iter().cycle().skip(1))
                    .map(move |(a, b)| segment_distance(p, *a, *b))
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// Whether `p` is inside the ring `ring` (even and odd crossings).
fn in_ring(ring: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// The distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(Pt::new(a.x + t * dx, a.y + t * dy))
}

/// How many pads the fill joins in each way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinCounts {
    /// Thermal reliefs by how many of their spokes reach the fill.
    pub no_spokes: u32,
    pub one_spoke: u32,
    pub two_or_more_spokes: u32,
    pub solid: u32,
    pub none: u32,
    /// The starved thermal reliefs among them ([`FillPad::starved`]).
    pub starved: u32,
    /// The thermal reliefs among them that the fill joins by nothing ([`FillPad::unjoinable`]).
    #[serde(default)]
    pub unjoinable: u32,
}

impl JoinCounts {
    fn add(&mut self, pad: &FillPad) {
        match (pad.join, pad.joined_spokes) {
            (JoinKind::Solid, _) => self.solid += 1,
            (JoinKind::None, _) => self.none += 1,
            (JoinKind::Thermal, Some(0) | None) => self.no_spokes += 1,
            (JoinKind::Thermal, Some(1)) => self.one_spoke += 1,
            (JoinKind::Thermal, Some(_)) => self.two_or_more_spokes += 1,
        }
        self.starved += u32::from(pad.starved);
        self.unjoinable += u32::from(pad.unjoinable.is_some());
    }

    fn sum(&mut self, other: &JoinCounts) {
        self.no_spokes += other.no_spokes;
        self.one_spoke += other.one_spoke;
        self.two_or_more_spokes += other.two_or_more_spokes;
        self.solid += other.solid;
        self.none += other.none;
        self.starved += other.starved;
        self.unjoinable += other.unjoinable;
    }

    /// How many pads in all.
    pub fn pads(&self) -> u32 {
        self.no_spokes + self.one_spoke + self.two_or_more_spokes + self.solid + self.none
    }

    fn text(&self) -> String {
        format!(
            "{} pad(s): {} by 2 or more spokes, {} by 1 spoke, {} by no spoke, {} solid, {} none; {} starved, {} unjoinable",
            self.pads(),
            self.two_or_more_spokes,
            self.one_spoke,
            self.no_spokes,
            self.solid,
            self.none,
            self.starved,
            self.unjoinable
        )
    }
}

/// The fill of one pour, plane or zone on one layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillArea {
    /// The routes file's word for the layer (`top`, `inner1`, `bottom`) and KiCad's name.
    pub layer: String,
    pub layer_name: String,
    pub net: String,
    pub source: FillSource,
    /// Whether the fill is the one the board file holds rather than one worked out by netsmith
    /// (a board that came from KiCad with its zones filled).
    pub held: bool,
    /// The fill's area, in mm².
    pub area: f64,
    /// The fill's copper, piece by piece, each with its holes, as the Gerbers hold it (issue
    /// #1293): where a track from a pad reaches the fill.
    #[serde(default)]
    pub outline: Vec<FillPolygon>,
    /// Each pad of its net in its outline, in the board's order of pads.
    pub pads: Vec<FillPad>,
    pub counts: JoinCounts,
    /// The pads of other nets in its outline.
    pub cleared: Vec<ClearedPad>,
    /// The copper islands the fill keeps (its island setting keeps them), and the ones it took
    /// out.
    pub islands: Vec<FillIsland>,
    pub removed_islands: Vec<FillIsland>,
}

/// A starved thermal relief, as the design rules check names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StarvedPad {
    pub layer: String,
    pub net: String,
    pub part: String,
    pub pad: String,
    pub at: Pt,
    pub spokes: u32,
    pub joined_spokes: u32,
    pub tracks: u32,
}

/// A thermal relief the fill joins by nothing, as the design rules check's `unjoinable_thermal`
/// names it, and why (issue #1222).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnjoinablePad {
    pub layer: String,
    pub net: String,
    pub part: String,
    pub pad: String,
    pub at: Pt,
    pub spokes: u32,
    pub why: String,
}

/// A switching regulator's ground pad that no fill of its net on its layer joins with solid
/// copper (issue #1586): the fills that hold it relieve it (a thermal relief, however many of its
/// spokes reach the fill), do not join it, or are solid and do not reach it. One fill that joins
/// it solid is enough, whichever it is: a patch zone over it, or a zone of the routes file
/// (issue #1666). The ground of a switching regulator carries its switched current and its heat,
/// so its pads want solid copper: the pin that has the pad states it with `.pour_connection &=
/// PadConnection::Solid`. A regulator is a part that provides `BuckIc`
/// ([`netsmith_core::switching_regulators`], as `board nets --power-stage` finds them), and its
/// ground pads are the IC's pads on the net of its `vin.neg`, of whichever of its pins (a
/// `GND2` or an exposed pad on the net is one too).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegulatorGround {
    /// The regulator IC's path in the design (`reg.ic`).
    pub path: String,
    pub layer: String,
    pub net: String,
    pub part: String,
    pub pad: String,
    pub at: Pt,
    /// How the first fill that holds it joins it: `thermal` or `none`, or `solid` where the
    /// fill does not reach it. [`RegulatorGround::fills`] has every fill.
    pub join: JoinKind,
    /// The spokes of its relief and how many reach the fill, for a thermal relief.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spokes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined_spokes: Option<u32>,
    /// Whether the relief is also a starved one (`starved_thermal`).
    pub starved: bool,
    /// The path of the pin that states the pad's connection, when one does (`reg.ic.vin.neg`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stated_by: Option<String>,
    /// The path of the IC's pin that has the pad (`reg.ic.gnd2`): the pin whose
    /// `.pour_connection` the fill takes for it (issue #1667). Its setting reaches the pads
    /// [`RegulatorGround::pin_pads`] of this part and no other pad.
    #[serde(default)]
    pub pin: String,
    /// The pads of `part` that [`RegulatorGround::pin`] has, the pad among them.
    #[serde(default)]
    pub pin_pads: Vec<String>,
    /// Each fill of the net on the layer that holds the pad, in the order of the fills: none
    /// joins it solid.
    #[serde(default)]
    pub fills: Vec<RegulatorFill>,
    /// The warning in words, after the pad and its place: how each fill holds it, and what to
    /// change. `board fill` prints it and the editor shows it.
    #[serde(default)]
    pub warning: String,
}

/// How one fill holds a switching regulator's ground pad that no fill joins solid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegulatorFill {
    pub source: FillSource,
    pub join: JoinKind,
    /// Whether the fill reaches the pad (by a spoke, a track, or solid copper).
    pub joined: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spokes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined_spokes: Option<u32>,
    pub starved: bool,
}

impl RegulatorFill {
    /// How the fill holds the pad, in words: `the pour holds it on a thermal relief, 3 of 4
    /// spokes`.
    fn text(&self) -> String {
        let fill = self.source.word();
        match (self.join, self.spokes, self.joined_spokes) {
            (JoinKind::Thermal, Some(n), Some(r)) => {
                let starved = if self.starved { ", starved" } else { "" };
                format!("the {fill} holds it on a thermal relief, {r} of {n} spokes{starved}")
            }
            (JoinKind::Thermal, _, _) => format!("the {fill} holds it on a thermal relief"),
            (JoinKind::Solid, _, _) => format!("the {fill} is solid but does not reach it"),
            (JoinKind::None, _, _) => {
                format!("the {fill} does not join it (its pad connection is none)")
            }
        }
    }
}

impl RegulatorGround {
    /// The warning in words ([`RegulatorGround::warning`]).
    fn words(&self) -> String {
        let how: Vec<String> = self.fills.iter().map(RegulatorFill::text).collect();
        // A pin's `Solid` makes solid copper of every fill that relieves the pad or leaves it
        // unjoined; a solid fill that does not reach the pad is cut off from it by something
        // else, which no setting of the pin changes.
        let unreached = self
            .fills
            .iter()
            .all(|f| f.join == JoinKind::Solid && !f.joined);
        let what = if unreached {
            format!(
                "no fill of {} reaches it, and no setting of its pin changes that: lay a patch zone of the net over the pad, or clear what keeps the fill off it",
                self.net
            )
        } else {
            let pads = match self.pin_pads.as_slice() {
                [] | [_] => format!("the pad {}", pad_name(&self.part, &self.pad)),
                many => format!("its pads {} of {}", many.join(", "), self.part),
            };
            format!(
                "join it solid with `.pour_connection &= PadConnection::Solid` on its pin `{}`, which reaches {pads}",
                self.pin
            )
        };
        format!(
            "the ground of the switching regulator `{}`: {}; a regulator's ground carries its switched current and its heat: {what}",
            self.path,
            how.join("; ")
        )
    }
}

/// What the fill of a board's pours does with its pads ([module](self)).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillReport {
    pub board: String,
    /// The outline's top left corner in the frame of the board file.
    pub outline_at: Pt,
    /// Each pour, plane or zone of a net, by layer from the top, then in the board file's order.
    pub fills: Vec<FillArea>,
    /// The counts of every fill together.
    pub counts: JoinCounts,
    /// Every starved thermal relief.
    pub starved: Vec<StarvedPad>,
    /// Every thermal relief the fill joins by nothing.
    #[serde(default)]
    pub unjoinable: Vec<UnjoinablePad>,
    /// Every switching regulator's ground pad a fill holds and does not join solid (issue
    /// #1586), the warnings of `board fill`.
    #[serde(default)]
    pub regulator_grounds: Vec<RegulatorGround>,
}

impl crate::stage::Routed {
    /// The report of `board` as it is, with whatever copper is on it: the fill of every zone of
    /// a net of its board file.
    pub fn fill_report(&self) -> Result<FillReport, CopperError> {
        let art = self.artwork()?;
        let rules = self.designed().plot_rules();
        let edge = netsmith_geom::edge_outline(&art).map_err(CopperError)?;
        let pt = |p: netsmith_geom::Pt| Pt::new(p.x, p.y);
        let island = |(at, area): (netsmith_geom::Pt, f64)| FillIsland {
            at: pt(at),
            area,
            outline: Vec::new(),
        };
        let removed = |(at, area): (netsmith_geom::Pt, f64), piece: netsmith_geom::PolygonArea| {
            let piece = crate::copper::area(piece);
            FillIsland {
                outline: std::iter::once(&piece.outer)
                    .chain(&piece.holes)
                    .map(|ring| crate::simplify::simplify_ring(ring, ISLAND_SIMPLIFY))
                    .filter(|ring| ring.len() >= 3)
                    .collect(),
                ..island((at, area))
            }
        };
        let polygon = |piece: netsmith_geom::PolygonArea| {
            let piece = crate::copper::area(piece);
            let ring = |r: &[Pt]| crate::simplify::simplify_ring(r, ISLAND_SIMPLIFY);
            let outer = ring(&piece.outer);
            (outer.len() >= 3).then(|| FillPolygon {
                outer,
                holes: piece
                    .holes
                    .iter()
                    .map(|h| ring(h))
                    .filter(|h| h.len() >= 3)
                    .collect(),
            })
        };
        // The connectivity the design rules check reads, so that a relief other copper of its
        // net joins to a fill is not starved here either (issue #1771). Built only for a board
        // with a relief KiCad's count calls starved.
        let conn = std::cell::OnceCell::new();
        let joined_besides = |part: &str, number: &str, zone: usize, layer: &str| {
            art.pads
                .iter()
                .position(|q| q.part == part && q.number == number)
                .is_some_and(|i| {
                    conn.get_or_init(|| netsmith_geom::Connectivity::of(&art, &rules))
                        .pad_joined_besides(i, zone, layer)
                })
        };
        let mut fills = Vec::new();
        // Every layer at once, as the design rules check judges them (issue #1292).
        for (layer, joins) in netsmith_geom::pad_joins(&art, &edge, &rules).map_err(CopperError)? {
            let layer = &layer;
            let copper = LayerId::of_name(layer);
            let word: &str = match copper {
                Some(c) => c.word(),
                None => layer,
            };
            for z in joins {
                let net = art.zones[z.zone].net.clone().unwrap_or_default();
                let source = fill_source(self, layer, &net, art.zones[z.zone].priority);
                let mut counts = JoinCounts::default();
                let pads: Vec<FillPad> = z
                    .pads
                    .into_iter()
                    .map(|(p, join)| {
                        let own = self.designed().pad_pour(&p.part, &p.number);
                        let mut pad = fill_pad(p.part, p.number, pt(p.at), join);
                        if pad.starved && joined_besides(&pad.part, &pad.pad, z.zone, layer) {
                            pad.starved = false;
                        }
                        pad.stated_by = own.map(|o| o.path.clone());
                        pad.spoke_width = own.and_then(|o| o.spoke_width);
                        counts.add(&pad);
                        pad
                    })
                    .collect();
                fills.push(FillArea {
                    layer: word.to_string(),
                    layer_name: layer.clone(),
                    net,
                    source,
                    held: z.held,
                    area: z.fill.iter().map(|a| a.size()).sum(),
                    outline: z.fill.into_iter().filter_map(polygon).collect(),
                    pads,
                    counts,
                    cleared: z
                        .cleared
                        .into_iter()
                        .map(|p| ClearedPad {
                            part: p.part,
                            pad: p.number,
                            net: p.net,
                            at: pt(p.at),
                        })
                        .collect(),
                    islands: z.islands.into_iter().map(island).collect(),
                    removed_islands: z
                        .removed
                        .into_iter()
                        .zip(z.removed_fill)
                        .map(|(at, piece)| removed(at, piece))
                        .collect(),
                });
            }
        }
        let mut counts = JoinCounts::default();
        let mut starved = Vec::new();
        let mut unjoinable = Vec::new();
        for f in &fills {
            counts.sum(&f.counts);
            unjoinable.extend(f.pads.iter().filter_map(|p| {
                Some(UnjoinablePad {
                    layer: f.layer.clone(),
                    net: f.net.clone(),
                    part: p.part.clone(),
                    pad: p.pad.clone(),
                    at: p.at,
                    spokes: p.spokes.unwrap_or(0),
                    why: p.unjoinable.clone()?,
                })
            }));
            starved.extend(f.pads.iter().filter(|p| p.starved).map(|p| StarvedPad {
                layer: f.layer.clone(),
                net: f.net.clone(),
                part: p.part.clone(),
                pad: p.pad.clone(),
                at: p.at,
                spokes: p.spokes.unwrap_or(0),
                joined_spokes: p.joined_spokes.unwrap_or(0),
                tracks: p.tracks,
            }));
        }
        let regulator_grounds = regulator_grounds(self.designed(), &fills);
        Ok(FillReport {
            board: self.placed.designed.name.clone(),
            outline_at: self.placed.designed.outline.min,
            fills,
            counts,
            starved,
            unjoinable,
            regulator_grounds,
        })
    }
}

impl FillReport {
    /// The report as text for a person: each fill with its counts, its pads, the pads it clears
    /// and its islands, then the counts of the board and the starved reliefs.
    pub fn text(&self) -> String {
        self.text_moved(Pt::new(0.0, 0.0), "board file")
    }

    /// [`FillReport::text`] with its places moved by `by`, mm, and the frame they are then in
    /// named `frame` (`outline`): the report's are in the board file's, and minus the outline's
    /// corner [`FillReport::outline_at`] is the outline's.
    pub fn text_moved(&self, by: Pt, frame: &str) -> String {
        let at = |p: Pt| format!("({:.3}, {:.3})", p.x + by.x, p.y + by.y);
        let mut out = format!(
            "{}: the fill of {} pour(s), plane(s) and zone(s), as the Gerbers hold it (places in mm in the {frame}'s frame; the outline's top left corner is at {})\n",
            self.board,
            self.fills.len(),
            at(self.outline_at)
        );
        for f in &self.fills {
            out.push_str(&format!(
                "{} {} on {}{}: {:.2} mm2, {}\n",
                f.layer,
                f.source.word(),
                f.net,
                if f.held {
                    " (the fill the board file holds)"
                } else {
                    ""
                },
                f.area,
                f.counts.text()
            ));
            for p in &f.pads {
                let how = match (p.join, p.spokes, p.joined_spokes) {
                    (JoinKind::Thermal, Some(0), _) => "thermal, no spokes".into(),
                    (JoinKind::Thermal, Some(n), Some(r)) => format!("thermal, {r} of {n} spokes"),
                    (JoinKind::Solid, _, _) if !p.joined => {
                        "solid, the fill does not reach it".into()
                    }
                    (kind, _, _) => kind.word().to_string(),
                };
                let tracks = match p.tracks {
                    0 => String::new(),
                    1 => " and 1 track".into(),
                    n => format!(" and {n} tracks"),
                };
                let flag = match &p.unjoinable {
                    Some(why) => format!(" (unjoinable: {why})"),
                    None if p.starved => " (starved)".into(),
                    None if p.joined_elsewhere => " (joined by another fill of its net)".into(),
                    None => String::new(),
                };
                // A pad its pin joins otherwise than the pour (issue #1276).
                let own = match (&p.stated_by, p.spoke_width) {
                    (Some(pin), Some(w)) => format!(" (as its pin `{pin}` states, {w} mm spokes)"),
                    (Some(pin), None) => format!(" (as its pin `{pin}` states)"),
                    _ => String::new(),
                };
                out.push_str(&format!(
                    "  {} at {}: {how}{tracks}{own}{flag}\n",
                    pad_name(&p.part, &p.pad),
                    at(p.at),
                ));
            }
            if !f.cleared.is_empty() {
                let names: Vec<String> = f
                    .cleared
                    .iter()
                    .map(|p| {
                        format!(
                            "{} ({})",
                            pad_name(&p.part, &p.pad),
                            p.net.as_deref().unwrap_or("no net")
                        )
                    })
                    .collect();
                out.push_str(&format!(
                    "  keeps clear of {} pad(s) of other nets: {}\n",
                    f.cleared.len(),
                    names.join(", ")
                ));
            }
            for (what, islands) in [
                ("kept", &f.islands),
                ("removed by the fill", &f.removed_islands),
            ] {
                for i in islands.iter() {
                    out.push_str(&format!(
                        "  copper island {what} at {}: {:.3} mm2\n",
                        at(i.at),
                        i.area
                    ));
                }
            }
        }
        out.push_str(&format!("in all: {}\n", self.counts.text()));
        if self.starved.is_empty() {
            out.push_str("starved thermal reliefs: none\n");
        } else {
            out.push_str(&format!(
                "starved thermal reliefs (one or more but fewer than {} spokes and tracks join the pad to the fill): {}\n",
                netsmith_geom::MIN_SPOKES,
                self.starved.len()
            ));
            for s in &self.starved {
                out.push_str(&format!(
                    "  {} on {} ({}) at {}: {} of {} spokes, {} track(s)\n",
                    pad_name(&s.part, &s.pad),
                    s.layer,
                    s.net,
                    at(s.at),
                    s.joined_spokes,
                    s.spokes,
                    s.tracks
                ));
            }
        }
        if self.unjoinable.is_empty() {
            out.push_str("thermal reliefs the fill joins by nothing: none\n");
        } else {
            out.push_str(&format!(
                "thermal reliefs the fill joins by nothing (no spoke and no track; the pad's own via or track joins it): {}\n",
                self.unjoinable.len()
            ));
            for u in &self.unjoinable {
                out.push_str(&format!(
                    "  {} on {} ({}) at {}: {}\n",
                    pad_name(&u.part, &u.pad),
                    u.layer,
                    u.net,
                    at(u.at),
                    u.why
                ));
            }
        }
        if let Some(lines) = self.regulator_text(&at) {
            out.push_str(&lines);
        }
        out
    }

    /// The warnings of the switching regulators' ground pads (issue #1586); `None` on a board
    /// whose fills hold no regulator's ground pad that is not solid.
    fn regulator_text(&self, at: &dyn Fn(Pt) -> String) -> Option<String> {
        if self.regulator_grounds.is_empty() {
            return None;
        }
        let mut out = format!(
            "switching regulators' ground pads a fill does not join with solid copper: {}\n",
            self.regulator_grounds.len()
        );
        for g in &self.regulator_grounds {
            out.push_str(&format!(
                "  warning: {} on {} ({}) at {}, {}\n",
                pad_name(&g.part, &g.pad),
                g.layer,
                g.net,
                at(g.at),
                g.warning,
            ));
        }
        Some(out)
    }
}

/// What the fill of a zone of the board file on `layer` of `net`, of the priority `priority`, is.
/// A zone of the routes file restates a pour or a plane of its net; one of another net leaves the
/// pour drawn round it (issue #1314), and so does a patch of its own net (issue #1608), which the
/// board file raises above the pour, written at priority 0 ([`Routed::zone_lift`](crate::stage::Routed::zone_lift)): a fill above 0
/// is the patch's.
pub(crate) fn fill_source(
    board: &crate::stage::Routed,
    layer: &str,
    net: &str,
    priority: u32,
) -> FillSource {
    let copper = LayerId::of_name(layer);
    if copper.is_some_and(|l| board.replaced(l, net))
        || priority > 0
        || !board
            .placed
            .designed
            .pours
            .iter()
            .any(|p| Some(p.layer) == copper && p.net == net)
            && !board
                .placed
                .designed
                .planes
                .iter()
                .any(|p| Some(p.layer) == copper && p.net == net)
    {
        FillSource::Zone
    } else if matches!(copper, Some(LayerId::Inner(_))) {
        FillSource::Plane
    } else {
        FillSource::Pour
    }
}

/// The ground pads of `board`'s switching regulators that no fill of their net on their layer
/// joins with solid copper that reaches them, in the order of the fills that first hold them. A
/// pad several fills hold (a pour and a patch zone over it, issue #1666) is one warning, and none
/// where one of them joins it solid.
fn regulator_grounds(board: &crate::stage::Designed, fills: &[FillArea]) -> Vec<RegulatorGround> {
    let mut out: Vec<RegulatorGround> = Vec::new();
    // Each pad by its regulator, layer and number, with whether a fill joins it solid.
    let mut solid: Vec<(usize, String, String)> = Vec::new();
    for f in fills {
        for (r, reg) in board
            .regulators()
            .iter()
            .enumerate()
            .filter(|(_, r)| r.gnd.net == f.net)
        {
            for p in f
                .pads
                .iter()
                .filter(|p| p.part == reg.refdes && reg.gnd.pads.contains(&p.pad))
            {
                if p.join == JoinKind::Solid && p.joined {
                    solid.push((r, f.layer.clone(), p.pad.clone()));
                    continue;
                }
                let fill = RegulatorFill {
                    source: f.source,
                    join: p.join,
                    joined: p.joined,
                    spokes: p.spokes,
                    joined_spokes: p.joined_spokes,
                    starved: p.starved,
                };
                if let Some(g) = out.iter_mut().find(|g| {
                    g.path == reg.path && g.part == p.part && g.layer == f.layer && g.pad == p.pad
                }) {
                    g.fills.push(fill);
                    continue;
                }
                // The pin the fill takes the pad's setting from: the one that states it, or
                // the IC's pin that has the pad (issue #1667).
                let declared = reg.gnd.pin_of(&p.pad).unwrap_or("vin.neg");
                let pin = p
                    .stated_by
                    .clone()
                    .unwrap_or_else(|| format!("{}.{declared}", reg.path));
                let mut pin_pads: Vec<String> = match &p.stated_by {
                    Some(_) => board
                        .pad_pour(&p.part, &p.pad)
                        .map(|o| {
                            o.pins
                                .iter()
                                .filter(|q| q.refdes == p.part)
                                .map(|q| q.pin.clone())
                                .collect()
                        })
                        .unwrap_or_default(),
                    None => reg
                        .gnd
                        .pads_of(declared)
                        .into_iter()
                        .map(String::from)
                        .collect(),
                };
                if !pin_pads.contains(&p.pad) {
                    pin_pads.push(p.pad.clone());
                }
                out.push(RegulatorGround {
                    path: reg.path.clone(),
                    layer: f.layer.clone(),
                    net: f.net.clone(),
                    part: p.part.clone(),
                    pad: p.pad.clone(),
                    at: p.at,
                    join: p.join,
                    spokes: p.spokes,
                    joined_spokes: p.joined_spokes,
                    starved: p.starved,
                    stated_by: p.stated_by.clone(),
                    pin,
                    pin_pads,
                    fills: vec![fill],
                    warning: String::new(),
                });
            }
        }
    }
    out.retain(|g| {
        !solid.iter().any(|(r, layer, pad)| {
            board.regulators()[*r].path == g.path && *layer == g.layer && *pad == g.pad
        })
    });
    for g in &mut out {
        g.warning = g.words();
    }
    out
}

/// A pad by its part and number, `U1.2`, or the part alone for a pad with no number (a
/// fiducial's).
pub(crate) fn pad_name(part: &str, pad: &str) -> String {
    if pad.is_empty() {
        part.to_string()
    } else {
        format!("{part}.{pad}")
    }
}

fn fill_pad(part: String, pad: String, at: Pt, join: netsmith_geom::PadJoin) -> FillPad {
    let starved = join.starved();
    let unjoinable = join.unjoinable().map(ToString::to_string);
    let joined_elsewhere = matches!(
        join,
        netsmith_geom::PadJoin::Thermal {
            reach: 0,
            tracks: 0,
            elsewhere: true,
            ..
        }
    );
    match join {
        netsmith_geom::PadJoin::Solid { touched } => FillPad {
            part,
            pad,
            at,
            join: JoinKind::Solid,
            spokes: None,
            joined_spokes: None,
            tracks: 0,
            joined: touched,
            starved,
            unjoinable,
            joined_elsewhere,
            stated_by: None,
            spoke_width: None,
        },
        netsmith_geom::PadJoin::Thermal {
            spokes,
            reach,
            tracks,
            ..
        } => FillPad {
            part,
            pad,
            at,
            join: JoinKind::Thermal,
            spokes: Some(spokes as u32),
            joined_spokes: Some(reach as u32),
            tracks: tracks as u32,
            joined: reach + tracks > 0,
            starved,
            unjoinable,
            joined_elsewhere,
            stated_by: None,
            spoke_width: None,
        },
        netsmith_geom::PadJoin::Unjoined => FillPad {
            part,
            pad,
            at,
            join: JoinKind::None,
            spokes: None,
            joined_spokes: None,
            tracks: 0,
            joined: false,
            starved,
            unjoinable,
            joined_elsewhere,
            stated_by: None,
            spoke_width: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{BoardPour, LayerId};

    /// The four-layer board (planes inside) with a GND pour on the top whose 1.5 mm clearance
    /// round D1's anode pad cuts the spokes of the GND pad beside it.
    fn starving() -> crate::stage::Routed {
        let mut board = crate::board::tests::four_layer_board();
        board.placed.designed.pours.push(BoardPour {
            layer: LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: Some(1.5),
            min_width: None,
            pads: None,
        });
        board
    }

    #[test]
    fn the_starved_pads_are_the_checks_and_the_fill_is_the_gerbers() {
        let board = starving();
        let report = board.fill_report().unwrap();
        let checked = netsmith_geom::drc_check(
            &board.kicad_pcb(),
            Some(&board.designed().kicad_pro()),
            &Default::default(),
        )
        .unwrap();
        let mut found: Vec<(String, (i64, i64))> = checked
            .findings
            .iter()
            .filter(|f| f.rule.id() == "starved_thermal")
            .map(|f| {
                let pad = f.items.iter().find_map(|i| i.part.clone()).unwrap();
                (
                    pad,
                    ((f.at.x * 1e3).round() as i64, (f.at.y * 1e3).round() as i64),
                )
            })
            .collect();
        found.sort();
        let mut ours: Vec<(String, (i64, i64))> = report
            .starved
            .iter()
            .map(|s| {
                (
                    s.part.clone(),
                    ((s.at.x * 1e3).round() as i64, (s.at.y * 1e3).round() as i64),
                )
            })
            .collect();
        ours.sort();
        assert_eq!(ours.len(), 1, "{}", report.text());
        assert_eq!(ours, found, "{}", report.text());
        assert_eq!(report.counts.starved, 1);

        // Each layer's fill has the area of the Gerbers' fill of it.
        let copper = board.copper().unwrap();
        for l in &copper.layers {
            let gerber: f64 = l.pours.iter().map(|p| p.area.size()).sum();
            let reported: f64 = report
                .fills
                .iter()
                .filter(|f| f.layer_name == l.layer)
                .map(|f| f.area)
                .sum();
            assert!(
                (gerber - reported).abs() < 1e-6,
                "{}: {gerber} and {reported}",
                l.layer
            );
        }
        let top: Vec<&FillArea> = report.fills.iter().filter(|f| f.layer == "top").collect();
        assert_eq!(top.len(), 1);
        assert_eq!(
            (top[0].source, top[0].net.as_str()),
            (FillSource::Pour, "GND")
        );
        assert!(
            !top[0].cleared.is_empty(),
            "the pour clears the other nets' pads"
        );
        assert!(
            report
                .fills
                .iter()
                .any(|f| f.source == FillSource::Plane && f.layer == "inner1"),
            "{}",
            report.text()
        );
        // The counts are of the pads listed.
        let mut sum = JoinCounts::default();
        for f in &report.fills {
            assert_eq!(f.counts.pads() as usize, f.pads.len());
            sum.sum(&f.counts);
        }
        assert_eq!(sum, report.counts);
        let text = report.text();
        assert!(text.contains("(starved)"), "{text}");
        assert!(
            text.contains("starved thermal reliefs (one or more but fewer than 2"),
            "{text}"
        );
    }

    /// `starving` with D1 taken for a switching regulator whose ground is its pad 1 on GND.
    fn regulator_on(board: &mut crate::stage::Routed) {
        let pin = |net: &str, pad: &str| netsmith_core::RegulatorPin {
            net: net.into(),
            pads: vec![pad.into()],
            pins: vec!["vin.neg".into()],
        };
        board
            .placed
            .designed
            .regulators_mut()
            .push(netsmith_core::SwitchingRegulator {
                refdes: "D1".into(),
                path: "reg.ic".into(),
                vin: pin("3V3", "9"),
                gnd: pin("GND", "1"),
                sw: pin("net-led.anode", "2"),
                fb: None,
                input_caps: Vec::new(),
                support: Vec::new(),
                switch_parts: Vec::new(),
            });
    }

    #[test]
    fn a_regulators_ground_pad_on_a_relief_is_a_warning_and_one_joined_solid_is_not() {
        let mut board = starving();
        let before = board.fill_report().unwrap();
        assert!(before.regulator_grounds.is_empty(), "{}", before.text());
        assert!(
            !before.text().contains("switching regulators' ground pads"),
            "{}",
            before.text()
        );

        regulator_on(&mut board);
        let report = board.fill_report().unwrap();
        let top: Vec<&RegulatorGround> = report
            .regulator_grounds
            .iter()
            .filter(|g| g.layer == "top")
            .collect();
        assert_eq!(top.len(), 1, "{}", report.text());
        let g = top[0];
        assert_eq!(
            (g.part.as_str(), g.pad.as_str(), g.net.as_str(), g.join),
            ("D1", "1", "GND", JoinKind::Thermal)
        );
        assert!(g.starved, "the pour starves D1.1: {}", report.text());
        assert_eq!(g.stated_by, None);
        let text = report.text();
        assert!(
            text.contains(
                "switching regulators' ground pads a fill does not join with solid copper:"
            ),
            "{text}"
        );
        assert!(
            text.contains("warning: D1.1 on top (GND) at (")
                && text.contains(
                    "the ground of the switching regulator `reg.ic`: the pour holds it on a thermal relief, "
                )
                && text.contains(
                    "join it solid with `.pour_connection &= PadConnection::Solid` on its pin `reg.ic.vin.neg`, which reaches the pad D1.1"
                ),
            "{text}"
        );
        // The JSON has the same.
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["regulator_grounds"][0]["path"], "reg.ic");
        assert_eq!(json["regulator_grounds"][0]["pin"], "reg.ic.vin.neg");
        assert_eq!(json["regulator_grounds"][0]["fills"][0]["source"], "pour");

        // The pin that states its pads solid takes the warning away: the pad is joined solid.
        board
            .placed
            .designed
            .intent_mut()
            .pad_pours
            .push(netsmith_core::PadPour {
                path: "reg.ic.vin.neg".into(),
                pins: vec![netsmith_core::PinRef {
                    refdes: "D1".into(),
                    pin: "1".into(),
                }],
                connection: Some(netsmith_core::PadConnection::Solid),
                spoke_width: None,
            });
        let solid = board.fill_report().unwrap();
        assert!(solid.regulator_grounds.is_empty(), "{}", solid.text());
        let pad = solid
            .fills
            .iter()
            .filter(|f| f.layer == "top")
            .flat_map(|f| &f.pads)
            .find(|p| p.part == "D1" && p.pad == "1")
            .unwrap();
        assert_eq!((pad.join, pad.joined), (JoinKind::Solid, true));

        // A pin that states a relief keeps the warning, and it names that pin.
        board.placed.designed.intent_mut().pad_pours[0].connection =
            Some(netsmith_core::PadConnection::Thermal);
        let thermal = board.fill_report().unwrap();
        let g = thermal
            .regulator_grounds
            .iter()
            .find(|g| g.layer == "top")
            .unwrap();
        assert_eq!(g.stated_by.as_deref(), Some("reg.ic.vin.neg"));
    }

    /// A zone of the routes file on F.Cu of `net` over `area`, with the pad connection `pads`
    /// and the priority `priority`.
    fn zone(
        net: &str,
        area: crate::geometry::Rect,
        pads: crate::board::ZonePads,
        priority: u32,
    ) -> crate::board::BoardZone {
        crate::board::BoardZone {
            patch: false,
            net: net.into(),
            layers: vec![LayerId::Top],
            outline: area.corners().to_vec(),
            holes: Vec::new(),
            priority,
            clearance: 0.2,
            min_width: 0.2,
            pads,
            thermal_gap: 0.3,
            spoke_width: 0.3,
            islands: crate::board::ZoneIslands::Remove,
            island_min_area: None,
        }
    }

    fn unjoinable_findings(board: &crate::stage::Routed) -> usize {
        netsmith_geom::drc_check(
            &board.kicad_pcb(),
            Some(&board.designed().kicad_pro()),
            &Default::default(),
        )
        .unwrap()
        .findings
        .iter()
        .filter(|f| f.rule.id() == "unjoinable_thermal")
        .count()
    }

    /// The LED board with a GND pour on the top, thermal reliefs at its pads.
    fn poured_top() -> crate::stage::Routed {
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
        board
    }

    /// The joins of the pour's fill on the top, but of `but`: each pad with how it is joined.
    fn pour_joins(report: &FillReport, but: (&str, &str)) -> Vec<(String, String, JoinKind, bool)> {
        let mut joins: Vec<_> = report
            .fills
            .iter()
            .filter(|f| f.layer == "top" && f.source == FillSource::Pour)
            .flat_map(|f| f.pads.iter())
            .filter(|p| (p.part.as_str(), p.pad.as_str()) != but)
            .map(|p| (p.part.clone(), p.pad.clone(), p.join, p.joined))
            .collect();
        joins.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        joins
    }

    #[test]
    fn a_patch_zone_joins_a_pad_solid_and_keeps_the_rest_of_the_pour() {
        // Issue #1608: a solid GND zone marked `patch` over one GND pad of a thermal GND pour
        // joins that pad solid, and the pour stays, with its other pads as they were; the same
        // zone without the mark replaces the pour on the layer (issue #1314).
        use crate::board::ZonePads;
        let mut board = poured_top();
        let before = board.fill_report().unwrap();
        let pad = before
            .fills
            .iter()
            .filter(|f| f.layer == "top" && f.source == FillSource::Pour)
            .flat_map(|f| f.pads.iter())
            .find(|p| p.join == JoinKind::Thermal && p.joined)
            .unwrap_or_else(|| panic!("a GND pad the pour joins: {}", before.text()))
            .clone();
        let around = crate::geometry::Rect::new(
            Pt::new(pad.at.x - 1.2, pad.at.y - 1.2),
            Pt::new(pad.at.x + 1.2, pad.at.y + 1.2),
        );
        let mut patch = zone("GND", around, ZonePads::Solid, 0);
        patch.patch = true;
        board.zones.push(patch.clone());
        assert!(!board.replaced(LayerId::Top, "GND"));
        assert_eq!(board.zone_lift(), 1, "the patch is written above the pour");
        let report = board.fill_report().unwrap();
        let joins: Vec<(FillSource, JoinKind, bool)> = report
            .fills
            .iter()
            .filter(|f| f.layer == "top")
            .flat_map(|f| f.pads.iter().map(move |p| (f.source, p)))
            .filter(|(_, p)| (p.part.as_str(), p.pad.as_str()) == (&pad.part, &pad.pad))
            .map(|(source, p)| (source, p.join, p.joined))
            .collect();
        assert!(
            joins.contains(&(FillSource::Zone, JoinKind::Solid, true)),
            "{joins:?}\n{}",
            report.text()
        );
        let but = (pad.part.as_str(), pad.pad.as_str());
        assert!(!pour_joins(&before, but).is_empty(), "{}", before.text());
        assert_eq!(
            pour_joins(&report, but),
            pour_joins(&before, but),
            "{}",
            report.text()
        );
        assert_eq!(report.counts.unjoinable, 0, "{}", report.text());

        // Without the mark the zone replaces the pour: no fill of the pour is left on the top.
        patch.patch = false;
        board.zones = vec![patch];
        assert!(board.replaced(LayerId::Top, "GND"));
        let replaced = board.fill_report().unwrap();
        assert!(
            !replaced
                .fills
                .iter()
                .any(|f| f.layer == "top" && f.source == FillSource::Pour),
            "{}",
            replaced.text()
        );
    }

    /// `board` with each of `parts` taken for a switching regulator, its ground pad `pad` on GND
    /// on the IC's pin `pin`: `(refdes, pad, pin)`.
    fn regulators(board: &mut crate::stage::Routed, parts: &[(&str, &str, &str)]) {
        let pin = |net: &str, pad: &str, name: &str| netsmith_core::RegulatorPin {
            net: net.into(),
            pads: vec![pad.into()],
            pins: vec![name.into()],
        };
        for (i, (refdes, pad, name)) in parts.iter().enumerate() {
            board
                .placed
                .designed
                .regulators_mut()
                .push(netsmith_core::SwitchingRegulator {
                    refdes: refdes.to_string(),
                    path: format!("stage.reg{i}.ic"),
                    vin: pin("VCC", "9", "vin.pos"),
                    gnd: pin("GND", pad, name),
                    sw: pin("SW", "8", "sw.pos"),
                    fb: None,
                    input_caps: Vec::new(),
                    support: Vec::new(),
                    switch_parts: Vec::new(),
                });
        }
    }

    #[test]
    fn a_regulators_ground_pad_a_patch_zone_joins_solid_is_no_warning() {
        // Issue #1666: the pour holds D1.1 on a thermal relief, and a solid patch of GND over
        // it joins it solid: one fill that joins the pad solid is enough.
        use crate::board::ZonePads;
        let mut board = poured_top();
        regulators(&mut board, &[("D1", "1", "vin.neg")]);
        let before = board.fill_report().unwrap();
        let [g] = before.regulator_grounds.as_slice() else {
            panic!("D1.1 on the pour's relief: {}", before.text());
        };
        assert_eq!((g.part.as_str(), g.pad.as_str()), ("D1", "1"));
        assert_eq!(g.fills.len(), 1, "{}", before.text());
        assert_eq!(
            (g.fills[0].source, g.fills[0].join),
            (FillSource::Pour, JoinKind::Thermal)
        );
        let around = crate::geometry::Rect::new(
            Pt::new(g.at.x - 1.2, g.at.y - 1.2),
            Pt::new(g.at.x + 1.2, g.at.y + 1.2),
        );
        let mut patch = zone("GND", around, ZonePads::Solid, 0);
        patch.patch = true;
        board.zones.push(patch.clone());
        let report = board.fill_report().unwrap();
        // The pour under the patch still holds the pad on its own relief: the warning is not the
        // pour's alone.
        assert!(
            report
                .fills
                .iter()
                .filter(|f| f.layer == "top" && f.source == FillSource::Pour)
                .flat_map(|f| &f.pads)
                .any(|p| (p.part.as_str(), p.pad.as_str()) == ("D1", "1")
                    && p.join == JoinKind::Thermal),
            "{}",
            report.text()
        );
        assert!(
            report.regulator_grounds.is_empty(),
            "the patch joins D1.1 solid: {}",
            report.text()
        );
        assert!(
            !report.text().contains("switching regulators' ground pads"),
            "{}",
            report.text()
        );

        // A patch that relieves the pad too is one more fill that does not join it solid: the
        // warning names both.
        patch.pads = ZonePads::Thermal;
        board.zones = vec![patch];
        let relieved = board.fill_report().unwrap();
        let [g] = relieved.regulator_grounds.as_slice() else {
            panic!("D1.1 relieved by both: {}", relieved.text());
        };
        let sources: Vec<FillSource> = g.fills.iter().map(|f| f.source).collect();
        assert!(
            sources.contains(&FillSource::Zone) && g.fills.len() >= 2,
            "{sources:?}: {}",
            relieved.text()
        );
        assert!(
            g.warning.contains("the zone holds it on a thermal relief")
                && g.warning.contains("the pour "),
            "{}",
            g.warning
        );
    }

    #[test]
    fn following_each_regulator_ground_warning_clears_it() {
        // Issue #1667: two regulators on one ground, each ground pad on a pin of its own (one
        // IC's `vin.neg`, the other's `gnd2`). Each warning names the pin that has its pad; that
        // pin's `Solid`, as the design stage gives it (the pads of the pin), clears the warning.
        let mut board = poured_top();
        regulators(&mut board, &[("D1", "1", "vin.neg"), ("J1", "2", "gnd2")]);
        let report = board.fill_report().unwrap();
        let warned: Vec<(String, String, String)> = report
            .regulator_grounds
            .iter()
            .filter(|g| g.layer == "top")
            .map(|g| (g.part.clone(), g.pad.clone(), g.pin.clone()))
            .collect();
        assert_eq!(
            warned,
            [
                ("D1".into(), "1".into(), "stage.reg0.ic.vin.neg".into()),
                ("J1".into(), "2".into(), "stage.reg1.ic.gnd2".into()),
            ],
            "{}",
            report.text()
        );
        for g in report.regulator_grounds.iter().filter(|g| g.layer == "top") {
            assert!(
                g.warning.contains(&format!("on its pin `{}`", g.pin)),
                "{}",
                g.warning
            );
            let mut followed = board.clone();
            followed
                .placed
                .designed
                .intent_mut()
                .pad_pours
                .push(netsmith_core::PadPour {
                    path: g.pin.clone(),
                    pins: g
                        .pin_pads
                        .iter()
                        .map(|pad| netsmith_core::PinRef {
                            refdes: g.part.clone(),
                            pin: pad.clone(),
                        })
                        .collect(),
                    connection: Some(netsmith_core::PadConnection::Solid),
                    spoke_width: None,
                });
            let after = followed.fill_report().unwrap();
            assert!(
                !after
                    .regulator_grounds
                    .iter()
                    .any(|a| (&a.part, &a.pad, &a.layer) == (&g.part, &g.pad, &g.layer)),
                "following `{}` clears it: {}",
                g.warning,
                after.text()
            );
        }
    }

    #[test]
    fn a_pad_a_solid_zone_of_its_net_joins_is_not_unjoinable_in_the_zone_under_it() {
        // Issue #1292: a thermal GND zone over the board, and a solid GND zone of a higher
        // priority over one of its pads, which the lower zone gives its area: none of the lower
        // zone's spokes is on its fill, but the higher zone's fill joins the pad.
        use crate::board::ZonePads;
        let mut board = crate::board::tests::led_board();
        board.zones.push(zone(
            "GND",
            board.placed.designed.outline.expanded(-0.3),
            ZonePads::Thermal,
            0,
        ));
        let before = board.fill_report().unwrap();
        let pad = before.fills[0]
            .pads
            .iter()
            .find(|p| p.join == JoinKind::Thermal && p.joined)
            .unwrap_or_else(|| panic!("a GND pad the zone joins: {}", before.text()))
            .clone();
        let around = crate::geometry::Rect::new(
            Pt::new(pad.at.x - 1.5, pad.at.y - 1.5),
            Pt::new(pad.at.x + 1.5, pad.at.y + 1.5),
        );
        board.zones.push(zone("GND", around, ZonePads::Solid, 1));
        let report = board.fill_report().unwrap();
        let fills_of_the_pad: Vec<(&FillArea, &FillPad)> = report
            .fills
            .iter()
            .flat_map(|f| f.pads.iter().map(move |p| (f, p)))
            .filter(|(_, p)| (p.part.as_str(), p.pad.as_str()) == (&pad.part, &pad.pad))
            .collect();
        // The higher zone joins it solid; the lower one's relief reaches nothing but is not
        // unjoinable.
        assert!(
            fills_of_the_pad
                .iter()
                .any(|(_, p)| p.join == JoinKind::Solid && p.joined),
            "{}",
            report.text()
        );
        assert!(
            fills_of_the_pad
                .iter()
                .any(|(_, p)| p.join == JoinKind::Thermal && p.joined_spokes == Some(0)),
            "{}",
            report.text()
        );
        assert!(report.unjoinable.is_empty(), "{}", report.text());
        assert!(
            fills_of_the_pad.iter().any(|(_, p)| p.joined_elsewhere),
            "{}",
            report.text()
        );
        assert!(
            report
                .text()
                .contains("(joined by another fill of its net)"),
            "{}",
            report.text()
        );
        assert_eq!(report.counts.unjoinable, 0, "{}", report.text());
        // `board drc` (and `fab`, which runs it) judge the pad by the same join.
        assert_eq!(unjoinable_findings(&board), 0);
    }

    #[test]
    fn a_pad_is_counted_by_the_spokes_that_reach_the_fill() {
        let pad = |join| fill_pad("U1".into(), "2".into(), Pt::new(0.0, 0.0), join);
        let thermal = |spokes, reach, tracks| netsmith_geom::PadJoin::Thermal {
            spokes,
            reach,
            lone: 0,
            tracks,
            unjoinable: (reach == 0).then(|| netsmith_geom::Unjoinable::Blocked(Vec::new())),
            elsewhere: false,
        };
        let mut c = JoinCounts::default();
        for join in [
            thermal(4, 1, 0),
            thermal(4, 1, 1),
            thermal(4, 3, 0),
            thermal(0, 0, 0),
            netsmith_geom::PadJoin::Solid { touched: true },
            netsmith_geom::PadJoin::Unjoined,
        ] {
            c.add(&pad(join));
        }
        assert_eq!(
            c,
            JoinCounts {
                no_spokes: 1,
                one_spoke: 2,
                two_or_more_spokes: 1,
                solid: 1,
                none: 1,
                starved: 1,
                unjoinable: 1,
            }
        );
    }
}
