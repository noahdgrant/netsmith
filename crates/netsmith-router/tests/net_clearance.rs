//! A net whose rail states a `.min_clearance` (issue #758) keeps that space from copper of every
//! other net: the router keeps it, the `.kicad_pro` has a net class that states it, and
//! netsmith's own design rules check, which reads the class, finds the routed board clean.
//!
//! The board is a seeded one of `synthetic.rs`, with a clearance given to some of its nets.

use crate::seeded::Seeded;
use crate::common;

use netsmith_pcb::stage::Routed;
use netsmith_geom::{DrcRules, drc_check};
use netsmith_router::{RouteOptions, route_with};

use common::synthetic_board;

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

/// The least distance between copper of `net`'s tracks and the tracks of other nets on the
/// same layer, in mm.
fn least_gap(board: &Routed, net: &str) -> f64 {
    let mut least = f64::INFINITY;
    for a in board.tracks.iter().filter(|t| t.net == net) {
        for b in board
            .tracks
            .iter()
            .filter(|t| t.net != net && t.layer == a.layer)
        {
            let centres = [
                a.distance_to(b.from),
                a.distance_to(b.to),
                b.distance_to(a.from),
                b.distance_to(a.to),
            ]
            .into_iter()
            .fold(f64::INFINITY, f64::min);
            least = least.min(centres - a.width / 2.0 - b.width / 2.0);
        }
    }
    least
}

#[test]
fn nets_kept_further_route_completely_keep_their_clearance_and_pass_the_check() {
    // The witness: routed as if no net were kept further, the board breaks the space of the
    // 0.4 mm somewhere. Four signal nets off the fine-pitch package (whose pads are nearer
    // each other than the clearance) are kept further: the four whose tracks the router packed
    // nearest to another net's when nothing kept them off. A seed whose board the router packs
    // loosely, as a change to the placer can make it, has no witness: the next seed is tried.
    let (mut board, kept) = [3, 1, 2, 4, 5, 6]
        .into_iter()
        .find_map(|seed| {
            let board = synthetic_board(seed, 40, 8, 8, 20, 20).seeded();
            let mut blind = board.clone();
            route_with(&mut blind, RouteOptions::default());
            let off_package = |n: &&netsmith_pcb::BoardNet| {
                n.name.starts_with('S') && !n.pads.iter().any(|p| p.refdes.starts_with('U'))
            };
            let mut gaps: Vec<(f64, String)> = board
                .placed.designed.nets
                .iter()
                .filter(off_package)
                .map(|n| (least_gap(&blind, &n.name), n.name.clone()))
                .filter(|(gap, _)| gap.is_finite())
                .collect();
            gaps.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            gaps.truncate(4);
            eprintln!("seed {seed}, routed blind, the least gaps of the nets kept: {gaps:?}");
            gaps.iter()
                .any(|(g, _)| *g < 0.4 - 1e-6)
                .then(|| (board, gaps.into_iter().map(|(_, n)| n).collect::<Vec<String>>()))
        })
        .expect("a seed whose blind routing breaks the space: the clearance changes something");
    for net in &kept {
        board.placed.designed.intent_mut().net_clearances.push((net.clone(), 0.4));
    }
    assert!(board.placed.designed.rules.clearance < 0.4);
    let pro = board.designed().kicad_pro();
    assert!(pro.contains(r#""name": "Clearance_0.4mm""#), "{pro}");
    let rules = DrcRules::from_project(&pro).unwrap();
    assert_eq!(rules.net_clearance(Some(&kept[0])), 0.4);
    let routing = route_with(&mut board, RouteOptions::default());
    assert!(routing.left.is_empty(), "{:?}", routing.left.lines);
    assert_eq!(errors(&board), Vec::<String>::new());
    for net in &kept {
        let gap = least_gap(&board, net);
        assert!(gap >= 0.4 - 1e-6, "{net}: {gap} mm from another net's track");
    }
}

