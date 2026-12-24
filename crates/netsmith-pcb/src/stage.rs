//! The board at each stage it passes: [`Designed`], [`Placed`] and [`Routed`]
//! (`docs/research/staged-board-design.md`). Each stage holds the one before it, as a field and
//! through [`Placed::designed`] and [`Routed::placed`], and the stages are what one stage hands
//! the next: the design stage gives a [`Designed`] ([`ToPlace::of`]), the placer gives a
//! [`Placed`], the router routes a [`Routed`] that starts as a [`Routed::seed`], and fab writes a
//! [`Routed`].
//!
//! Each stage owns the fields it adds (step f of the plan), and a stage does not dereference to
//! the stage before it: a function that asks for a `&Placed` is not given a `&Routed` without
//! [`Routed::placed`], and a [`Designed`] method cannot read a pose or copper. Each method of the
//! board is on the least stage it reads: a design fact on [`Designed`], a pose on [`Placed`],
//! copper on [`Routed`].

use std::collections::{BTreeMap, BTreeSet};

use netsmith_core::Process;

use crate::board::{
    BoardCutout, BoardDesign, BoardKeepout, BoardNet, BoardPour, BoardZone, FixedCopper, Plane,
    Teardrop, Track, Via,
};
use crate::board::{NmPt, Part, PartAt, Pose, micro_degrees};
use crate::geometry::Rect;
use crate::overhang::Overhang;
use crate::placement::PlaceOptions;
use crate::rules::Rules;

/// A board as the design stage gives it: its parts, nets, process and edge. Its parts have no
/// place: a [`Placed`] holds one [`Pose`] for each.
#[derive(Debug, Clone, PartialEq)]
pub struct Designed {
    /// The design the board was made from, shared and never copied (step d of
    /// `docs/research/staged-board-design.md`): its net intent is read through
    /// [`Designed::intent`]. It is not written with the board: `dev route`'s file holds it beside
    /// the board, and a board read alone (`netsmith-pcb`'s fixtures) has an empty one.
    pub design: BoardDesign,
    pub name: String,
    /// The board edge, in mm: a rectangle, with corners rounded by `corner_radius`. On a
    /// board with a `polygon` outline, the box that holds the polygon.
    pub outline: Rect,
    /// The radius of the outline's four corners, 0 for square ones (and for a polygon).
    pub corner_radius: f64,
    /// The board edge when it is not a rectangle with four equal corners, on the sheet
    /// (issue #57). [`Designed::edge`] is the edge whichever shape it is.
    pub polygon: Option<crate::polygon::Polygon>,
    /// Rectangular holes inside the outline.
    pub cutouts: Vec<BoardCutout>,
    /// The outer layers that are poured, top first. Every net with a pour is a net of the
    /// board.
    pub pours: Vec<BoardPour>,
    /// Areas where tracks, vias, copper or parts are not allowed.
    pub keepouts: Vec<BoardKeepout>,
    /// The parts, in the design's order, with no pose.
    pub parts: Vec<Part>,
    pub nets: Vec<BoardNet>,
    /// What the board is to be made to, derived from its process ([`Rules::for_process`]) when
    /// the board is made or read, and not written. On a routed board the signal track width is
    /// the one the router routed at (`netsmith_router::RouteOptions::track_width`), which may
    /// be wider than the process's.
    pub rules: Rules,
    /// The process it is made with, which the writers take the stackup from.
    pub process: Process,
    /// The inner layers, from the top. Empty for a two-layer board. Every net with a plane
    /// is a net of the board.
    pub planes: Vec<Plane>,
    /// The width that gives each net of the design's impedance targets its impedance on each
    /// layer a track may be on (issue #1025), solved once from the build-up: what
    /// [`Designed::track_width_on`] draws the net at.
    pub impedance_widths: Vec<crate::impedance::TargetWidth>,
    /// The parts the person said may hang over the board edge, by reference designator
    /// (ADR 0045, "Built: overhang"). [`Placed::check_placement`] does not report the
    /// courtyard of such a part past an edge it may hang over.
    pub overhang: BTreeMap<String, Overhang>,
    /// The parts whose place the design's requirements pin, by reference designator (ADR
    /// 0045): the placer did not move them, whatever its seed.
    pub pinned: BTreeSet<String>,
}

/// A board whose parts are placed: what the placer gives, with no copper.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub designed: Designed,
    /// Where each part is, one for each of [`Designed::parts`] and in the same order:
    /// [`Placed::part_at`], [`Placed::part`] and [`Placed::parts`] give a part with its pose.
    pub poses: Vec<Pose>,
    /// The parts the layout file puts where an imported KiCad board has them (an entry with
    /// `source = "import"`, which `netsmith routes import` writes), by reference designator:
    /// [`Placed::check_placement`] lets two of them share courtyard area
    /// ([`Placed::imported_overlaps`]). Empty for a board with no such entry.
    pub imported: BTreeSet<String>,
    /// The layout file's waivers of findings of a part's own footprint (issue #1196), as
    /// [`crate::apply_layout`] read them: the part by its path, the rule, the pads or the place
    /// (in mm from the outline's corner), the reason and the source. [`Placed::drc_waivers`]
    /// gives them to the design rules check.
    pub drc_waivers: Vec<crate::layout::RuleWaiver>,
    /// The designators the placer put off their own side, above the part, or could keep off no
    /// pad (issue #1729, [`crate::LabelPlace`]): `fab` lists them in `fab-notes.txt`. Empty for a
    /// board whose labels the placer did not place.
    pub labels: Vec<crate::LabelPlace>,
}

/// A board as routed: a [`Placed`] with copper. It may hold no copper, or only the routes
/// file's: the router starts from a [`Routed::seed`] and fills the rest, and the design rules
/// check of a board that is only placed reads a [`Routed::unrouted`].
#[derive(Debug, Clone, PartialEq)]
pub struct Routed {
    pub placed: Placed,
    /// Routed copper. Empty until the board is routed.
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// The teardrops where tracks meet pads and vias; empty until the board is routed, and
    /// after it when they are switched off.
    pub teardrops: Vec<Teardrop>,
    /// The copper a routes file fixed (ADR 0030, [`crate::routes`]): the router keeps it as it
    /// is and adds none to a locked net. Empty for a board with no routes file.
    pub fixed: FixedCopper,
    /// The zones a routes file fixed ([`BoardZone`]). Empty for a board with no routes file, or
    /// one whose file has none.
    pub zones: Vec<BoardZone>,
}

/// A [`Designed`] before its parts are placed, with what the placer is told: what
/// [`ToPlace::of`] makes of a design, and what the placer places.
#[derive(Debug, Clone)]
pub struct ToPlace {
    /// The board, in an outline of no size, its parts with no pose: the placer gives it its
    /// outline and the poses ([`ToPlace::into_placed`]).
    pub designed: Designed,
    /// What the layout file and the caller said, before the requirements were turned into
    /// places.
    pub base: PlaceOptions,
    /// `base` with the requirements' fixed parts, wants, offsets, faces and overhangs: what the
    /// placer keeps to.
    pub placement: PlaceOptions,
}

impl ToPlace {
    /// Where each part is before the placer moves it: at the origin, unturned, on the face
    /// the options and the requirements gave it ([`PlaceOptions::sides`]), the front if none
    /// did.
    pub fn start(&self) -> Vec<Pose> {
        start_poses(&self.designed.parts, &self.placement)
    }

    /// The board with the parts at `poses` (one for each part, as [`ToPlace::start`] gives
    /// them) in an outline of `outline`: the placed stage, which the placer hands on.
    pub fn into_placed(self, outline: Rect, corner_radius: f64, poses: Vec<Pose>) -> Placed {
        let mut designed = self.designed;
        designed.outline = outline;
        designed.corner_radius = corner_radius;
        Placed::new(designed, poses)
    }
}

/// The poses of `parts` before any is placed: each at the origin on the face `placement` gives
/// it ([`ToPlace::start`]).
pub(crate) fn start_poses(parts: &[Part], placement: &PlaceOptions) -> Vec<Pose> {
    parts
        .iter()
        .map(|p| Pose::on(placement.sides.get(&p.refdes).copied().unwrap_or_default()))
        .collect()
}

impl Placed {
    /// The board of `designed` with its parts at `poses`, one for each part and in the same
    /// order: what the placer gives.
    pub fn new(designed: Designed, poses: Vec<Pose>) -> Placed {
        assert_eq!(
            designed.parts.len(),
            poses.len(),
            "a placed board has one pose for each part"
        );
        Placed {
            designed,
            poses,
            imported: BTreeSet::new(),
            drc_waivers: Vec::new(),
            labels: Vec::new(),
        }
    }

    /// Part `i` of [`Designed::parts`] with its pose.
    pub fn part_at(&self, i: usize) -> PartAt<'_> {
        PartAt::new(&self.designed.parts[i], self.poses[i])
    }

    /// Every part with its pose, in the order of [`Designed::parts`].
    pub fn parts(&self) -> impl ExactSizeIterator<Item = PartAt<'_>> + DoubleEndedIterator + Clone {
        debug_assert_eq!(
            self.designed.parts.len(),
            self.poses.len(),
            "a pose for each part"
        );
        self.designed
            .parts
            .iter()
            .zip(&self.poses)
            .map(|(part, pose)| PartAt::new(part, *pose))
    }

    /// The part `refdes` with its pose, if the board has it ([`Designed::part`] without the
    /// pose).
    pub fn part(&self, refdes: &str) -> Option<PartAt<'_>> {
        self.parts().find(|p| p.refdes == refdes)
    }

    /// Keep the parts (and their poses) for which `keep` is true, in their order.
    pub fn retain_parts(&mut self, mut keep: impl FnMut(&Part) -> bool) {
        let kept: Vec<bool> = self.designed.parts.iter().map(&mut keep).collect();
        let mut k = kept.iter();
        self.designed
            .parts
            .retain(|_| *k.next().expect("one for each part"));
        let mut k = kept.iter();
        self.poses.retain(|_| *k.next().expect("one for each pose"));
    }

    /// Add `part` at `pose`, after the others.
    pub fn push_part(&mut self, part: Part, pose: Pose) {
        self.designed.parts.push(part);
        self.poses.push(pose);
    }

    /// The pose of the part `refdes` to change, if the board has it.
    pub fn pose_mut(&mut self, refdes: &str) -> Option<&mut Pose> {
        let i = self
            .designed
            .parts
            .iter()
            .position(|p| p.refdes == refdes)?;
        Some(&mut self.poses[i])
    }

    /// Each part with its pose to change.
    pub fn poses_mut(&mut self) -> impl Iterator<Item = (&Part, &mut Pose)> {
        self.designed.parts.iter().zip(&mut self.poses)
    }

    pub fn designed(&self) -> &Designed {
        &self.designed
    }

    pub fn into_designed(self) -> Designed {
        self.designed
    }
}

impl Routed {
    /// What the router starts from: `placed`, on which the caller lays the routes file's copper
    /// (`apply_routes`) before the router fills the rest.
    pub fn seed(placed: Placed) -> Routed {
        Routed::unrouted(placed)
    }

    /// `placed` with no copper: what the design rules check and the findings of a board that
    /// is placed and not routed read.
    pub fn unrouted(placed: Placed) -> Routed {
        Routed {
            placed,
            tracks: Vec::new(),
            vias: Vec::new(),
            teardrops: Vec::new(),
            fixed: FixedCopper::default(),
            zones: Vec::new(),
        }
    }

    pub fn placed(&self) -> &Placed {
        &self.placed
    }

    pub fn designed(&self) -> &Designed {
        &self.placed.designed
    }

    /// The placed board, its copper dropped.
    pub fn into_placed(self) -> Placed {
        self.placed
    }
}

mod serde_impl {
    //! A board's JSON (`dev route`'s file and `netsmith-pcb`'s fixtures): every field of every
    //! stage in one object, in the order the one board type wrote them before the stages owned
    //! their fields, so a file reads back the same. The design and the rules are not written
    //! ([`Designed::design`], [`Designed::rules`]): a board read back has an empty design and the
    //! rules of its process.

    use super::*;
    use crate::board::{BoardCutout, BoardKeepout, BoardPour};
    use serde::{Deserialize, Serialize};

    fn empty<T>(v: &&[T]) -> bool {
        v.is_empty()
    }

    fn no_names(v: &&BTreeSet<String>) -> bool {
        v.is_empty()
    }

    fn no_fixed(f: &&FixedCopper) -> bool {
        f.is_empty()
    }

    #[derive(Serialize)]
    struct Out<'a> {
        name: &'a str,
        outline: &'a Rect,
        corner_radius: f64,
        polygon: &'a Option<crate::polygon::Polygon>,
        cutouts: &'a [BoardCutout],
        pours: &'a [BoardPour],
        keepouts: &'a [BoardKeepout],
        parts: Vec<PartOut<'a>>,
        nets: &'a [BoardNet],
        process: &'a Process,
        planes: &'a [Plane],
        tracks: &'a [Track],
        vias: &'a [Via],
        teardrops: &'a [Teardrop],
        #[serde(skip_serializing_if = "empty")]
        impedance_widths: &'a [crate::impedance::TargetWidth],
        overhang: &'a BTreeMap<String, Overhang>,
        pinned: &'a BTreeSet<String>,
        #[serde(skip_serializing_if = "no_names")]
        imported: &'a BTreeSet<String>,
        #[serde(skip_serializing_if = "no_fixed")]
        fixed: &'a FixedCopper,
        #[serde(skip_serializing_if = "empty")]
        zones: &'a [BoardZone],
        #[serde(skip_serializing_if = "empty")]
        drc_waivers: &'a [crate::layout::RuleWaiver],
        #[serde(skip_serializing_if = "empty")]
        labels: &'a [crate::LabelPlace],
    }

    #[derive(Deserialize)]
    struct In {
        name: String,
        outline: Rect,
        corner_radius: f64,
        polygon: Option<crate::polygon::Polygon>,
        cutouts: Vec<BoardCutout>,
        pours: Vec<BoardPour>,
        keepouts: Vec<BoardKeepout>,
        parts: Vec<PartIn>,
        nets: Vec<BoardNet>,
        process: Process,
        planes: Vec<Plane>,
        tracks: Vec<Track>,
        vias: Vec<Via>,
        #[serde(default)]
        teardrops: Vec<Teardrop>,
        #[serde(default)]
        impedance_widths: Vec<crate::impedance::TargetWidth>,
        overhang: BTreeMap<String, Overhang>,
        pinned: BTreeSet<String>,
        #[serde(default)]
        imported: BTreeSet<String>,
        #[serde(default)]
        fixed: FixedCopper,
        #[serde(default)]
        zones: Vec<BoardZone>,
        #[serde(default)]
        drc_waivers: Vec<crate::layout::RuleWaiver>,
        #[serde(default)]
        labels: Vec<crate::LabelPlace>,
    }

    /// A part as the board's JSON writes it: its facts with its pose between them, in the order
    /// the one part type wrote them before the part and its pose were split.
    #[derive(Serialize)]
    struct PartOut<'a> {
        refdes: &'a str,
        path: &'a str,
        kind: &'a str,
        provides: &'a [String],
        #[serde(skip_serializing_if = "Option::is_none")]
        declared_kind: Option<netsmith_core::PartKind>,
        value: &'a str,
        library_id: &'a str,
        footprint: &'a crate::Footprint,
        power_pads: &'a [String],
        at: crate::geometry::Pt,
        rotation: f64,
        side: crate::Side,
        reference_side: crate::ReferenceSide,
        #[serde(skip_serializing_if = "Option::is_none")]
        designator: Option<crate::DesignatorPlace>,
        #[serde(skip_serializing_if = "plain_silk")]
        silk: &'a crate::Silk,
        height: Option<f64>,
        #[serde(skip_serializing_if = "zero")]
        standoff: f64,
        #[serde(skip_serializing_if = "zero")]
        height_growth: f64,
        #[serde(skip_serializing_if = "zero")]
        routing_margin: f64,
        #[serde(skip_serializing_if = "zero")]
        soft_margin: f64,
        #[serde(skip_serializing_if = "str::is_empty")]
        soft_margin_source: &'a str,
        #[serde(skip_serializing_if = "empty")]
        apart: &'a [crate::PartApart],
        protrusion: &'a Option<crate::protrusion::Protrusion>,
        hand_fitted: bool,
        symbol: &'a Option<netsmith_kicad::SymbolLink>,
        #[serde(skip_serializing_if = "empty")]
        layout: &'a [crate::part_layout::PartGuideline],
        #[serde(skip_serializing_if = "empty")]
        contacts: &'a [(String, crate::geometry::Pt)],
    }

    fn zero(v: &f64) -> bool {
        *v == 0.0
    }

    fn plain_silk(v: &&crate::Silk) -> bool {
        v.is_designator()
    }

    impl<'a> PartOut<'a> {
        fn of(p: PartAt<'a>) -> PartOut<'a> {
            let (part, pose) = (p.part, p.pose);
            PartOut {
                refdes: &part.refdes,
                path: &part.path,
                kind: &part.kind,
                provides: &part.provides,
                declared_kind: part.declared_kind,
                value: &part.value,
                library_id: &part.library_id,
                footprint: &part.footprint,
                power_pads: &part.power_pads,
                at: pose.at_mm(),
                rotation: pose.rotation(),
                side: pose.side,
                reference_side: pose.reference_side,
                designator: pose.designator,
                silk: &part.silk,
                height: part.height,
                standoff: part.standoff,
                height_growth: part.height_growth,
                routing_margin: part.routing_margin,
                soft_margin: part.soft_margin,
                soft_margin_source: &part.soft_margin_source,
                apart: &part.apart,
                protrusion: &part.protrusion,
                hand_fitted: part.hand_fitted,
                symbol: &part.symbol,
                layout: &part.layout,
                contacts: &part.contacts,
            }
        }
    }

    /// A part as the board's JSON holds it, read back and split into the part and its pose.
    #[derive(Deserialize)]
    struct PartIn {
        refdes: String,
        path: String,
        kind: String,
        provides: Vec<String>,
        #[serde(default)]
        declared_kind: Option<netsmith_core::PartKind>,
        value: String,
        library_id: String,
        footprint: crate::Footprint,
        power_pads: Vec<String>,
        at: crate::geometry::Pt,
        rotation: f64,
        side: crate::Side,
        reference_side: crate::ReferenceSide,
        #[serde(default)]
        designator: Option<crate::DesignatorPlace>,
        #[serde(default)]
        silk: crate::Silk,
        height: Option<f64>,
        #[serde(default)]
        standoff: f64,
        #[serde(default)]
        height_growth: f64,
        #[serde(default)]
        routing_margin: f64,
        #[serde(default)]
        soft_margin: f64,
        #[serde(default)]
        soft_margin_source: String,
        #[serde(default)]
        apart: Vec<crate::PartApart>,
        protrusion: Option<crate::protrusion::Protrusion>,
        hand_fitted: bool,
        #[serde(default)]
        symbol: Option<netsmith_kicad::SymbolLink>,
        #[serde(default)]
        layout: Vec<crate::part_layout::PartGuideline>,
        #[serde(default)]
        contacts: Vec<(String, crate::geometry::Pt)>,
    }

    impl PartIn {
        fn split(self) -> (Part, Pose) {
            let pose = Pose {
                at: NmPt::of_mm(self.at),
                turn: micro_degrees(self.rotation),
                side: self.side,
                reference_side: self.reference_side,
                designator: self.designator,
            };
            let part = Part {
                refdes: self.refdes,
                path: self.path,
                kind: self.kind,
                provides: self.provides,
                declared_kind: self.declared_kind,
                value: self.value,
                library_id: self.library_id,
                footprint: self.footprint,
                power_pads: self.power_pads,
                silk: self.silk,
                height: self.height,
                standoff: self.standoff,
                height_growth: self.height_growth,
                routing_margin: self.routing_margin,
                soft_margin: self.soft_margin,
                soft_margin_source: self.soft_margin_source,
                apart: self.apart,
                protrusion: self.protrusion,
                hand_fitted: self.hand_fitted,
                symbol: self.symbol,
                layout: self.layout,
                contacts: self.contacts,
            };
            (part, pose)
        }
    }

    static NO_FIXED: FixedCopper = FixedCopper {
        tracks: 0,
        vias: 0,
        locked: BTreeSet::new(),
    };

    fn out<'a>(placed: &'a Placed, copper: Option<&'a Routed>) -> Out<'a> {
        let d = &placed.designed;
        Out {
            name: &d.name,
            outline: &d.outline,
            corner_radius: d.corner_radius,
            polygon: &d.polygon,
            cutouts: &d.cutouts,
            pours: &d.pours,
            keepouts: &d.keepouts,
            parts: placed.parts().map(PartOut::of).collect(),
            nets: &d.nets,
            process: &d.process,
            planes: &d.planes,
            tracks: copper.map_or(&[], |r| &r.tracks),
            vias: copper.map_or(&[], |r| &r.vias),
            teardrops: copper.map_or(&[], |r| &r.teardrops),
            impedance_widths: &d.impedance_widths,
            overhang: &d.overhang,
            pinned: &d.pinned,
            imported: &placed.imported,
            fixed: copper.map_or(&NO_FIXED, |r| &r.fixed),
            zones: copper.map_or(&[], |r| &r.zones),
            drc_waivers: &placed.drc_waivers,
            labels: &placed.labels,
        }
    }

    /// A part with its pose is written as it is in a board's `parts`.
    impl Serialize for PartAt<'_> {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            PartOut::of(*self).serialize(s)
        }
    }

    /// A placed board is written as a routed one with no copper.
    impl Serialize for Placed {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            out(self, None).serialize(s)
        }
    }

    impl Serialize for Routed {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            out(&self.placed, Some(self)).serialize(s)
        }
    }

    /// A board read back has the rules of its process, which are not written, and an empty
    /// design.
    impl<'de> Deserialize<'de> for Routed {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Routed, D::Error> {
            let b = In::deserialize(d)?;
            let rules = Rules::for_process(&b.process).map_err(serde::de::Error::custom)?;
            let (parts, poses) = b.parts.into_iter().map(PartIn::split).unzip();
            Ok(Routed {
                placed: Placed {
                    designed: Designed {
                        design: BoardDesign::default(),
                        name: b.name,
                        outline: b.outline,
                        corner_radius: b.corner_radius,
                        polygon: b.polygon,
                        cutouts: b.cutouts,
                        pours: b.pours,
                        keepouts: b.keepouts,
                        parts,
                        nets: b.nets,
                        rules,
                        process: b.process,
                        planes: b.planes,
                        impedance_widths: b.impedance_widths,
                        overhang: b.overhang,
                        pinned: b.pinned,
                    },
                    poses,
                    imported: b.imported,
                    drc_waivers: b.drc_waivers,
                    labels: b.labels,
                },
                tracks: b.tracks,
                vias: b.vias,
                teardrops: b.teardrops,
                fixed: b.fixed,
                zones: b.zones,
            })
        }
    }
}
