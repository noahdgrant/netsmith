//! The artwork built from the model is the one read from the board's tree, field for field and to
//! the last bit, on the placer's fixtures and on boards changed to hold what they lack: parts on
//! the back at every kind of turn, a footprint with every construct the reader knows, and copper
//! of every kind.

use netsmith_kicad::Sexp;

use crate::board::tests::{
    four_layer_board, hdi_board, led_board, six_layer_board, ten_layer_board,
};
use crate::board::{
    BoardCutout, BoardKeepout, BoardPour, BoardZone, DesignatorPlace, LayerId, Side, Silk,
    Teardrop, Track, Via, ViaSpan, ZoneIslands, ZonePads,
};
use crate::geometry::Pt;
use crate::stage::Routed;

fn routed(board: Routed) -> Routed {
    board
}

/// The first place where two lists differ, by index, for a message.
fn first_difference<T: PartialEq + std::fmt::Debug>(
    what: &str,
    a: &[T],
    b: &[T],
) -> Option<String> {
    if let Some(i) = (0..a.len().min(b.len())).find(|&i| a[i] != b[i]) {
        return Some(format!(
            "{what}[{i}] differs:\n  model: {:?}\n  tree:  {:?}",
            a[i], b[i]
        ));
    }
    (a.len() != b.len()).then(|| {
        format!(
            "{what}: {} from the model, {} from the tree",
            a.len(),
            b.len()
        )
    })
}

/// Asserts that the board's artwork built from the model is the one read from its tree, and
/// names the first field that is not.
#[track_caller]
pub(crate) fn assert_same(board: &Routed) {
    let model = board.artwork().expect("the model's artwork");
    let tree = netsmith_geom::Artwork::from_sexp(&crate::export::board_tree(board))
        .expect("the tree's artwork");
    if model == tree {
        return;
    }
    let lists = [
        first_difference("copper", &model.copper, &tree.copper),
        first_difference("pads", &model.pads, &tree.pads),
        first_difference("vias", &model.vias, &tree.vias),
        first_difference("tracks", &model.tracks, &tree.tracks),
        first_difference("zones", &model.zones, &tree.zones),
        first_difference("graphics", &model.graphics, &tree.graphics),
        first_difference("texts", &model.texts, &tree.texts),
        first_difference("footprints", &model.footprints, &tree.footprints),
        first_difference("stackup", &model.stackup, &tree.stackup),
        first_difference("skipped", &model.skipped, &tree.skipped),
    ];
    let found: Vec<String> = lists.into_iter().flatten().collect();
    if found.is_empty() {
        panic!(
            "the board's settings differ:\n  model: {:?} {:?} {} {} {} {} {}\n  tree:  {:?} {:?} {} {} {} {} {}",
            model.origin,
            model.thickness,
            model.mask_margin,
            model.paste_margin,
            model.paste_ratio,
            model.tent_front,
            model.tent_back,
            tree.origin,
            tree.thickness,
            tree.mask_margin,
            tree.paste_margin,
            tree.paste_ratio,
            tree.tent_front,
            tree.tent_back,
        );
    }
    panic!("{}", found.join("\n"));
}

#[test]
fn each_fixture_of_the_placer_has_the_artwork_of_its_tree() {
    for board in [
        led_board(),
        four_layer_board(),
        six_layer_board(),
        hdi_board(),
        ten_layer_board(),
    ] {
        assert_same(&routed(board));
    }
}

/// The turns a part is tried at: right angles, which are exact, and others, which are not, at
/// places off the board file's 0.1 µm.
const TURNS: [f64; 8] = [0.0, 90.0, 180.0, 270.0, 30.0, 135.5, 333.333_333_3, -45.0];

#[test]
fn a_part_on_either_face_at_any_turn_has_the_artwork_of_its_tree() {
    for side in [Side::Front, Side::Back] {
        for (k, turn) in TURNS.iter().enumerate() {
            let mut board = four_layer_board();
            for (i, part) in board.placed.designed.parts.iter_mut().enumerate() {
                part.side = side;
                part.rotation = *turn + 17.0 * i as f64;
                part.at = Pt::new(
                    25.123_456_789 + 3.0 * i as f64 + k as f64 * 0.000_07,
                    22.987_654_321 - 0.000_049_9 * k as f64,
                );
            }
            assert_same(&routed(board));
        }
    }
}

/// Every construct of a footprint that the board file's reader reads, as a library holds it: pads
/// of each shape and kind with their own margins, drill offsets, chamfers and custom primitives,
/// each kind of drawing, text, a text box, a curve, a hidden text, the footprint's own margins
/// and a keepout drawn with an arc.
const EVERY_CONSTRUCT: &[&str] = &[
    r#"(solder_mask_margin 0.03)"#,
    r#"(solder_paste_margin -0.02)"#,
    r#"(clearance 0.21)"#,
    r#"(zone_connect 2)"#,
    r#"(property "Datasheet" "~" (at 0 0 0) (layer "F.Fab") (hide yes) (effects (font (size 1.27 1.27))))"#,
    r#"(property "Note" "${VALUE} on ${FOOTPRINT_NAME}" (at 0.3333333 1.1 15) (layer "F.Fab") (effects (font (size 0.8 0.7) (thickness 0.1) italic) (justify left bottom)))"#,
    r#"(fp_text user "${REFERENCE}" (at 0.123456 -0.654321 90) (layer "F.Fab") (effects (font (size 0.4 0.4) (thickness 0.06)) (justify right top)))"#,
    r#"(fp_text user "hidden" (at 0 0) (layer "F.SilkS") (hide yes) (effects (font (size 1 1))))"#,
    r#"(fp_line (start -1.111111 -0.5) (end 1.2345678 0.7654321) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))"#,
    r#"(fp_rect (start -1.5 -0.9) (end 1.5 0.9123457) (stroke (width 0.05) (type default)) (fill none) (layer "F.CrtYd"))"#,
    r#"(fp_circle (center 0.25 0.3) (end 0.5 0.3) (stroke (width 0.1) (type solid)) (fill solid) (layer "F.Fab"))"#,
    r#"(fp_arc (start -0.7 0.6) (mid 0 0.9) (end 0.7 0.6) (stroke (width 0.1) (type solid)) (layer "F.SilkS"))"#,
    r#"(fp_poly (pts (xy -0.2 -0.2) (xy 0.2 -0.2) (xy 0.0000001 0.3)) (stroke (width 0) (type solid)) (fill solid) (layer "F.Mask"))"#,
    r#"(fp_curve (pts (xy -1 1) (xy -0.5 1.5) (xy 0.5 0.5) (xy 1 1)) (stroke (width 0.1) (type solid)) (layer "F.SilkS"))"#,
    r#"(fp_text_box "a box of words that wrap" (start -1 -1) (end 1.5 0.4) (angle 10) (layer "F.Fab") (margins 0.1 0.1 0.1 0.1) (effects (font (size 0.5 0.5) (thickness 0.075)) (justify left)) (border yes) (stroke (width 0.05) (type solid)))"#,
    r#"(pad "3" thru_hole oval (at 2.54 0.3 30) (size 1.7 1.1) (drill oval 1.0 0.6 (offset 0.2 -0.1)) (layers "*.Cu" "*.Mask") (remove_unused_layers yes) (solder_mask_margin 0.07) (pinfunction "EXTRA"))"#,
    r#"(pad "4" np_thru_hole circle (at -2.54 0) (size 1.2 1.2) (drill 1.2) (layers "*.Cu" "*.Mask"))"#,
    r#"(pad "5" smd roundrect (at 0 -1.234567 45) (size 0.6 0.9) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.2) (chamfer_ratio 0.25) (chamfer top_left bottom_right) (solder_paste_margin_ratio -0.1) (thermal_bridge_angle 45) (thermal_bridge_width 0.3) (zone_connect 1))"#,
    r#"(pad "6" smd trapezoid (at 1.1 1.3) (size 0.8 0.5) (rect_delta 0.1 0.05) (layers "F.Cu" "F.Mask"))"#,
    r#"(pad "7" smd custom (at -1.3 1.2 90) (size 0.4 0.4) (layers "F.Cu" "F.Mask") (options (clearance outline) (anchor rect)) (primitives (gr_line (start 0 0) (end 0.5 0.3) (width 0.2)) (gr_arc (start 0 0) (mid 0.2 0.1) (end 0.4 0) (width 0.1)) (gr_circle (center 0.1 0.1) (end 0.3 0.1) (width 0) (fill yes)) (gr_rect (start -0.2 -0.2) (end 0.2 0.1) (width 0.05) (fill yes)) (gr_poly (pts (xy 0 0) (xy 0.3 0) (xy 0.15 0.25)) (width 0) (fill yes)) (gr_curve (pts (xy 0 0) (xy 0.1 0.3) (xy 0.3 0.3) (xy 0.4 0)) (width 0.05)) (gr_bbox (start 0 0) (end 0.1 0.1))))"#,
    r#"(pad "8" smd circle (at 0.7 -0.7) (size 0.5 0.5) (drill (offset 0.05 0.05)) (layers "B.Cu" "B.Mask"))"#,
    r#"(pad "9" connect rect (at -0.7 -1.7) (size 0.5 0.3) (layers "F.Cu"))"#,
    r#"(zone (net 0) (net_name "") (layers "F&B.Cu") (hatch full 0.508) (connect_pads (clearance 0)) (min_thickness 0.254) (keepout (tracks not_allowed) (vias not_allowed) (pads allowed) (copperpour not_allowed) (footprints allowed)) (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts (xy -1 -2) (arc (start 3 -2) (mid 3.7071 -1.2929) (end 3 1)) (xy -1 1))))"#,
    r#"(model "${KICAD9_3DMODEL_DIR}/LED_SMD.3dshapes/LED_0603_1608Metric.wrl" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"#,
    r#"(zone (net 0) (net_name "") (layer "F.Cu") (hatch full 0.508) (connect_pads (clearance 0)) (min_thickness 0.254) (keepout (tracks allowed) (vias not_allowed) (pads allowed) (copperpour allowed) (footprints allowed)) (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1))))"#,
];

/// The LED board with [`EVERY_CONSTRUCT`] in its first part's footprint, and a keepout the part
/// carries, which goes between the two zones of the footprint (before its model).
fn every_construct_board() -> crate::stage::Routed {
    let mut board = led_board();
    let Sexp::List(fields) = &mut board.placed.designed.parts[0].footprint.source else {
        panic!("a footprint is a list");
    };
    for item in EVERY_CONSTRUCT {
        fields.push(Sexp::parse(item).unwrap_or_else(|e| panic!("{item}: {e}")));
    }
    board.placed.designed.parts[0].path = "led".into();
    board.placed.designed.keepouts.push(BoardKeepout {
        name: "led.screw".into(),
        part: Some("led".into()),
        at: Some(Pt::new(-0.5, -0.25)),
        size: (1.0, 0.75),
        layers: vec![LayerId::Top, LayerId::Bottom],
        tracks: true,
        vias: true,
        copper: true,
        parts: true,
        max_height: None,
        on_carrier_face: false,
        polygon: None,
    });
    board
}

#[test]
fn a_footprint_with_every_construct_has_the_artwork_of_its_tree_on_either_face() {
    for side in [Side::Front, Side::Back] {
        for turn in TURNS {
            let mut board = every_construct_board();
            let part = &mut board.placed.designed.parts[0];
            part.side = side;
            part.rotation = turn;
            part.at = Pt::new(26.000_049, 23.333_333_33);
            let routed = routed(board);
            assert_same(&routed);
            let art = routed.artwork().unwrap();
            assert!(
                art.zones.iter().filter(|z| z.owner == "D1").count() == 3,
                "the footprint's two zones and its carried keepout: {:?}",
                art.zones
            );
        }
    }
}

#[test]
fn what_the_model_says_of_a_part_has_the_artwork_of_its_tree() {
    for side in [Side::Front, Side::Back] {
        let mut board = led_board();
        // The library's `attr` gets `dnp` for a part not fitted.
        let refdes = board.placed.designed.parts[0].refdes.clone();
        board
            .placed
            .designed
            .intent_mut()
            .not_fitted
            .push(netsmith_core::NotFitted { refdes, tune: None });
        board.placed.designed.parts[1].silk = Silk::Text("PWR".into());
        board.placed.designed.parts[2].silk = Silk::Nothing;
        for part in &mut board.placed.designed.parts {
            part.side = side;
            part.rotation = 30.0;
            part.designator = Some(DesignatorPlace {
                at: Pt::new(0.333_333, -1.777_777),
                turn: 12.5,
            });
        }
        // A pin's own joint to a pour, written on its pad over the library's.
        let refdes = board.placed.designed.parts[0].refdes.clone();
        board
            .placed
            .designed
            .intent_mut()
            .pad_pours
            .push(netsmith_core::PadPour {
                path: "led.d1.k".into(),
                pins: vec![netsmith_core::PinRef {
                    refdes,
                    pin: "1".into(),
                }],
                connection: Some(ZonePads::Solid),
                spoke_width: Some(0.333_333_3),
            });
        assert_same(&routed(board));
    }
}

/// What the bill of materials and the placement file read of a footprint (issue #1811): its
/// library name, its properties and its `attr`, from a library with no `Reference` and no
/// `Value`, a property given twice and every attribute the package reads, and from one with no
/// `attr`.
#[test]
fn what_the_package_reads_of_a_footprint_has_the_artwork_of_its_tree() {
    for side in [Side::Front, Side::Back] {
        let mut board = led_board();
        let Sexp::List(fields) = &mut board.placed.designed.parts[0].footprint.source else {
            panic!("a footprint is a list");
        };
        fields.retain(|f| {
            f.head() != Some("attr")
                && !(f.head() == Some("property")
                    && matches!(
                        f.args().first().and_then(Sexp::text),
                        Some("Reference" | "Value")
                    ))
        });
        for item in [
            r#"(property "LCSC Part #" "C1" (at 0 0 0) (layer "F.Fab") (hide yes))"#,
            r#"(property "LCSC Part #" "C2" (at 0 0 0) (layer "F.Fab") (hide yes))"#,
            r#"(attr smd through_hole exclude_from_bom board_only)"#,
        ] {
            fields.push(Sexp::parse(item).unwrap());
        }
        let Sexp::List(fields) = &mut board.placed.designed.parts[1].footprint.source else {
            panic!("a footprint is a list");
        };
        fields.retain(|f| f.head() != Some("attr"));
        for part in &mut board.placed.designed.parts {
            part.side = side;
        }
        let routed = routed(board);
        assert_same(&routed);
        let art = routed.artwork().unwrap();
        let (first, second) = (&art.footprints[0], &art.footprints[1]);
        assert_eq!(first.properties["LCSC Part #"], "C2");
        assert_eq!(first.properties["Reference"], first.part);
        assert!(first.properties.contains_key("Value"));
        assert!(first.properties.contains_key(crate::export::PATH_PROPERTY));
        assert!(first.smd && first.through_hole && first.exclude_from_bom && first.board_only);
        assert!(!(second.smd || second.through_hole || second.not_fitted));
        assert!(first.footprint.contains(':'), "{}", first.footprint);
    }
}

#[test]
fn copper_of_every_kind_has_the_artwork_of_its_tree() {
    assert_same(&routed(every_copper_board()));
}

/// The HDI board with copper of every kind, rule areas, a cutout and round corners.
fn every_copper_board() -> crate::stage::Routed {
    let mut board = hdi_board();
    let net = |i: usize| board.placed.designed.nets[i].name.clone();
    let (a, b) = (net(0), net(1));
    let count = board.designed().copper_count();
    board.tracks = vec![
        Track::straight(
            &a,
            LayerId::Top,
            Pt::new(21.000_049, 21.5),
            Pt::new(24.123_456_7, 22.0),
            0.2,
        ),
        Track {
            mid: Some(Pt::new(25.0, 23.000_001)),
            ..Track::straight(
                &b,
                LayerId::Bottom,
                Pt::new(24.0, 22.0),
                Pt::new(26.0, 22.0),
                0.15,
            )
        },
        // An arc whose three points lie on a line is read as a straight track.
        Track {
            mid: Some(Pt::new(22.0, 25.0)),
            ..Track::straight(
                &b,
                LayerId::Inner(1),
                Pt::new(21.0, 25.0),
                Pt::new(23.0, 25.0),
                0.1,
            )
        },
    ];
    board.vias = vec![
        Via {
            net: a.clone(),
            at: Pt::new(23.333_333_3, 24.0),
            diameter: 0.45,
            drill: 0.2,
            span: None,
        },
        Via {
            net: b.clone(),
            at: Pt::new(27.0, 24.0),
            diameter: 0.3,
            drill: 0.1,
            span: Some(ViaSpan::between(LayerId::Top, LayerId::Inner(1), count)),
        },
        Via {
            net: b.clone(),
            at: Pt::new(28.0, 24.0),
            diameter: 0.3,
            drill: 0.1,
            span: Some(ViaSpan::between(
                LayerId::Inner(1),
                LayerId::Inner(4),
                count,
            )),
        },
    ];
    // Two teardrops of one net that meet: they take distinct priorities.
    let drop = |x: f64| Teardrop {
        net: a.clone(),
        layer: LayerId::Top,
        points: vec![
            Pt::new(x, 21.0),
            Pt::new(x + 0.5, 21.2),
            Pt::new(x + 0.000_07, 21.4),
        ],
    };
    board.teardrops = vec![drop(21.0), drop(21.2)];
    board.placed.designed.pours.push(BoardPour {
        layer: LayerId::Top,
        net: a.clone(),
        stitch_pitch: None,
        thermal_gap: Some(0.3),
        spoke_width: None,
        clearance: Some(0.333_333_3),
        min_width: None,
        pads: Some(ZonePads::Solid),
    });
    let zone = |layers: Vec<LayerId>, islands: ZoneIslands, priority: u32| BoardZone {
        net: b.clone(),
        layers,
        outline: vec![
            Pt::new(22.0, 22.0),
            Pt::new(30.0, 22.0),
            Pt::new(30.0, 26.123_456_7),
            Pt::new(22.0, 26.0),
        ],
        holes: vec![vec![
            Pt::new(23.0, 23.0),
            Pt::new(24.0, 23.0),
            Pt::new(24.0, 24.0),
        ]],
        priority,
        clearance: 0.25,
        min_width: 0.2,
        pads: ZonePads::ThruHoleOnly,
        thermal_gap: 0.4,
        spoke_width: 0.45,
        islands,
        island_min_area: Some(0.5),
        patch: false,
    };
    board.zones = vec![
        zone(vec![LayerId::Bottom], ZoneIslands::Keep, 0),
        zone(
            vec![LayerId::Inner(2), LayerId::Inner(3)],
            ZoneIslands::RemoveBelow,
            2,
        ),
    ];
    board.placed.designed.keepouts.push(BoardKeepout {
        name: "board.keep".into(),
        part: None,
        at: Some(Pt::new(1.0, 1.0)),
        size: (2.0, 1.5),
        layers: vec![LayerId::Top, LayerId::Inner(1)],
        tracks: true,
        vias: false,
        copper: true,
        parts: true,
        max_height: None,
        on_carrier_face: false,
        polygon: None,
    });
    board.placed.designed.cutouts.push(BoardCutout {
        name: "slot".into(),
        at: Some(Pt::new(3.0, 4.0)),
        size: (2.0, 1.0),
        radius: 0.3,
    });
    board.placed.designed.corner_radius = 1.5;
    board
}

/// The design rules check of the model's artwork, to the rules built from the model, is the check
/// of the board's text to the text of its project file: the same findings in the same order.
#[test]
fn the_check_of_the_model_is_the_check_of_the_board_file() {
    let mut wide = led_board();
    let net = wide.placed.designed.nets[0].name.clone();
    let kept = wide.placed.designed.rules.clearance + 0.111_11;
    wide.placed
        .designed
        .intent_mut()
        .net_widths
        .push((net.clone(), 0.433_333_3));
    wide.placed
        .designed
        .intent_mut()
        .net_clearances
        .push((net, kept));
    for board in [
        led_board(),
        four_layer_board(),
        six_layer_board(),
        ten_layer_board(),
        every_construct_board(),
        every_copper_board(),
        wide,
    ] {
        let board = routed(board);
        let rules = board.designed().check_rules();
        for extras in [
            netsmith_geom::DrcExtras::default(),
            netsmith_geom::DrcExtras {
                // The board's setup states the mask web, which comes before the caller's.
                mask_web: Some(0.5),
                ..board.placed.designed.rules.process_rules()
            },
        ] {
            let model = board.drc(&rules, &extras).expect("the model's check");
            let text = netsmith_geom::drc_check(
                &board.kicad_pcb(),
                Some(&board.designed().kicad_pro()),
                &extras,
            )
            .expect("the text's check");
            assert_eq!(model, text, "{}", board.placed.designed.name);
        }
    }
}
