//! The fixed copper of a board as obstacles.

use super::*;

pub(crate) fn initial_obstacles(board: &netsmith_pcb::stage::Routed, stack: &Stack) -> Obstacles {
    let rules = &board.placed.designed.rules;
    // An inner signal layer keeps the process's space between inner copper and a hole
    // (`Rules::plane_clearance`, the larger of the copper space and the inner layers' space to
    // a hole) from every hole, plated or not (issue #833); a board with none keeps the outer
    // layers' spaces alone, as before.
    let inner = stack.len() > 2;
    let inner_hole = |list: &mut Vec<Obstacle>, net: Option<usize>, form: Form, keep: f64| {
        if inner && rules.plane_clearance > keep {
            list.push(Obstacle {
                net,
                layers: Layers::inner(),
                form,
                clearance: rules.plane_clearance + MARGIN,
                copper: false,
            });
        }
    };
    let net_of: HashMap<(&str, &str), usize> = board
        .placed
        .designed
        .nets
        .iter()
        .enumerate()
        .flat_map(|(n, net)| {
            net.pads
                .iter()
                .map(move |p| ((p.refdes.as_str(), p.number.as_str()), n))
        })
        .collect();
    let mut list = Vec::new();
    let mut via_keepouts = Vec::new();
    for part in &board.placed.designed.parts {
        for pad in &part.footprint.pads {
            let (front, back) = part.pad_layers(pad);
            if !front && !back {
                // A hole with no copper (a mounting hole, a pogo-pin pad) still keeps
                // copper and other holes away from its edge.
                if let Some((a, b, radius)) = part.hole(pad) {
                    // The page's "NPTH to track" (issue #431).
                    let keep = rules.clearance.max(rules.hole_clearance);
                    list.push(Obstacle {
                        net: None,
                        layers: Layers::ALL,
                        form: Form::Segment(a, b, radius),
                        clearance: keep + MARGIN,
                        copper: false,
                    });
                    inner_hole(&mut list, None, Form::Segment(a, b, radius), keep);
                    // A via's hole keeps `hole_to_hole` from this hole's edge.
                    via_keepouts.push((
                        Form::Segment(a, b, radius),
                        rules.hole_to_hole + rules.via_drill / 2.0 + MARGIN,
                    ));
                }
                // Its opening in the solder mask, which may be wider than the hole, exposes
                // copper: a track keeps the process's space from it (issue #431).
                let mask = mask_sides(part, pad);
                if !mask.is_empty() && pad.width > 0.0 && pad.height > 0.0 {
                    let form = match pad.shape {
                        netsmith_pcb::PadShape::Circle => {
                            Form::Circle(part.pad_centre(pad), pad.width.min(pad.height) / 2.0)
                        }
                        _ => Form::Rect(part.pad_bounds(pad)),
                    };
                    list.push(Obstacle {
                        net: None,
                        layers: mask,
                        form,
                        clearance: rules.mask_to_track + MARGIN,
                        copper: false,
                    });
                }
                continue;
            }
            let bounds = part.pad_bounds(pad);
            let pad_net = net_of
                .get(&(part.refdes.as_str(), pad.number.as_str()))
                .copied();
            // A track keeps the page's "PTH to track" from a plated pad's hole, and "NPTH to
            // track" from a hole with copper round it that is not plated (issue #431); the pad's
            // copper and its clearance usually keep more.
            if let Some((a, b, radius)) = part.hole(pad) {
                let keep = if pad.kind == netsmith_pcb::PadKind::NpThruHole {
                    rules.hole_clearance
                } else {
                    rules.plated_hole_clearance
                };
                list.push(Obstacle {
                    net: pad_net,
                    layers: Layers::ALL,
                    form: Form::Segment(a, b, radius),
                    clearance: keep + MARGIN,
                    copper: false,
                });
                inner_hole(&mut list, pad_net, Form::Segment(a, b, radius), keep);
            }
            // A pad whose opening in the solder mask reaches past its copper by a margin of
            // its own keeps a track of another net the process's mask to track space from
            // the opening.
            let mask_keep = match pad.mask_margin {
                Some(margin) if margin > 0.0 && !mask_sides(part, pad).is_empty() => {
                    margin + rules.mask_to_track
                }
                _ => 0.0,
            };
            list.push(Obstacle {
                net: pad_net,
                // A through-hole pad has copper on every layer, the inner ones too.
                layers: Layers::of_pad(front, back),
                form: Form::Rect(bounds),
                // The larger of the board's clearance (or its net's, issue #758) and the pad's
                // own, as the design rules check applies it, and of the space from its mask
                // opening.
                clearance: pad_net
                    .map_or(rules.clearance, |n| {
                        board
                            .designed()
                            .clearance(&board.placed.designed.nets[n].name)
                    })
                    .max(pad.clearance.unwrap_or(0.0))
                    .max(mask_keep)
                    + MARGIN,
                copper: true,
            });
            // A via keeps off every pad, and keeps its hole clear of a pad's hole.
            let reach = match pad.drill {
                Some(drill) => {
                    // The via's hole keeps `hole_to_hole` from the pad's hole, measured from
                    // the pad's centre, which is at least half the shorter side from its edge
                    // (and the hole is off that centre by the drill's offset).
                    let apart = drill.width.max(drill.height) / 2.0
                        + drill.offset.distance(Default::default())
                        + rules.hole_to_hole
                        + rules.via_drill / 2.0;
                    let inset = bounds.width().min(bounds.height()) / 2.0;
                    (apart - inset).max(rules.via_diameter / 2.0) + MARGIN
                }
                None => rules.via_diameter / 2.0 + PITCH / 2.0,
            };
            via_keepouts.push((Form::Rect(bounds), reach));
        }
    }
    // An opening the footprint draws in the solder mask exposes any copper in it, so a via
    // (whose own hole the mask may not cover) keeps the mask's least web from it, and a
    // track keeps the process's mask to track space from it, as from a pad's opening. The
    // footprint does not say which face the opening is on, so it keeps both faces clear.
    for part in &board.placed.designed.parts {
        for opening in part.mask_openings() {
            // A drawn opening over the part's own pads (to widen theirs) is no space for
            // another net's copper but is the pads' own: a track of their net reaches them.
            // Pads of several nets in one opening leave it to the pads' own clearances, as
            // a track could not reach any of them otherwise.
            let mut nets: Vec<Option<usize>> = Vec::new();
            for pad in &part.footprint.pads {
                let at = part.pad_bounds(pad);
                if at.min.x < opening.max.x
                    && opening.min.x < at.max.x
                    && at.min.y < opening.max.y
                    && opening.min.y < at.max.y
                {
                    let net = net_of
                        .get(&(part.refdes.as_str(), pad.number.as_str()))
                        .copied();
                    if !nets.contains(&net) {
                        nets.push(net);
                    }
                }
            }
            if nets.len() <= 1 {
                list.push(Obstacle {
                    net: nets.first().copied().flatten(),
                    layers: Layers::outer(true, true),
                    form: Form::Rect(opening),
                    clearance: rules.mask_to_track + MARGIN,
                    copper: false,
                });
            }
            via_keepouts.push((
                Form::Rect(opening),
                rules.via_diameter / 2.0 + rules.mask_bridge + MARGIN,
            ));
        }
    }
    // Keepouts: tracks keep out of the areas that forbid them on a layer (and, because a
    // track's cells also bound vias here, vias keep out of them too), and vias of the
    // areas that forbid them: the design's and those of the parts' footprints (issue #1291).
    for k in board.placed().copper_keepouts() {
        let mut layers = Layers::outer(k.on(LayerId::Top), k.on(LayerId::Bottom));
        for (n, &inner) in stack.copper.iter().enumerate().skip(2) {
            if k.on(inner) {
                layers = layers.with(n);
            }
        }
        if k.tracks && !layers.is_empty() {
            list.push(Obstacle {
                net: None,
                layers,
                form: Form::Rect(k.rect),
                clearance: MARGIN,
                copper: false,
            });
        }
        if k.vias {
            via_keepouts.push((Form::Rect(k.rect), rules.via_diameter / 2.0 + PITCH / 2.0));
        }
    }
    // The board edge: the outline (its rounded rectangle, or its polygon's lines and arcs as
    // short straight pieces) and the edge of each cutout.
    let edges = board.designed().edge().segments().into_iter().chain(
        board
            .designed()
            .cutout_shapes()
            .into_iter()
            .flat_map(|(_, shape)| shape.segments()),
    );
    for (from, to) in edges {
        list.push(Obstacle {
            net: None,
            layers: Layers::ALL,
            form: Form::Segment(from, to, 0.0),
            clearance: rules.copper_to_edge + MARGIN,
            copper: false,
        });
    }
    Obstacles { list, via_keepouts }
}

/// The copper on the board before the router starts, which a routes file fixed
/// (`netsmith_pcb::Routes`): obstacles of their nets, as the router's own copper is
/// ([`Router::copper_of`]), that no rip-up removes. An arc is its chords, kept
/// [`netsmith_geom::ARC_ERROR`] wider.
pub(crate) fn fixed_copper(
    board: &netsmith_pcb::stage::Routed,
    stack: &Stack,
    net_index: &HashMap<&str, usize>,
    fixed: &mut Obstacles,
) {
    // The space of copper of a net: its clearance (issue #758), with the margin.
    let clearance = |net: &str| board.designed().clearance(net) + MARGIN;
    for t in &board.tracks {
        let net = net_index.get(t.net.as_str()).copied();
        let half = t.width / 2.0
            + if t.mid.is_some() {
                netsmith_geom::ARC_ERROR
            } else {
                0.0
            };
        for w in t.centre_line().windows(2) {
            fixed.list.push(Obstacle {
                net,
                layers: stack.layers_of(t.layer),
                form: Form::Segment(w[0], w[1], half),
                clearance: clearance(&t.net),
                copper: true,
            });
        }
    }
    for v in &board.vias {
        fixed.list.push(Obstacle {
            net: net_index.get(v.net.as_str()).copied(),
            layers: stack.via_layers(v),
            form: Form::Circle(v.at, v.diameter / 2.0),
            clearance: clearance(&v.net),
            copper: true,
        });
        // Another via's hole keeps its distance, whatever the net.
        fixed.via_keepouts.push((
            Form::Circle(v.at, 0.0),
            board.placed.designed.rules.via_hole_to_hole
                + v.drill / 2.0
                + board.placed.designed.rules.via_drill / 2.0
                + MARGIN,
        ));
    }
}
