//! The walkaround query (`netsmith_router::walk`): where a segment of a new track is free, the
//! way round copper when it is not, and why there is none. Boards are the LED example with
//! copper of other nets added in a free place of it. Nothing here is timed: the work is counted
//! in the states the search took (`Walked::tried`).

use netsmith_pcb::stage::Routed;
use netsmith_geom::{DrcExtras, DrcRule, drc_check};
use netsmith_pcb::{LayerId, Pt, Track, Via};
use netsmith_router::walk::{Blocked, Ground, MOST_TRIED, Walk, Walked, grounds_built};

use crate::seeded::Seeded;
use crate::common;

const WIDTH: f64 = 0.2;

/// The LED board on an outline with room to spare, so that a part of it is empty.
fn led() -> Routed {
    let mut board = common::example_board("led", &common::fixtures()).seeded();
    board.placed.designed.outline.max = Pt::new(board.placed.designed.outline.max.x + 20.0, board.placed.designed.outline.max.y + 14.0);
    board
}

/// The first spot on a half millimetre lattice of the board where a track 6 mm wide fits on
/// both layers: a place with no copper within 3 mm.
fn empty_place(board: &Routed) -> Pt {
    let ground = Ground::of(board).unwrap();
    let walker = ground.walker();
    let o = board.placed.designed.outline;
    let mut y = o.min.y;
    while y <= o.max.y {
        let mut x = o.min.x;
        while x <= o.max.x {
            let c = Pt::new(x, y);
            let free = [LayerId::Top, LayerId::Bottom]
                .iter()
                .all(|&l| walker.free("TEST", l, 6.0, c, c) == Some(true));
            if free {
                return c;
            }
            x += 0.5;
        }
        y += 0.5;
    }
    panic!("the board has no empty place: {:?}", board.placed.designed.outline);
}

fn at(c: Pt, x: f64, y: f64) -> Pt {
    Pt::new(c.x + x, c.y + y)
}

/// A bar of another net across the way, in the empty place.
fn with_bar(c: Pt, net: &str) -> Routed {
    let mut board = led();
    board.tracks.push(Track::straight(
        net,
        LayerId::Top,
        at(c, 0.0, -1.5),
        at(c, 0.0, 1.5),
        0.4,
    ));
    board
}

fn walk(net: &str, layer: LayerId, from: Pt, to: Pt, heading: Option<Pt>) -> Walk<'_> {
    Walk {
        net,
        layer,
        width: WIDTH,
        from,
        to,
        heading,
    }
}

fn path(board: &Routed, w: &Walk<'_>) -> Result<Walked, Blocked> {
    Ground::of(board).unwrap().walker().path(w)
}

fn turn(u: Pt, v: Pt) -> f64 {
    let dot = u.x * v.x + u.y * v.y;
    (dot / (u.x.hypot(u.y) * v.x.hypot(v.y)))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// Whether every segment of the path is free, every bend is 45 degrees at most, and so is the
/// first turn from the heading.
fn assert_sound(board: &Routed, w: &Walk<'_>, walked: &Walked) {
    let ground = Ground::of(board).unwrap();
    let walker = ground.walker();
    let p = &walked.points;
    assert_eq!(p.first(), Some(&w.from));
    assert_eq!(p.last(), Some(&w.to));
    let dir = |a: Pt, b: Pt| Pt::new(b.x - a.x, b.y - a.y);
    for pair in p.windows(2) {
        assert_eq!(
            walker.free(w.net, w.layer, w.width, pair[0], pair[1]),
            Some(true),
            "{pair:?} is not free"
        );
    }
    for three in p.windows(3) {
        let t = turn(dir(three[0], three[1]), dir(three[1], three[2]));
        assert!(t <= 45.001, "a bend of {t} degrees at {:?}", three[1]);
    }
    if let (Some(h), true) = (w.heading, p.len() >= 2) {
        let t = turn(h, dir(p[0], p[1]));
        assert!(
            t <= 45.001,
            "the first segment turns {t} degrees from the heading"
        );
    }
}

#[test]
fn a_free_segment_is_the_path_and_takes_no_search() {
    let board = led();
    let c = empty_place(&board);
    let w = walk(
        "TEST",
        LayerId::Top,
        at(c, -2.0, 0.3),
        at(c, 2.0, -0.7),
        None,
    );
    let walked = path(&board, &w).unwrap();
    assert_eq!(walked.points, vec![w.from, w.to]);
    assert_eq!(walked.tried, 0);
}

#[test]
fn a_track_goes_round_copper_of_another_net_with_bends_of_45_degrees_at_most() {
    let c = empty_place(&led());
    let board = with_bar(c, "GND");
    let w = walk(
        "TEST",
        LayerId::Top,
        at(c, -2.0, 0.0),
        at(c, 2.0, 0.0),
        None,
    );
    let ground = Ground::of(&board).unwrap();
    assert_eq!(
        ground
            .walker()
            .free(w.net, w.layer, w.width, w.from, w.to),
        Some(false),
        "the bar is in the way"
    );
    let walked = path(&board, &w).unwrap();
    assert!(
        walked.tried > 0 && walked.tried < MOST_TRIED,
        "{}",
        walked.tried
    );
    assert!(walked.points.len() >= 3);
    assert_sound(&board, &w, &walked);
    // A way round a bar, not a wander: a few corners, and not twice the straight run.
    let length: f64 = walked.points.windows(2).map(|p| p[0].distance(p[1])).sum();
    assert!(walked.points.len() <= 6, "{:?}", walked.points);
    assert!(length < 2.0 * w.from.distance(w.to), "{length}");
}

#[test]
fn a_wider_track_needs_a_longer_way_round() {
    let c = empty_place(&led());
    let board = with_bar(c, "GND");
    let narrow = walk(
        "TEST",
        LayerId::Top,
        at(c, -2.0, 0.0),
        at(c, 2.0, 0.0),
        None,
    );
    let wide = Walk {
        width: 0.8,
        ..narrow
    };
    let length = |w: &Walk<'_>| -> f64 {
        path(&board, w)
            .unwrap()
            .points
            .windows(2)
            .map(|p| p[0].distance(p[1]))
            .sum()
    };
    assert!(length(&wide) > length(&narrow));
}

#[test]
fn copper_of_the_walked_net_and_of_the_other_layer_is_no_obstacle() {
    let c = empty_place(&led());
    let board = with_bar(c, "GND");
    let level = |net, layer| walk(net, layer, at(c, -2.0, 0.0), at(c, 2.0, 0.0), None);
    for w in [
        level("GND", LayerId::Top),
        level("TEST", LayerId::Bottom),
    ] {
        let walked = path(&board, &w).unwrap();
        assert_eq!(walked.points, vec![w.from, w.to]);
        assert_eq!(walked.tried, 0);
    }
}

#[test]
fn an_end_on_copper_is_refused_with_no_search_and_names_the_copper() {
    let c = empty_place(&led());
    let board = with_bar(c, "GND");
    let w = walk(
        "TEST",
        LayerId::Top,
        at(c, -2.0, 0.0),
        at(c, 0.1, 0.0),
        None,
    );
    let gnd_track = Some("a track of net GND".to_string());
    let end = path(&board, &w).unwrap_err();
    assert_eq!(end, Blocked::End { by: gnd_track.clone() });
    assert!(end.to_string().contains("too near a track of net GND"), "{end}");
    let w = walk(
        "TEST",
        LayerId::Top,
        at(c, 0.1, 0.0),
        at(c, 2.0, 0.0),
        None,
    );
    assert_eq!(path(&board, &w), Err(Blocked::Start { by: gnd_track }));
}

#[test]
fn an_end_on_a_pad_or_at_the_board_edge_names_it() {
    let board = led();
    let art = board.artwork().unwrap();
    // A pad of a net, on the front: the end on it is too near that pad.
    let pad = art
        .pads
        .iter()
        .find(|p| p.net.is_some() && p.layers.iter().any(|l| l == "F.Cu"))
        .expect("the LED board has a pad of a net on the front");
    let c = empty_place(&board);
    let to = Pt::new(pad.at.x, pad.at.y);
    let w = walk("TEST", LayerId::Top, c, to, None);
    let want = format!(
        "pad {} of {} (net {})",
        pad.number,
        pad.part,
        pad.net.as_deref().unwrap()
    );
    assert_eq!(path(&board, &w), Err(Blocked::End { by: Some(want) }));
    // Just inside the board edge, in the empty part of the outline.
    let o = board.placed.designed.outline;
    let edge = Pt::new(o.max.x - 0.05, o.max.y - 2.0);
    let w = walk("TEST", LayerId::Top, c, edge, None);
    let blocked = path(&board, &w).unwrap_err();
    assert_eq!(blocked.by(), Some("the board edge"), "{blocked:?}");
    assert!(blocked.to_string().contains("too near the board edge"), "{blocked}");
}

#[test]
fn a_pocket_closed_by_copper_has_no_way_out_and_says_so_after_a_bounded_search() {
    let c = empty_place(&led());
    let mut board = led();
    // A box 3 mm wide of another net's track, with the start inside.
    let corners = [(-1.5, -1.5), (1.5, -1.5), (1.5, 1.5), (-1.5, 1.5), (-1.5, -1.5)];
    for pair in corners.windows(2) {
        board.tracks.push(Track::straight(
            "GND",
            LayerId::Top,
            at(c, pair[0].0, pair[0].1),
            at(c, pair[1].0, pair[1].1),
            0.4,
        ));
    }
    let w = walk("TEST", LayerId::Top, c, at(c, 2.9, 0.0), None);
    match path(&board, &w) {
        Err(Blocked::WalledIn { tried, by }) => {
            assert!(tried > 0 && tried < MOST_TRIED, "{tried}");
            // The obstacle named is the one the straight way runs into: the wall of the box.
            assert_eq!(by.as_deref(), Some("a track of net GND"));
        }
        other => panic!("{other:?}"),
    }
    // The reason is a sentence for the person drawing, with the obstacle in it.
    let reason = Blocked::WalledIn {
        tried: 1,
        by: Some("pad 1 of R1 (net GND)".into()),
    }
    .to_string();
    assert!(reason.contains("no way round"), "{reason}");
    assert!(reason.contains("runs into pad 1 of R1 (net GND)"), "{reason}");
}

#[test]
fn the_first_segment_turns_from_the_heading_by_45_degrees_at_most() {
    let board = led();
    let c = empty_place(&board);
    // The segment arriving at `from` runs north (y grows downward): a straight run east
    // would be a right angle, so the track bends first.
    let heading = Some(Pt::new(0.0, -1.0));
    let w = walk("TEST", LayerId::Top, c, at(c, 2.0, 0.5), heading);
    let walked = path(&board, &w).unwrap();
    assert!(walked.points.len() >= 3);
    assert_sound(&board, &w, &walked);
}

/// How long the query takes on a routed board of a hundred parts: printed, never judged (`--ignored
/// --nocapture`).
#[test]
#[ignore = "a measurement, not a check"]
fn measured() {
    use std::time::Instant;
    let mut board = common::tight_board(0, (50.0, 42.0)).seeded();
    netsmith_router::route(&mut board);
    let net = board.placed.designed.nets[0].name.clone();
    let started = Instant::now();
    let ground = Ground::of(&board).unwrap();
    let walker = ground.walker();
    println!("ground and room built in {:?}", started.elapsed());
    let o = board.placed.designed.outline;
    let (mut found, mut blocked, mut tried) = (0, 0, 0);
    let started = Instant::now();
    for k in 0..40 {
        let f = |n: f64| 3.0 + (n * 7.31) % 1.0;
        let from = Pt::new(o.min.x + f(k as f64) * 10.0, o.min.y + f(k as f64 + 0.5) * 8.0);
        let to = Pt::new(from.x + 3.0 + (k % 5) as f64, from.y + 2.0 - (k % 3) as f64);
        let w = Walk {
            net: &net,
            layer: LayerId::Top,
            width: WIDTH,
            from,
            to,
            heading: None,
        };
        match walker.path(&w) {
            Ok(walked) => {
                found += 1;
                tried += walked.tried;
            }
            Err(blocked_by) => {
                blocked += 1;
                tried += blocked_by.tried();
            }
        }
    }
    println!(
        "40 walks in {:?}: {found} found, {blocked} blocked, {tried} states",
        started.elapsed()
    );
}

/// The check on `board`, less the errors of copper not yet drawn (what `routes::edit_all` leaves
/// out too).
fn errors(board: &Routed) -> Vec<String> {
    let extras = DrcExtras {
        margin: 0.0,
        mask_web: Some(board.placed.designed.rules.mask_bridge),
        via_in_pad: Some(board.placed.designed.process.via_in_pad),
        excused_courtyards: board.placed().excused_courtyards(),
        hole_to_track: Some(board.placed.designed.rules.hole_clearance),
        plated_hole_clearance: Some(board.placed.designed.rules.plated_hole_clearance),
        pad_to_pad: Some(board.placed.designed.rules.pad_to_pad),
        pad_hole_to_hole: Some(board.placed.designed.rules.hole_to_hole),
        mask_to_track: Some(board.placed.designed.rules.mask_to_track),
        plated_slot: Some(board.placed.designed.rules.plated_slot),
        npth_slot: Some(board.placed.designed.rules.npth_slot),
        npth_drill: Some(board.placed.designed.rules.npth_drill),
        pad_ring: Some(board.placed.designed.rules.min_annular_ring),
        text_to_mask: Some(board.placed.designed.rules.silk_to_pad),
        least_widths: board.designed().least_widths(),
        inner_least_widths: board.designed().inner_least_widths(),
        target_widths: board.designed().target_track_widths(),
        neck_reach: netsmith_router::route::NECK_REACH,
        via_counts: board.designed().via_counts(),
        via_group_gap: board.placed.designed.rules.group_gap(),
        rule_area_reach: None,
        via_hole_pad_reach: None,
        via_ring_pad_reach: None,
        track_angle: true,
        round_track_angle: None,
        marks: None,
        stackup: None,
        vias: None,
        branches: Vec::new(),
        pin_currents: Vec::new(),
        sizing: None,
        net_currents: Vec::new(),
        waivers: Vec::new(),
        strict_guidelines: false,
        mask_web_summary: false,
        open: Vec::new(),
    };
    drc_check(&board.kicad_pcb(), Some(&board.designed().kicad_pro()), &extras)
        .unwrap()
        .errors()
        .filter(|f| {
            !matches!(
                f.rule,
                DrcRule::UnconnectedItems | DrcRule::TrackDangling | DrcRule::ViaDangling
            )
        })
        .map(ToString::to_string)
        .collect()
}

#[test]
fn the_design_rules_check_finds_nothing_in_a_walked_track() {
    let c = empty_place(&led());
    let mut board = with_bar(c, "GND");
    let before = errors(&board);
    let w = walk(
        "VCC",
        LayerId::Top,
        at(c, -2.0, 0.0),
        at(c, 2.0, 0.0),
        None,
    );
    let walked = path(&board, &w).unwrap();
    for pair in walked.points.windows(2) {
        board.tracks.push(Track::straight(
            "VCC",
            LayerId::Top,
            pair[0],
            pair[1],
            WIDTH,
        ));
    }
    assert_eq!(errors(&board), before);
    // The same track straight through the bar is an error: the check does see the bar.
    let mut through = with_bar(c, "GND");
    through
        .tracks
        .push(Track::straight("VCC", LayerId::Top, w.from, w.to, WIDTH));
    assert_ne!(errors(&through), before);
}

/// The router's copper is not an obstacle, but it is said to be crossed (the second slice of
/// #726): the same bar is gone round as copper of the board and walked straight through, and
/// named as crossed, as copper of the router.
#[test]
fn the_routers_copper_is_no_obstacle_and_is_named_when_the_track_crosses_it() {
    let c = empty_place(&led());
    let bar = Track::straight(
        "GND",
        LayerId::Top,
        at(c, 0.0, -1.5),
        at(c, 0.0, 1.5),
        0.4,
    );
    let w = walk(
        "TEST",
        LayerId::Top,
        at(c, -2.0, 0.0),
        at(c, 2.0, 0.0),
        None,
    );
    let corners = [w.from, w.to];
    // As copper of the board (the routes file's): the way bends round it, so it is not crossed.
    let fixed = with_bar(c, "GND");
    let round = path(&fixed, &w).unwrap();
    assert!(round.points.len() > 2, "{:?}", round.points);
    let ground = Ground::of(&fixed).unwrap();
    let tracks = [bar];
    let none = ground.crossed("TEST", w.layer, WIDTH, &round.points, &tracks, &[]);
    assert!(none.tracks.is_empty(), "{none:?}");
    // As copper of the router (not on the board): the straight segment is free, with no search,
    // and crosses it.
    let board = led();
    let straight = path(&board, &w).unwrap();
    assert_eq!(straight.points, corners.to_vec());
    assert_eq!(straight.tried, 0);
    let ground = Ground::of(&board).unwrap();
    let got = ground.crossed("TEST", w.layer, WIDTH, &corners, &tracks, &[]);
    assert_eq!(got.tracks, vec![0]);
    assert!(got.vias.is_empty());
}

#[test]
fn only_the_routers_copper_the_track_is_in_the_way_of_is_crossed() {
    let c = empty_place(&led());
    let board = led();
    let ground = Ground::of(&board).unwrap();
    let on = |net: &str, layer: LayerId, x: f64| {
        Track::straight(net, layer, at(c, x, -1.5), at(c, x, 1.5), 0.4)
    };
    let tracks = [
        on("GND", LayerId::Top, 0.0),  // 0: across the track
        on("GND", LayerId::Bottom, 0.0),   // 1: the other layer
        on("TEST", LayerId::Top, 0.0), // 2: the track's own net
        on("GND", LayerId::Top, 1.5),  // 3: a bar the track stops short of
        on("GND", LayerId::Top, 1.0),  // 4: too near the track's end
    ];
    let via = |net: &str, x: f64| Via {
        net: net.into(),
        at: at(c, x, 0.1),
        diameter: 0.45,
        drill: 0.2,
        span: None,
    };
    let vias = [via("GND", -0.5), via("TEST", -0.6), via("GND", 2.0)];
    let corners = [at(c, -2.0, 0.0), at(c, 0.85, 0.0)];
    let got = ground.crossed("TEST", LayerId::Top, WIDTH, &corners, &tracks, &vias);
    assert_eq!(got.tracks, vec![0, 4], "{got:?}");
    // Through vias are copper on both layers.
    assert_eq!(got.vias, vec![0], "{got:?}");
    let back = ground.crossed("TEST", LayerId::Bottom, WIDTH, &corners, &tracks, &vias);
    assert_eq!(back.tracks, vec![1], "{back:?}");
    assert_eq!(back.vias, vec![0], "{back:?}");
    // A track of one corner is a disc, and no corner is no copper.
    let dot = ground.crossed("TEST", LayerId::Top, WIDTH, &[at(c, 0.0, 0.0)], &tracks, &vias);
    assert_eq!(dot.tracks, vec![0]);
    let nothing = ground.crossed("TEST", LayerId::Top, WIDTH, &[], &tracks, &vias);
    assert_eq!(nothing, Default::default());
}

#[test]
fn each_ground_built_is_counted_on_its_thread() {
    let board = led();
    let c = empty_place(&board);
    let before = grounds_built();
    let ground = Ground::of(&board).unwrap();
    let _again = Ground::of(&board).unwrap();
    assert_eq!(grounds_built(), before + 2);
    // Asking a ground builds none.
    let _ = ground
        .walker()
        .free("TEST", LayerId::Top, WIDTH, c, at(c, 1.0, 0.0));
    let _ = ground.walker().path(&walk(
        "TEST",
        LayerId::Top,
        c,
        at(c, 1.0, 1.0),
        None,
    ));
    assert_eq!(grounds_built(), before + 2);
}
