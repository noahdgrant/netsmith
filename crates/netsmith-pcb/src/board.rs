//! The board's parts, nets, copper and the rest of what its stages hold
//! ([`crate::stage`]): a design's parts as placed footprints inside an outline, and its nets as
//! the pads they join.

use std::collections::{BTreeMap, HashMap};

use netsmith_core::{Design, DesignError, Process};
use netsmith_kicad::{MapError, Mapping};

use crate::footprint::{Footprint, FootprintError, FootprintLibrary, Layer, Mount, Pad};
use crate::geometry::{Pt, Rect};
use crate::overhang::{self, Edge, Overhang};
use crate::placement::{DoesNotFit, ORIGIN, PlaceOptions};
use crate::rules::{NetClass, Rules};
use crate::shape::RoundRect;

mod check;
mod features;
mod load;
mod pairs;
mod placed;
mod pose;
mod problems;
mod process;
mod queries;
mod reports;
mod spans;
mod targets;
#[cfg(test)]
pub(crate) mod tests;
mod to_place;

pub use features::*;
pub use pairs::{DEFAULT_SKEW, diff_pairs_of};
pub use placed::*;
pub use pose::*;
pub use problems::*;
pub use process::ViasInPads;
pub use spans::{ViaOffer, span_depth, via_offers};
pub use targets::PairCoupling;

#[derive(Debug)]
pub enum BoardError {
    Design(DesignError),
    /// The board says nothing about how it is to be made.
    NoProcess {
        board: String,
    },
    /// The process cannot make this board: it has layers the router cannot draw, or a
    /// thickness the board has not chosen.
    Process(String),
    /// No footprint is known for this part.
    Map {
        refdes: String,
        error: MapError,
    },
    Footprint {
        refdes: String,
        error: FootprintError,
    },
    /// The placement names a part that the design does not have.
    NoPart {
        refdes: String,
    },
    /// The parts do not fit the size the board was given.
    DoesNotFit(DoesNotFit),
    /// The design's polygon outline is not a board edge: it does not close, or it crosses
    /// itself (issue #57).
    Outline(String),
    /// The design's requirements on where parts go (ADR 0045) cannot all be met: each entry
    /// names what conflicts and the numbers.
    Constraints(Vec<String>),
    /// The requirements of the physical file, the circuit and the layout file provably cannot
    /// all hold, or a courtyard is past an edge nobody allowed: found before the placer ran
    /// (ADR 0045 section 14), so nothing was placed.
    Unplaceable(Box<crate::explain::Precheck>),
    /// A net names a pad that its part's footprint does not have.
    NoPad {
        net: String,
        refdes: String,
        pad: String,
        footprint: String,
        available: Vec<String>,
    },
}

impl std::fmt::Display for BoardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Design(e) => write!(f, "invalid design: {e}"),
            Self::NoProcess { board } => write!(
                f,
                "`{board}` does not say how it is made, and a PCB needs design rules: add `import std::mfg::jlcpcb::TwoLayer` and `.process: TwoLayer` to the board"
            ),
            Self::Process(message) => write!(f, "{message}"),
            Self::Outline(message) => write!(f, "{message}"),
            Self::Map { refdes, error } => write!(f, "{refdes}: {error}"),
            Self::Footprint { refdes, error } => write!(f, "{refdes}: {error}"),
            Self::NoPart { refdes } => write!(
                f,
                "the placement puts {refdes} on a face of the board, but the design has no part {refdes}"
            ),
            Self::DoesNotFit(e) => write!(f, "{e}"),
            Self::Constraints(errors) => write!(
                f,
                "the requirements on where parts go cannot all be met:\n  - {}",
                errors.join("\n  - ")
            ),
            Self::Unplaceable(found) => write!(f, "{}", found.errors().join("\n")),
            Self::NoPad {
                net,
                refdes,
                pad,
                footprint,
                available,
            } => write!(
                f,
                "net {net} joins pad {pad} of {refdes}, but footprint {footprint} has only pads {}",
                available.join(", ")
            ),
        }
    }
}

impl std::error::Error for BoardError {}

/// The box of the outline the design states, from the top left corner of the sheet, as the
/// most it allows (a range's top; infinite where a side is left open), and whether it is
/// known on both sides, and whether its size is a range (the real outline may be smaller).
pub fn outline_box(design: &Design) -> (Rect, bool, bool) {
    let Some(o) = &design.features.outline else {
        return (
            Rect::new(ORIGIN, Pt::new(f64::INFINITY, f64::INFINITY)),
            false,
            false,
        );
    };
    let top = |(_, hi): (f64, f64)| if hi.is_finite() { hi } else { f64::INFINITY };
    let (w, h) = (top(o.width), top(o.height));
    let limit = o.width.0 < o.width.1 - 1e-9 || o.height.0 < o.height.1 - 1e-9;
    (
        Rect::new(ORIGIN, Pt::new(ORIGIN.x + w, ORIGIN.y + h)),
        w.is_finite() && h.is_finite(),
        limit,
    )
}

/// What [`Loaded::of`] found: everything [`ToPlace::of`](crate::stage::ToPlace::of) needs before
/// it turns the requirements into places.
pub struct Loaded {
    pub process: Process,
    pub rules: Rules,
    /// The options with the design's keepouts, cutouts and height limits added.
    pub placement: PlaceOptions,
    /// The footprints, not yet placed.
    pub parts: Vec<Part>,
    /// Where each of `parts` is before placing: at the origin, on the face the options gave it.
    pub poses: Vec<Pose>,
}

impl From<DesignError> for BoardError {
    fn from(e: DesignError) -> Self {
        Self::Design(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BoardNet {
    pub name: String,
    pub pads: Vec<PadRef>,
}

/// The design a board was made from ([`Designed::design`](crate::stage::Designed::design)),
/// shared between the copies of a board,
/// with what the board derives from it once: its switching regulators.
///
/// Two are equal when they hold the same design, or when what a board reads of them is equal:
/// the net intent of [`Designed::intent`](crate::stage::Designed::intent), the parts not fitted and the regulators. So a board made
/// again from a design whose schematic alone changed (a doc comment, a note) is the same board,
/// as it was when the board copied those fields.
#[derive(Clone, Default)]
pub struct BoardDesign {
    design: std::sync::Arc<Design>,
    regulators: std::sync::Arc<Vec<netsmith_core::SwitchingRegulator>>,
}

impl BoardDesign {
    pub fn new(design: std::sync::Arc<Design>) -> BoardDesign {
        let regulators = std::sync::Arc::new(netsmith_core::switching_regulators(&design));
        BoardDesign { design, regulators }
    }

    pub fn design(&self) -> &Design {
        &self.design
    }

    /// The design's net intent to change, for a test or a run that states other intent: the
    /// design is copied first if another board shares it. The regulators stay those of the
    /// design as it was made.
    pub fn intent_mut(&mut self) -> &mut netsmith_core::Features {
        &mut std::sync::Arc::make_mut(&mut self.design).features
    }

    pub fn regulators(&self) -> &[netsmith_core::SwitchingRegulator] {
        &self.regulators
    }

    /// The regulators to change, for a test that takes a part for one.
    pub fn regulators_mut(&mut self) -> &mut Vec<netsmith_core::SwitchingRegulator> {
        std::sync::Arc::make_mut(&mut self.regulators)
    }

    /// What a board reads of its design, for [`PartialEq`].
    fn read(&self) -> impl PartialEq + '_ {
        let f = &self.design.features;
        (
            (
                &f.net_widths,
                &f.net_clearances,
                &f.rail_nets,
                &f.impedance_targets,
                &f.pairs,
                &f.length_groups,
                &f.track_paths,
            ),
            (
                f.corner,
                &f.net_routes,
                &f.net_currents,
                &f.branch_currents,
                &f.pin_currents,
                &f.pad_pours,
                &f.not_fitted,
            ),
            &*self.regulators,
        )
    }
}

impl PartialEq for BoardDesign {
    fn eq(&self, other: &BoardDesign) -> bool {
        std::sync::Arc::ptr_eq(&self.design, &other.design) || self.read() == other.read()
    }
}

impl std::fmt::Debug for BoardDesign {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BoardDesign({:?})", self.design.name)
    }
}

impl crate::stage::Designed {
    /// The design the board was made from.
    pub fn design(&self) -> &Design {
        self.design.design()
    }

    /// The net intent of the design (`netsmith_core::Features`): the widths, clearances,
    /// currents, pairs, paths, routes and corner the design states for its nets, which the
    /// board reads and does not copy.
    pub fn intent(&self) -> &netsmith_core::Features {
        &self.design.design().features
    }

    /// Whether the part `refdes` is not fitted (`.fitted &= false`, issue #1273): its footprint
    /// is on the board and marked `dnp` in the KiCad board.
    pub fn not_fitted(&self, refdes: &str) -> bool {
        self.intent().not_fitted.iter().any(|n| n.refdes == refdes)
    }

    /// The design's switching regulators with their pins by role and the capacitors round them
    /// (issue #1585, [`netsmith_core::switching_regulators`]), found once when the board was
    /// made: the power-stage report and the `switch_node_copper` note read them, since the board
    /// file does not say which part is a regulator.
    pub fn regulators(&self) -> &[netsmith_core::SwitchingRegulator] {
        self.design.regulators()
    }

    /// The design's net intent to change ([`BoardDesign::intent_mut`]): what a test, or a run
    /// that states other intent, writes in place of the design's.
    pub fn intent_mut(&mut self) -> &mut netsmith_core::Features {
        self.design.intent_mut()
    }

    /// The design's regulators to change ([`BoardDesign::regulators_mut`]), for a test.
    pub fn regulators_mut(&mut self) -> &mut Vec<netsmith_core::SwitchingRegulator> {
        self.design.regulators_mut()
    }
}

impl crate::stage::Placed {
    /// The layout file's waivers of findings of a part's own footprint, for the design rules check
    /// (`netsmith_geom::DrcExtras::waivers`): each part by its designator, each place in the frame
    /// of the board file. A waiver of a part the board no longer has is left out
    /// ([`crate::apply_layout`] refuses one).
    pub fn drc_waivers(&self) -> Vec<netsmith_geom::DrcWaiver> {
        self.drc_waivers
            .iter()
            .filter_map(|w| {
                let part = self.parts().find(|p| p.path == w.part)?;
                Some(netsmith_geom::DrcWaiver {
                    key: format!("{}.{}", w.part, w.rule),
                    rule: netsmith_geom::DrcRule::from_id(&w.rule)?,
                    part: part.refdes.clone(),
                    part_at: netsmith_geom::Pt::new(part.pose.at_mm().x, part.pose.at_mm().y),
                    pads: w.pads.clone(),
                    at: w.at.map(|[x, y]| {
                        netsmith_geom::Pt::new(
                            self.designed.outline.min.x + x,
                            self.designed.outline.min.y + y,
                        )
                    }),
                    reason: w.reason.clone(),
                    source: w.source.clone(),
                })
            })
            .collect()
    }
}

/// The copper of a board that a routes file fixed ([`crate::routes`]): the first `tracks` of
/// [`Routed::tracks`](crate::stage::Routed::tracks) and the first `vias` of
/// [`Routed::vias`](crate::stage::Routed::vias), which the router and every pass
/// after it leave exactly as they are, and the nets whose copper is the file's alone (`lock =
/// true`), to which the router adds nothing.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FixedCopper {
    pub tracks: usize,
    pub vias: usize,
    pub locked: std::collections::BTreeSet<String>,
}

impl FixedCopper {
    pub fn is_empty(&self) -> bool {
        self.tracks == 0 && self.vias == 0 && self.locked.is_empty()
    }

    /// Whether the router may add copper to `net`.
    pub fn is_locked(&self, net: &str) -> bool {
        self.locked.contains(net)
    }
}

/// The gap between two boxes, zero if they touch or overlap.
pub fn rect_distance(a: &Rect, b: &Rect) -> f64 {
    let dx = (a.min.x - b.max.x).max(b.min.x - a.max.x).max(0.0);
    let dy = (a.min.y - b.max.y).max(b.min.y - a.max.y).max(0.0);
    dx.hypot(dy)
}

/// The least distance between two segments that do not cross.
fn segment_distance(a: (Pt, Pt), b: (Pt, Pt)) -> f64 {
    let to_segment = |p: Pt, (s, e): (Pt, Pt)| {
        let d = e - s;
        let len2 = d.x * d.x + d.y * d.y;
        let t = if len2 == 0.0 {
            0.0
        } else {
            (((p.x - s.x) * d.x + (p.y - s.y) * d.y) / len2).clamp(0.0, 1.0)
        };
        p.distance(Pt::new(s.x + d.x * t, s.y + d.y * t))
    };
    [
        to_segment(a.0, b),
        to_segment(a.1, b),
        to_segment(b.0, a),
        to_segment(b.1, a),
    ]
    .into_iter()
    .fold(f64::MAX, f64::min)
}

/// The least distance from a segment to a box, zero if it touches it.
fn segment_to_rect((p, q): (Pt, Pt), r: &Rect) -> f64 {
    let steps = ((p.distance(q) / 0.05).ceil() as usize).max(1);
    (0..=steps)
        .map(|k| {
            let t = k as f64 / steps as f64;
            let at = Pt::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t);
            let dx = (r.min.x - at.x).max(at.x - r.max.x).max(0.0);
            let dy = (r.min.y - at.y).max(at.y - r.max.y).max(0.0);
            dx.hypot(dy)
        })
        .fold(f64::MAX, f64::min)
}
