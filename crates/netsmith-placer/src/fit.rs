//! Placing the parts inside an outline the design states (ADR 0020, item 3).
//!
//! The parts that are not mechanical are arranged as for a board that is sized to fit, and
//! the arrangement is centred in the outline; with a part the layout file locks, or a
//! requirement on where a part is, they are laid out in the outline itself, round what stays
//! (issue #1224). If the outline is too small for it, the error says by how much. Mounting
//! holes and fiducials go in the corners of the outline.

use netsmith_core::{Outline, PartKind};

use crate::place::{self, Context};
use netsmith_pcb::{
    BoardEdge, BoardNet, DoesNotFit, Fixed, ORIGIN, PartAt, PlaceOptions, Polygon, Pt, Rect,
    RoundRect, Rules, is_mechanical,
};

/// The space between mechanical parts side by side in a corner.
const GAP: f64 = 1.0;
/// Space kept between silkscreen and the board edge, on top of the copper to edge space.
const SILK_EDGE: f64 = 0.3;

/// Round up to a tenth of a millimetre.
fn up(v: f64) -> f64 {
    (v * 10.0 - 1e-9).ceil() / 10.0
}

fn tidy(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The size along one axis: the least the design allows that holds `need`, or the
/// arrangement's own size if the design puts no limit on it.
///
/// A size with no top is at least `floor`, which a board with a fiducial needs (see
/// [`fiducial_floor`]).
fn axis(range: (f64, f64), need: f64, arranged: f64, floor: f64) -> Result<f64, f64> {
    let (lo, hi) = range;
    if need > hi + 1e-9 {
        return Err(need - hi);
    }
    let natural = if hi.is_finite() {
        up(need)
    } else {
        arranged.max(floor)
    };
    Ok(lo.max(natural.min(hi)))
}

/// How wide and tall a board with no stated size is at least, for its fiducials: the copper of
/// a fiducial keeps `fiducial_edge` from every edge (issue #761), so the board is twice that and
/// the copper across. 0 without a fiducial, or where the process states no such space.
fn fiducial_floor(parts: &[PartAt<'_>], mechanical: &[usize], rules: &Rules) -> f64 {
    if rules.fiducial_edge <= 0.0 {
        return 0.0;
    }
    mechanical
        .iter()
        .filter(|&&i| parts[i].declared_kind == Some(PartKind::Fiducial))
        .flat_map(|&i| {
            parts[i]
                .footprint
                .pads
                .iter()
                .map(|p| p.width.max(p.height))
        })
        .fold(None::<f64>, |m, d| Some(m.map_or(d, |m| m.max(d))))
        .map_or(0.0, |d| up(2.0 * rules.fiducial_edge + d + 0.05))
}

/// Lay `parts` out inside the outline the design states, and return its rectangle.
///
/// The arrangement is the placer's ([`place::arrange_best`]) given the size to fit
/// (`PlaceOptions::fit`), with its keepouts and the faces the parts were told to be on. A
/// size that is a range is the least that holds the parts, within the range; if the parts
/// need more than its top, the placer says by how much.
///
/// A polygon outline (issue #57, on the sheet) is exactly the size of its box: the parts are
/// laid out in the box, clear of the part of it outside the polygon (which `placement` holds
/// among its cutouts), and the corners and the pads are measured against the polygon.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fit(
    parts: &mut [PartAt<'_>],
    nets: &[BoardNet],
    outline: &Outline,
    polygon: Option<&Polygon>,
    rules: &Rules,
    placement: &PlaceOptions,
    planes: &[String],
    pours: bool,
    signal_layers: usize,
    pairs: &[(String, String)],
) -> Result<Rect, DoesNotFit> {
    // A polygon is its box's size, whatever the ranges say.
    let outline = &match polygon {
        Some(p) => {
            let b = p.bounds();
            Outline {
                width: (b.width(), b.width()),
                height: (b.height(), b.height()),
                corner_radius: 0.0,
                polygon: None,
            }
        }
        None => outline.clone(),
    };
    let context = Context {
        rules,
        planes,
        corner_radius: outline.corner_radius,
        pours,
        signal_layers,
        pairs,
    };
    let (mechanical, movable): (Vec<usize>, Vec<usize>) =
        (0..parts.len()).partition(|&i| is_mechanical(parts[i].declared_kind));
    let originals: Vec<PartAt> = movable.iter().map(|&i| parts[i]).collect();
    let group = || originals.clone();

    // Courtyards that are more than both faces of the outline's top hold are refused here,
    // before the placing with no size and the annealer in the outline (issue #819).
    if outline.width.1.is_finite() && outline.height.1.is_finite() {
        let top = PlaceOptions {
            fit: Some((outline.width.1, outline.height.1)),
            ..placement.clone()
        };
        if let Some(refusal) = place::refuse_dense(&originals, &top) {
            return Err(refusal);
        }
    }

    // What the parts need, if the board is as big as they like.
    let mut natural = group();
    let sized = PlaceOptions {
        fit: None,
        ..placement.clone()
    };
    let arranged = place::arrange_best(&mut natural, nets, &sized, &context)?;
    let need = place::boxes(&natural, rules).map_or((0.0, 0.0), |(court, all)| {
        place::needs_of(court, all, placement.wall()).0
    });

    let floor = fiducial_floor(parts, &mechanical, rules);
    let (w, h) = (
        axis(outline.width, need.0, arranged.width(), floor),
        axis(outline.height, need.1, arranged.height(), floor),
    );
    // The size to lay out in: the one the range gives, or its top where the parts need more
    // (so that the placer, which may share the faces, says by how much if it cannot).
    let top = |range: (f64, f64), natural: f64| {
        if range.1.is_finite() {
            range.1
        } else {
            natural
        }
    };
    let size = (
        w.unwrap_or_else(|_| top(outline.width, arranged.width())),
        h.unwrap_or_else(|_| top(outline.height, arranged.height())),
    );
    // The mechanical parts are in the corners of the outline, whose size is known now; the
    // rows of the other parts keep clear of them.
    let outline_rect = Rect::new(ORIGIN, Pt::new(ORIGIN.x + size.0, ORIGIN.y + size.1));
    let edge = match polygon {
        Some(p) => BoardEdge::Polygon(p.clone()),
        None => BoardEdge::Round(RoundRect::new(outline_rect, outline.corner_radius)),
    };
    // The text of a part the layout file locks is where the file, read again after placing,
    // puts it: on its side, or on another that keeps it off the edge (issue #1506). The other
    // parts are placed round that.
    let adjusted = texts_off_edge(parts, placement, &edge, rules);
    let placement = adjusted.as_ref().unwrap_or(placement);
    corners(parts, &mechanical, outline_rect, &edge, rules);
    // A mechanical part the layout file places is where it says.
    for &i in &mechanical {
        if let Some(f) = placement.fixed.get(&parts[i].refdes) {
            parts[i].pose.set_at_mm(ORIGIN + f.at);
            parts[i].pose.set_rotation(f.rotation);
            parts[i].pose.side = f.side;
            parts[i].pose.reference_side = f.text.unwrap_or_default();
            parts[i].pose.designator = f.designator;
        }
    }
    // A mechanical part the design's requirements govern is put in the corner and then moved
    // to where they allow.
    for &i in &mechanical {
        if let Some(want) = placement.wants.get(&parts[i].refdes) {
            parts[i]
                .pose
                .set_at_mm(want.clamp(parts[i].pose.rotation(), parts[i].pose.at_mm()));
        }
    }
    let mut keepouts = placement.keepouts.clone();
    keepouts.extend(mechanical.iter().map(|&i| parts[i].courtyard()));
    let mut placed = natural;
    let mut rect = outline_rect;
    let mut done = false;
    // (Not with requirements on positions: shifting the arrangement would move the parts
    // out of their windows, so the parts are laid out and annealed in the size instead. A
    // relation between two parts is one too: the arrangement that stands is the rows', which
    // do not know it. Nor with a part the layout file locks (issue #1224): the other parts
    // would be moved to the middle and the lock would stay, so that a part moved onto a
    // locked courtyard, or onto one of its shapes, would stand there; laid out in the size,
    // they are placed round it.)
    let locked = originals
        .iter()
        .any(|p| placement.fixed.contains_key(&p.refdes));
    // A distance between kinds of parts (`keep`, issue 1277) is one too: the rows do not
    // know it.
    let apart = originals.iter().any(|p| !p.apart.is_empty());
    if w.is_ok()
        && h.is_ok()
        && placement.wants.is_empty()
        && placement.offsets.is_empty()
        && !locked
        && !apart
    {
        // The arrangement the parts make fits the size: it stands, in the middle of the
        // outline, and moves only where a hole or a keepout is in its way.
        let spare = Pt::new(size.0 - arranged.width(), size.1 - arranged.height());
        for p in placed
            .iter_mut()
            .filter(|p| !placement.fixed.contains_key(&p.refdes))
        {
            p.pose.set_at_mm(Pt::new(
                tidy(p.pose.at_mm().x + (spare.x / 2.0 / 0.05).round() * 0.05),
                tidy(p.pose.at_mm().y + (spare.y / 2.0 / 0.05).round() * 0.05),
            ));
        }
        // The rows keep the courtyards off the edge; a pad that sticks out of its courtyard
        // may still be nearer than the process allows, which only the annealer sees to.
        let pads_clear = placed.iter().all(|p| {
            p.footprint
                .pads
                .iter()
                .filter(|pad| p.pad_layers(pad) != (false, false))
                .all(|pad| edge.box_depth(&p.pad_bounds(pad)) >= rules.copper_to_edge - 1e-9)
        });
        // Nor may a courtyard stand outside a polygon: the arrangement was made for its box.
        let inside = polygon.is_none()
            || placed
                .iter()
                .all(|p| edge.box_depth(&p.courtyard()) >= -1e-9);
        done = pads_clear
            && inside
            && ((keepouts.is_empty()
                && placement.height_zones.is_empty()
                && placement.face_keepouts.is_empty()
                // A zone a part carries (a body's standoff, its underside keepout, issue
                // #1335) is in the way as a keepout is: the rows do not know it.
                && placement.carried.is_empty())
                || {
                    // The mechanical parts are in the corners, and stay: with them in the run, their
                    // reference text and silkscreen are kept clear of too.
                    let count = placed.len();
                    let mut options = placement.clone();
                    for &i in &mechanical {
                        placed.push(parts[i]);
                        options.fixed.insert(
                            parts[i].refdes.clone(),
                            Fixed {
                                at: parts[i].pose.at_mm() - ORIGIN,
                                rotation: parts[i].pose.rotation(),
                                side: parts[i].pose.side,
                                text: Some(parts[i].pose.reference_side),
                                designator: parts[i].pose.designator,
                            },
                        );
                    }
                    let ok = place::anneal_within(
                        &mut placed,
                        nets,
                        &options,
                        &context,
                        outline_rect,
                        &placement.keepouts,
                    );
                    placed.truncate(count);
                    ok
                });
    }
    if !done {
        // The parts need more than the range gives, or could not be kept clear of what is in
        // the way: lay them out in the size from the start, sharing the faces if that helps.
        placed = group();
        let fixed = PlaceOptions {
            fit: Some(size),
            keepouts,
            ..placement.clone()
        };
        rect = place::arrange_best(&mut placed, nets, &fixed, &context).map_err(|mut e| {
            // A fault proved for this size holds for another seed only if no seed's board
            // is larger: past a wall of a smaller size a part may be inside a larger one.
            if !largest(outline, size)
                && let Some(ended) = e.ended.as_mut()
            {
                ended.lasting = None;
            }
            e
        })?;
    }
    for (k, &i) in movable.iter().enumerate() {
        parts[i].pose.set_at_mm(placed[k].pose.at_mm());
        parts[i].pose.set_rotation(placed[k].pose.rotation());
        parts[i].pose.reference_side = placed[k].pose.reference_side;
        parts[i].pose.side = placed[k].pose.side;
    }
    Ok(rect)
}

/// Whether a board of `size` is as large as `outline` allows on both axes, so that every seed
/// gives a board of that size (a polygon is the size of its box): what the placer proves of a
/// board's walls holds then for every seed (issue #1891).
pub(crate) fn largest(outline: &Outline, size: (f64, f64)) -> bool {
    outline.polygon.is_some()
        || (outline.width.1.is_finite()
            && outline.height.1.is_finite()
            && size.0 >= outline.width.1 - 1e-9
            && size.1 >= outline.height.1 - 1e-9)
}

/// Put the mechanical parts in the corners: holes first, then fiducials, one to a corner
/// clockwise from the top left, and a second round beside the first. The corners are those
/// of the outline's box `r`; a part is moved in along the corner's diagonal until it is far
/// enough inside the edge, which for a polygon whose box corner is cut away (an L) is the
/// inner corner nearest it.
fn corners(
    parts: &mut [PartAt<'_>],
    mechanical: &[usize],
    r: Rect,
    shape: &BoardEdge,
    rules: &Rules,
) {
    let mut order = mechanical.to_vec();
    let rank = |declared_kind: Option<PartKind>| match declared_kind {
        Some(PartKind::MountingHole) => 0,
        Some(PartKind::PlatedHole) => 1,
        _ => 2,
    };
    // By path, not designator, so renumbering the parts moves none (issue #1048).
    order.sort_by(|&a, &b| {
        (rank(parts[a].declared_kind), &parts[a].path)
            .cmp(&(rank(parts[b].declared_kind), &parts[b].path))
    });
    // How far from the side edge each corner has been used, counting the gap after it.
    let mut used = [0.0f64; 4];
    for (n, &i) in order.iter().enumerate() {
        let k = n % 4;
        let c = parts[i].footprint.courtyard;
        let (w, h) = (c.width(), c.height());
        let (left, top) = (k == 0 || k == 3, k < 2);
        // The reference text sits above the courtyard: it has to be inside the board too.
        let text_top =
            parts[i].reference_at(rules).y - rules.min_text_height / 2.0 - rules.min_text_thickness;
        let above = (c.min.y - text_top).max(0.0);
        // Inset the part from the edge until all four corners of its courtyard and text are
        // the least distance inside the shape, which a rounded corner makes more than a
        // straight one. A fiducial's copper has to be further in still: the fabricator asks for
        // `fiducial_edge` between its copper and the edge (issue #761), 0.01 mm over because the
        // place is rounded to 0.01 mm. `copper` is the box of its pads from the courtyard's
        // top left corner.
        let least = rules.copper_to_edge + SILK_EDGE;
        let copper = if parts[i].declared_kind == Some(PartKind::Fiducial)
            && rules.fiducial_edge > 0.0
            && !parts[i].footprint.pads.is_empty()
        {
            let (mut lo, mut hi) = (Pt::new(f64::MAX, f64::MAX), Pt::new(f64::MIN, f64::MIN));
            for pad in &parts[i].footprint.pads {
                lo = Pt::new(
                    lo.x.min(pad.at.x - pad.width / 2.0),
                    lo.y.min(pad.at.y - pad.height / 2.0),
                );
                hi = Pt::new(
                    hi.x.max(pad.at.x + pad.width / 2.0),
                    hi.y.max(pad.at.y + pad.height / 2.0),
                );
            }
            Some(Rect::new(
                Pt::new(lo.x - c.min.x, lo.y - c.min.y),
                Pt::new(hi.x - c.min.x, hi.y - c.min.y),
            ))
        } else {
            None
        };
        let mut inset = least;
        let origin = loop {
            let along = inset.max(used[k]);
            let x = if left {
                r.min.x + along
            } else {
                r.max.x - along - w
            };
            let y = if top {
                r.min.y + inset + above
            } else {
                r.max.y - inset - h
            };
            let keep_in = Rect::new(Pt::new(x, y - above), Pt::new(x + w, y + h));
            let depth = shape.box_depth(&keep_in);
            let copper_clear = copper.is_none_or(|cu| {
                let at = Rect::new(
                    Pt::new(x + cu.min.x, y + cu.min.y),
                    Pt::new(x + cu.max.x, y + cu.max.y),
                );
                shape.box_depth(&at) >= rules.fiducial_edge + 0.01 - 1e-9
            });
            if (depth >= least - 1e-9 && copper_clear) || inset > r.width().max(r.height()) {
                break Pt::new(x, y);
            }
            inset += 0.1;
        };
        parts[i]
            .pose
            .set_at_mm(Pt::new(tidy(origin.x - c.min.x), tidy(origin.y - c.min.y)));
        let along = if left {
            origin.x - r.min.x
        } else {
            r.max.x - origin.x - w
        };
        used[k] = along + w + GAP;
    }
}

/// The options with the text side of each part they fix moved to the one that keeps its text
/// off `edge` ([`PartAt::text_side_off_edge`]) where that is another; `None` when none moves.
fn texts_off_edge(
    parts: &[PartAt<'_>],
    placement: &PlaceOptions,
    edge: &BoardEdge,
    rules: &Rules,
) -> Option<PlaceOptions> {
    let moved: Vec<(String, netsmith_pcb::ReferenceSide)> = parts
        .iter()
        .filter_map(|p| {
            let f = placement.fixed.get(&p.refdes)?;
            // A text with no side of its own is the labels' to place, after placing.
            let text = f.text?;
            let mut probe = *p;
            probe.pose.set_at_mm(ORIGIN + f.at);
            probe.pose.set_rotation(f.rotation);
            probe.pose.side = f.side;
            probe.pose.reference_side = text;
            probe.pose.designator = f.designator;
            let side = probe.text_side_off_edge(edge, rules);
            (side != text).then(|| (p.refdes.clone(), side))
        })
        .collect();
    if moved.is_empty() {
        return None;
    }
    let mut out = placement.clone();
    for (refdes, side) in moved {
        if let Some(f) = out.fixed.get_mut(&refdes) {
            f.text = Some(side);
        }
    }
    Some(out)
}
