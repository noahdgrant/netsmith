//! The rooms a part has on a face and what it carries.

use super::*;

impl<'a> Engine<'a> {
    /// How far part `j` is in the keepouts part `c` carries, or nearer than `gap` to them:
    /// for each, its name, its box where it is, and the depth. A keepout that forbids parts
    /// is measured against the part's room (its courtyard), as the check does; a height
    /// limit the part is too tall for, against its body grown by a margin
    /// ([`Engine::zone_box`]). The part that carries a keepout is not in it.
    pub(super) fn carried_depths(&self, c: usize, j: usize, gap: f64) -> Vec<(&'a str, Rect, f64)> {
        let mut found = Vec::new();
        if c == j || self.models[c].carries.is_empty() {
            return found;
        }
        let at = self.shape_index(c);
        let model = &self.models[j];
        for carry in &self.models[c].carries {
            let named = &self.p.carried[carry.zone];
            let zone = named.for_carrier_on(self.models[c].side);
            let rect = carry.boxes[at.min(carry.boxes.len() - 1)].translated(self.pos(c));
            let mut depth = 0.0f64;
            if zone.keeps_out(model.side) {
                for room in self.rooms(j) {
                    depth = depth.max(penetration(&room, &rect, gap));
                }
            }
            if zone.limits(model.height, model.side) {
                depth = depth.max(penetration(&self.zone_box(j), &rect, gap));
            }
            if depth > 0.0 {
                found.push((named.name.as_str(), rect, depth));
            }
        }
        found
    }

    /// What the keepouts part `c` carries cost part `j`: soft near them, hard in them, as a
    /// keepout for parts does.
    pub(super) fn carried_cost(&self, c: usize, j: usize) -> Cost {
        let mut cost = Cost::default();
        for (_, _, depth) in self.carried_depths(c, j, KEEPOUT_GAP) {
            cost.soft += W_GAP * depth;
        }
        for (_, _, depth) in self.carried_depths(c, j, 0.0) {
            if depth > 1e-6 {
                cost.hard += W_HARD * (depth + 0.05);
            }
        }
        cost
    }

    /// How far part `j`'s room on the face of fine-pitch part `c` reaches into `c`'s escape
    /// ring, or nearer than `gap` to it, and the ring where it is. Nothing for the part
    /// itself, for a part with no ring, or for a part on the other face with no hole. A part
    /// exempt from the ring (a capacitor that decouples `c`, whose place is by its pins) is
    /// measured instead against `c`'s pads on the nets it is not on, each grown by
    /// [`PIN_ROOM`] (issue #1010): it stands by the pins it is for, not pressed against the
    /// pins whose tracks have to leave past it. The last field says which of the two it is.
    pub(super) fn ring_depth(&self, c: usize, j: usize, gap: f64) -> Option<(Rect, f64, bool)> {
        if c == j {
            return None;
        }
        let shape = self.shape(c);
        shape.ring?;
        let at = self.pos(c);
        let rooms = self.rooms_on(j, self.models[c].side);
        let deepest = |boxes: &mut dyn Iterator<Item = Rect>| {
            boxes
                .map(|b| {
                    let depth = rooms
                        .iter()
                        .map(|(room, _)| penetration(room, &b, gap))
                        .fold(0.0f64, f64::max);
                    (b, depth)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, depth)| *depth > 0.0)
        };
        if self.near_ok[c * self.models.len() + j] {
            let pads = self.pin_rooms.get(&(c, j))?;
            return deepest(
                &mut pads
                    .iter()
                    .map(|&k| shape.pad_rects[k].translated(at).expanded(PIN_ROOM)),
            )
            .map(|(b, depth)| (b, depth, false));
        }
        deepest(&mut std::iter::once(shape.ring?.translated(at))).map(|(b, depth)| (b, depth, true))
    }

    /// What the escape ring of part `c` costs part `j`: soft near it, hard in it, as a
    /// keepout does.
    pub(super) fn ring_cost(&self, c: usize, j: usize) -> Cost {
        let mut cost = Cost::default();
        if let Some((_, depth, _)) = self.ring_depth(c, j, KEEPOUT_GAP) {
            cost.soft += W_GAP * depth;
        }
        if let Some((_, depth, _)) = self.ring_depth(c, j, 0.0)
            && depth > 1e-6
        {
            cost.hard += W_HARD * (depth + 0.05);
        }
        cost
    }

    /// The boxes part `i` takes on `face`, as `PartAt::room_on` finds them, and whether they
    /// are its pads.
    pub(super) fn rooms_on(&self, i: usize, face: Side) -> Vec<(Rect, bool)> {
        let m = &self.models[i];
        if !m.hole {
            return if face == m.side {
                self.rooms(i).into_iter().map(|r| (r, false)).collect()
            } else {
                Vec::new()
            };
        }
        let (own, opposite) = m.court_faces;
        let (here, there) = if face == m.side {
            (own, opposite)
        } else {
            (opposite, own)
        };
        if here || !there {
            return self.rooms(i).into_iter().map(|r| (r, false)).collect();
        }
        let pos = self.pos(i);
        self.shape(i)
            .rooms
            .iter()
            .map(|r| (r.translated(pos), true))
            .collect()
    }

    /// The pairs of boxes in which parts `i` and `j` must not overlap, one for each face
    /// they both take room on, and whether either box is a part's pads. Where one stands
    /// excused over the other's protruding pins (`netsmith_pcb::judge_protrusion`), the pair on that face is the
    /// pads of both.
    pub(super) fn room_pairs(&self, i: usize, j: usize) -> Vec<(Rect, Rect, bool)> {
        let mut pairs: Vec<(Rect, Rect, bool)> = Vec::new();
        let excused = self
            .excused(i, j)
            .or_else(|| self.excused(j, i).map(|_| false));
        for face in [Side::Front, Side::Back] {
            if let Some(pins_first) = excused {
                let (t, c) = if pins_first { (i, j) } else { (j, i) };
                if face == self.models[c].side {
                    let protrusions: Vec<Rect> = self
                        .shape(t)
                        .rooms
                        .iter()
                        .map(|r| r.translated(self.pos(t)))
                        .collect();
                    let pads: Vec<Rect> = self
                        .shape(c)
                        .pad_boxes
                        .iter()
                        .map(|r| r.translated(self.pos(c)))
                        .collect();
                    for &x in &protrusions {
                        for &y in &pads {
                            let pair = if pins_first {
                                (x, y, true)
                            } else {
                                (y, x, true)
                            };
                            if !pairs.contains(&pair) {
                                pairs.push(pair);
                            }
                        }
                    }
                    continue;
                }
            }
            let (ra, rb) = (self.rooms_on(i, face), self.rooms_on(j, face));
            // A courtyard is grown by its routing margin (issue #1313); a part's pads are not.
            let grow =
                |r: Rect, pads: bool, m: f64| if pads || m <= 0.0 { r } else { r.expanded(m) };
            let (ma, mb) = (self.models[i].margin, self.models[j].margin);
            for &(x, px) in &ra {
                for &(y, py) in &rb {
                    let pair = (grow(x, px, ma), grow(y, py, mb), px || py);
                    if !pairs.contains(&pair) {
                        pairs.push(pair);
                    }
                }
            }
        }
        pairs
    }

    /// Whether part `c` stands excused over the protruding pins of part `t` where they are now
    /// (`netsmith_pcb::judge_protrusion`): `Some(true)` for `t` first. Asked as `excused(t, c)`.
    pub(super) fn excused(&self, t: usize, c: usize) -> Option<bool> {
        let (mt, mc) = (&self.models[t], &self.models[c]);
        let length = mt.protrusion?;
        if !mt.hole || mc.hole || mt.side == mc.side {
            return None;
        }
        let cover = netsmith_pcb::Cover {
            height: mc.height,
            hand_fitted: mc.hand_fitted,
            body: self.zone_box(c),
            side: mc.side,
        };
        matches!(
            netsmith_pcb::judge_protrusion(length, &cover, self.p.zones),
            netsmith_pcb::Verdict::Excused { .. }
        )
        .then_some(true)
    }

    pub(super) fn court(&self, i: usize) -> Rect {
        self.shape(i).court.translated(self.pos(i))
    }

    /// What part `i` takes against a height-limited zone: its body, the same box the check
    /// measures (`netsmith_pcb::stage::Placed::check_placement`), grown by [`HEIGHT_ZONE_MARGIN`], so that a clear
    /// result passes the check. A footprint that draws no fabrication outline has only its
    /// courtyard, which stays as it is (ADR 0045 section 11).
    pub(super) fn zone_box(&self, i: usize) -> Rect {
        if self.models[i].body_is_courtyard {
            return self.court(i);
        }
        self.shape(i)
            .body
            .translated(self.pos(i))
            .expanded(HEIGHT_ZONE_MARGIN)
    }

    /// The shapes of part `i`'s courtyard where it is, each its own obstacle (the
    /// footprint's `courtyard_shapes`), as the placement check counts them.
    pub(super) fn courts(&self, i: usize) -> impl Iterator<Item = Rect> + '_ {
        let at = self.pos(i);
        self.shape(i).courts.iter().map(move |r| r.translated(at))
    }

    /// Whether keepout `k` is a piece of the outside of a polygon outline that part `i` may
    /// hang into: it may hang over a side the piece touches, and its courtyard reaches that
    /// side (issue #783).
    pub(super) fn open_to(&self, i: usize, k: &Rect) -> bool {
        let may = self.models[i].may;
        if !may.any() || self.p.open_outside.is_empty() {
            return false;
        }
        let room = netsmith_pcb::clip_to_outline(&self.court(i), &self.p.outline);
        self.p.open_outside.iter().any(|(r, sides)| {
            r == k && netsmith_pcb::overhang_reached(&room, &self.p.outline, may, *sides).any()
        })
    }

    /// The rooms part `i` takes against other courtyards: its courtyard's shapes, each
    /// clipped to the outline if the design says it may hang over an edge (as
    /// `netsmith_pcb::stage::Placed::check_placement` counts them, so that two parts that hang over the same edge
    /// may overlap beyond it).
    /// [`Engine::rooms`] grown by the part's routing margin on every side (issue #1313): what
    /// another part's courtyard, grown by its own, must not overlap.
    pub(super) fn spaced_rooms(&self, i: usize) -> Vec<Rect> {
        let margin = self.models[i].margin;
        let rooms = self.rooms(i);
        if margin <= 0.0 {
            return rooms;
        }
        rooms.into_iter().map(|r| r.expanded(margin)).collect()
    }

    pub(super) fn rooms(&self, i: usize) -> Vec<Rect> {
        let clip = self.models[i].may.any();
        self.courts(i)
            .map(|court| {
                if clip {
                    netsmith_pcb::clip_to_outline(&court, &self.p.outline)
                } else {
                    court
                }
            })
            .collect()
    }

    pub(super) fn pad_at(&self, part: usize, pad: usize) -> Pt {
        self.pos(part) + self.shape(part).pads[pad]
    }
}
