//! The stitching clusters of `board nets`' quality section (issue #1738): stitching vias of a
//! poured net that bunch together, counted by `net_quality::StitchingClusters`.

use netsmith_fabricate::net_quality::{
    Quality, STITCHING_MIN_VIAS, STITCHING_RADIUS, StitchingClusters,
};
use netsmith_pcb::{BoardPour, LayerId, Pt, Rect, Track, Via};

use crate::router_quality::placer_common;

/// The four-layer example's board with no parts and no copper, 20 by 12 mm, its ground poured
/// on both outer layers and stitched every `pitch` mm.
fn poured(pitch: f64) -> netsmith_pcb::stage::Routed {
    let mut board = placer_common::example_board("four_layer", &placer_common::fixtures());
    board.placed.retain_parts(|_| false);
    board.tracks.clear();
    board.vias.clear();
    board.placed.designed.outline = Rect::new(Pt::new(0.0, 0.0), Pt::new(20.0, 12.0));
    board.placed.designed.pours = [LayerId::Top, LayerId::Bottom]
        .into_iter()
        .map(|layer| BoardPour {
            layer,
            net: "GND".into(),
            stitch_pitch: Some(pitch),
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        })
        .collect();
    board
}

fn via(board: &netsmith_pcb::stage::Routed, x: f64, y: f64) -> Via {
    Via {
        net: "GND".into(),
        at: Pt::new(x, y),
        diameter: board.placed.designed.rules.via_diameter,
        drill: board.placed.designed.rules.via_drill,
        span: None,
    }
}

fn clusters(board: &netsmith_pcb::stage::Routed) -> StitchingClusters {
    StitchingClusters::of_board(board, STITCHING_RADIUS, STITCHING_MIN_VIAS)
}

#[test]
fn a_tight_bunch_of_stitching_vias_is_one_cluster_with_its_vias() {
    let mut board = poured(4.0);
    // Five ground vias 0.6 mm apart round (10, 6): one cluster of five.
    for (dx, dy) in [(0.0, 0.0), (0.6, 0.0), (-0.6, 0.0), (0.0, 0.6), (0.0, -0.6)] {
        board.vias.push(via(&board, 10.0 + dx, 6.0 + dy));
    }
    // A via beside them that a ground track ends on is no stitching via, and a pair far off
    // is too few for a cluster.
    board.vias.push(via(&board, 11.2, 6.0));
    board.tracks.push(Track::straight(
        "GND",
        LayerId::Top,
        Pt::new(11.2, 6.0),
        Pt::new(14.0, 6.0),
        0.25,
    ));
    board.vias.push(via(&board, 3.0, 3.0));
    board.vias.push(via(&board, 3.8, 3.0));
    let c = clusters(&board);
    assert_eq!((c.clusters, c.vias), (1, 5), "{c:?}");
    let g = &c.groups[0];
    assert_eq!((g.net.as_str(), g.vias), ("GND", 5));
    assert!((g.at[0] - 10.0).abs() < 1e-9 && (g.at[1] - 6.0).abs() < 1e-9, "{g:?}");
    // The quality section holds it, says it, and the gate counts it over a limit of 0.
    let q = Quality::of_board(&board).with_stitching(&board, STITCHING_RADIUS, STITCHING_MIN_VIAS);
    assert!(
        q.text().contains("stitching clusters: 1 cluster(s)"),
        "{}",
        q.text()
    );
    let json = serde_json::to_value(&q).unwrap();
    assert_eq!(json["stitching_clusters"]["clusters"], 1, "{json}");
    assert_eq!(json["stitching_clusters"]["vias"], 5, "{json}");
    assert_eq!(q.stitching_over(0).map(|o| o.count), Some(1));
    assert_eq!(q.stitching_over(1), None);
    // With a least size of six there is none, and with a radius of half a millimetre neither.
    assert_eq!(StitchingClusters::of_board(&board, 1.3, 6).clusters, 0);
    assert_eq!(StitchingClusters::of_board(&board, 0.5, 4).clusters, 0);
}

#[test]
fn stitching_on_an_even_grid_at_its_pitch_is_no_cluster() {
    let mut board = poured(2.0);
    let laid = netsmith_router::stitching_vias(&board);
    assert!(laid.len() > 10, "the pour is stitched: {}", laid.len());
    board.vias.extend(laid);
    let c = clusters(&board);
    assert_eq!((c.clusters, c.vias), (0, 0), "{c:?}");
}
