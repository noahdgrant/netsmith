//! A net that states a wide `.min_track` (a rail that carries current, ADR 0036) is routed at
//! that width, and what the router calls routed passes netsmith's own design rules check
//! (ADR 0037). Before this, a track wider than a via was masked too narrowly round other
//! copper, and a wide stub out of a fine-pitch pad touched the pad beside it: 68 errors on a
//! 70-part board with rails of 0.6 and 0.9 mm, 16 on 49 parts, shorts included.
//!
//! The boards are the seeded ones of `synthetic.rs`, with widths given to some of their nets.

use crate::seeded::Seeded;
use crate::common;

use netsmith_pcb::stage::Routed;
use netsmith_geom::{DrcExtras, DrcRule, drc_check};

use netsmith_pcb::{BoardKeepout, Pt};
use netsmith_router::{RouteOptions, route_with};

use common::{hard_boards, synthetic_board};

/// The errors netsmith's check finds on `board`, as `fab` runs it.
fn errors(board: &Routed) -> Vec<String> {
    let report = drc_check(
        &board.kicad_pcb(),
        Some(&board.designed().kicad_pro()),
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    report.errors().map(|f| f.to_string()).collect()
}

/// Give four signal nets each 0.6 mm, 0.9 mm and 0.36 mm, a handful of high-current rails.
/// The least length of copper, in mm, a board's rails of each width are drawn at it.
const WIDE_MM: f64 = 5.0;

fn with_rails(mut board: Routed) -> Routed {
    let signal: Vec<String> = board
        .placed.designed.nets
        .iter()
        .filter(|n| n.name.starts_with('S'))
        .map(|n| n.name.clone())
        .collect();
    for (k, width) in [0.6, 0.9, 0.36].into_iter().enumerate() {
        for name in signal.iter().skip(k * 3).step_by(9).take(4) {
            board.placed.designed.intent_mut().net_widths.push((name.clone(), width));
        }
    }
    board
}

#[test]
fn boards_with_rails_of_0_6_and_0_9_mm_route_completely_and_pass_the_check() {
    // (seed, small parts, regulators, pads per side of the package, nets of the package,
    // other nets): 49 parts, 73 parts and 70 parts with a package of 80 pads.
    for (seed, shape) in [
        (4, (40, 8, 8, 20, 20)),
        (2, (60, 12, 12, 40, 30)),
        (1, (52, 17, 20, 72, 36)),
        (7, (52, 17, 20, 72, 36)),
    ] {
        let (chips, regs, per_side, ic, parts) = shape;
        let mut board = with_rails(synthetic_board(seed, chips, regs, per_side, ic, parts).seeded());
        let routing = route_with(&mut board, RouteOptions::default());
        let name = format!("seed {seed}, {} parts", board.placed.designed.parts.len());
        assert!(routing.left.is_empty(), "{name}: {:?}", routing.left.lines);
        assert_eq!(errors(&board), Vec::<String>::new(), "{name}");
        // The rails really were drawn wide, not all necked down: the length of their copper at
        // each width (a count of tracks would follow how many pieces the clean-up of issue
        // #1486 joins into one).
        let wide = |w: f64| -> f64 {
            board
                .tracks
                .iter()
                .filter(|t| t.width >= w - 1e-9)
                .map(|t| t.length())
                .sum()
        };
        eprintln!("{name}: {:.1} / {:.1} mm", wide(0.6), wide(0.9));
        assert!(
            wide(0.6) > WIDE_MM && wide(0.9) > WIDE_MM,
            "{name}: {:.1} / {:.1} mm",
            wide(0.6),
            wide(0.9)
        );
    }
}

#[test]
fn a_wide_rail_on_the_planes_nets_passes_the_check_too() {
    let mut board = synthetic_board(1, 40, 8, 8, 20, 20).seeded();
    board.placed.designed.intent_mut().net_widths.push(("3V3".into(), 0.63));
    board.placed.designed.intent_mut().net_widths.push(("GND".into(), 0.86));
    let routing = route_with(&mut board, RouteOptions::default());
    assert!(routing.left.is_empty(), "{:?}", routing.left.lines);
    assert_eq!(errors(&board), Vec::<String>::new());
}

#[test]
fn a_board_that_cannot_be_routed_says_so_and_what_it_drew_passes_the_check() {
    // Eight parts, and a wall of keepout between the left and the right half that no track
    // may cross on either face: the nets that join the halves cannot be routed.
    let mut board = hard_boards(1).remove(0).seeded();
    board.placed.designed.keepouts.push(BoardKeepout {
        name: "wall".into(),
        part: None,
        at: Some(Pt::new(8.2, 0.0)),
        size: (0.6, 20.0),
        layers: vec![netsmith_pcb::LayerId::Top, netsmith_pcb::LayerId::Bottom],
        tracks: true,
        vias: true,
        copper: false,
        parts: false,
        max_height: None,
        on_carrier_face: false,
        polygon: None,
    });
    for net in board
        .placed.designed.nets
        .iter()
        .map(|n| n.name.clone())
        .collect::<Vec<_>>()
    {
        board.placed.designed.intent_mut().net_widths.push((net, 0.6));
    }
    let routing = route_with(&mut board, RouteOptions::default());
    assert!(!routing.left.is_empty(), "the wall cannot be crossed");
    assert!(
        routing.left.lines.iter().all(|l| !l.net.is_empty()),
        "each line left is named"
    );
    let found = errors(&board);
    assert!(
        found
            .iter()
            .all(|e| !e.contains("[clearance]") && !e.contains("[shorting_items]")),
        "{found:?}"
    );
}

/// The same rails, sized by their current: the width is the least their current needs.
fn with_currents(mut board: Routed) -> Routed {
    board = with_rails(board);
    board.placed.designed.intent_mut().net_currents = board
        .designed().intent().net_widths
        .iter()
        .map(|(net, width)| netsmith_core::NetCurrent {
            net: net.clone(),
            current: 1.0,
            least_width: *width,
            inner_least_width: None,
            vias: 1,
            source: String::new(),
            ..Default::default()
        })
        .collect();
    board
}

#[test]
fn a_rail_sized_by_its_current_is_necked_down_only_near_its_own_pads() {
    for (seed, shape) in [(4, (40, 8, 8, 20, 20)), (5, (52, 17, 20, 72, 36))] {
        let (chips, regs, per_side, ic, parts) = shape;
        let mut board = with_currents(synthetic_board(seed, chips, regs, per_side, ic, parts).seeded());
        let routing = route_with(&mut board, RouteOptions::default());
        let name = format!("seed {seed}, {} parts", board.placed.designed.parts.len());
        assert!(routing.left.is_empty(), "{name}: {:?}", routing.left.lines);
        let reach = netsmith_router::route::NECK_REACH;
        for t in &board.tracks {
            let least = board.designed().least_width(&t.net);
            if t.width >= least - 1e-9 {
                continue;
            }
            // Near the pads of a part on the net: the box round their centres, grown by the
            // reach.
            let boxes: Vec<netsmith_pcb::Rect> = board
                .placed.designed.nets
                .iter()
                .filter(|n| n.name == t.net)
                .flat_map(|n| n.pads.iter())
                .filter_map(|p| board.placed().neck_box(&p.refdes))
                .map(|b| b.expanded(reach + 1e-6))
                .collect();
            let near = |p: Pt| {
                boxes
                    .iter()
                    .any(|b| b.contains(&netsmith_pcb::Rect::new(p, p)))
            };
            assert!(
                near(t.from) && near(t.to),
                "{name}: {} is {} mm wide, under its {least} mm, away from its pads: {t:?}",
                t.net,
                t.width
            );
        }
        // The design rules check, told the least widths, agrees.
        let extras = DrcExtras {
            least_widths: board.designed().least_widths(),
            inner_least_widths: board.designed().inner_least_widths(),
            neck_reach: reach,
            ..DrcExtras::default()
        };
        let report = drc_check(
            &board.kicad_pcb(),
            Some(&board.designed().kicad_pro()),
            &extras,
        )
        .unwrap();
        assert_eq!(report.count(DrcRule::TrackCurrent), 0, "{name}\n{report}");
    }
}

#[test]
fn a_rail_whose_current_one_via_does_not_carry_changes_layer_through_vias_side_by_side() {
    let mut board = with_currents(synthetic_board(4, 40, 8, 8, 20, 20).seeded());
    for c in &mut board.placed.designed.intent_mut().net_currents {
        c.vias = 3;
    }
    let routing = route_with(&mut board, RouteOptions::default());
    assert!(routing.left.is_empty(), "{:?}", routing.left.lines);
    let rails: Vec<String> = board.designed().intent().net_currents.iter().map(|c| c.net.clone()).collect();
    let on_rails = board.vias.iter().filter(|v| rails.contains(&v.net)).count();
    assert!(on_rails >= 3, "the rails change layer: {on_rails} vias");
    assert_eq!(
        netsmith_router::parallel::short_clusters(&board),
        Vec::new(),
        "every via of a rail stands with two more"
    );
    let extras = DrcExtras {
        via_counts: board.designed().via_counts(),
        ..DrcExtras::default()
    };
    let report = drc_check(
        &board.kicad_pcb(),
        Some(&board.designed().kicad_pro()),
        &extras,
    )
    .unwrap();
    assert_eq!(report.count(DrcRule::ViaCurrent), 0, "{report}");
    assert_eq!(errors(&board), Vec::<String>::new());
    // And the check counts: with four needed, the clusters of three are short.
    let more = DrcExtras {
        via_counts: board
            .designed().via_counts()
            .into_iter()
            .map(|(n, _)| (n, 4))
            .collect(),
        ..DrcExtras::default()
    };
    let report = drc_check(
        &board.kicad_pcb(),
        Some(&board.designed().kicad_pro()),
        &more,
    )
    .unwrap();
    assert!(report.count(DrcRule::ViaCurrent) >= 1, "{report}");
}

#[test]
fn a_rail_whose_current_one_via_does_not_carry_takes_no_via_in_a_pad() {
    // The others of a cluster never stand in a pad, so a via in a pad of such a rail would stand
    // alone: on seeds 3 and 6 the paths that began in a passive's pad left clusters of one.
    for seed in [3, 6] {
        let mut board = with_currents(synthetic_board(seed, 40, 8, 8, 20, 20).seeded());
        for c in &mut board.placed.designed.intent_mut().net_currents {
            c.vias = 3;
        }
        let routing = route_with(&mut board, RouteOptions::default());
        assert!(routing.left.is_empty(), "seed {seed}: {:?}", routing.left.lines);
        assert_eq!(
            netsmith_router::parallel::short_clusters(&board),
            Vec::new(),
            "seed {seed}: every via of a rail stands with two more"
        );
    }
}
