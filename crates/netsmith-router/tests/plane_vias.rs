//! Fewer vias to the planes (issue #834): two pads of a plane net near each other share one via,
//! and a pad that an outer pour of its net joins to the plane gives up its own. Each board here
//! routes completely with fewer vias than with the pass off, and passes netsmith's own design
//! rules check; `kicad_drc.rs` has KiCad's unconnected check on the same boards.

use netsmith_pcb::stage::Routed;
use netsmith_core::{Design, Net, Part, PinRef};
use netsmith_pcb::{Pt, Rect};
use netsmith_router::{RouteOptions, route_with};

use crate::seeded::Seeded;
use crate::common;

/// A four-layer board (GND and 3V3 planes, and the top poured on GND if `poured`) of four 0402
/// resistors in two columns: the left pads of the left two are on GND and the right pads of the
/// right two on 3V3, each pair 1.2 mm apart, and two signals run across between them.
pub(crate) fn board(poured: bool) -> Routed {
    let part = |refdes: &str| Part {
        provides: Vec::new(),
        declared_kind: netsmith_testkit::std_kind("Resistor")
            .and_then(netsmith_core::PartKind::from_word),
        refdes: refdes.into(),
        kind: "Resistor".into(),
        value: "1k".into(),
        package: Some("0402".into()),
        path: String::new(),
        pins: Vec::new(),
    };
    let net = |name: &str, pads: &[(&str, &str)]| Net {
        name: name.into(),
        pins: pads
            .iter()
            .map(|(r, p)| PinRef {
                refdes: (*r).into(),
                pin: (*p).into(),
            })
            .collect(),
    };
    let places = [
        ("R1", 8.0, 6.0),
        ("R2", 8.0, 7.2),
        ("R3", 14.0, 6.0),
        ("R4", 14.0, 7.2),
    ];
    let design = Design {
        modules: Vec::new(),
        name: "PlaneVias".into(),
        process: Some(common::four_layer_process()),
        features: Default::default(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        parts: places.iter().map(|(r, ..)| part(r)).collect(),
        nets: vec![
            net("GND", &[("R1", "1"), ("R2", "1")]),
            net("3V3", &[("R3", "2"), ("R4", "2")]),
            net("S1", &[("R1", "2"), ("R3", "1")]),
            net("S2", &[("R2", "2"), ("R4", "1")]),
        ],
    };
    let mut board = netsmith_placer::board_from_design(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &common::fixtures(),
    )
    .unwrap();
    for (placed, (_, x, y)) in board.poses.iter_mut().zip(places) {
        placed.set_at_mm(Pt::new(x, y));
        placed.set_rotation(0.0);
        // The text sides the placer chose are for the outline it made, not this one.
        placed.reference_side = netsmith_pcb::ReferenceSide::default();
    }
    board.designed.outline = Rect::new(Pt::new(3.0, 3.0), Pt::new(19.0, 11.0));
    if poured {
        board.designed.pours.push(netsmith_pcb::BoardPour {
            layer: netsmith_pcb::LayerId::Top,
            net: "GND".into(),
            stitch_pitch: Some(4.0),
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
    }
    board.seeded()
}

/// The board routed with the options, and its vias of the plane nets.
pub(crate) fn routed(poured: bool, options: RouteOptions) -> (Routed, usize) {
    let mut b = board(poured);
    assert_eq!(b.placed.designed.planes.len(), 2);
    assert_eq!(b.placed.designed.pours.len(), usize::from(poured));
    let routing = route_with(&mut b, options);
    assert!(routing.left.is_empty(), "{:?}", routing.left);
    assert_eq!(b.ratsnest().len(), 0);
    let vias = b
        .vias
        .iter()
        .filter(|v| v.net == "GND" || v.net == "3V3")
        .count();
    (b, vias)
}

/// Both passes off: every pad of a plane net keeps a via of its own.
pub(crate) fn off() -> RouteOptions {
    RouteOptions {
        share_vias: false,
        pour_pads: false,
        ..RouteOptions::default()
    }
}

/// The errors of netsmith's own design rules check (ADR 0037), with no KiCad.
fn own_findings(board: &Routed) -> Vec<String> {
    let report = netsmith_geom::drc_check(
        &board.kicad_pcb(),
        Some(&board.designed().kicad_pro()),
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    report.errors().map(|f| f.to_string()).collect()
}

#[test]
fn pads_of_a_plane_net_near_each_other_share_a_via() {
    let (_, before) = routed(false, off());
    let (board, after) = routed(false, RouteOptions::default());
    println!("{before} vias to the planes, {after} with shared vias");
    // Each pad had its own via; each pair now shares one.
    assert_eq!((before, after), (4, 2));
    assert_eq!(own_findings(&board), Vec::<String>::new());
}

#[test]
fn a_pad_in_a_pour_of_its_net_gives_up_its_via() {
    let only_pours = RouteOptions {
        share_vias: false,
        ..RouteOptions::default()
    };
    let (before_board, before) = routed(true, off());
    let (board, after) = routed(true, only_pours);
    let gnd = |b: &Routed| b.vias.iter().filter(|v| v.net == "GND").count();
    println!(
        "{before} vias of the plane nets ({} GND), {after} with the pour ({} GND)",
        gnd(&before_board),
        gnd(&board)
    );
    // The two GND pads in the pour gave up their vias; the 3V3 pads, under no pour of theirs,
    // kept theirs.
    assert_eq!(before - after, 2);
    assert_eq!(
        board.vias.iter().filter(|v| v.net == "3V3").count(),
        2,
        "{:?}",
        board.vias
    );
    assert_eq!(own_findings(&board), Vec::<String>::new());
}

#[test]
fn the_ratsnest_counts_a_pad_joined_to_its_plane_by_the_pour_and_a_via_it_covers() {
    // The pads' own vias and tracks taken off a board routed with both passes off: the pour
    // joins the pads to its stitching vias, and the ratsnest says nothing is left.
    let (mut board, _) = routed(true, off());
    let touches = |t: &netsmith_pcb::Track, at: Pt| {
        t.from.distance(at) < 1e-6 || t.to.distance(at) < 1e-6
    };
    let pad_vias: Vec<Pt> = board
        .vias
        .iter()
        .filter(|v| v.net == "GND" && board.tracks.iter().any(|t| touches(t, v.at)))
        .map(|v| v.at)
        .collect();
    assert_eq!(pad_vias.len(), 2, "{:?}", board.vias);
    assert!(
        board.vias.iter().filter(|v| v.net == "GND").count() > 2,
        "the pour is stitched"
    );
    board
        .tracks
        .retain(|t| t.net != "GND" || !pad_vias.iter().any(|&at| touches(t, at)));
    board.vias.retain(|v| !pad_vias.contains(&v.at));
    board.teardrops.retain(|t| t.net != "GND");
    assert_eq!(board.ratsnest_without_pour_fills().len(), 2);
    assert_eq!(board.ratsnest().len(), 0);
    // With the stitching gone too, nothing joins the pour to the plane.
    board.vias.retain(|v| v.net != "GND");
    assert_eq!(board.ratsnest().len(), 2);
}

/// The poured board with R1 in its top left corner (issue #1115), routed with the pour pass
/// alone, and the same board with R1's GND pad's own track and via, and their teardrops, taken
/// off. The board's edge takes the ends of that pad's spokes to the left and up, and its S1
/// pad's clearance the one to the right, so the pour joins the pad by the spoke down alone.
pub(crate) fn corner() -> (Routed, Routed) {
    let (b, mut bare) = corner_with_teardrops();
    let r1 = gnd_pad(&b, "R1");
    let near = |at: &Pt| at.distance(r1) < 1.0;
    bare.teardrops
        .retain(|t| t.net != "GND" || !t.points.iter().any(near));
    (b, bare)
}

/// [`corner`], with the teardrops of the track and via taken off left on R1's GND pad: they
/// join the pad to the pour beside its spoke, which netsmith's `starved_thermal` sees and KiCad's
/// does not (issue #1771).
pub(crate) fn corner_with_teardrops() -> (Routed, Routed) {
    let mut b = board(true);
    b.placed.poses[0].set_at_mm(Pt::new(4.3, 3.8));
    let options = RouteOptions {
        share_vias: false,
        ..RouteOptions::default()
    };
    let routing = route_with(&mut b, options);
    assert!(routing.left.is_empty(), "{:?}", routing.left);
    assert_eq!(b.ratsnest().len(), 0);
    let r1 = gnd_pad(&b, "R1");
    let mut bare = b.clone();
    let touches = |t: &netsmith_pcb::Track| t.from.distance(r1) < 0.01 || t.to.distance(r1) < 0.01;
    let ends: Vec<Pt> = b
        .tracks
        .iter()
        .filter(|t| t.net == "GND" && touches(t))
        .flat_map(|t| [t.from, t.to])
        .collect();
    bare.tracks.retain(|t| t.net != "GND" || !touches(t));
    bare.vias
        .retain(|v| v.net != "GND" || !ends.iter().any(|e| e.distance(v.at) < 0.01));
    (b, bare)
}

/// The centre of the GND pad of a resistor of [`board`].
fn gnd_pad(b: &Routed, refdes: &str) -> Pt {
    let art = b.artwork().unwrap();
    let p = art
        .pads
        .iter()
        .find(|p| p.part == refdes && p.number == "1")
        .unwrap();
    Pt::new(p.at.x, p.at.y)
}

#[test]
fn a_pad_the_pour_joins_with_one_spoke_keeps_its_via() {
    // KiCad's check calls R1's GND pad a starved thermal relief without its via: it keeps it, and
    // R2's, in the open pour, still goes.
    let (b, bare) = corner();
    let own_via = |at: Pt| {
        b.tracks.iter().any(|t| {
            t.net == "GND"
                && [(t.from, t.to), (t.to, t.from)].iter().any(|(a, z)| {
                    a.distance(at) < 0.01 && b.vias.iter().any(|v| v.at.distance(*z) < 0.01)
                })
        })
    };
    assert!(own_via(gnd_pad(&b, "R1")), "R1 keeps its via: {:?}", b.vias);
    assert!(!own_via(gnd_pad(&b, "R2")), "R2 gives its via up: {:?}", b.vias);
    let starved = |b: &Routed| -> Vec<String> {
        b.starved_pour_pads()
            .unwrap()
            .into_iter()
            .map(|(r, n, _)| format!("{r}.{n}"))
            .collect()
    };
    assert_eq!(starved(&b), Vec::<String>::new());
    // Without its track and via the pad is starved: the track joins it as a second spoke would.
    assert_eq!(starved(&bare), ["R1.1"]);
    assert_eq!(own_findings(&b), Vec::<String>::new());
}

/// The poured board with R1 moved into a ring of track of a net of its own (issue 1484): the
/// ring cuts an island of the pour round R1, and the island holds a point of the stitching grid.
fn island() -> Routed {
    let mut b = board(true);
    b.placed.poses[0].set_at_mm(Pt::new(5.6, 8.8));
    b.placed.poses[1].set_at_mm(Pt::new(9.0, 7.2));
    b.placed.designed.nets.push(netsmith_pcb::BoardNet {
        name: "RING".into(),
        pads: Vec::new(),
    });
    let corners = [
        Pt::new(3.6, 6.4),
        Pt::new(7.6, 6.4),
        Pt::new(7.6, 10.5),
        Pt::new(3.6, 10.5),
    ];
    for k in 0..4 {
        b.tracks.push(netsmith_pcb::Track::straight(
            "RING",
            netsmith_pcb::LayerId::Top,
            corners[k],
            corners[(k + 1) % 4],
            0.25,
        ));
    }
    b
}

#[test]
fn a_pad_on_an_island_of_the_pour_is_left_to_the_stitching_via_there() {
    let mut b = island();
    let options = RouteOptions {
        share_vias: false,
        ..RouteOptions::default()
    };
    let routing = route_with(&mut b, options);
    assert!(routing.left.is_empty(), "{:?}", routing.left);
    assert_eq!(b.ratsnest().len(), 0);
    let r1 = gnd_pad(&b, "R1");
    // The island's stitching via, and no other via of the net in the ring.
    let inside: Vec<Pt> = b
        .vias
        .iter()
        .filter(|v| v.net == "GND" && v.at.x > 3.6 && v.at.x < 7.6 && v.at.y > 6.4 && v.at.y < 10.5)
        .map(|v| v.at)
        .collect();
    assert_eq!(inside.len(), 1, "{:?}", b.vias);
    let own = b
        .tracks
        .iter()
        .filter(|t| t.net == "GND")
        .filter(|t| t.from.distance(r1) < 0.01 || t.to.distance(r1) < 0.01)
        .count();
    assert_eq!(own, 0, "R1's GND pad keeps a track of its own");
    assert_eq!(own_findings(&b), Vec::<String>::new());
}
