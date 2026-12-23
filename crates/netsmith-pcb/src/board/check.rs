//! The placement check: [`Placed::check_placement`](crate::stage::Placed::check_placement).

use super::*;

impl crate::stage::Placed {
    /// Everything wrong with where the parts are: courtyards that overlap, courtyards that
    /// stick out of the outline, pads nearer the edge than `rules.copper_to_edge`, and holes
    /// nearer the holes and copper of other parts than the process allows. Empty when the
    /// placement is valid.
    ///
    /// A part the design says may hang over an edge ([`Designed::overhang`](crate::stage::Designed::overhang)) is not reported
    /// past that edge, and takes only the room its courtyard has inside the outline: that is
    /// the part of it that overlaps other courtyards, keepouts and cutouts. Its pads are
    /// checked as ever.
    ///
    /// Two parts that the layout file puts where an imported KiCad board has them
    /// ([`Placed::imported`](crate::stage::Placed::imported)) may share courtyard area: that board was made with its own
    /// footprints, whose courtyards can be smaller than netsmith's. Such an overlap is not here
    /// but in [`Placed::imported_overlaps`](crate::stage::Placed::imported_overlaps), which `fab` says as a warning.
    pub fn check_placement(&self) -> Vec<PlacementProblem> {
        self.placement_findings(None).0
    }

    /// The problems of [`Placed::check_placement`](crate::stage::Placed::check_placement) that are about the part `refdes`: its own
    /// (outline, edge, keepouts, cutouts, heights) and those it shares with another part
    /// (overlaps, holes). The same as filtering the whole check, measured on that part only,
    /// so that asking where one part fits ([`Placed::fit_part`](crate::stage::Placed::fit_part)) costs one pass over the parts.
    /// Empty when the board has no such part.
    pub fn placement_problems_of(&self, refdes: &str) -> Vec<PlacementProblem> {
        match self.designed.parts.iter().position(|p| p.refdes == refdes) {
            Some(i) => self.placement_findings(Some(i)).0,
            None => Vec::new(),
        }
    }

    /// The courtyards that overlap of two parts that both stand where an imported KiCad board
    /// has them ([`Placed::imported`](crate::stage::Placed::imported)), which [`Placed::check_placement`](crate::stage::Placed::check_placement) leaves out.
    pub fn imported_overlaps(&self) -> Vec<PlacementProblem> {
        self.placement_findings(None).1
    }

    /// The placement check's problems, and the overlaps of imported parts that it excuses; with
    /// `only`, those about the part at that index.
    fn placement_findings(
        &self,
        only: Option<usize>,
    ) -> (Vec<PlacementProblem>, Vec<PlacementProblem>) {
        let courtyards: Vec<Rect> = self.designed.parts.iter().map(Placed::courtyard).collect();
        // Where a part's room is: its courtyard, clipped to the outline if it may hang over.
        let may: Vec<crate::overhang::Edges> = self
            .designed
            .parts
            .iter()
            .map(|p| {
                self.designed
                    .overhang
                    .get(&p.refdes)
                    .map(Overhang::edges)
                    .unwrap_or_default()
            })
            .collect();
        let rooms: Vec<Rect> = courtyards
            .iter()
            .zip(&may)
            .map(|(c, m)| {
                if m.any() {
                    overhang::clip(c, &self.designed.outline)
                } else {
                    *c
                }
            })
            .collect();
        // Each shape of the courtyard is a room of its own against other courtyards,
        // keepouts and cutouts, clipped the same way. The outline is judged on the box.
        let shapes: Vec<Vec<Rect>> = self
            .designed
            .parts
            .iter()
            .zip(&may)
            .map(|(p, m)| {
                let mut shapes = p.courtyards();
                if m.any() {
                    for s in &mut shapes {
                        *s = overhang::clip(s, &self.designed.outline);
                    }
                }
                shapes
            })
            .collect();
        let cutouts = self.designed().cutout_shapes();
        let zones = self.height_zones();
        let mut problems = Vec::new();
        let mut excused = Vec::new();
        for c in self
            .designed
            .cutouts
            .iter()
            .filter(|c| only.is_none() && c.at.is_none())
        {
            problems.push(PlacementProblem::NoPosition {
                what: "cutout",
                name: c.name.clone(),
            });
        }
        for k in self
            .designed
            .keepouts
            .iter()
            .filter(|k| only.is_none() && k.at.is_none())
        {
            problems.push(PlacementProblem::NoPosition {
                what: "keepout",
                name: k.name.clone(),
            });
        }
        let keepouts = self.height_areas();
        let edge = self.designed().edge();
        for (cutout, hole) in cutouts.iter().filter(|_| only.is_none()) {
            if edge.box_depth(&hole.rect) < -1e-6 {
                problems.push(PlacementProblem::CutoutOutsideOutline {
                    cutout: cutout.name.clone(),
                });
            }
        }
        for (i, a) in self.designed.parts.iter().enumerate() {
            // With `only`, a part other than that one is measured only against it.
            let own = only.is_none_or(|k| k == i);
            if own {
                self.part_findings(
                    i,
                    &may,
                    &rooms,
                    &courtyards,
                    &shapes,
                    &cutouts,
                    &keepouts,
                    &mut problems,
                );
            }
            for (j, b) in self.designed.parts.iter().enumerate().skip(i + 1) {
                if !own && only != Some(j) {
                    continue;
                }
                // Parts on opposite faces may share the board's area, unless one has a hole
                // through the board that takes room there (`Placed::room_on`).
                if a.rooms_overlap(
                    &shapes[i],
                    b,
                    &shapes[j],
                    self.designed.rules.clearance,
                    &zones,
                ) {
                    let problem =
                        PlacementProblem::overlap_of(a, b, self.designed.rules.clearance, &zones);
                    let imported =
                        self.imported.contains(&a.refdes) && self.imported.contains(&b.refdes);
                    if imported && matches!(problem, PlacementProblem::Overlap { .. }) {
                        excused.push(problem);
                    } else {
                        problems.push(problem);
                    }
                }
                self.designed().check_holes(a, b, true, &mut problems);
                self.designed().check_holes(b, a, false, &mut problems);
            }
        }
        (problems, excused)
    }

    /// The problems of the part at `i` that are its own: past the outline, in a keepout, too
    /// tall, in a cutout, a pad near a cutout or the edge.
    #[allow(clippy::too_many_arguments)]
    fn part_findings(
        &self,
        i: usize,
        may: &[crate::overhang::Edges],
        rooms: &[Rect],
        courtyards: &[Rect],
        shapes: &[Vec<Rect>],
        cutouts: &[(&BoardCutout, RoundRect)],
        keepouts: &[KeepoutArea],
        problems: &mut Vec<PlacementProblem>,
    ) {
        let a = &self.designed.parts[i];
        {
            let declared = may[i];
            let past: Vec<(Edge, f64)> = overhang::past(&courtyards[i], &self.designed.outline)
                .into_iter()
                .filter(|&(edge, _)| !declared.has(edge))
                .collect();
            // The corners of the room, but not those on an edge the part may hang over, which
            // are the board's edge and not its rounded corners.
            let o = &self.designed.outline;
            let (in_corner, cut) = match &self.designed.polygon {
                // A polygon's edge is measured along all of it, not only at the room's
                // corners, which may all be inside an L while its inner corner is in the room.
                // Past a side of the box the design allows, the room is clipped to the box.
                Some(polygon) => match polygon.overreach(&rooms[i], declared) {
                    Some((depth, point)) => (
                        true,
                        Some((
                            depth,
                            (point.x - o.min.x, point.y - o.min.y),
                            overhang::place_word(&self.designed.outline, point),
                        )),
                    ),
                    None => (false, None),
                },
                None => {
                    let shape = self.designed().outline_shape();
                    let in_corner = rooms[i].corners().iter().any(|&c| {
                        let on_edge = (declared.left && c.x <= o.min.x + 1e-6)
                            || (declared.right && c.x >= o.max.x - 1e-6)
                            || (declared.top && c.y <= o.min.y + 1e-6)
                            || (declared.bottom && c.y >= o.max.y - 1e-6);
                        !on_edge && !shape.contains(c)
                    });
                    (in_corner, None)
                }
            };
            let (cut, at, near) = match cut {
                Some((depth, at, near)) => (Some(depth), Some(at), near),
                None => (None, None, None),
            };
            if !past.is_empty() || in_corner {
                let stated = self.designed.overhang.get(&a.refdes);
                problems.push(PlacementProblem::OutsideOutline {
                    refdes: a.refdes.clone(),
                    path: a.path.clone(),
                    past,
                    stated: declared.list(),
                    by: stated.map(Overhang::by).unwrap_or_default(),
                    cut,
                    at,
                    near,
                });
            }
            for k in keepouts
                .iter()
                .filter(|k| k.carrier.as_deref() != Some(a.path.as_str()))
            {
                if k.forbids_parts_on(a.side) && shapes[i].iter().any(|s| s.overlaps(&k.rect)) {
                    problems.push(PlacementProblem::InKeepout {
                        refdes: a.refdes.clone(),
                        path: a.path.clone(),
                        keepout: k.name.clone(),
                    });
                }
                let trapped = k.tracks
                    && a.footprint.pads.iter().any(|p| {
                        let (front, back) = p.copper_layers();
                        ((front && k.on(LayerId::Top)) || (back && k.on(LayerId::Bottom)))
                            && a.pad_bounds(p).overlaps(&k.rect)
                    });
                if trapped {
                    problems.push(PlacementProblem::PadInKeepout {
                        refdes: a.refdes.clone(),
                        path: a.path.clone(),
                        keepout: k.name.clone(),
                    });
                }
            }
            // A part taller than the limit of a keepout it stands under, on its face. The body
            // is what stands there (the footprint's fabrication outline, else its courtyard).
            // A part that states a `.height_growth` is checked at its grown height (issue #1263).
            if let Some(height) = a.grown_height() {
                let body = a.body();
                for k in keepouts
                    .iter()
                    .filter(|k| k.carrier.as_deref() != Some(a.path.as_str()))
                {
                    let Some(limit) = k.max_height else { continue };
                    if k.limits_height_on(a.side)
                        && k.covers(&body)
                        && height > limit + HEIGHT_TOLERANCE
                    {
                        let centre = body.centre();
                        problems.push(PlacementProblem::TooTall {
                            refdes: a.refdes.clone(),
                            path: a.path.clone(),
                            keepout: k.name.clone(),
                            height,
                            limit,
                            growth: a.height_growth,
                            side: a.side,
                            at: (
                                centre.x - self.designed.outline.min.x,
                                centre.y - self.designed.outline.min.y,
                            ),
                        });
                    }
                }
            }
            for (cutout, hole) in cutouts {
                let in_cutout = shapes[i].iter().any(|s| s.overlaps(&hole.rect));
                if in_cutout {
                    problems.push(PlacementProblem::InCutout {
                        refdes: a.refdes.clone(),
                        path: a.path.clone(),
                        cutout: cutout.name.clone(),
                    });
                }
                let nearest = a
                    .footprint
                    .pads
                    .iter()
                    .filter(|p| p.copper_layers() != (false, false))
                    .map(|p| rect_distance(&a.pad_bounds(p), &hole.rect))
                    .fold(f64::MAX, f64::min);
                if nearest < self.designed.rules.copper_to_edge - 1e-9 && !in_cutout {
                    problems.push(PlacementProblem::PadNearCutout {
                        refdes: a.refdes.clone(),
                        path: a.path.clone(),
                        cutout: cutout.name.clone(),
                        distance: nearest,
                    });
                }
            }
            let nearest = a
                .footprint
                .pads
                .iter()
                .filter(|p| a.pad_layers(p) != (false, false))
                .map(|p| self.designed().pad_edge_distance(a, p))
                .fold(f64::MAX, f64::min);
            if nearest < self.designed.rules.copper_to_edge - 1e-9 {
                problems.push(PlacementProblem::PadNearEdge {
                    refdes: a.refdes.clone(),
                    path: a.path.clone(),
                    distance: nearest,
                });
            }
        }
    }
}
