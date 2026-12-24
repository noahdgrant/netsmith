//! Requirements on where parts go (ADR 0045), turned into what the placer can obey.
//!
//! A design states, in the `.place` of a part or a module, ranges for the centre and the
//! edges of the part's body box, for its turn and for its face (`netsmith_core::Placement`).
//! Everything is measured in the frame of the layout file: the origin is the outline's top
//! left corner, x grows to the right and y downward, in millimetres. The body is the box of
//! the footprint's fabrication layer drawing, or its courtyard if it draws none
//! ([`crate::footprint::Footprint::body`]).
//!
//! [`plan`] runs before anything is placed. For each part it works out, for each of the four
//! turns the part may take, where the footprint's origin may be (a [`Want`]); a part whose
//! requirements leave one turn and one place is pinned, which is the same as a part the layout
//! file locks (`PlaceOptions::fixed`). A requirement that no turn can meet, a window outside
//! the outline, two pinned parts whose courtyards overlap and a locked part of the layout
//! file that breaks a requirement are errors there, each naming what conflicts and the
//! numbers. The annealer then keeps every other constrained part inside its [`Want`].
//!
//! A module's `.place` is the box of all its parts. The placer enforces the half of it that
//! keeps the module in: no part of it has its left or top edge below a lower bound of the
//! module's, or its right or bottom edge above an upper bound. The rest of a module's
//! requirements is measured by the check after placement ([`netsmith_geom::drc_check`]).
//!
//! **Why a requirement is on the body, in the design's source** (ADR 0045 sections 3 and 8; the
//! owner decided on 2026-11-02). A requirement is true of this product's case and not of the
//! USB connector, so it is not part knowledge (ADR 0030 tier 2: "does it hold in every design"
//! fails); and it is not a decision, since a decision is where a person put the part. The
//! solved position is a decision or a derived result and stays in the layout file, whose `at`
//! stays the footprint's origin (one frame for the placement and the CPL file); the check
//! converts and shows both. The case states the receptacle's shell and not the origin the
//! library author picked, so a requirement on the body survives a change of package. Since
//! ADR 0048 the home is the board's physical file. Every field is a quantity, so a tolerance
//! (`+/-`, `..`), an expression and another member (`.outline.height / 2`) work as everywhere,
//! and statement order does not matter. `+/-` needs a constant on both sides, so a window
//! round an expression is two relations, `>=` and `<=`. The placer's grid is 0.05 mm; a window
//! narrower than that is one value, its middle (issue #56).
//!
//! Rejected: **the layout file only** (`[Widget.constraints.usb]`): no language change, but no
//! relation, no expression and no link to the outline without a second expression language,
//! the requirement and its solution in one file so that a drag could silently rewrite the
//! requirement, and a requirement not reviewed beside the circuit. **A `constrain` statement**:
//! a verb and a mini-language beside the quantity algebra the language has, with order, ranges,
//! tolerances and expressions to specify again. Two places for one fact is ADR 0001's refusal.
//!
//! **Relations between two parts** (ADR 0045 section 12; the reading below is accepted as built
//! by the owner, 2026-11-11). A relation (`==`, `>=`, `<=`) is one between two parts when, with every part
//! that mentions no `.place` evaluated to a constant, the places left are exactly two: a
//! position along one axis of two different parts, with coefficients 1 and -1. Anything else
//! (a sum of two places, a turn, a module's own `.place`, two fields of one part, a product)
//! stays a relation of the model, listed as `not evaluated`. A relation is no bound on either
//! part. It lowers to `Design::features::offsets`, an `Offset { a, b, lo, hi, source }` in
//! millimetres in the layout file's frame; a window no value can hold is an error of `build`,
//! and two relations that disagree are left to the placer and the check. The solver evaluates
//! none of them. In the annealer a relation is a hard rule with the weight of the walls (200 for
//! each mm), measured on the bodies in the turn and on the face they have; when a move leaves
//! one unmet the part at the other end is moved to the nearest place where it holds, by a rule
//! and not a draw. A window narrower than two grid steps is met exactly, so the part that
//! follows may be off the grid by a few hundredths of a millimetre; the layout file stores
//! places to 0.01 mm, so a saved layout may differ from the exact place by 0.005 mm and the
//! check's half micrometre is not guaranteed for so narrow a window after the editor saves.
//! `plan` measures relations between parts that stay, and a relation that cannot be met is an
//! error before placing. The check is `netsmith_geom::ConstraintRelation`, the rule
//! `constraint`: an error, or a warning with `constraints = "warn"`, never waived by
//! `--allow-drc-violations`. A `row` statement of the physical file lowers to these relations
//! (`netsmith-check/src/row.rs`). Not planned until a board needs it: a module's box or a turn
//! as an end of a relation (both could be added without changing the syntax), a relation among
//! three places, the line between the two parts in the PCB view, and a drag that keeps a
//! relation.
//!
//! **Risks the decision accepted.** The body box is only as good as the footprint's `F.Fab`
//! (a connector whose shell is not drawn there is measured by its courtyard, which is larger;
//! the finding says which, and a constraint on the centre is less sensitive than one on an
//! edge). A wrong frame (DXF y up, inches, an offset origin) puts every number wrong by the same
//! amount, so the import prints its transform. Hard windows may make a board that does not
//! route, or cost board area near a dense module; the placer reports the least violation.
//! Relations are not solved, so a mistaken one shows at placement and not at `build`.
//!
//! **The editor** (C4 and C5, issue #815) draws each part's window ([`part_windows`]) on the PCB
//! view with a ghost of the body at the nearest place it allows, holds a drag inside it, and
//! "Require here" writes the part's place as requirements in the physical file
//! (`netsmith-workspace/src/required.rs`).
//!
//! **Not built** (issue #56): a `netsmith layout check` that measures more than the locked entries (C6;
//! the command measures those, `netsmith_fabricate::layout_edit`), mating across boards (C7, ADR 0040),
//! `MountingHole.head_diameter`, a box check for a module's `.place.x` and `.y`, and a polygon
//! outline (C8, issue #57).
//!
//! **Two choices of the build of the requirements** (ADR 0045 section 8; accepted as built by
//! the owner, 2026-11-11): the fields are spelt as `String` for `side`, and `x`/`y` on a module
//! (its box centre) are accepted, measured on the box round all its parts.

use std::collections::BTreeMap;

use netsmith_core::{Design, PlaceField};

use crate::board::{NmPt, PartAt, Pose, Side, micro_degrees};
use crate::geometry::{Pt, Rect};
use crate::overhang::{self, Edge, Edges, Overhang};
use crate::placement::{Fixed, ORIGIN, PlaceOptions};

/// The grid the placer puts origins on, in mm.
pub(crate) const GRID: f64 = 0.05;

/// The tolerance with which a position meets a window, in mm: half a micrometre, as the
/// design rules check measures (ADR 0037).
pub(crate) const TOLERANCE: f64 = 5e-4;

/// Where the origin of a part's footprint may be, in sheet coordinates, for one turn. An end
/// is infinite when nothing bounds it. A range narrower than the grid is one value (its
/// middle), which the placer sets exactly instead of on the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    pub x: (f64, f64),
    pub y: (f64, f64),
}

/// What a part's requirements leave to the placer.
#[derive(Debug, Clone, PartialEq)]
pub struct Want {
    /// For the turns `base`, `base + step`, `base + 2 * step`, ... degrees (four of them for a
    /// step of 90, eight for 45): where the origin may be, or `None` if the requirements rule
    /// that turn out.
    pub reach: Vec<Option<Reach>>,
    /// The turn of `reach[0]`, in degrees from 0 up to 90: 0 unless the requirements allow no
    /// right angle and state another turn (issue #822), which the part then keeps, give or
    /// take right angles ([`base_turn`]).
    pub base: f64,
    /// The step between two turns the part may take, in degrees: 90, or 45 for a part whose
    /// `.place.turn_step` allows the turns between the right angles (issue #1046).
    pub step: f64,
    /// Whether any requirement is about where the part is along x, or along y.
    pub holds_x: bool,
    pub holds_y: bool,
    /// Whether the requirements say, for some turn, that the part hangs over an edge of the
    /// outline (see [`crate::overhang`]).
    pub overhangs: bool,
}

/// The index of a right angle in [`Want::reach`] of a want whose `base` is 0, or `None` for
/// any other angle.
pub fn quarter(angle: f64) -> Option<usize> {
    steps_from(0.0, RIGHT, angle)
}

/// A right angle, the step a part turns by unless it says otherwise, in degrees.
pub const RIGHT: f64 = 90.0;

/// How many steps of `step` degrees `angle` is past `base`, from 0 up to `360 / step`, or
/// `None` if the two differ by other than whole steps.
fn steps_from(base: f64, step: f64, angle: f64) -> Option<usize> {
    let n = (360.0 / step).round() as usize;
    let a = (angle - base).rem_euclid(360.0);
    let q = (a / step).round();
    ((a - q * step).abs() < 1e-6).then_some((q as usize) % n)
}

impl Want {
    /// The index in [`Want::reach`] of a part turned `angle`, or `None` if the angle is not
    /// one of the turns of the want.
    pub fn turn(&self, angle: f64) -> Option<usize> {
        steps_from(self.base, self.step, angle)
    }

    /// The turn of `reach[q]`, in degrees.
    pub fn angle(&self, q: usize) -> f64 {
        (self.base + self.step * q as f64).rem_euclid(360.0)
    }

    /// How many turns the want has: four, or eight for a step of 45 degrees.
    pub fn turns(&self) -> usize {
        self.reach.len()
    }

    /// Whether `angle` is a turn the requirements allow.
    pub fn allows(&self, angle: f64) -> bool {
        self.turn(angle).is_some_and(|q| self.reach[q].is_some())
    }

    /// The nearest origin the requirements allow to `at`, for a part turned `angle`; `at`
    /// itself if the turn is not allowed.
    pub fn clamp(&self, angle: f64, at: Pt) -> Pt {
        match self.turn(angle).and_then(|q| self.reach[q]) {
            Some(r) => Pt::new(
                at.x.clamp(r.x.0, r.x.1.max(r.x.0)),
                at.y.clamp(r.y.0, r.y.1.max(r.y.0)),
            ),
            None => at,
        }
    }

    /// The box that holds every origin the requirements allow, if it is bounded.
    pub fn extent(&self) -> Option<Rect> {
        let mut lo = Pt::new(f64::INFINITY, f64::INFINITY);
        let mut hi = Pt::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for r in self.reach.iter().flatten() {
            lo = Pt::new(lo.x.min(r.x.0), lo.y.min(r.y.0));
            hi = Pt::new(hi.x.max(r.x.1), hi.y.max(r.y.1));
        }
        (lo.x.is_finite() && lo.y.is_finite() && hi.x.is_finite() && hi.y.is_finite())
            .then(|| Rect::new(lo, hi))
    }
}

/// What [`plan`] decided.
#[derive(Debug, Default)]
pub struct Plan {
    /// Parts whose requirements leave one place and one turn: they stay there.
    pub fixed: BTreeMap<String, Fixed>,
    /// The other constrained parts, which the annealer keeps inside their wants.
    pub wants: BTreeMap<String, Want>,
    /// The face of every constrained part, which the placer does not change.
    pub sides: BTreeMap<String, Side>,
    /// The parts whose requirements put an edge of their body at or past an edge of the
    /// outline, which makes the courtyard past it intended.
    pub overhang: BTreeMap<String, Overhang>,
    /// The relations between two parts, which the annealer keeps and the check measures.
    pub offsets: Vec<PlanOffset>,
}

/// A relation between two parts' places for the placer (ADR 0045, section 3): the measure of
/// the field `fb` of part `b`'s body minus that of the field `fa` of part `a`'s, along one
/// axis, is in `lo..=hi`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanOffset {
    /// The reference designators of the two parts, and their paths in the design.
    pub a: String,
    pub b: String,
    pub a_path: String,
    pub b_path: String,
    pub fa: PlaceField,
    pub fb: PlaceField,
    pub lo: f64,
    pub hi: f64,
    /// `radio.row_b.place.x - radio.row_a.place.x (radio.physical.nsm:12)`.
    pub label: String,
}

impl PlanOffset {
    /// Whether the relation is along x (else along y).
    pub fn axis(&self) -> usize {
        axis_of(self.fa).unwrap_or(0)
    }

    /// How far `value` (`b` minus `a`) is from the window, in mm: 0 when it is in it.
    pub fn miss(&self, value: f64) -> f64 {
        (self.lo - value).max(value - self.hi).max(0.0)
    }

    /// The relation and its window, as a person reads them.
    pub fn says(&self) -> String {
        format!(
            "`{}` allows {}",
            self.label,
            range_text(self.lo, self.hi, "mm")
        )
    }
}

/// One requirement on one part, with where it comes from.
pub(crate) struct Req {
    pub(crate) field: PlaceField,
    pub(crate) lo: f64,
    pub(crate) hi: f64,
    /// Whether a module the part is in states it for all its parts.
    inherited: bool,
    /// `usb.place.left (widget.nsm:14)`
    label: String,
    /// `usb.place.left`
    pub(crate) id: String,
    /// `widget.nsm:14`, or several places separated by commas; empty if unknown.
    pub(crate) source: String,
}

pub(crate) fn range_text(lo: f64, hi: f64, unit: &str) -> String {
    let n = |v: f64| format!("{}", (v * 1e4).round() / 1e4);
    match (lo.is_finite(), hi.is_finite()) {
        (true, true) if (hi - lo).abs() < 1e-9 => format!("{} {unit}", n(lo)),
        (true, true) => format!("{} to {} {unit}", n(lo), n(hi)),
        (true, false) => format!("at least {} {unit}", n(lo)),
        (false, true) => format!("at most {} {unit}", n(hi)),
        (false, false) => "anything".to_string(),
    }
}

impl Req {
    fn says(&self) -> String {
        format!(
            "`{}` allows {}",
            self.label,
            range_text(self.lo, self.hi, self.field.unit())
        )
    }
}

fn label(path: &str, field: &str, source: &str) -> String {
    if source.is_empty() {
        format!("{path}.place.{field}")
    } else {
        format!("{path}.place.{field} ({source})")
    }
}

/// The requirements that apply to the part at `path`: its own, and the ones of the modules
/// it is in that keep a part inside (a least `left` or `top`, a most `right` or `bottom`).
pub(crate) fn requirements(design: &Design, path: &str) -> (Vec<Req>, Option<(String, String)>) {
    let mut reqs = Vec::new();
    let mut side = None;
    for p in &design.features.constraints {
        let own = p.path == path;
        let inside = p.module && path.starts_with(&format!("{}.", p.path));
        if !own && !inside {
            continue;
        }
        for b in &p.bounds {
            let (lo, hi) = (b.lo, b.hi);
            let text = label(&p.path, b.field.word(), &b.source);
            if own {
                reqs.push(Req {
                    field: b.field,
                    lo,
                    hi,
                    inherited: false,
                    label: text,
                    id: format!("{}.place.{}", p.path, b.field.word()),
                    source: b.source.clone(),
                });
                continue;
            }
            let (lo, hi) = match b.field {
                PlaceField::Left | PlaceField::Top => (lo, f64::INFINITY),
                PlaceField::Right | PlaceField::Bottom => (f64::NEG_INFINITY, hi),
                _ => continue,
            };
            if lo.is_finite() || hi.is_finite() {
                reqs.push(Req {
                    field: b.field,
                    lo,
                    hi,
                    inherited: true,
                    label: format!("{text}, which holds for every part of the module"),
                    id: format!("{}.place.{}", p.path, b.field.word()),
                    source: b.source.clone(),
                });
            }
        }
        if own && let Some(s) = &p.side {
            side = Some((s.clone(), label(&p.path, "side", &p.side_source)));
        }
    }
    (reqs, side)
}

/// One requirement on where a part's body goes, as the editor's PCB view draws it and holds a
/// drag to it (issue #815): the window of one field, in millimetres from the outline's top left
/// corner (degrees for `rotation`), an end infinite when nothing bounds it.
#[derive(Debug, Clone, PartialEq)]
pub struct PartWindow {
    pub field: PlaceField,
    pub lo: f64,
    pub hi: f64,
    /// `usb.place.left`, or the module's `block.place.left`.
    pub id: String,
    /// `widget.physical.nsm:14`, or several places separated by commas; empty if unknown.
    pub source: String,
    /// Stated on a module the part is in, for every part of it: only the half that keeps a part
    /// inside (a least `left` or `top`, a most `right` or `bottom`), as the placer holds it.
    pub module: bool,
}

/// The requirements on where the part at `path` goes that the placer holds it to: its own, and
/// the half of each of its modules' that keeps it inside, as [`plan`] reads them.
pub fn part_windows(design: &Design, path: &str) -> Vec<PartWindow> {
    requirements(design, path)
        .0
        .into_iter()
        .map(|r| PartWindow {
            field: r.field,
            lo: r.lo,
            hi: r.hi,
            id: r.id,
            source: r.source,
            module: r.inherited,
        })
        .collect()
}

/// The body of a footprint with origin at 0, turned `angle`, on the face `side`.
pub(crate) fn body_at(part: &PartAt<'_>, angle: f64, side: Side) -> Rect {
    part.footprint.body.rotated_for(side == Side::Back, angle)
}

/// How far a body at `at` is from meeting `req`, in mm: 0 when it does, else by how much it
/// misses. The measure of the field, in the frame of the outline.
pub(crate) fn miss(req: &Req, body: Rect, rotation: f64) -> f64 {
    let (v, scale) = match req.field {
        PlaceField::X => (body.centre().x - ORIGIN.x, 1.0),
        PlaceField::Y => (body.centre().y - ORIGIN.y, 1.0),
        PlaceField::Left => (body.min.x - ORIGIN.x, 1.0),
        PlaceField::Right => (body.max.x - ORIGIN.x, 1.0),
        PlaceField::Top => (body.min.y - ORIGIN.y, 1.0),
        PlaceField::Bottom => (body.max.y - ORIGIN.y, 1.0),
        PlaceField::Rotation => {
            // The nearest multiple of 360 degrees that lands in the window.
            let r = rotation.rem_euclid(360.0);
            let best = [r - 360.0, r, r + 360.0]
                .into_iter()
                .map(|t| (req.lo - t).max(t - req.hi).max(0.0))
                .fold(f64::INFINITY, f64::min);
            return best;
        }
    };
    (req.lo - v * scale).max(v * scale - req.hi).max(0.0)
}

/// The measure of the field of a body, for a message.
pub(crate) fn measured(field: PlaceField, body: Rect) -> f64 {
    match field {
        PlaceField::X => body.centre().x - ORIGIN.x,
        PlaceField::Y => body.centre().y - ORIGIN.y,
        PlaceField::Left => body.min.x - ORIGIN.x,
        PlaceField::Right => body.max.x - ORIGIN.x,
        PlaceField::Top => body.min.y - ORIGIN.y,
        PlaceField::Bottom => body.max.y - ORIGIN.y,
        PlaceField::Rotation => 0.0,
    }
}

pub fn axis_of(field: PlaceField) -> Option<usize> {
    match field {
        PlaceField::X | PlaceField::Left | PlaceField::Right => Some(0),
        PlaceField::Y | PlaceField::Top | PlaceField::Bottom => Some(1),
        PlaceField::Rotation => None,
    }
}

/// Where along `body`'s own box the field is measured, from the origin of the footprint.
pub fn offset(field: PlaceField, body: Rect) -> f64 {
    match field {
        PlaceField::X => body.centre().x,
        PlaceField::Y => body.centre().y,
        PlaceField::Left => body.min.x,
        PlaceField::Right => body.max.x,
        PlaceField::Top => body.min.y,
        PlaceField::Bottom => body.max.y,
        PlaceField::Rotation => 0.0,
    }
}

/// The interval of origins on one axis that meets every requirement on it, in sheet
/// coordinates, or `None` if there is none. An interval narrower than the grid is its middle.
fn interval(reqs: &[Req], axis: usize, body: Rect) -> Option<(f64, f64)> {
    let origin = if axis == 0 { ORIGIN.x } else { ORIGIN.y };
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for r in reqs.iter().filter(|r| axis_of(r.field) == Some(axis)) {
        let off = offset(r.field, body);
        lo = lo.max(origin + r.lo - off);
        hi = hi.min(origin + r.hi - off);
    }
    if lo > hi + TOLERANCE / 2.0 {
        return None;
    }
    if lo.is_finite() && hi.is_finite() && hi - lo < GRID {
        let m = ((lo + hi) / 2.0 * 1e6).round() / 1e6;
        return Some((m, m));
    }
    Some((lo, hi))
}

/// The edges of the outline that the part's own requirements put the body's edge at or past:
/// the whole window a `left`, `right`, `top` or `bottom` requirement leaves is at or beyond
/// the outline's same edge (flush counts), so the person has asked for the body to be there.
/// The windows of several requirements on one edge are intersected. A window on `x` or `y`, a
/// bound a module states for its parts, and a side of an outline whose size is not fixed
/// state nothing.
fn stated_edges(reqs: &[Req], width: Option<f64>, height: Option<f64>) -> Edges {
    let mut edges = Edges::default();
    for (field, edge, size) in [
        (PlaceField::Left, Edge::Left, Some(0.0)),
        (PlaceField::Right, Edge::Right, width),
        (PlaceField::Top, Edge::Top, Some(0.0)),
        (PlaceField::Bottom, Edge::Bottom, height),
    ] {
        let own: Vec<&Req> = reqs
            .iter()
            .filter(|r| r.field == field && !r.inherited)
            .collect();
        let (Some(size), false) = (size, own.is_empty()) else {
            continue;
        };
        let lo = own.iter().map(|r| r.lo).fold(f64::NEG_INFINITY, f64::max);
        let hi = own.iter().map(|r| r.hi).fold(f64::INFINITY, f64::min);
        let beyond = match edge {
            Edge::Left | Edge::Top => hi.is_finite() && hi <= size + TOLERANCE,
            Edge::Right | Edge::Bottom => lo.is_finite() && lo >= size - TOLERANCE,
        };
        if beyond {
            edges.set(edge);
        }
    }
    edges
}

/// The overhang a part's requirements state on the edges `may`, with the requirements that
/// say it, or `None` when they state none.
fn stated_overhang(reqs: &[Req], may: Edges) -> Option<Overhang> {
    may.any().then(|| Overhang::Stated {
        edges: may,
        says: reqs
            .iter()
            .filter(|r| {
                !r.inherited
                    && Edge::ALL
                        .into_iter()
                        .any(|e| may.has(e) && r.field.word() == e.word())
            })
            .map(Req::says)
            .collect::<Vec<_>>()
            .join(", "),
    })
}

/// Whether every requirement on the rotation allows a part turned `angle`.
fn turn_meets(reqs: &[Req], angle: f64) -> bool {
    reqs.iter()
        .filter(|r| r.field == PlaceField::Rotation)
        .all(|r| miss(r, Rect::new(Pt::default(), Pt::default()), angle) < 1e-6)
}

/// The turn the four turns a part may take start from, in degrees from 0 up to 90 (issue
/// #822): 0 when the requirements on the rotation allow a right angle, else the middle of
/// the window of the first of them whose middle they all allow (`rotation &= 45` is 45,
/// `rotation &= 30..60` is 45), or `None` when no such turn is found. The placer turns a part
/// by right angles from it.
pub(crate) fn base_turn(reqs: &[Req]) -> Option<f64> {
    if (0..4).any(|q| turn_meets(reqs, q as f64 * 90.0)) {
        return Some(0.0);
    }
    reqs.iter()
        .filter(|r| r.field == PlaceField::Rotation && r.lo.is_finite() && r.hi.is_finite())
        .map(|r| ((r.lo + r.hi) / 2.0).rem_euclid(360.0))
        .find(|&angle| turn_meets(reqs, angle))
        .map(|angle| angle.rem_euclid(90.0))
}

/// Which of the turns `base`, `base + step`, `base + 2 * step`, ... (four for a step of 90
/// degrees, eight for 45) every requirement on the rotation allows.
pub(crate) fn turns_allowed(reqs: &[Req], base: f64, step: f64) -> Vec<bool> {
    let n = (360.0 / step).round() as usize;
    (0..n)
        .map(|q| turn_meets(reqs, base + q as f64 * step))
        .collect()
}

/// The step the part at `path` may be turned by, in degrees: its own `.place.turn_step`
/// (issue #1046), else a right angle. A module's says nothing (it has none).
pub(crate) fn turn_step(design: &Design, path: &str) -> f64 {
    design
        .features
        .constraints
        .iter()
        .find(|p| p.path == path && !p.module)
        .and_then(|p| p.turn_step)
        .unwrap_or(RIGHT)
}

pub(crate) fn number(v: f64) -> String {
    format!("{}", (v * 1e3).round() / 1e3)
}

/// The outline's size where it is one value, else its most if that is finite.
fn outline_extent(design: &Design) -> (Option<f64>, Option<f64>) {
    let pick = |(lo, hi): (f64, f64)| {
        if hi.is_finite() {
            Some(hi)
        } else if lo > 0.0 {
            Some(lo)
        } else {
            None
        }
    };
    match &design.features.outline {
        Some(o) => (pick(o.width), pick(o.height)),
        None => (None, None),
    }
}

/// What a part that the layout file locks at `f` breaks of its requirements, as the error
/// [`plan`] gives, or `None` if the locked place meets them all.
fn locked_break(
    part: &PartAt<'_>,
    f: &Fixed,
    reqs: &[Req],
    side_req: Option<&(String, String)>,
) -> Option<String> {
    let name = crate::board::member(&part.path, &part.refdes);
    let body = body_at(part, f.rotation, f.side).translated(ORIGIN + f.at);
    let mut bad: Vec<String> = Vec::new();
    for r in reqs {
        let m = miss(r, body, f.rotation);
        if m > TOLERANCE {
            bad.push(if r.field == PlaceField::Rotation {
                format!("{}, and it is turned {}", r.says(), number(f.rotation))
            } else {
                format!(
                    "{}, and its {} is {} mm",
                    r.says(),
                    r.field.word(),
                    number(measured(r.field, body))
                )
            });
        }
    }
    if let Some((s, l)) = side_req
        && (s == "bottom") != (f.side == Side::Back)
    {
        bad.push(format!(
            "`{l}` allows \"{s}\", and it is on the {}",
            if f.side == Side::Back {
                "bottom"
            } else {
                "top"
            }
        ));
    }
    (!bad.is_empty()).then(|| {
        format!(
            "{name} is locked in the layout file at ({}, {}) mm, and that breaks a requirement of the design: {}; unlock it and let the placer move it, or change the requirement",
            number(f.at.x),
            number(f.at.y),
            bad.join("; ")
        )
    })
}

/// The parts the layout file locks (`options.fixed`) at a place that breaks a requirement of
/// the physical file: the part's path and the message [`plan`] gives for it. `netsmith layout
/// check` says them without placing anything.
pub fn locked_breaks(
    design: &Design,
    parts: &[PartAt<'_>],
    options: &PlaceOptions,
) -> Vec<(String, String)> {
    parts
        .iter()
        .filter_map(|part| {
            let (reqs, side_req) = requirements(design, &part.path);
            if reqs.is_empty() && side_req.is_none() {
                return None;
            }
            let f = options.fixed.get(&part.refdes)?;
            locked_break(part, f, &reqs, side_req.as_ref()).map(|m| (part.path.clone(), m))
        })
        .collect()
}

/// Work out what the requirements of `design` leave to the placer, or why they cannot all
/// be met. `parts` are the footprints as loaded, with the faces `options` gave them.
pub fn plan(
    design: &Design,
    parts: &[PartAt<'_>],
    options: &PlaceOptions,
    clearance: f64,
) -> Result<Plan, Vec<String>> {
    let mut plan = Plan::default();
    let mut errors = Vec::new();
    let (width, height) = outline_extent(design);
    // Where each part ends up if the requirements decide it: refdes, pose, who said so.
    let mut decided: Vec<(String, Pt, f64, Side, String, Edges)> = Vec::new();

    for part in parts {
        let (reqs, side_req) = requirements(design, &part.path);
        let step = turn_step(design, &part.path);
        if reqs.is_empty() && side_req.is_none() && step == RIGHT {
            continue;
        }
        let name = crate::board::member(&part.path, &part.refdes);
        let says: Vec<String> = reqs.iter().map(Req::says).collect();
        let causes = says.join(", ");

        // The face: the requirement's, else what the layout or the caller said, else the top.
        let layout_side = options.sides.get(&part.refdes).copied();
        let side = match &side_req {
            Some((s, _)) if s == "bottom" => Side::Back,
            Some(_) => Side::Front,
            None => layout_side.unwrap_or(Side::Front),
        };

        // A part the layout file locks stays where it is, if that meets the requirements.
        if let Some(f) = options.fixed.get(&part.refdes) {
            if let Some(broken) = locked_break(part, f, &reqs, side_req.as_ref()) {
                errors.push(broken);
            }
            // A lock fixes where the part is; it does not say it may hang over an edge. Only
            // the part's own requirements do (owner decision, 2026-11-03, ADR 0045 section 10).
            let may = stated_edges(&reqs, width, height);
            if let Some(stated) = stated_overhang(&reqs, may) {
                plan.overhang.insert(part.refdes.clone(), stated);
            }
            decided.push((
                part.refdes.clone(),
                ORIGIN + f.at,
                f.rotation,
                f.side,
                format!(
                    "the layout file locks it at ({}, {})",
                    number(f.at.x),
                    number(f.at.y)
                ),
                may,
            ));
            continue;
        }

        let Some(base) = base_turn(&reqs) else {
            let r = reqs
                .iter()
                .filter(|r| r.field == PlaceField::Rotation)
                .map(Req::says)
                .collect::<Vec<_>>()
                .join(", ");
            errors.push(format!(
                "{name} cannot be turned as required: {r}, and no one turn meets them all"
            ));
            continue;
        };
        let allowed = turns_allowed(&reqs, base, step);
        let mut reach = vec![None; allowed.len()];
        let mut why: Vec<String> = Vec::new();
        for (q, ok) in allowed.iter().enumerate() {
            if !ok {
                continue;
            }
            let angle = base + q as f64 * step;
            let body = body_at(part, angle, side);
            let (x, y) = (interval(&reqs, 0, body), interval(&reqs, 1, body));
            match (x, y) {
                (Some(x), Some(y)) => reach[q] = Some(Reach { x, y }),
                _ => {
                    let axis = if x.is_none() { "x" } else { "y" };
                    why.push(format!(
                        "turned {angle} degrees its body is {} by {} mm, and along {axis} no position meets {}",
                        number(body.width()),
                        number(body.height()),
                        reqs.iter()
                            .filter(|r| axis_of(r.field) == Some(usize::from(x.is_some())))
                            .map(Req::says)
                            .collect::<Vec<_>>()
                            .join(" and ")
                    ));
                }
            }
        }
        if reach.iter().all(Option::is_none) {
            errors.push(format!(
                "{name} cannot meet its requirements ({causes}): {}{}",
                why.join("; "),
                if part.footprint.body_is_courtyard {
                    " (the footprint draws no fabrication layer, so its courtyard is the body)"
                } else {
                    ""
                }
            ));
            continue;
        }

        // The edges the part's own requirements put its body at or past (ADR 0045, section 10).
        let may = stated_edges(&reqs, width, height);
        // A window that is wholly outside a fixed outline. A part whose requirement states an
        // overhang on an edge (ADR 0045 section 10, accepted as built 2026-11-11) may have its centre outside
        // in that direction: its body is meant to stick out, and the pads staying inside is
        // the overhang rule's. A window on `x` or `y` keeps the old rule.
        for (q, slot) in reach.iter_mut().enumerate() {
            let Some(r) = *slot else { continue };
            let body = body_at(part, base + q as f64 * step, side);
            let c = body.centre();
            for (axis, range, size) in [(0, r.x, width), (1, r.y, height)] {
                let Some(size) = size else { continue };
                let origin = if axis == 0 { ORIGIN.x } else { ORIGIN.y };
                let centre = if axis == 0 { c.x } else { c.y };
                let (lo, hi) = (range.0 + centre - origin, range.1 + centre - origin);
                let (before, after) = if axis == 0 {
                    (Edge::Left, Edge::Right)
                } else {
                    (Edge::Top, Edge::Bottom)
                };
                let outside_before = hi < -TOLERANCE;
                let outside_after = lo > size + TOLERANCE;
                if (outside_before && !may.has(before)) || (outside_after && !may.has(after)) {
                    errors.push(format!(
                        "{name} is required to be where its body's centre is {} mm from the {} edge ({causes}), and the outline is {} mm {}",
                        range_text(lo, hi, "").trim_end(),
                        if axis == 0 { "left" } else { "top" },
                        number(size),
                        if axis == 0 { "wide" } else { "high" }
                    ));
                    *slot = None;
                }
            }
        }
        if reach.iter().all(Option::is_none) {
            continue;
        }

        plan.sides.insert(part.refdes.clone(), side);
        let live: Vec<usize> = (0..reach.len()).filter(|&q| reach[q].is_some()).collect();
        if let Some(stated) = stated_overhang(&reqs, may) {
            plan.overhang.insert(part.refdes.clone(), stated);
        }
        let pinned = live.len() == 1
            && reach[live[0]].is_some_and(|r| {
                r.x.0 == r.x.1 && r.y.0 == r.y.1 && r.x.0.is_finite() && r.y.0.is_finite()
            });
        if pinned {
            let q = live[0];
            let r = reach[q].expect("live");
            let rotation = base + q as f64 * step;
            plan.fixed.insert(
                part.refdes.clone(),
                Fixed {
                    at: Pt::new(r.x.0, r.y.0) - ORIGIN,
                    rotation,
                    side,
                    // Kept off the edge while placing; the placer settles it after.
                    text: Some(crate::board::ReferenceSide::Above),
                    designator: None,
                },
            );
            decided.push((
                part.refdes.clone(),
                Pt::new(r.x.0, r.y.0),
                rotation,
                side,
                format!("its requirements ({causes}) pin it"),
                may,
            ));
        } else {
            let holds_x = reqs.iter().any(|r| axis_of(r.field) == Some(0));
            let holds_y = reqs.iter().any(|r| axis_of(r.field) == Some(1));
            let needs_search = reach.iter().flatten().any(|r| {
                r.x.0 != f64::NEG_INFINITY
                    || r.x.1 != f64::INFINITY
                    || r.y.0 != f64::NEG_INFINITY
                    || r.y.1 != f64::INFINITY
            }) || live.len() < reach.len()
                || base != 0.0
                || step != RIGHT;
            if needs_search {
                plan.wants.insert(
                    part.refdes.clone(),
                    Want {
                        reach,
                        base,
                        step,
                        holds_x,
                        holds_y,
                        overhangs: may.any(),
                    },
                );
            }
        }
    }

    // Relations between two parts (ADR 0045, section 3). The annealer keeps them; two parts
    // that are both decided, or one decided and one whose requirements leave no way to meet
    // it, are reported here, with the numbers, and not looped on.
    for o in &design.features.offsets {
        let (Some(a), Some(b)) = (
            parts.iter().find(|p| p.path == o.a.path),
            parts.iter().find(|p| p.path == o.b.path),
        ) else {
            continue;
        };
        let id = format!(
            "{}.place.{} - {}.place.{}",
            o.b.path,
            o.b.field.word(),
            o.a.path,
            o.a.field.word()
        );
        plan.offsets.push(PlanOffset {
            a: a.refdes.clone(),
            b: b.refdes.clone(),
            a_path: o.a.path.clone(),
            b_path: o.b.path.clone(),
            fa: o.a.field,
            fb: o.b.field,
            lo: o.lo,
            hi: o.hi,
            label: if o.source.is_empty() {
                id
            } else {
                format!("{id} ({})", o.source)
            },
        });
    }
    // A part the layout file locks is decided for a relation whether or not a requirement of
    // its own says anything about it.
    let mut known = decided.clone();
    for part in parts {
        if let Some(f) = options.fixed.get(&part.refdes)
            && !known.iter().any(|d| d.0 == part.refdes)
        {
            known.push((
                part.refdes.clone(),
                ORIGIN + f.at,
                f.rotation,
                f.side,
                format!(
                    "the layout file locks it at ({}, {})",
                    number(f.at.x),
                    number(f.at.y)
                ),
                Edges::default(),
            ));
        }
    }
    for o in &plan.offsets {
        if let Some(why) = offset_cannot_be_met(o, parts, &known, &plan) {
            errors.push(why);
        }
    }

    // Two parts that are decided, on the same face, whose courtyards overlap.
    for (i, a) in decided.iter().enumerate() {
        for b in &decided[i + 1..] {
            let (Some(pa), Some(pb)) = (
                parts.iter().find(|p| p.refdes == a.0),
                parts.iter().find(|p| p.refdes == b.0),
            ) else {
                continue;
            };
            // The parts as they would lie, to find the room each takes on each face (a part
            // with a hole may take only its pads on a face, `PartAt::room_on`).
            fn lies<'a>(p: &PartAt<'a>, at: Pt, rotation: f64, side: Side) -> PartAt<'a> {
                p.with(Pose {
                    at: NmPt::of_mm(at),
                    turn: micro_degrees(rotation),
                    side,
                    ..p.pose
                })
            }
            // The box round a courtyard and its shapes, each a room of its own.
            let court = |p: &PartAt<'_>, at: Pt, rotation: f64, side: Side| {
                p.footprint
                    .courtyard
                    .rotated_for(side == Side::Back, rotation)
                    .translated(at)
            };
            let shapes = |p: &PartAt<'_>, at: Pt, rotation: f64, side: Side| -> Vec<Rect> {
                p.footprint
                    .courtyard_shapes
                    .iter()
                    .flat_map(|r| r.turned_cover(side == Side::Back, rotation))
                    .map(|r| r.translated(at))
                    .collect()
            };
            // A part that hangs over the edge takes only the room it has on the board.
            let on_board = |c: Rect, may: Edges| match (width, height) {
                (Some(w), Some(h)) if may.any() => {
                    overhang::clip(&c, &Rect::new(ORIGIN, Pt::new(ORIGIN.x + w, ORIGIN.y + h)))
                }
                _ => c,
            };
            let (ca, cb) = (
                on_board(court(pa, a.1, a.2, a.3), a.5),
                on_board(court(pb, b.1, b.2, b.3), b.5),
            );
            let rooms_of =
                |p: &PartAt<'_>, w: &(String, Pt, f64, Side, String, Edges)| -> Vec<Rect> {
                    shapes(p, w.1, w.2, w.3)
                        .into_iter()
                        .map(|s| on_board(s, w.5))
                        .collect()
                };
            let (ra, rb) = (rooms_of(pa, a), rooms_of(pb, b));
            let (qa, qb) = (lies(pa, a.1, a.2, a.3), lies(pb, b.1, b.2, b.3));
            if qa.rooms_overlap(&ra, &qb, &rb, clearance, &options.height_zones) {
                let span = |c: &Rect| {
                    format!(
                        "x {} to {}, y {} to {}",
                        number(c.min.x - ORIGIN.x),
                        number(c.max.x - ORIGIN.x),
                        number(c.min.y - ORIGIN.y),
                        number(c.max.y - ORIGIN.y)
                    )
                };
                // What the pins under one of them add to it (ADR 0045 section 15).
                let pins = match crate::board::PlacementProblem::overlap_of(
                    &qa,
                    &qb,
                    clearance,
                    &options.height_zones,
                ) {
                    p @ (crate::board::PlacementProblem::OverPins { .. }
                    | crate::board::PlacementProblem::Overlap { pins: Some(_), .. }) => {
                        format!("; {p}")
                    }
                    _ => String::new(),
                };
                let (na, nb) = (
                    crate::board::member(&pa.path, &a.0),
                    crate::board::member(&pb.path, &b.0),
                );
                errors.push(format!(
                    "{na} and {nb} are put on top of each other: {na} ({}), {nb} ({}); the courtyard of {na} spans {} mm and that of {nb} spans {} mm{pins}",
                    a.4, b.4, span(&ca), span(&cb)
                ));
            }
        }
    }

    if errors.is_empty() {
        Ok(plan)
    } else {
        Err(errors)
    }
}

/// What a field measures, as a person says it.
pub(crate) fn what(field: PlaceField) -> &'static str {
    match field {
        PlaceField::X | PlaceField::Y => "the centre",
        PlaceField::Left => "the left edge",
        PlaceField::Right => "the right edge",
        PlaceField::Top => "the top edge",
        PlaceField::Bottom => "the bottom edge",
        PlaceField::Rotation => "the turn",
    }
}

/// The decided part `refdes` as [`plan`] left it: where its origin is on the sheet, its turn,
/// its face, and why it is there.
type Decided = (String, Pt, f64, Side, String, Edges);

/// Why a relation between two parts cannot be met, when the requirements already decide it:
/// both parts are fixed (pinned by their requirements or locked in the layout file) and the
/// relation does not hold between them, or one is fixed and the requirements of the other
/// leave no turn and no place where it holds. `None` when it can be met, or the search may.
fn offset_cannot_be_met(
    o: &PlanOffset,
    parts: &[PartAt<'_>],
    decided: &[Decided],
    plan: &Plan,
) -> Option<String> {
    let find = |refdes: &str| parts.iter().find(|p| p.refdes == refdes);
    let fixed = |refdes: &str| decided.iter().find(|d| d.0 == refdes);
    let (pa, pb) = (find(&o.a)?, find(&o.b)?);
    let axis = o.axis();
    let name = |p: &PartAt<'_>| crate::board::member(&p.path, &p.refdes);
    let value = |d: &Decided, p: &PartAt<'_>, field: PlaceField| {
        offset(field, body_at(p, d.2, d.3).translated(d.1))
    };
    let along = |at: Pt| if axis == 0 { at.x } else { at.y };
    match (fixed(&o.a), fixed(&o.b)) {
        (Some(da), Some(db)) => {
            let (va, vb) = (value(da, pa, o.fa), value(db, pb, o.fb));
            let v = vb - va;
            let miss = o.miss(v);
            (miss > TOLERANCE).then(|| {
                format!(
                    "constraint {} is violated: {} is fixed ({}) and {} is fixed ({}); {} of the body of {} minus {} of the body of {} is {} mm along {}, and it allows {} ({} mm over)",
                    o.label,
                    name(pa),
                    da.4,
                    name(pb),
                    db.4,
                    what(o.fb),
                    name(pb),
                    what(o.fa),
                    name(pa),
                    number(v),
                    if axis == 0 { "x" } else { "y" },
                    range_text(o.lo, o.hi, "mm"),
                    number(miss)
                )
            })
        }
        (Some(d), None) | (None, Some(d)) => {
            // `d` is the fixed end; the other end `p` is searched.
            let fixed_is_a = fixed(&o.a).is_some();
            let (fixed_part, free_part) = if fixed_is_a { (pa, pb) } else { (pb, pa) };
            let (f_fixed, f_free) = if fixed_is_a {
                (o.fa, o.fb)
            } else {
                (o.fb, o.fa)
            };
            let want = plan.wants.get(&free_part.refdes)?;
            let v_fixed = value(d, fixed_part, f_fixed);
            // The values the free end's measure may take, so that the relation holds.
            let (lo, hi) = if fixed_is_a {
                (v_fixed + o.lo, v_fixed + o.hi)
            } else {
                (v_fixed - o.hi, v_fixed - o.lo)
            };
            let side = plan
                .sides
                .get(&free_part.refdes)
                .copied()
                .unwrap_or(free_part.pose.side);
            let mut allowed: Vec<String> = Vec::new();
            for (q, reach) in want.reach.iter().enumerate() {
                let Some(r) = reach else { continue };
                let off = offset(f_free, body_at(free_part, want.angle(q), side));
                let range = if axis == 0 { r.x } else { r.y };
                // Where the measure must be for the relation to hold, against where the
                // requirements let it be, in the frame of the outline.
                let (from, to) = (lo, hi);
                let (reach_lo, reach_hi) = (range.0 + off, range.1 + off);
                if from <= reach_hi + TOLERANCE && to >= reach_lo - TOLERANCE {
                    return None;
                }
                let origin = if axis == 0 { ORIGIN.x } else { ORIGIN.y };
                allowed.push(format!(
                    "turned {} degrees {} of its body must be {} mm along {}, and its requirements allow {}",
                    number(want.angle(q)),
                    what(f_free),
                    range_text(from - origin, to - origin, "").trim_end(),
                    if axis == 0 { "x" } else { "y" },
                    range_text(reach_lo - origin, reach_hi - origin, "mm")
                ));
            }
            (!allowed.is_empty()).then(|| {
                format!(
                    "constraint {} cannot be met: {} is fixed ({}) at {} mm along {}, and {} cannot be where it holds: {}",
                    o.label,
                    name(fixed_part),
                    d.4,
                    number(along(d.1) - if axis == 0 { ORIGIN.x } else { ORIGIN.y }),
                    if axis == 0 { "x" } else { "y" },
                    name(free_part),
                    allowed.join("; ")
                )
            })
        }
        (None, None) => None,
    }
}
