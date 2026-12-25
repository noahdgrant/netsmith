//! Faults no seed moves (issue #1891): a fault of where a run ended that holds wherever the
//! layout file and the requirements let its parts be, so that no other run, retry or seed
//! places the board.
//!
//! The placer only ever puts a part inside its window ([`Engine::clamp`]), and a part fixed
//! by the layout file or pinned by its requirements stays where it is. A fault proved here
//! holds for every pose of the window, in every turn and with the reference text on every
//! side: the part's courtyard past a wall it keeps on an axis the requirements leave free,
//! its pads past the copper's distance from the edge, or the courtyards (or pad rooms) of two
//! such parts over each other. What is not proved is not claimed: a part in a relation, a
//! part with no window, one that may hang over an edge (its room is clipped to the outline),
//! one over the protruding pins of another (the rule depends on where it stands), a part the
//! placer may move to the other face ([`lasting_fault`]'s `settled`), and every other kind of
//! fault (a keepout, text, a relation, a carried keepout) leave the seeds to be tried.

use super::*;

/// One shape a part may take, by its index in `Model::shapes`, with the box of origins it may
/// have in it, in mm: `(x_lo, x_hi)` and `(y_lo, y_hi)`.
type Place = (usize, (f64, f64), (f64, f64));

impl<'a> Engine<'a> {
    /// Every shape part `i` may take and where its origin may be in it: its one shape and
    /// place for a part that stays, each turn its requirements allow (with the text on each
    /// side) and its window for a part they limit. `None` for any other part, and for a part
    /// in a relation (the parts it is linked to move it off the grid).
    fn places(&self, i: usize) -> Option<Vec<Place>> {
        let m = &self.models[i];
        if m.fixed {
            let at = self.pos(i);
            return Some(vec![(self.shape_index(i), (at.x, at.x), (at.y, at.y))]);
        }
        if !self.links_of[i].is_empty() {
            return None;
        }
        let want = m.want.as_ref()?;
        let sub = self.sub[i];
        let span = |(lo, hi): (i64, i64), pin: Option<f64>, sub: f64| {
            pin.map_or((lo as f64 * UNIT + sub, hi as f64 * UNIT + sub), |v| (v, v))
        };
        let mut places = Vec::new();
        for turn in 0..m.turns() {
            let Some(t) = want.turns[usize::from(turn)] else {
                continue;
            };
            let (x, y) = (span(t.x, t.pin_x, sub.x), span(t.y, t.pin_y, sub.y));
            for text in 0..TEXT_SIDES as u8 {
                places.push((variant(turn, text).min(m.shapes.len() - 1), x, y));
            }
        }
        Some(places)
    }

    /// Whether part `i` in shape `s` with its origin in the box `(x, y)` is kept off the
    /// walls on every axis its requirements leave free and its pads off the edge by the
    /// copper's distance, somewhere in the box: what [`Engine::single`] asks of the courtyard
    /// and the pads. The outline is taken as its box, which a rounded corner only makes
    /// smaller, so a `false` is certain.
    fn may_be_inside(&self, i: usize, (s, x, y): Place) -> bool {
        let m = &self.models[i];
        let shape = &m.shapes[s];
        let (skip_x, skip_y) = m
            .want
            .as_ref()
            .map_or((false, false), |w| (w.holds_x, w.holds_y));
        let r = &self.p.region;
        // Short by more than this on one corner costs more than `HARD_EPS`.
        let tol = HARD_EPS / W_HARD;
        // Whether an origin in `range` puts the box `(lo, hi)` (relative to the origin) at
        // least `keep` inside the outline's `(min, max)`.
        let fits = |range: (f64, f64), (lo, hi): (f64, f64), (min, max): (f64, f64), keep: f64| {
            range.0.max(min + keep - lo - tol) <= range.1.min(max - keep - hi + tol)
        };
        let wall = self.p.rules.edge_wall();
        let court = shape.court;
        if !skip_x && !fits(x, (court.min.x, court.max.x), (r.min.x, r.max.x), wall) {
            return false;
        }
        if !skip_y && !fits(y, (court.min.y, court.max.y), (r.min.y, r.max.y), wall) {
            return false;
        }
        let kept = self.p.rules.copper_to_edge + PAD_SLACK;
        let pads_kept = m.overhangs || wall + shape.pad_inset < kept;
        match shape.pad_boxes.iter().copied().reduce(|a, b| a.union(&b)) {
            Some(pads) if pads_kept => {
                fits(x, (pads.min.x, pads.max.x), (r.min.x, r.max.x), kept)
                    && fits(y, (pads.min.y, pads.max.y), (r.min.y, r.max.y), kept)
            }
            _ => true,
        }
    }

    /// The boxes part `i` takes on `face` in shape `s`, relative to its origin, and whether
    /// they are its pads: [`Engine::rooms_on`] for a part that may not hang over an edge.
    fn rooms_in(&self, i: usize, s: usize, face: Side) -> Vec<(Rect, bool)> {
        let m = &self.models[i];
        let shape = &m.shapes[s];
        let courts = || shape.courts.iter().map(|&r| (r, false)).collect();
        if !m.hole {
            return if face == m.side { courts() } else { Vec::new() };
        }
        let (own, opposite) = m.court_faces;
        let (here, there) = if face == m.side {
            (own, opposite)
        } else {
            (opposite, own)
        };
        if here || !there {
            return courts();
        }
        shape.rooms.iter().map(|&r| (r, true)).collect()
    }

    /// Whether parts `i` and `j`, in shapes and boxes of origins `a` and `b`, have rooms over
    /// each other wherever in the boxes they are, as [`Engine::ended`] counts an overlap.
    fn always_over(&self, (i, a): (usize, Place), (j, b): (usize, Place)) -> bool {
        // The least overlap of `(lo, hi)` of each when their origins are in their ranges.
        let least =
            |(alo, ahi): (f64, f64), ra: (f64, f64), (blo, bhi): (f64, f64), rb: (f64, f64)| {
                [(ra.0, rb.1), (ra.1, rb.0)]
                    .into_iter()
                    .map(|(ta, tb)| (ahi + ta).min(bhi + tb) - (alo + ta).max(blo + tb))
                    .fold(f64::INFINITY, f64::min)
            };
        let grow = |r: Rect, pads: bool, margin: f64| {
            if pads || margin <= 0.0 {
                r
            } else {
                r.expanded(margin)
            }
        };
        let (ma, mb) = (self.models[i].margin, self.models[j].margin);
        [Side::Front, Side::Back].into_iter().any(|face| {
            let theirs = self.rooms_in(j, b.0, face);
            self.rooms_in(i, a.0, face).into_iter().any(|(x, px)| {
                let x = grow(x, px, ma);
                theirs.iter().any(|&(y, py)| {
                    let y = grow(y, py, mb);
                    least((x.min.x, x.max.x), a.1, (y.min.x, y.max.x), b.1) > 1e-6
                        && least((x.min.y, x.max.y), a.2, (y.min.y, y.max.y), b.2) > 1e-6
                })
            })
        })
    }

    /// The first fault of where the parts are now that holds wherever they may be, as a
    /// sentence, with the parts it is about: a part outside what is kept clear, or two parts
    /// over each other, each of them `settled` (on the same face in every run).
    fn lasting(&self, settled: &[bool], shown: &[String]) -> Option<(String, Vec<usize>)> {
        let n = self.models.len();
        let bounded: Vec<Option<Vec<Place>>> = (0..n)
            .map(|i| (settled.get(i) == Some(&true)).then(|| self.places(i))?)
            .collect();
        for i in 0..n {
            if self.models[i].fixed || self.single(i).hard <= HARD_EPS {
                continue;
            }
            if let Some(places) = &bounded[i]
                && places.iter().all(|&p| !self.may_be_inside(i, p))
            {
                return Some((
                    format!(
                        "{} is outside what is kept clear wherever its requirements let it be",
                        shown[i]
                    ),
                    vec![i],
                ));
            }
        }
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (&self.models[i], &self.models[j]);
                // A room clipped to the outline, or one excused over protruding pins, is not
                // the same box wherever the part is.
                if (a.fixed && b.fixed)
                    || a.may.any()
                    || b.may.any()
                    || a.protrusion.is_some()
                    || b.protrusion.is_some()
                {
                    continue;
                }
                let (Some(pa), Some(pb)) = (&bounded[i], &bounded[j]) else {
                    continue;
                };
                let over = self
                    .room_pairs(i, j)
                    .iter()
                    .any(|(x, y, _)| penetration(x, y, 0.0) > 1e-6);
                if over
                    && pa
                        .iter()
                        .all(|&p| pb.iter().all(|&q| self.always_over((i, p), (j, q))))
                {
                    return Some((
                        format!(
                            "the courtyards of {} and {} overlap wherever their requirements let them be",
                            shown[i], shown[j]
                        ),
                        vec![i, j],
                    ));
                }
            }
        }
        None
    }
}

/// A fault of the parts where a run left them that no run of the placer avoids, whatever its
/// seed ([`Engine::lasting`]): the sentence, and the parts it is about by reference designator;
/// `None` if none is proved. `settled` says, for each part, whether it is on the same face in
/// every run of the placer for the board (a part it may move to the other face to make room is
/// not); `p` is the problem of the run, with the parts the layout file and the requirements fix
/// and no others.
pub(crate) fn lasting_fault(
    parts: &mut [PartAt<'_>],
    p: &Problem,
    settled: &[bool],
) -> Option<(String, Vec<String>)> {
    let shown: Vec<String> = parts
        .iter()
        .map(|part| netsmith_pcb::board_member(&part.path, &part.refdes))
        .collect();
    let (why, of) = Engine::new(parts, p).lasting(settled, &shown)?;
    Some((
        why,
        of.into_iter().map(|i| parts[i].refdes.clone()).collect(),
    ))
}
