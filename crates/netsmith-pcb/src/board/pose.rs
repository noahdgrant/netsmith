//! The sides of a board, and where a part is on it: its [`Pose`], and the part at its pose
//! ([`PartAt`]), whose pads, courtyard, body and text are on the board.

use super::*;
use crate::footprint::Shape;

/// How far a chord of a drawn arc may lie from the curve when the reference text is kept
/// clear of the silkscreen, in mm.
const ARC_SAGITTA: f64 = 0.01;

/// Which face of the board a part is on.
///
/// A part on the back is the front footprint seen in a mirror along its y axis (its x is
/// negated) and then turned by its rotation, as KiCad flips a footprint to the other side:
/// its pads are on `B.Cu` and its silkscreen and courtyard on the `B.` layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Side {
    #[default]
    Front,
    Back,
}

impl Side {
    /// The face's word in messages and the layout file: `top` or `bottom`.
    pub fn word(self) -> &'static str {
        match self {
            Side::Front => "top",
            Side::Back => "bottom",
        }
    }

    /// The outer copper layer of this face.
    pub fn copper(self) -> LayerId {
        match self {
            Side::Front => LayerId::Top,
            Side::Back => LayerId::Bottom,
        }
    }
}

/// Which side of a part its reference text is on, as the part lies on the board: the text is
/// upright whatever the part's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum ReferenceSide {
    /// Where libraries put it.
    #[default]
    Above = 0,
    Below = 1,
    Left = 2,
    Right = 3,
}

impl ReferenceSide {
    pub const ALL: [ReferenceSide; 4] = [Self::Above, Self::Below, Self::Left, Self::Right];
}

/// Where a part's designator text is when the layout file says (its `designator` entry, issue
/// #1506): the centre of the text as an offset from the footprint's origin on the board, x right
/// and y down, in mm, and the turn of the text, counterclockwise on screen, in degrees. The
/// offset is the board's, not the footprint's: a turn of the part moves neither.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct DesignatorPlace {
    pub at: Pt,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
}

/// The room kept beyond the box of the designator's text when it is kept off the board edge
/// ([`PartAt::text_side_off_edge`]), in mm: what a font's glyphs may reach past netsmith's
/// measure of the text, as the placer's own pad round the text.
pub const TEXT_EDGE_PAD: f64 = 0.15;

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// How many nanometres a length in mm is, to the nearest: how a pose holds a place.
pub fn nm(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

/// How many millionths of a degree a turn in degrees is, to the nearest: how a pose holds a
/// turn.
pub fn micro_degrees(degrees: f64) -> i64 {
    (degrees * 1e6).round() as i64
}

/// A place on the board in whole nanometres, x right and y down, in KiCad's sheet frame (the
/// frame of [`Pt`]). A count of nanometres below 2^53 is exact as an `f64`, so
/// [`NmPt::mm`] gives the nearest `f64` of the place in mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NmPt {
    pub x: i64,
    pub y: i64,
}

impl NmPt {
    pub const fn new(x: i64, y: i64) -> NmPt {
        NmPt { x, y }
    }

    /// The nearest whole nanometres to a place in mm.
    pub fn of_mm(p: Pt) -> NmPt {
        NmPt::new(nm(p.x), nm(p.y))
    }

    /// The place in mm.
    pub fn mm(self) -> Pt {
        Pt::new(self.x as f64 / 1e6, self.y as f64 / 1e6)
    }
}

/// Where a part is on the board: the place of its footprint's origin, its turn, its face and
/// where its designator text is. A board's parts get their poses from the placer, the layout
/// file or the requirements; before placing there are none ([`crate::stage::ToPlace`]).
///
/// The place is whole nanometres and the turn whole millionths of a degree
/// (`docs/research/staged-board-design.md` 1.4), so a pose written and read back is the same
/// pose. Geometry reads them in `f64` through [`Pose::at_mm`] and [`Pose::rotation`]; a pose
/// set from `f64` ([`Pose::set_at_mm`], [`Pose::set_rotation`]) is rounded there.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pose {
    /// Where the footprint's origin is on the board, in nanometres.
    pub at: NmPt,
    /// The turn, counterclockwise on screen, in millionths of a degree.
    pub turn: i64,
    pub side: Side,
    /// Which side of the part its reference text is on.
    pub reference_side: ReferenceSide,
    /// Where its designator text is, when the layout file says (issue #1506); `None` puts it on
    /// its `reference_side`.
    pub designator: Option<DesignatorPlace>,
}

impl Pose {
    /// A part at the origin, unturned, on `side`, with its text where libraries put it: where a
    /// part is before the placer moves it.
    pub fn on(side: Side) -> Pose {
        Pose {
            side,
            ..Pose::default()
        }
    }

    /// A part at `at` (mm), turned `rotation` degrees, on `side`, each rounded to the pose's
    /// units, with its text where libraries put it.
    pub fn at_mm_turned(at: Pt, rotation: f64, side: Side) -> Pose {
        Pose {
            at: NmPt::of_mm(at),
            turn: micro_degrees(rotation),
            side,
            ..Pose::default()
        }
    }

    /// Where the footprint's origin is on the board, in mm.
    pub fn at_mm(&self) -> Pt {
        self.at.mm()
    }

    /// Put the footprint's origin at `at`, in mm, rounded to the nearest nanometre.
    pub fn set_at_mm(&mut self, at: Pt) {
        self.at = NmPt::of_mm(at);
    }

    /// Move the footprint's origin by `by`, in mm, and round the place to the nearest
    /// nanometre.
    pub fn move_mm(&mut self, by: Pt) {
        self.set_at_mm(self.at_mm() + by);
    }

    /// The turn in degrees, counterclockwise on screen.
    pub fn rotation(&self) -> f64 {
        self.turn as f64 / 1e6
    }

    /// Turn the part to `degrees`, rounded to the nearest millionth of a degree.
    pub fn set_rotation(&mut self, degrees: f64) {
        self.turn = micro_degrees(degrees);
    }
}

/// A part with its pose: what the part's pads, courtyard, body and text are on the board.
///
/// It reads the facts of the [`Part`] through `Deref`, so `part_at.refdes` and
/// `part_at.footprint` are the part's, and its pose is `part_at.pose`. The pose is held by value
/// (it is a few numbers), so a view of the part at another pose is a copy with the pose changed:
/// `p.with(Pose { rotation: 90.0, ..p.pose })`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartAt<'a> {
    pub part: &'a Part,
    pub pose: Pose,
}

impl std::ops::Deref for PartAt<'_> {
    type Target = Part;

    fn deref(&self) -> &Part {
        self.part
    }
}

impl std::borrow::Borrow<Part> for PartAt<'_> {
    fn borrow(&self) -> &Part {
        self.part
    }
}

impl<'a> PartAt<'a> {
    pub fn new(part: &'a Part, pose: Pose) -> PartAt<'a> {
        PartAt { part, pose }
    }

    /// This part at another pose.
    pub fn with(self, pose: Pose) -> PartAt<'a> {
        PartAt { pose, ..self }
    }
}

impl PartAt<'_> {
    /// What the standoff of the part's body limits (issue #775): a part on the same face may
    /// stand under the body only as tall as the body stands off the board. A zone the part
    /// carries, in its footprint's frame, over its body, on its own face, that forbids
    /// nothing. `None` for a part on the board (a standoff of zero limits nothing: the courtyard
    /// does) and for a label.
    pub fn standoff_zone(&self) -> Option<crate::placement::CarriedZone> {
        if self.standoff <= 0.0 || self.is_artwork() {
            return None;
        }
        let back = self.pose.side == Side::Back;
        Some(crate::placement::CarriedZone {
            name: format!("{}{}", Part::STANDOFF_ZONE, self.refdes),
            part: self.path.clone(),
            local: self.footprint.body,
            parts: false,
            front: !back,
            back,
            limit: Some(self.standoff),
            on_carrier_face: true,
        })
    }

    /// The turn of the text the silkscreen prints, on the board, in degrees counterclockwise:
    /// the layout file's `designator` turn, or 0, upright.
    pub fn text_turn(&self) -> f64 {
        self.pose.designator.map_or(0.0, |d| d.turn)
    }

    /// The box round the text the silkscreen prints for the part, on the board, turned as it
    /// is ([`PartAt::text_turn`]); `None` for a part that prints none, and for artwork.
    pub fn text_rect(&self, rules: &Rules) -> Option<Rect> {
        if self.is_artwork() || self.silk_text().is_none() {
            return None;
        }
        let (w, h) = (self.text_width(rules) / 2.0, self.text_height(rules) / 2.0);
        let r = Rect::new(Pt::new(-w, -h), Pt::new(w, h));
        let r = if self.text_turn() == 0.0 {
            r
        } else {
            r.rotated(self.text_turn())
        };
        Some(r.translated(self.to_board(self.reference_at(rules))))
    }

    /// The side of the part its text goes on so that the text keeps the silk to edge space
    /// (`rules.silk_to_silk`, KiCad's `min_silk_clearance`, with [`TEXT_EDGE_PAD`] for the
    /// font) inside `edge`, as the part lies now (issue #1506): its own side when that keeps
    /// it, else the first of [`ReferenceSide::ALL`] that does, else the one that leaves the
    /// text furthest in. A part whose layout file entry places its designator keeps its side:
    /// the place is the entry's. A part that prints no text keeps its side too.
    pub fn text_side_off_edge(
        &self,
        edge: &crate::polygon::BoardEdge,
        rules: &Rules,
    ) -> ReferenceSide {
        if self.pose.designator.is_some() {
            return self.pose.reference_side;
        }
        let need = rules.silk_to_silk;
        let mut probe = *self;
        let mut depth_of = |side: ReferenceSide| {
            probe.pose.reference_side = side;
            probe
                .text_rect(rules)
                .map(|r| edge.box_depth(&r.expanded(TEXT_EDGE_PAD)))
        };
        let Some(own) = depth_of(self.pose.reference_side) else {
            return self.pose.reference_side;
        };
        if own >= need - 1e-9 {
            return self.pose.reference_side;
        }
        let mut best = (self.pose.reference_side, own);
        for side in ReferenceSide::ALL {
            let depth = depth_of(side).unwrap_or(f64::NEG_INFINITY);
            if depth >= need - 1e-9 {
                return side;
            }
            if depth > best.1 + 1e-9 {
                best = (side, depth);
            }
        }
        best.0
    }

    /// How near this part's courtyard is to `other`'s, and the space their routing margins ask
    /// for between them (`.routing_margin`, issue #1313): `Some((gap, need))`, in mm, when the
    /// courtyards are nearer than the sum of the two margins. The gap is the larger of the
    /// spaces along x and along y between the nearest two shapes of the courtyards, which a
    /// courtyard grown by its margin on every side measures. `None` when they keep the space,
    /// when neither has a margin, when they are on opposite faces and neither has a hole, and
    /// when the courtyards overlap (the placement check says that).
    pub fn margin_short(&self, other: &PartAt<'_>) -> Option<(f64, f64)> {
        let need = self.routing_margin + other.routing_margin;
        if need <= 0.0
            || (self.pose.side != other.pose.side && !self.has_hole() && !other.has_hole())
        {
            return None;
        }
        let mut gap = f64::INFINITY;
        for a in self.courtyards() {
            for b in other.courtyards() {
                let dx = (a.min.x - b.max.x).max(b.min.x - a.max.x);
                let dy = (a.min.y - b.max.y).max(b.min.y - a.max.y);
                gap = gap.min(dx.max(dy));
            }
        }
        (gap > -1e-6 && gap < need - 1e-6).then_some((gap.max(0.0), need))
    }

    /// How near `other`'s courtyard is to this part's, when this part has a soft margin
    /// (`soft margin 3mm round .u1`, issue 1310) that it is nearer than: `Some((gap, margin))`,
    /// in mm. The gap is measured as [`PartAt::margin_short`] measures it, the larger of the
    /// spaces along x and along y between the nearest two shapes of the courtyards. `None` when
    /// the part has no soft margin, when `other` keeps it, when they are on opposite faces and
    /// neither has a hole, and when the courtyards overlap (the placement check says that).
    /// Only this part's margin counts: a margin is asked round the part that states it.
    pub fn soft_short(&self, other: &PartAt<'_>) -> Option<(f64, f64)> {
        let need = self.soft_margin;
        if need <= 0.0
            || (self.pose.side != other.pose.side && !self.has_hole() && !other.has_hole())
        {
            return None;
        }
        let mut gap = f64::INFINITY;
        for a in self.courtyards() {
            for b in other.courtyards() {
                let dx = (a.min.x - b.max.x).max(b.min.x - a.max.x);
                let dy = (a.min.y - b.max.y).max(b.min.y - a.max.y);
                gap = gap.min(dx.max(dy));
            }
        }
        (gap > -1e-6 && gap < need - 1e-6).then_some((gap.max(0.0), need))
    }

    /// What face `face` of the board the part takes room on, and whether that room is its
    /// pads (ADR 0031): a surface-mount part takes its courtyard on its own face
    /// only; a part with a hole takes its courtyard on both, except that a footprint which
    /// draws its courtyard on only one face's layer is judged on the other face by its pads,
    /// each grown by `clearance`, so a part on that face may stand over the rest of its
    /// body. A footprint that draws both courtyard layers, or none, counts on both as ever.
    /// `courts` are the courtyard's shapes to use where it counts, each its own room (the
    /// board's clip of them, if the part may hang over an edge): [`PartAt::courtyards`]. The
    /// boxes are empty where the part takes no room.
    pub fn room_on(&self, face: Side, clearance: f64, courts: &[Rect]) -> Vec<Rect> {
        if !self.has_hole() {
            return if face == self.pose.side {
                courts.to_vec()
            } else {
                Vec::new()
            };
        }
        // The footprint's front layer is the part's own face, whichever it is on.
        let (own, opposite) = self.footprint.courtyard_faces;
        let (here, there) = if face == self.pose.side {
            (own, opposite)
        } else {
            (opposite, own)
        };
        if here || !there {
            return courts.to_vec();
        }
        self.footprint
            .pads
            .iter()
            .map(|p| self.pad_bounds(p).expanded(clearance))
            .collect()
    }

    /// Whether two parts take room in the same place on either face of the board: `court_a`
    /// and `court_b` are the courtyard shapes to count ([`PartAt::room_on`]). A part that stands
    /// excused over the other's protruding pins ([`crate::protrusion`]) takes only its pads there,
    /// against the pads of the other; `zones` are the height limits that rule judges by.
    pub fn rooms_overlap(
        &self,
        court_a: &[Rect],
        other: &PartAt<'_>,
        court_b: &[Rect],
        clearance: f64,
        zones: &[crate::placement::HeightZone],
    ) -> bool {
        let excused = crate::protrusion::excused(self, other, zones);
        [Side::Front, Side::Back].into_iter().any(|face| {
            let (mine, theirs) = match excused {
                Some(pins_first) => {
                    let (protrusion, cover) = if pins_first {
                        (self, other)
                    } else {
                        (other, self)
                    };
                    if face == cover.pose.side {
                        let (t, c) = crate::protrusion::excused_rooms(protrusion, cover, clearance);
                        if pins_first { (t, c) } else { (c, t) }
                    } else {
                        (
                            self.room_on(face, clearance, court_a),
                            other.room_on(face, clearance, court_b),
                        )
                    }
                }
                None => (
                    self.room_on(face, clearance, court_a),
                    other.room_on(face, clearance, court_b),
                ),
            };
            mine.iter().any(|a| theirs.iter().any(|b| a.overlaps(b)))
        })
    }

    /// The largest area two parts share on one face, in mm2, with their rooms as
    /// [`Self::rooms_overlap`] counts them (the courtyards as they lie; the pads grown by
    /// `clearance` where a footprint draws its courtyard on one face only): what the
    /// placement check gives with an overlap, for its size.
    pub fn shared_area(
        &self,
        other: &PartAt<'_>,
        clearance: f64,
        zones: &[crate::placement::HeightZone],
    ) -> f64 {
        let (court_a, court_b) = (self.courtyards(), other.courtyards());
        let excused = crate::protrusion::excused(self, other, zones);
        let share = |a: &Rect, b: &Rect| {
            (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0)
                * (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0)
        };
        [Side::Front, Side::Back]
            .into_iter()
            .map(|face| {
                let plain = || {
                    (
                        self.room_on(face, clearance, &court_a),
                        other.room_on(face, clearance, &court_b),
                    )
                };
                let (mine, theirs) = match excused {
                    Some(pins_first) => {
                        let (protrusion, cover) = if pins_first {
                            (self, other)
                        } else {
                            (other, self)
                        };
                        if face == cover.pose.side {
                            let (t, c) =
                                crate::protrusion::excused_rooms(protrusion, cover, clearance);
                            if pins_first { (t, c) } else { (c, t) }
                        } else {
                            plain()
                        }
                    }
                    None => plain(),
                };
                mine.iter()
                    .flat_map(|a| theirs.iter().map(move |b| share(a, b)))
                    .fold(0.0, f64::max)
            })
            .fold(0.0, f64::max)
    }

    /// Where the centre of the reference text goes, in the footprint's own frame. It is on
    /// the part's [`ReferenceSide`], clear of the footprint's silkscreen and courtyard by the
    /// process's silk to pad space. Above, it is where the library puts it, or further out if
    /// that is nearer than the rules allow. The text is written upright on the board
    /// whatever the part's turn, so its place is found for the part as it lies on the board
    /// and turned back to the footprint's frame. A layout file entry that places the
    /// designator ([`DesignatorPlace`]) puts it there instead.
    pub fn reference_at(&self, rules: &Rules) -> Pt {
        let fp = &self.footprint;
        // The layout file's place, on the board, turned back to the footprint's frame.
        if let Some(d) = self.pose.designator {
            let local = d.at.rotate(-self.pose.rotation());
            return if self.mirrored() {
                Pt::new(-local.x, local.y)
            } else {
                local
            };
        }
        // A point of the footprint's frame as it lies on the board, round the origin.
        let lie = |p: Pt| {
            let p = if self.mirrored() {
                Pt::new(-p.x, p.y)
            } else {
                p
            };
            p.rotate(self.pose.rotation())
        };
        // The box of the courtyard and the silkscreen as the part lies.
        let court = fp
            .courtyard
            .rotated_for(self.mirrored(), self.pose.rotation());
        let silk = fp
            .graphics
            .iter()
            .filter(|g| g.layer == Layer::Silk)
            .flat_map(|g| {
                // An arc bulges past its three points: its chords follow the curve.
                let points = match g.shape {
                    Shape::Arc { .. } => g.shape.outline(ARC_SAGITTA),
                    _ => g.shape.extent_points(),
                };
                points
                    .into_iter()
                    .map(move |p| Rect::new(p, p).expanded(g.stroke / 2.0))
            })
            .fold(court, |a, r| {
                let r = Rect::new(lie(r.min), lie(r.max));
                let r = Rect::new(
                    Pt::new(r.min.x.min(r.max.x), r.min.y.min(r.max.y)),
                    Pt::new(r.min.x.max(r.max.x), r.min.y.max(r.max.y)),
                );
                a.union(&r)
            });
        let height = self.text_height(rules);
        let away = rules.silk_to_pad + rules.min_text_thickness;
        let library = lie(fp.reference_at);
        let on_board = match self.pose.reference_side {
            ReferenceSide::Above => {
                let y = silk.min.y - away - height / 2.0;
                Pt::new(library.x, library.y.min(y))
            }
            ReferenceSide::Below => Pt::new(library.x, silk.max.y + away + height / 2.0),
            ReferenceSide::Left => Pt::new(
                silk.min.x - away - self.text_width(rules) / 2.0,
                silk.centre().y,
            ),
            ReferenceSide::Right => Pt::new(
                silk.max.x + away + self.text_width(rules) / 2.0,
                silk.centre().y,
            ),
        };
        let local = on_board.rotate(-self.pose.rotation());
        if self.mirrored() {
            Pt::new(-local.x, local.y)
        } else {
            local
        }
    }

    /// Whether the part is on the back, which mirrors its footprint.
    pub fn mirrored(&self) -> bool {
        self.pose.side == Side::Back
    }

    /// A point of the footprint's own frame, on the board.
    pub fn to_board(&self, local: Pt) -> Pt {
        let local = if self.mirrored() {
            Pt::new(-local.x, local.y)
        } else {
            local
        };
        self.pose.at_mm() + local.rotate(self.pose.rotation())
    }

    /// A box of the footprint's own frame, on the board.
    pub fn rect_to_board(&self, r: Rect) -> Rect {
        let r = if self.mirrored() { r.mirrored_x() } else { r };
        r.rotated(self.pose.rotation())
            .translated(self.pose.at_mm())
    }

    /// Whether the pad has copper on the front and on the back of the board. A through-hole
    /// pad has both; a surface-mount pad has the face its part is on.
    pub fn pad_layers(&self, pad: &Pad) -> (bool, bool) {
        let (front, back) = pad.copper_layers();
        if self.mirrored() {
            (back, front)
        } else {
            (front, back)
        }
    }

    pub fn pad_centre(&self, pad: &Pad) -> Pt {
        self.to_board(pad.at)
    }

    /// The box the pad's copper spans on the board.
    pub fn pad_bounds(&self, pad: &Pad) -> Rect {
        self.rect_to_board(pad.bounds())
    }

    /// A point of the board in the footprint's own frame: [`PartAt::to_board`] undone.
    pub fn from_board(&self, at: Pt) -> Pt {
        let local = (at - self.pose.at_mm()).rotate(-self.pose.rotation());
        if self.mirrored() {
            Pt::new(-local.x, local.y)
        } else {
            local
        }
    }

    /// How far a point of the board is from the pad's copper, in mm, 0 on it
    /// ([`Pad::copper_distance`]): what judges a via to stand in a pad, or its hole to touch one.
    pub fn pad_copper_distance(&self, pad: &Pad, at: Pt) -> f64 {
        pad.copper_distance(self.from_board(at))
    }

    /// The pad's hole on the board as a capsule: the two ends of its axis and its radius.
    /// A round hole has both ends at its centre, which is off the pad's centre by the
    /// drill's offset. A slot lies along the pad's own x or y axis and turns with the pad
    /// and the part, so it may lie at any angle on the board. `None` for a pad with no hole.
    pub fn hole(&self, pad: &Pad) -> Option<(Pt, Pt, f64)> {
        let drill = pad.drill?;
        let centre = self.to_board(pad.hole_at()?);
        let (long, short) = (drill.width.max(drill.height), drill.width.min(drill.height));
        let reach = (long - short) / 2.0;
        // A slot lies along the pad's x axis when it is wider than it is high.
        let axis = if drill.width >= drill.height {
            Pt::new(reach, 0.0)
        } else {
            Pt::new(0.0, reach)
        };
        let end = axis.rotate(self.pad_angle(pad));
        Some((centre - end, centre + end, short / 2.0))
    }

    /// The pad's total turn on the board.
    pub fn pad_angle(&self, pad: &Pad) -> f64 {
        if self.mirrored() {
            self.pose.rotation() - pad.angle
        } else {
            pad.angle + self.pose.rotation()
        }
    }

    /// The boxes of the openings the footprint draws in the solder mask, on the board.
    pub fn mask_openings(&self) -> Vec<Rect> {
        self.footprint
            .mask_openings
            .iter()
            .map(|r| self.rect_to_board(*r))
            .collect()
    }

    /// The box round the courtyard on the board.
    pub fn courtyard(&self) -> Rect {
        self.rect_to_board(self.footprint.courtyard)
    }

    /// The courtyard's shapes on the board, each its own room: what the placement check and
    /// the placer keep other parts out of ([`Footprint::courtyard_shapes`]). A part turned off
    /// the right angles has each shape as the strips that hold it turned
    /// ([`Rect::turned_cover`]), not the one box round it, so that it packs closer (issue #996).
    pub fn courtyards(&self) -> Vec<Rect> {
        self.footprint
            .courtyard_shapes
            .iter()
            .flat_map(|r| r.turned_cover(self.mirrored(), self.pose.rotation()))
            .map(|r| r.translated(self.pose.at_mm()))
            .collect()
    }

    /// The body's box on the board: what a constraint on a position measures (ADR 0045).
    pub fn body(&self) -> Rect {
        self.rect_to_board(self.footprint.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footprint::Graphic;

    #[test]
    fn the_reference_text_keeps_clear_of_the_bulge_of_an_arc_not_only_of_its_three_points() {
        // An arc of a circle of radius 2 from -20 to 20 degrees, through -10: its three points
        // reach x = 1.88 at the most, and the curve 2.0, at 0 degrees.
        let mut board = crate::board::tests::led_board();
        let rules = board.placed.designed.rules.clone();
        board.placed.poses[0] = Pose {
            reference_side: ReferenceSide::Right,
            ..Pose::default()
        };
        let part = &mut board.placed.designed.parts[0];
        part.footprint.courtyard = Rect::new(Pt::default(), Pt::default());
        part.footprint.graphics.clear();
        let on_circle =
            |deg: f64| Pt::new(2.0 * deg.to_radians().cos(), 2.0 * deg.to_radians().sin());
        part.footprint.graphics.push(Graphic {
            layer: Layer::Silk,
            shape: Shape::Arc {
                start: on_circle(-20.0),
                mid: on_circle(-10.0),
                end: on_circle(20.0),
            },
            stroke: 0.12,
            filled: false,
        });
        let part = board.placed.part_at(0);
        let at = part.reference_at(&rules);
        let away = rules.silk_to_pad + rules.min_text_thickness;
        let clear = 2.0 + 0.06 + away + part.text_width(&rules) / 2.0;
        assert!(at.x > clear - 0.011, "{} against {clear}", at.x);
        assert!(at.x < clear + 1e-6, "{} against {clear}", at.x);
    }
}
