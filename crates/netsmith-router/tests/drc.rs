//! netsmith's own design rules check on the boards the placer and the router make (ADR 0037):
//! boards routed from many seeds must have no error, the check must see the same missing
//! connections as the ratsnest, a 70-part board must pass it (how long the check takes is
//! printed by `measured`, not asserted: no test passes or fails by the speed of the machine), and
//! where KiCad is installed its check must agree with ours on a sample of them.

use netsmith_pcb::stage::Routed;
use netsmith_testkit::TempDir;
use std::time::Instant;

use netsmith_fab::{KicadDrcComparison, compare_kicad_drc, parse_kicad_drc};
use netsmith_geom::{DrcRule, drc_check, DrcExtras, DrcReport};
use netsmith_fab::{KicadCli, KicadCliExe};
use netsmith_router::{RouteOptions, route, route_with};

use crate::seeded::Seeded;
use crate::common;

use common::{hard_boards, synthetic_board};

/// The check as `fab` runs it on the files it writes for `board`.
fn ours(board: &Routed) -> DrcReport {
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
        .unwrap_or_else(|e| panic!("{}: {e}", board.placed.designed.name))
}

/// KiCad's check of the same files compared with ours, or `None` if KiCad is not here.
fn against_kicad(name: &str, board: &Routed, mine: &DrcReport) -> Option<KicadDrcComparison> {
    let cli = KicadCliExe::locate_runnable()?;
    let dir = TempDir::new(&format!("pcb-drc-{name}"));
    let path = dir.join(format!("{name}.kicad_pcb"));
    std::fs::write(&path, board.kicad_pcb()).ok()?;
    std::fs::write(path.with_extension("kicad_pro"), board.designed().kicad_pro()).ok()?;
    let json = cli
        .drc_json(&path)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    Some(compare_kicad_drc(mine, &parse_kicad_drc(&json).unwrap(), 0.1))
}

#[test]
fn a_hundred_boards_from_a_hundred_seeds_route_to_no_error_and_the_count_of_missing_connections_is_the_ratsnests()
 {
    let boards = crate::seeded::all(hard_boards(100));
    let mut routed = 0;
    for (n, mut board) in boards.into_iter().enumerate() {
        let left = route(&mut board);
        // Before routing, the missing connections are the ratsnest's; after, those it left.
        let mine = ours(&board);
        assert_eq!(
            mine.count(DrcRule::UnconnectedItems),
            board.ratsnest().len(),
            "board {n}: {mine}"
        );
        if left.is_empty() {
            routed += 1;
            let errors: Vec<_> = mine.errors().map(ToString::to_string).collect();
            assert_eq!(errors, Vec::<String>::new(), "board {n}");
        }
    }
    assert!(routed >= 90, "only {routed} of 100 routed");
}

#[test]
fn unrouted_boards_have_exactly_the_ratsnests_missing_connections_and_nothing_else_wrong() {
    for mut board in crate::seeded::all(hard_boards(10)) {
        let mine = ours(&board);
        assert_eq!(
            mine.count(DrcRule::UnconnectedItems),
            board.ratsnest().len()
        );
        assert!(
            mine.errors().all(|f| f.rule == DrcRule::UnconnectedItems),
            "{mine}"
        );
        let _ = route(&mut board);
    }
}

#[test]
fn kicad_agrees_on_a_sample_of_routed_random_boards() {
    let boards = crate::seeded::all(hard_boards(100));
    let sample: Vec<(usize, Routed)> = boards
        .into_iter()
        .enumerate()
        .filter(|(n, _)| n % 7 == 0)
        .map(|(n, mut b)| {
            let _ = route(&mut b);
            (n, b)
        })
        .collect();
    let (mut agreed, mut failures) = (0, Vec::new());
    let results: Vec<_> = std::thread::scope(|s| {
        sample
            .iter()
            .map(|(n, b)| {
                s.spawn(move || {
                    let mine = ours(b);
                    against_kicad(&format!("rand{n}"), b, &mine).map(|c| (*n, mine, c))
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect()
    });
    for (n, mine, c) in results.into_iter().flatten() {
        agreed += c.agreed;
        if !c.agrees() {
            failures.push(format!("board {n}: {c}{mine}"));
        }
    }
    eprintln!(
        "random boards: {} compared with KiCad, {agreed} findings agree",
        sample.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn boards_from_the_synthetic_generator_route_clean_and_agree_with_kicad() {
    let mut failures = Vec::new();
    for seed in 1..=4u64 {
        let mut board = synthetic_board(seed, 10, 3, 8, 10, 4).seeded();
        let routing = route_with(&mut board, RouteOptions::default());
        assert!(
            routing.left.is_empty(),
            "seed {seed}: {:?}",
            routing.left.lines
        );
        let mine = ours(&board);
        let errors: Vec<_> = mine.errors().map(ToString::to_string).collect();
        assert_eq!(errors, Vec::<String>::new(), "seed {seed}");
        if let Some(c) = against_kicad(&format!("synth{seed}"), &board, &mine)
            && !c.agrees()
        {
            failures.push(format!("seed {seed}: {c}{mine}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The routed board of seventy parts (`synthetic_board(7, ...)`), and the files `fab` writes for it.
fn seventy_parts() -> (Routed, String, String) {
    let mut board = synthetic_board(7, 52, 17, 20, 72, 36).seeded();
    assert_eq!(board.placed.designed.parts.len(), 70);
    let routing = route_with(&mut board, RouteOptions::default());
    assert!(routing.left.is_empty());
    let (text, pro) = (board.kicad_pcb(), board.designed().kicad_pro());
    (board, text, pro)
}

#[test]
fn a_board_of_seventy_parts_passes_the_check() {
    let (_, text, pro) = seventy_parts();
    let report = drc_check(&text, Some(&pro), &DrcExtras::default()).unwrap();
    assert!(report.is_clean(), "{report}");
}

/// Prints how long the check of the board of seventy parts takes (a release build takes a
/// fraction of a second): `cargo test --release -p netsmith-router --test main drc::measured --
/// --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn measured() {
    let (board, text, pro) = seventy_parts();
    let started = Instant::now();
    let report = drc_check(&text, Some(&pro), &DrcExtras::default()).unwrap();
    eprintln!(
        "70 parts, {} tracks, {} vias: checked in {:?}, {} finding(s)",
        board.tracks.len(),
        board.vias.len(),
        started.elapsed(),
        report.findings.len()
    );
}

#[test]
fn routed_boards_get_teardrops_that_change_no_track_and_pass_the_check() {
    let mut drops = 0;
    for (n, board) in hard_boards(6).into_iter().map(Seeded::seeded).enumerate() {
        // With no arcs, which keep clear of the teardrops (`routed_boards_bend_by_arcs_...`).
        let (mut with, mut without) = (board.clone(), board);
        let square = RouteOptions {
            arcs: 0.0,
            ..RouteOptions::default()
        };
        route_with(&mut with, square);
        route_with(
            &mut without,
            RouteOptions {
                teardrops: false,
                ..square
            },
        );
        assert_eq!(with.tracks, without.tracks, "board {n}");
        assert_eq!(with.vias, without.vias, "board {n}");
        assert!(without.teardrops.is_empty());
        drops += with.teardrops.len();
        // Every teardrop is on a net of a track it widens, and in the board file as KiCad's mark.
        for d in &with.teardrops {
            assert!(
                with.tracks
                    .iter()
                    .any(|t| t.net == d.net && t.layer == d.layer),
                "board {n}: {d:?}"
            );
        }
        let text = with.kicad_pcb();
        assert_eq!(
            text.matches("$teardrop_padvia$").count(),
            with.teardrops.len()
        );
        // The same board gives the same teardrops.
        let mut again = without.clone();
        netsmith_router::teardrop::add(&mut again);
        assert_eq!(again.teardrops, with.teardrops, "board {n}");
        let mine = ours(&with);
        if with.ratsnest().is_empty() {
            let errors: Vec<_> = mine.errors().map(ToString::to_string).collect();
            assert_eq!(errors, Vec::<String>::new(), "board {n}");
        }
        if let Some(c) = against_kicad(&format!("teardrops-{n}"), &with, &mine) {
            assert!(
                c.only_netsmith.is_empty() && c.only_kicad.is_empty(),
                "board {n}: {:?} {:?}",
                c.only_netsmith,
                c.only_kicad
            );
        }
    }
    assert!(drops > 0, "no routed board got a teardrop");
}

#[test]
fn routed_boards_bend_by_arcs_that_the_check_passes_and_the_same_lines_route() {
    let mut arcs = 0;
    for (n, board) in hard_boards(6).into_iter().map(Seeded::seeded).enumerate() {
        let (mut round, mut square) = (board.clone(), board);
        let left = route(&mut round);
        let left_square = route_with(
            &mut square,
            RouteOptions {
                arcs: 0.0,
                ..RouteOptions::default()
            },
        )
        .left;
        // The arcs come after the search: the same lines route, with the same vias, and after
        // the teardrops, which they keep as they are.
        assert_eq!(left, left_square, "board {n}");
        assert_eq!(round.vias, square.vias, "board {n}");
        assert_eq!(round.teardrops, square.teardrops, "board {n}");
        let drawn = round.tracks.iter().filter(|t| t.mid.is_some()).count();
        assert_eq!(round.tracks.len(), square.tracks.len() + drawn, "board {n}");
        assert!(square.tracks.iter().all(|t| t.mid.is_none()));
        arcs += drawn;
        let length = |b: &Routed| b.tracks.iter().map(|t| t.length()).sum::<f64>();
        assert!(length(&round) <= length(&square) + 1e-9, "board {n}");
        let file = round.kicad_pcb();
        assert_eq!(file.matches("(arc").count(), drawn, "board {n}");
        let mine = ours(&round);
        assert_eq!(mine.count(DrcRule::TrackAngle), 0, "board {n}: {mine}");
        if left.is_empty() {
            let errors: Vec<_> = mine.errors().map(ToString::to_string).collect();
            assert_eq!(errors, Vec::<String>::new(), "board {n}");
        }
    }
    eprintln!("{arcs} arcs on six boards");
    assert!(arcs > 50, "{arcs} arcs on six boards");
}
