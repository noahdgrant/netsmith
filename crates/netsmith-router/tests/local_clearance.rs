//! A pad's own `(clearance ...)` from its footprint (a stock fiducial has one) is kept by the
//! router as the design rules check applies it: the larger of it and the board's. The part is
//! an invented one, so no KiCad library is needed.

use crate::seeded::Seeded;
use crate::common;

use netsmith_pcb::stage::Routed;
use netsmith_core::{Design, Features, Net, Outline, Part, PinRef};
use netsmith_geom::{DrcReport, drc_check, DrcExtras};
use netsmith_pcb::{FootprintLibrary, Pt, Rect};
use netsmith_router::route;
use netsmith_testkit::TempDir;

use common::process;

/// A two-pad part that asks for a clearance from copper of other nets (on its pads, or, said
/// of the footprint as a whole, on each). `thru` makes its pads copper on both faces, so a
/// route cannot go under them.
fn footprint(name: &str, pad_clearance: &str, footprint_clearance: &str, thru: bool) -> String {
    let (attr, kind, layers) = if thru {
        (
            "through_hole",
            "thru_hole rect",
            "(drill 0.3) (layers \"*.Cu\" \"*.Mask\")",
        )
    } else {
        (
            "smd",
            "smd rect",
            "(layers \"F.Cu\" \"F.Mask\" \"F.Paste\")",
        )
    };
    format!(
        "(footprint \"{name}\" (version 20241229) (generator \"netsmith-test\") (layer \"F.Cu\") \
         {footprint_clearance} \
         (property \"Reference\" \"REF**\" (at 0 -1.6 0) (layer \"F.SilkS\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
         (property \"Value\" \"{name}\" (at 0 1.6 0) (layer \"F.Fab\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
         (attr {attr}) \
         (pad \"1\" {kind} (at -0.9 0) (size 0.8 1) {layers} {pad_clearance}) \
         (pad \"2\" {kind} (at 0.9 0) (size 0.8 1) {layers} {pad_clearance}) \
         (fp_rect (start -1 -0.5) (end 1 0.5) (stroke (width 0.05) (type solid)) (fill none) (layer \"F.CrtYd\")))\n"
    )
}

/// Three parts in a row: `R1` and `R3` joined by a net that must go round `R2`, whose two
/// pads are on nets of their own (to `R4`). The middle part is the invented one.
fn board(pad: &str, whole: &str) -> (Routed, f64) {
    let folder = TempDir::new("local-clearance");
    std::fs::write(
        folder.join("MIDDLE.kicad_mod"),
        footprint("MIDDLE", pad, whole, true),
    )
    .unwrap();
    std::fs::write(
        folder.join("PLAIN.kicad_mod"),
        footprint("PLAIN", "", "", false),
    )
    .unwrap();
    let part = |refdes: &str, package: &str| Part {
        provides: Vec::new(),
        declared_kind: netsmith_testkit::std_kind("Resistor").and_then(netsmith_core::PartKind::from_word),
        refdes: refdes.into(),
        kind: "Resistor".into(),
        value: "10k".into(),
        package: Some(package.into()),
        path: String::new(),
        pins: Vec::new(),
    };
    let net = |name: &str, a: (&str, &str), b: (&str, &str)| Net {
        name: name.into(),
        pins: vec![
            PinRef {
                refdes: a.0.into(),
                pin: a.1.into(),
            },
            PinRef {
                refdes: b.0.into(),
                pin: b.1.into(),
            },
        ],
    };
    let design = Design {
        modules: Vec::new(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        name: "Local".into(),
        process: Some(process()),
        features: Features {
            outline: Some(Outline {
                width: (20.0, 20.0),
                height: (12.0, 12.0),
                corner_radius: 0.0,
                polygon: None,
            }),
            ..Features::default()
        },
        parts: vec![
            part("R1", "PLAIN"),
            part("R2", "MIDDLE"),
            part("R3", "PLAIN"),
            part("R4", "PLAIN"),
        ],
        nets: vec![
            net("A", ("R1", "2"), ("R3", "1")),
            net("B", ("R2", "1"), ("R4", "1")),
            net("C", ("R2", "2"), ("R4", "2")),
        ],
    };
    let mapping = netsmith_kicad::Mapping::parse(
        "[[part]]\nkind = \"Resistor\"\npackage = \"MIDDLE\"\nsymbol = \"t:R\"\nfootprint = \"t:MIDDLE\"\n\
         [[part]]\nkind = \"Resistor\"\npackage = \"PLAIN\"\nsymbol = \"t:R\"\nfootprint = \"t:PLAIN\"\n",
        "local",
        std::path::Path::new("."),
    )
    .unwrap();
    let mapping = netsmith_kicad::Mapping::standard().merged(mapping).unwrap();
    let library = FootprintLibrary::at(netsmith_testkit::sample_footprints())
        .with_library("t", folder.path());
    let mut board = netsmith_placer::board_from_design(&design, &mapping, &library).unwrap();
    let at = [(4.0, 6.0), (10.0, 6.0), (16.0, 6.0), (10.0, 10.0)];
    for (p, (x, y)) in board.designed.parts.iter_mut().zip(at) {
        p.at = Pt::new(x, y);
        p.rotation = 0.0;
    }
    board.designed.outline = Rect::new(Pt::new(0.0, 0.0), Pt::new(20.0, 12.0));
    let clearance = board.designed.rules.clearance;
    (board.seeded(), clearance)
}

/// The least gap between a track of net `A` and the pads of `R2`.
fn least_gap(board: &Routed) -> f64 {
    let middle = board.placed.designed.parts.iter().find(|p| p.refdes == "R2").unwrap();
    let pads: Vec<Rect> = middle
        .footprint
        .pads
        .iter()
        .map(|p| middle.pad_bounds(p))
        .collect();
    let a = board.placed.designed.nets.iter().position(|n| n.name == "A").unwrap();
    board
        .tracks
        .iter()
        .filter(|t| t.net == board.placed.designed.nets[a].name)
        .flat_map(|t| {
            let pads = &pads;
            (0..=200).map(move |i| {
                let f = f64::from(i) / 200.0;
                let q = Pt::new(
                    t.from.x + (t.to.x - t.from.x) * f,
                    t.from.y + (t.to.y - t.from.y) * f,
                );
                pads.iter()
                    .map(|r| {
                        let dx = (r.min.x - q.x).max(q.x - r.max.x).max(0.0);
                        let dy = (r.min.y - q.y).max(q.y - r.max.y).max(0.0);
                        dx.hypot(dy) - t.width / 2.0
                    })
                    .fold(f64::MAX, f64::min)
            })
        })
        .fold(f64::MAX, f64::min)
}

fn check(board: &Routed) -> DrcReport {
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
    drc_check(&board.kicad_pcb(), Some(&board.designed().kicad_pro()), &extras).unwrap()
}

#[test]
fn a_pad_with_a_clearance_of_its_own_keeps_it_from_the_route_and_the_check_passes() {
    // The pads ask for it themselves, or the footprint asks for it of every pad.
    for (pad, whole) in [("(clearance 0.5)", ""), ("", "(clearance 0.5)")] {
        let (mut board, base) = board(pad, whole);
        assert!(base < 0.3, "the board's clearance is {base}");
        let left = route(&mut board);
        assert!(left.is_empty(), "{left:?}");
        let gap = least_gap(&board);
        assert!(gap >= 0.5 - 1e-6, "the route is {gap} mm from the pad");
        let report = check(&board);
        let errors: Vec<_> = report.errors().map(ToString::to_string).collect();
        assert_eq!(errors, Vec::<String>::new());
    }
}

#[test]
fn a_pad_with_a_mask_margin_of_its_own_keeps_the_mask_space_from_its_opening() {
    // ORBIT's SOIC and QFN footprints open the mask 0.102 mm round each pad (#728): a track of
    // another net keeps the process's mask to track space from the opening, not the pad.
    for (pad, whole) in [
        ("(solder_mask_margin 0.3)", ""),
        ("", "(solder_mask_margin 0.3)"),
    ] {
        let (mut board, base) = board(pad, whole);
        let keep = 0.3 + board.placed.designed.rules.mask_to_track;
        assert!(base < keep, "the board's clearance is {base}");
        let left = route(&mut board);
        assert!(left.is_empty(), "{left:?}");
        let gap = least_gap(&board);
        assert!(gap >= keep - 1e-6, "the route is {gap} mm from the pad");
        let report = check(&board);
        let errors: Vec<_> = report.errors().map(ToString::to_string).collect();
        assert_eq!(errors, Vec::<String>::new());
    }
}

/// The least gap between a track of net `A` and `rect`.
fn least_gap_to(board: &Routed, rect: Rect) -> f64 {
    let a = board.placed.designed.nets.iter().position(|n| n.name == "A").unwrap();
    board
        .tracks
        .iter()
        .filter(|t| t.net == board.placed.designed.nets[a].name)
        .flat_map(|t| {
            (0..=200).map(move |i| {
                let f = f64::from(i) / 200.0;
                let q = Pt::new(
                    t.from.x + (t.to.x - t.from.x) * f,
                    t.from.y + (t.to.y - t.from.y) * f,
                );
                let dx = (rect.min.x - q.x).max(q.x - rect.max.x).max(0.0);
                let dy = (rect.min.y - q.y).max(q.y - rect.max.y).max(0.0);
                dx.hypot(dy) - t.width / 2.0
            })
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn an_opening_the_footprint_draws_in_the_mask_keeps_a_track_the_mask_to_track_space_away() {
    // An opening drawn in the mask above the middle part, across the way net `A` takes round it
    // (nothing of the opening is a pad): the route keeps the process's space from it.
    let (mut board, _) = board("", "");
    let keep = board.placed.designed.rules.mask_to_track;
    let middle = board.placed.designed.parts.iter_mut().find(|p| p.refdes == "R2").unwrap();
    let local = Rect::new(Pt::new(-3.0, -1.6), Pt::new(3.0, -0.6));
    middle.footprint.mask_openings.push(local);
    let opening = middle.mask_openings()[0];
    let left = route(&mut board);
    assert!(left.is_empty(), "{left:?}");
    let gap = least_gap_to(&board, opening);
    assert!(
        gap >= keep - 1e-6,
        "the route is {gap} mm from the opening, under {keep}"
    );
}
