//! Tests of the board.

use netsmith_core::{Net, Part, PinRef};

use super::*;

pub fn fixtures() -> FootprintLibrary {
    FootprintLibrary::at(netsmith_testkit::sample_footprints())
}

fn part(refdes: &str, kind: &str, value: &str, package: Option<&str>) -> Part {
    Part {
        provides: Vec::new(),
        declared_kind: netsmith_testkit::std_kind(kind)
            .and_then(netsmith_core::PartKind::from_word),
        refdes: refdes.into(),
        kind: kind.into(),
        value: value.into(),
        package: package.map(str::to_string),
        path: String::new(),
        pins: Vec::new(),
    }
}

fn net(name: &str, pins: &[(&str, &str)]) -> Net {
    Net {
        name: name.into(),
        pins: pins
            .iter()
            .map(|(r, p)| PinRef {
                refdes: (*r).into(),
                pin: (*p).into(),
            })
            .collect(),
    }
}

/// The board `json` holds, a placed board from `tests/fixtures`, which the placer
/// wrote (`netsmith-placer`'s `pcb_fixtures` test keeps them in step with it, and says how
/// to write them again). The tests of this crate start from a placed board without
/// depending on the placer (issue #608).
fn fixture(json: &str) -> crate::stage::Routed {
    serde_json::from_str(json).expect("a fixture is the JSON of a board")
}

/// `led_design` placed: the board most tests of this crate check.
pub fn led_board() -> crate::stage::Routed {
    fixture(include_str!("../../tests/fixtures/led.board.json"))
}

/// `four_layer_design` placed.
pub fn four_layer_board() -> crate::stage::Routed {
    fixture(include_str!("../../tests/fixtures/four_layer.board.json"))
}

/// The LED board placed on six layers.
pub fn six_layer_board() -> crate::stage::Routed {
    fixture(include_str!("../../tests/fixtures/six_layer.board.json"))
}

/// The LED board placed on six layers, made with `HdiSixLayer` with buried vias (issue #1015):
/// GND on its first inner layer, 3V3 on its last, as [`six_layer_board`].
pub fn hdi_board() -> crate::stage::Routed {
    let mut board = six_layer_board();
    board.placed.designed.process = crate::rules::hdi_process(&[".buried_vias &= \"core\""]);
    board.placed.designed.rules =
        crate::Rules::for_process(&board.placed.designed.process).unwrap();
    board
}

/// The LED board placed on ACME's ten layers.
pub fn ten_layer_board() -> crate::stage::Routed {
    fixture(include_str!("../../tests/fixtures/ten_layer.board.json"))
}

/// The board of `design` with its parts where [`ToPlace::of`](crate::stage::ToPlace::of) leaves them, in an outline
/// of 60 by 40 mm: for the tests that put the parts where they want them.
pub fn unplaced_board(design: &Design) -> crate::stage::Routed {
    let to_place = crate::stage::ToPlace::of(
        design,
        &netsmith_kicad::Mapping::standard(),
        &fixtures(),
        &PlaceOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let poses = to_place.start();
    let placed = to_place.into_placed(Rect::new(ORIGIN, ORIGIN + Pt::new(60.0, 40.0)), 0.0, poses);
    crate::stage::Routed::unrouted(placed)
}

/// The same circuit as `examples/led.nsm`.
pub fn led_design() -> Design {
    Design {
        modules: Vec::new(),
        name: "LedExample".into(),
        process: Some(crate::rules::test_process()),
        features: Default::default(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        parts: vec![
            part("D1", "Led", "LED", None),
            part("J1", "Header1x2", "Conn_01x02", None),
            part("R1", "Resistor", "300", Some("0402")),
        ],
        nets: vec![
            net("GND", &[("D1", "1"), ("J1", "2")]),
            net("VCC", &[("J1", "1"), ("R1", "1")]),
            net("net-led.anode", &[("D1", "2"), ("R1", "2")]),
        ],
    }
}

/// The LED board on four layers: ground and 3.3 V planes, and the supply net called `3V3`.
pub fn four_layer_design() -> Design {
    let mut design = led_design();
    design.process = Some(crate::rules::four_layer_process(&[]));
    design.nets[1].name = "3V3".into();
    design
}

#[test]
fn a_board_of_a_fictional_fabricator_says_it_is_not_for_ordering() {
    let board = ten_layer_board();
    assert_eq!(board.designed().inner_layers().len(), 8);
    let note = board.process_note();
    assert!(
        note.starts_with("ACME TenLayer (numbers from std/mfg/acme.nsm: chosen, not sourced; ACME is a fictional fabricator)")
            && note.contains("10 layers (In1.Cu is a plane on GND, In2.Cu is a signal layer")
            && note.contains("In8.Cu is a plane on 3V3), 1.6 mm thick, 1 oz copper, build-up ACME-10L-1.6")
            && note.ends_with("; a fictional process: this package is not for ordering")
            && !note.contains("order it with these"),
        "{note}"
    );
    let extras = board.process_extras();
    assert!(
        extras.iter().any(|e| e.starts_with(
            "fictional fabricator: ACME does not exist; its numbers were chosen, not sourced, and stand for no real fabricator's capability, so this package cannot be ordered"
        )),
        "{extras:?}"
    );
    // A real fabricator's board says neither.
    let six = six_layer_board();
    assert!(six.process_note().ends_with("order it with these"));
    assert!(!six.process_extras().iter().any(|e| e.contains("fictional")));
}

#[test]
fn a_six_layer_board_has_planes_on_the_named_layers_and_says_what_each_inner_layer_is() {
    let board = six_layer_board();
    let planes: Vec<(&str, &str)> = board
        .placed
        .designed
        .planes
        .iter()
        .map(|p| (p.layer.name(), p.net.as_str()))
        .collect();
    assert_eq!(planes, [("In1.Cu", "GND"), ("In4.Cu", "3V3")]);
    assert_eq!(
        board.designed().inner_layers(),
        (1..=4).map(LayerId::Inner).collect::<Vec<_>>()
    );
    let note = board.process_note();
    assert!(
        note.contains(
            "6 layers (In1.Cu is a plane on GND, In2.Cu is a signal layer, with no tracks yet, In3.Cu is a signal layer, with no tracks yet, In4.Cu is a plane on 3V3), 1.6 mm thick, 1 oz copper, build-up JLC06161H-3313"
        ),
        "{note}"
    );
}

#[test]
fn the_process_note_counts_the_tracks_of_each_signal_layer() {
    // Issue #1589: the note says what the routed copper has, not that there is none yet.
    let mut board = six_layer_board();
    let at = |x: f64| Pt::new(x, 0.0);
    for (layer, width, n) in [
        (LayerId::Inner(2), 0.09, 3),
        (LayerId::Top, 0.09, 2),
        (LayerId::Inner(3), 0.2, 0),
    ] {
        for i in 0..n {
            let x = f64::from(i);
            board
                .tracks
                .push(Track::straight("GND", layer, at(x), at(x + 1.0), width));
        }
    }
    let note = board.process_note();
    assert!(
        note.contains("In2.Cu is a signal layer, with 3 tracks, In3.Cu is a signal layer, with no tracks, In4.Cu is a plane on 3V3"),
        "{note}"
    );
    board.tracks.retain(|t| t.layer != LayerId::Inner(2));
    board.tracks.push(Track::straight(
        "GND",
        LayerId::Inner(2),
        at(0.0),
        at(1.0),
        0.09,
    ));
    assert!(
        board
            .process_note()
            .contains("In2.Cu is a signal layer, with 1 track,"),
        "{}",
        board.process_note()
    );
}

#[test]
fn the_impedance_notes_quote_each_track_width_in_use_on_a_layer() {
    // Issue #1589: every track here is 0.09 mm (and one is 0.2 mm), and the board's own
    // track width is 0.14 mm: the notes quote 0.09 mm and 0.2 mm, not the board's width.
    let mut board = six_layer_board();
    board.placed.designed.rules.track_width = 0.14;
    let at = |x: f64| Pt::new(x, 0.0);
    for (layer, width, n) in [
        (LayerId::Inner(2), 0.09, 2),
        (LayerId::Inner(2), 0.2, 1),
        (LayerId::Top, 0.09, 1),
    ] {
        for i in 0..n {
            let x = f64::from(i);
            board
                .tracks
                .push(Track::straight("GND", layer, at(x), at(x + 1.0), width));
        }
    }
    assert_eq!(
        board.track_widths_on(LayerId::Inner(2)),
        [(0.09, 2), (0.2, 1)]
    );
    let extras = board.process_extras();
    let line = |layer: &str| {
        extras
            .iter()
            .find(|l| l.trim_start().starts_with(&format!("{layer}: ")))
            .unwrap_or_else(|| panic!("{layer}: {extras:?}"))
    };
    let in2 = line("In2.Cu");
    assert!(
        in2.contains("the 0.09 mm track (2 tracks) is ")
            && in2.contains("the 0.2 mm track (1 track) is ")
            && !in2.contains("0.14 mm"),
        "{in2}"
    );
    let front = line("F.Cu");
    assert!(
        front.contains("the 0.09 mm track (1 track) is ") && !front.contains("0.14 mm"),
        "{front}"
    );
    // A layer with no track says so and quotes the router's default width.
    let in3 = line("In3.Cu");
    assert!(
        in3.contains("no tracks on it; the router's default 0.14 mm track would be "),
        "{in3}"
    );
    assert!(
        !extras
            .iter()
            .any(|l| l.contains("impedance of the router's")),
        "{extras:?}"
    );
}

#[test]
fn the_inner_layers_of_a_four_layer_board_are_planes_on_the_nets_the_board_named() {
    let board = four_layer_board();
    let planes: Vec<(&str, &str)> = board
        .placed
        .designed
        .planes
        .iter()
        .map(|p| (p.layer.name(), p.net.as_str()))
        .collect();
    assert_eq!(planes, [("In1.Cu", "GND"), ("In2.Cu", "3V3")]);
    assert!(board.placed.designed.rules.plane_clearance >= board.placed.designed.rules.clearance);
    let two = led_board();
    assert_eq!(two.placed.designed.planes, vec![]);
}

#[test]
fn a_plane_on_a_net_the_design_does_not_have_names_the_layer_and_the_net() {
    // The design's supply net is called VCC, not 3V3.
    let mut design = four_layer_design();
    design.nets[1].name = "VCC".into();
    let text = crate::stage::ToPlace::of(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &fixtures(),
        &PlaceOptions::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        text.contains("In2.Cu is a plane on the net `3V3`")
            && text.contains("`LedExample` has no net of that name"),
        "{text}"
    );
}

#[test]
fn the_process_note_says_which_net_each_plane_is() {
    let board = four_layer_board();
    let note = board.process_note();
    assert!(
        note.contains(
            "4 layers (In1.Cu is a plane on GND, In2.Cu is a plane on 3V3), 1.6 mm thick"
        ),
        "{note}"
    );
    assert!(note.contains("track 0.09 mm"), "{note}");
    let two = led_board();
    assert!(two.process_note().contains("; 2 layers, 1.6 mm thick"));
}

#[test]
fn a_design_with_no_process_is_refused_with_what_to_add() {
    let mut design = led_design();
    design.process = None;
    let text = crate::stage::ToPlace::of(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &fixtures(),
        &PlaceOptions::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        text.contains("`LedExample` does not say how it is made"),
        "{text}"
    );
    assert!(text.contains(".process: TwoLayer"), "{text}");
    assert!(text.contains("import std::mfg::jlcpcb::TwoLayer"), "{text}");
}

#[test]
fn a_board_that_has_not_chosen_a_thickness_says_the_range() {
    let mut design = led_design();
    design.process.as_mut().unwrap().stackup.thickness = (0.4, 2.0);
    let text = crate::stage::ToPlace::of(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &fixtures(),
        &PlaceOptions::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(text.contains("offers 0.4 mm to 2 mm"), "{text}");
    assert!(
        text.contains(".process.stackup.thickness &= 1.6mm"),
        "{text}"
    );
}

#[test]
fn builds_a_board_from_a_design() {
    let board = led_board();
    assert_eq!(board.placed.designed.name, "LedExample");
    let refs: Vec<&str> = board
        .placed
        .parts()
        .map(|p| p.part.refdes.as_str())
        .collect();
    assert_eq!(refs, ["D1", "J1", "R1"]);
    assert_eq!(
        board.placed().part("D1").unwrap().library_id,
        "LED_SMD:LED_0603_1608Metric"
    );
    assert_eq!(board.placed().part("R1").unwrap().value, "300");
    assert_eq!(board.placed.designed.nets.len(), 3);
    assert_eq!(
        board.designed().net_of("R1", "2").unwrap().name,
        "net-led.anode"
    );
    assert!(board.designed().net_of("R1", "9").is_none());
}

#[test]
fn the_placed_led_board_is_a_valid_placement() {
    assert_eq!(led_board().placed().check_placement(), vec![]);
}

#[test]
fn a_part_on_the_back_is_the_footprint_in_a_mirror_with_its_pads_on_the_back_layer() {
    let board = led_board();
    let mut front = board.placed().part("R1").unwrap();
    front.pose.set_rotation(0.0);
    let pad2 = front.footprint.pads_numbered("2").next().unwrap().clone();
    let mut r1 = front;
    r1.pose.set_at_mm(Pt::new(10.0, 10.0));
    r1.pose.set_rotation(0.0);
    let before = r1.pad_centre(&pad2);
    r1.pose.side = Side::Back;
    let after = r1.pad_centre(&pad2);
    // Pad 2 is on the right of the footprint; on the back it is on the left.
    assert!((before.x - 10.0) > 0.0 && (after.x - 10.0) < 0.0);
    assert!((before.x - 10.0 + (after.x - 10.0)).abs() < 1e-9 && before.y == after.y);
    assert_eq!(r1.pad_layers(&pad2), (false, true));
    assert_eq!(front.pad_layers(&pad2), (true, false));
    assert_eq!(r1.pad_bounds(&pad2).centre().x, after.x);
    assert_eq!(r1.courtyard().width(), front.courtyard().width());
    // Turned by 90 degrees, the mirrored pad is where the mirror and the turn put it.
    r1.pose.set_rotation(90.0);
    let turned = r1.pad_centre(&pad2);
    assert!(close(
        turned,
        Pt::new(10.0 + (after.y - 10.0), 10.0 - (after.x - 10.0))
    ));
    assert_eq!(r1.pad_angle(&pad2), 90.0 - pad2.angle);
}

#[test]
fn courtyards_of_opposite_faces_may_overlap_unless_one_part_has_a_hole() {
    let mut board = led_board();
    let d1 = board.placed().part("D1").unwrap().pose.at_mm();
    {
        let r1 = board.placed.pose_mut("R1").unwrap();
        r1.set_at_mm(d1);
        r1.side = Side::Back;
    }
    assert_eq!(board.placed().check_placement(), vec![]);
    // The same place on the same face is an overlap.
    board.placed.pose_mut("R1").unwrap().side = Side::Front;
    assert!(board.placed().check_placement().iter().any(|p| matches!(
        p,
        PlacementProblem::Overlap { a, b, pins: None, .. } if a == "D1" && b == "R1"
    )));
    // A header has holes through the board, so a part on the other face under it clashes.
    let j1 = board.placed().part("J1").unwrap().pose.at_mm();
    let r1 = board.placed.pose_mut("R1").unwrap();
    r1.set_at_mm(j1);
    r1.side = Side::Back;
    assert!(board.placed().check_placement().iter().any(|p| matches!(
        p, PlacementProblem::Overlap { a, b, .. } if (a == "J1" && b == "R1") || (a == "R1" && b == "J1")
    )));
}

/// A plug-in module's footprint as a library draws it: two courtyard rectangles, each
/// 2.4 x 20.5 mm and 22 mm apart, and a row of five pads inside each. `extra` is more
/// footprint text (a pad, a drawing).
fn two_row_module(extra: &str) -> crate::footprint::Footprint {
    let mut text = String::from("(footprint \"Module\"\n");
    for (x, first) in [(0.0, 1), (22.0, 6)] {
        for k in 0..5 {
            text += &format!(
                "(pad \"{}\" smd rect (at {x} {}) (size 1.5 1.5) (layers \"F.Cu\" \"F.Mask\"))\n",
                first + k,
                -4.0 + 2.0 * k as f64
            );
        }
    }
    text += "(fp_rect (start -1.2 -10.25) (end 1.2 10.25) (layer \"F.CrtYd\"))\n";
    text += "(fp_rect (start 20.8 -10.25) (end 23.2 10.25) (layer \"F.CrtYd\"))\n";
    text += extra;
    text += ")";
    crate::footprint::Footprint::parse("T:Module", &text).unwrap()
}

/// A test point: a 1.5 mm pad in a 2.5 x 2.5 mm courtyard.
fn test_point() -> crate::footprint::Footprint {
    crate::footprint::Footprint::parse(
        "T:TestPoint",
        r#"(footprint "TestPoint"
            (pad "1" smd rect (at 0 0) (size 1.5 1.5) (layers "F.Cu" "F.Mask"))
            (fp_rect (start -1.25 -1.25) (end 1.25 1.25) (layer "F.CrtYd")))"#,
    )
    .unwrap()
}

/// The LED board with D1 the module and R1 the test point at `at`, in a 60 x 40 mm outline.
fn module_and_test_point(module: crate::footprint::Footprint, at: Pt) -> crate::stage::Routed {
    let mut board = led_board();
    board.placed.designed.outline = Rect::new(Pt::new(20.0, 20.0), Pt::new(80.0, 60.0));
    for (p, pose) in board
        .placed
        .designed
        .parts
        .iter_mut()
        .zip(&mut board.placed.poses)
    {
        match p.refdes.as_str() {
            "D1" => {
                p.footprint = module.clone();
                pose.set_at_mm(Pt::new(30.0, 40.0));
            }
            "R1" => {
                p.footprint = test_point();
                pose.set_at_mm(at);
            }
            _ => pose.set_at_mm(Pt::new(70.0, 30.0)),
        }
    }
    board
}

fn overlaps_d1_r1(board: &crate::stage::Routed) -> Vec<f64> {
    board
        .placed()
        .check_placement()
        .iter()
        .filter_map(|p| match p {
            PlacementProblem::Overlap { a, b, area, .. } if a == "D1" && b == "R1" => Some(*area),
            _ => None,
        })
        .collect()
}

#[test]
fn a_part_stands_between_two_courtyard_rectangles_of_another() {
    // The test point is 2.5 mm wide in the 17.6 mm between the module's two rectangles.
    let mut board = module_and_test_point(two_row_module(""), Pt::new(41.0, 40.0));
    assert_eq!(board.placed().check_placement(), vec![]);
    // The box round both rectangles (what the check counted before) is a 6.25 mm2 overlap.
    for p in &mut board.placed.designed.parts {
        p.footprint.courtyard_shapes = vec![p.footprint.courtyard];
    }
    assert_eq!(overlaps_d1_r1(&board), vec![6.25]);
}

#[test]
fn a_part_on_a_pad_of_a_part_with_two_courtyards_is_still_refused() {
    // On a pad of the first row, which is inside the first rectangle.
    let board = module_and_test_point(two_row_module(""), Pt::new(30.0, 38.0));
    let areas = overlaps_d1_r1(&board);
    // The rectangle is 2.4 mm wide, and the test point's courtyard 2.5 mm tall inside it.
    assert!(
        areas.len() == 1 && (areas[0] - 6.0).abs() < 1e-6,
        "{areas:?}"
    );
    // Touching the rectangle is not overlapping.
    let board = module_and_test_point(two_row_module(""), Pt::new(32.45, 40.0));
    assert_eq!(overlaps_d1_r1(&board), Vec::<f64>::new());
}

#[test]
fn a_pad_outside_every_courtyard_shape_is_kept_clear_as_copper() {
    // A pad in the middle of the module that no rectangle covers: a part on it overlaps,
    // and one beside it, between the rectangles, does not.
    let pad = r#"(pad "11" smd rect (at 11 0) (size 1.5 1.5) (layers "F.Cu" "F.Mask"))"#;
    let on_it = module_and_test_point(two_row_module(pad), Pt::new(41.0, 40.0));
    assert_eq!(overlaps_d1_r1(&on_it).len(), 1);
    let beside = module_and_test_point(two_row_module(pad), Pt::new(41.0, 46.0));
    assert_eq!(beside.placed().check_placement(), vec![]);
}

#[test]
fn two_parts_placed_by_an_import_may_share_courtyard_area_and_are_said_apart() {
    let mut board = led_board();
    let d1 = board.placed().part("D1").unwrap().pose.at_mm();
    let shifted = Pt::new(d1.x + 0.3, d1.y);
    board.placed.pose_mut("R1").unwrap().set_at_mm(shifted);
    let overlap = |p: &PlacementProblem| matches!(p, PlacementProblem::Overlap { a, b, .. } if a == "D1" && b == "R1");
    assert!(board.placed().check_placement().iter().any(overlap));
    // One of them where an imported board has it is not enough.
    board.placed.imported.insert("R1".into());
    assert!(board.placed().check_placement().iter().any(overlap));
    assert!(board.placed().imported_overlaps().is_empty());
    // Both: the check leaves it out, and it is said apart.
    board.placed.imported.insert("D1".into());
    assert!(!board.placed().check_placement().iter().any(overlap));
    assert!(board.placed().imported_overlaps().iter().any(overlap));
}

#[test]
fn an_overlap_names_both_members_by_path_with_the_designator_and_by_how_much() {
    let mut board = led_board();
    for p in &mut board.placed.designed.parts {
        p.path = match p.refdes.as_str() {
            "D1" => "status.led".into(),
            "R1" => "status.limit".into(),
            _ => String::new(),
        };
    }
    let r1 = board.placed().part("R1").unwrap().pose.at_mm();
    let d1 = board.placed.pose_mut("D1").unwrap();
    d1.set_at_mm(r1);
    let (a, b) = (
        board.placed().part("D1").unwrap(),
        board.placed().part("R1").unwrap(),
    );
    let (ca, cb) = (a.courtyard(), b.courtyard());
    let shared = (ca.max.x.min(cb.max.x) - ca.min.x.max(cb.min.x))
        * (ca.max.y.min(cb.max.y) - ca.min.y.max(cb.min.y));
    let text: Vec<String> = board
        .placed()
        .check_placement()
        .iter()
        .filter(|p| matches!(p, PlacementProblem::Overlap { .. }))
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        text,
        vec![format!(
            "the courtyards of `status.led` (D1) and `status.limit` (R1) overlap by {shared:.2} mm2"
        )]
    );
    // A part with no path is named by its designator alone.
    assert_eq!(member("", "J1"), "J1");
    assert_eq!(member("conn", "J1"), "`conn` (J1)");
}

#[test]
fn every_placement_check_message_names_the_member_by_path_with_the_designator() {
    let text = |p: PlacementProblem| p.to_string();
    let (r, path) = (|| "R3".to_string(), || "stage.r3".to_string());
    assert_eq!(
        text(PlacementProblem::InKeepout {
            refdes: r(),
            path: path(),
            keepout: "lid".into()
        }),
        "`stage.r3` (R3) overlaps the keepout `lid`, which forbids parts"
    );
    assert_eq!(
        text(PlacementProblem::PadInKeepout {
            refdes: r(),
            path: path(),
            keepout: "lid".into()
        }),
        "a pad of `stage.r3` (R3) is inside the keepout `lid`, which forbids tracks, so none can reach it"
    );
    // The room a mounting hole keeps for its screw head is called the head, not a keepout.
    assert_eq!(
        text(PlacementProblem::InKeepout {
            refdes: r(),
            path: path(),
            keepout: "mount.h1.head_diameter".into()
        }),
        "`stage.r3` (R3) overlaps the screw head of `mount.h1`, which forbids parts"
    );
    assert_eq!(
        text(PlacementProblem::PadInKeepout {
            refdes: r(),
            path: path(),
            keepout: "mount.h1.head_diameter".into()
        }),
        "a pad of `stage.r3` (R3) is inside the screw head of `mount.h1`, which forbids tracks, so none can reach it"
    );
    assert_eq!(
        text(PlacementProblem::InCutout {
            refdes: r(),
            path: path(),
            cutout: "slot".into()
        }),
        "`stage.r3` (R3) overlaps the cutout `slot`"
    );
    assert_eq!(
        text(PlacementProblem::PadNearCutout {
            refdes: r(),
            path: path(),
            cutout: "slot".into(),
            distance: 0.12
        }),
        "a pad of `stage.r3` (R3) is 0.12 mm from the edge of the cutout `slot`"
    );
    assert_eq!(
        text(PlacementProblem::PadNearEdge {
            refdes: r(),
            path: path(),
            distance: 0.12
        }),
        "a pad of `stage.r3` (R3) is 0.12 mm from the board edge"
    );
    assert_eq!(
        text(PlacementProblem::PadNearEdge {
            refdes: r(),
            path: path(),
            distance: -0.5
        }),
        "a pad of `stage.r3` (R3) is 0.50 mm outside the board edge"
    );
    assert_eq!(
        text(PlacementProblem::HoleTooNear {
            refdes: "J1".into(),
            path: "conn".into(),
            other_path: path(),
            pad: "1".into(),
            other: r(),
            other_pad: "2".into(),
            to: HoleNeighbour::Copper,
            distance: 0.1,
            least: 0.2
        }),
        "a hole of `conn` (J1) (pad 1) is 0.10 mm from the copper of `stage.r3` (R3) (pad 2), under the process's clearance of 0.2 mm"
    );
    assert_eq!(
        text(PlacementProblem::TooTall {
            refdes: r(),
            path: path(),
            keepout: "lid".into(),
            height: 3.0,
            limit: 2.0,
            growth: 0.0,
            side: Side::Front,
            at: (1.0, 2.0)
        }),
        "`stage.r3` (R3) stands 3.00 mm tall on the top face, and the keepout `lid` allows 2.00 mm there (1.00 mm too tall), where its body is, around (1.0, 2.0) mm from the board's top left corner"
    );
    // A part that states a `.height_growth` is checked grown, and the finding says so (issue
    // #1263).
    assert_eq!(
        text(PlacementProblem::TooTall {
            refdes: r(),
            path: path(),
            keepout: "lid".into(),
            height: 2.5,
            limit: 2.0,
            growth: 0.75,
            side: Side::Front,
            at: (1.0, 2.0)
        }),
        "`stage.r3` (R3) stands 2.50 mm tall on the top face when grown (its 1.75 mm height with its 0.75 mm `.height_growth` added), and the keepout `lid` allows 2.00 mm there (0.50 mm too tall), where its body is, around (1.0, 2.0) mm from the board's top left corner"
    );
    assert!(
        text(PlacementProblem::OutsideOutline {
            refdes: r(),
            path: path(),
            past: vec![(Edge::Left, 0.5)],
            stated: Vec::new(),
            by: String::new(),
            cut: None,
            at: None,
            near: None,
        })
        .starts_with("`stage.r3` (R3) is not wholly inside the board outline: its courtyard is 0.50 mm past the left edge")
    );
    // On a polygon outline the message says where, by the side or corner of the box.
    assert_eq!(
        text(PlacementProblem::OutsideOutline {
            refdes: r(),
            path: path(),
            past: Vec::new(),
            stated: Vec::new(),
            by: String::new(),
            cut: Some(0.41),
            at: Some((34.6, 59.8)),
            near: Some("bottom right corner"),
        }),
        "`stage.r3` (R3) is not wholly inside the board outline: its courtyard is 0.41 mm past the outline's edge by the bottom right corner of the outline's box, at (34.6, 59.8) mm from the board's top left corner"
    );
    assert_eq!(
        HeightUnchecked {
            refdes: r(),
            path: path(),
            keepout: "lid".into(),
            limit: 2.0,
            side: Side::Front,
            standard: None,
            growth: 0.0,
        }
        .to_string(),
        "height of `stage.r3` (R3) is unchecked: the keepout `lid` limits parts on the top face to 2.00 mm and the part states no height (say `.stage.r3.height &= 8mm`, with the real number)"
    );
    // A growth is added to a package standard's height, and the message says so (issue #1263).
    let standard = crate::standard_height::StandardHeight {
        standard: "JEDEC MS-012",
        max: 1.75,
        drawing: "TI D0008A",
    };
    assert_eq!(
        HeightUnchecked {
            refdes: r(),
            path: path(),
            keepout: "lid".into(),
            limit: 2.0,
            side: Side::Front,
            standard: Some(standard),
            growth: 0.5,
        }
        .to_string(),
        "height of `stage.r3` (R3) is unchecked: the keepout `lid` limits parts on the top face to 2.00 mm, the part states no height, and its package standard (JEDEC MS-012) allows up to 1.75 mm with its 0.50 mm `.height_growth` added, so a part in that package may or may not fit (say `.stage.r3.height &= 1mm`, with the real number from its datasheet)"
    );
    assert_eq!(
        StandardPass {
            refdes: r(),
            path: path(),
            keepout: "lid".into(),
            limit: 3.0,
            side: Side::Front,
            standard,
            growth: 0.5,
        }
        .to_string(),
        "`stage.r3` (R3) fits the 3.00 mm the keepout `lid` allows on the top face by its package standard (JEDEC MS-012, drawing TI D0008A, at most 1.75 mm with its 0.50 mm `.height_growth` added), not by a height of its own: the design states none and its catalog row has none"
    );
    assert!(
        Hang {
            refdes: r(),
            path: path(),
            edge: Edge::Left,
            by: 0.5,
            stated: "the requirement".into()
        }
        .to_string()
        .starts_with("`stage.r3` (R3) hangs over the left edge: its courtyard is 0.50 mm past it")
    );
}

#[test]
fn the_check_finds_overlaps_and_parts_off_the_board() {
    let mut board = led_board();
    let r1 = board.placed().part("R1").unwrap().pose.at_mm();
    let d1 = board.placed.pose_mut("D1").unwrap();
    d1.set_at_mm(r1 + Pt::new(0.5, 0.0));
    let j1 = board.placed.pose_mut("J1").unwrap();
    j1.set_at_mm(Pt::new(1000.0, 0.0));
    let problems = board.placed().check_placement();
    assert!(problems.iter().any(|p| matches!(
        p,
        PlacementProblem::Overlap { a, b, pins: None, .. } if a == "D1" && b == "R1"
    )));
    assert!(problems.iter().any(|p| matches!(
        p,
        PlacementProblem::OutsideOutline { refdes, .. } if refdes == "J1"
    )));
    assert!(matches!(
        problems.last(),
        Some(PlacementProblem::PadNearEdge { refdes, .. }) if refdes == "J1"
    ));
    assert_eq!(problems.len(), 3);
}

/// The led board with `refdes` moved so that its courtyard's right side is `past` mm past
/// the right edge (negative: inside it), and what `check_placement` says of that part.
fn moved_past_the_right_edge(refdes: &str, past: f64) -> crate::stage::Routed {
    let mut board = led_board();
    let edge = board.placed.designed.outline.max.x;
    let right = board.placed.part(refdes).unwrap().courtyard().max.x;
    let part = board.placed.pose_mut(refdes).unwrap();
    part.move_mm(Pt::new(edge + past - right, 0.0));
    board
}

fn about(board: &crate::stage::Routed, refdes: &str) -> Vec<PlacementProblem> {
    board
        .placed()
        .check_placement()
        .into_iter()
        .filter(|p| match p {
            PlacementProblem::OutsideOutline { refdes: r, .. }
            | PlacementProblem::PadNearEdge { refdes: r, .. } => r == refdes,
            _ => false,
        })
        .collect()
}

fn stated(edge: Edge) -> Overhang {
    let mut edges = crate::overhang::Edges::default();
    edges.set(edge);
    Overhang::Stated {
        edges,
        says: "`j1.place.right (a.nsm:3)` allows at least 36 mm".into(),
    }
}

#[test]
fn a_courtyard_past_an_edge_nobody_stated_is_outside_and_says_how_far() {
    let board = moved_past_the_right_edge("J1", 0.5);
    let found = about(&board, "J1");
    assert_eq!(found.len(), 1, "{found:?}");
    let text = found[0].to_string();
    let path = &board.placed().part("J1").unwrap().path;
    assert_eq!(
        text,
        format!(
            "J1 is not wholly inside the board outline: its courtyard is 0.50 mm past the right edge, and the design does not say it may hang over an edge; to allow it past the right edge, require the body to reach it, for example `.{path}.place.right >= outline.width`"
        )
    );
}

#[test]
fn a_courtyard_past_the_edge_the_design_states_is_not_reported_and_one_past_another_is() {
    let mut board = moved_past_the_right_edge("J1", 0.5);
    board
        .placed
        .designed
        .overhang
        .insert("J1".into(), stated(Edge::Right));
    assert_eq!(
        about(&board, "J1"),
        vec![],
        "a stated overhang is not a finding"
    );
    assert_eq!(board.placed().hangs().len(), 1);
    assert!((board.placed().hangs()[0].by - 0.5).abs() < 1e-6);
    // Stating another edge does not help.
    board
        .placed
        .designed
        .overhang
        .insert("J1".into(), stated(Edge::Bottom));
    let found = about(&board, "J1");
    assert_eq!(found.len(), 1, "{found:?}");
    let text = found[0].to_string();
    assert!(
        text.contains("its courtyard is 0.50 mm past the right edge")
            && text.contains("the design says it may hang over only the bottom edge (`j1.place.right (a.nsm:3)` allows at least 36 mm)"),
        "{text}"
    );
}

#[test]
fn a_pad_outside_is_a_finding_even_where_the_overhang_is_stated() {
    // The header's pads are 0.95 mm inside its courtyard's right side.
    let mut board = moved_past_the_right_edge("J1", 2.0);
    board
        .placed
        .designed
        .overhang
        .insert("J1".into(), stated(Edge::Right));
    let found = about(&board, "J1");
    assert_eq!(found.len(), 1, "{found:?}");
    let text = found[0].to_string();
    assert!(
        text.starts_with("a pad of J1 is ") && text.ends_with(" mm outside the board edge"),
        "{text}"
    );
    // Just far enough in that the copper keeps the process's space from the edge.
    let mut board =
        moved_past_the_right_edge("J1", 0.95 - board.placed.designed.rules.copper_to_edge);
    board
        .placed
        .designed
        .overhang
        .insert("J1".into(), stated(Edge::Right));
    assert_eq!(about(&board, "J1"), vec![]);
}

#[test]
fn a_stated_overhang_overlaps_other_parts_only_inside_the_outline() {
    let mut board = moved_past_the_right_edge("R1", 1.0);
    board
        .placed
        .designed
        .overhang
        .insert("R1".into(), stated(Edge::Right));
    board
        .placed
        .designed
        .overhang
        .insert("D1".into(), stated(Edge::Right));
    let overlaps = |board: &crate::stage::Routed| {
        board
            .placed()
            .check_placement()
            .into_iter()
            .filter(|p| matches!(p, PlacementProblem::Overlap { .. }))
            .count()
    };
    // D1 is put on R1, so that their courtyards share the area beyond the edge only.
    let edge = board.placed.designed.outline.max.x;
    let r1 = board.placed().part("R1").unwrap().courtyard();
    let c = board.placed.part("D1").unwrap().courtyard();
    let d1 = board.placed.pose_mut("D1").unwrap();
    let at = d1.at_mm();
    d1.set_at_mm(Pt::new(at.x + edge - c.min.x, at.y + r1.min.y - c.min.y));
    assert_eq!(overlaps(&board), 0, "the shared area is beyond the edge");
    // One that reaches into the board overlaps there.
    let d1 = board.placed.pose_mut("D1").unwrap();
    d1.set_at_mm(d1.at_mm() - Pt::new(0.4, 0.0));
    assert_eq!(overlaps(&board), 1);
}

#[test]
fn a_pad_too_near_the_edge_is_found() {
    let near_edge = |board: &crate::stage::Routed| -> Vec<PlacementProblem> {
        board
            .placed()
            .check_placement()
            .into_iter()
            .filter(|p| matches!(p, PlacementProblem::PadNearEdge { .. }))
            .collect()
    };
    let mut board = led_board();
    assert_eq!(board.placed().check_placement(), vec![]);
    // The leftmost pad of the board, wherever the placer put it.
    let (leftmost, left) = board
        .placed
        .parts()
        .flat_map(|p| {
            p.part
                .footprint
                .pads
                .iter()
                .map(move |pad| (p.refdes.clone(), p.pad_bounds(pad).min.x))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    board.placed.designed.outline.min.x = left - 0.1;
    // Every part whose leftmost pad is as far left as that one is too near the edge.
    let problems = near_edge(&board);
    assert!(!problems.is_empty());
    let mut found = false;
    for problem in &problems {
        match problem {
            PlacementProblem::PadNearEdge {
                refdes, distance, ..
            } => {
                assert!(
                    (distance - 0.1).abs() < 1e-9,
                    "{refdes} is {distance} mm off"
                );
                found |= *refdes == leftmost;
            }
            other => panic!("{other}"),
        }
    }
    assert!(found, "{leftmost} is not named: {problems:?}");
    board.placed.designed.outline.min.x = left - board.placed.designed.rules.copper_to_edge;
    assert_eq!(near_edge(&board), vec![], "exactly the rule is allowed");
}

/// A round pad of a mounting hole in a rounded corner is measured as the circle it is: its
/// box corner is nearly at the arc (0.05 mm), the copper is 1.09 mm from it.
#[test]
fn a_round_pad_near_a_rounded_corner_is_measured_as_a_circle() {
    let mut board = led_board();
    board.placed.designed.outline = Rect {
        min: Pt::new(0.0, 0.0),
        max: Pt::new(50.0, 50.0),
    };
    board.placed.designed.corner_radius = 5.0;
    let part = board.placed.designed.parts[0].clone();
    let mut pad = part.footprint.pads[0].clone();
    pad.shape = crate::footprint::PadShape::Circle;
    pad.width = 5.0;
    pad.height = 5.0;
    pad.at = Pt::new(0.0, 0.0);
    pad.extent = None;
    let part = PartAt::new(
        &part,
        Pose {
            at: crate::board::NmPt::of_mm(Pt::new(4.0, 4.0)),
            ..board.placed.poses[0]
        },
    );
    let circle = board.designed().pad_edge_distance(&part, &pad);
    let by_box = board.designed().edge_distance(&part.pad_bounds(&pad));
    let expected = 5.0 - 2f64.sqrt() - 2.5;
    assert!((circle - expected).abs() < 1e-9, "{circle}");
    assert!(by_box < 0.06, "{by_box}");
    // A pad that is not round is still measured by its box.
    pad.shape = crate::footprint::PadShape::Rect;
    assert!((board.designed().pad_edge_distance(&part, &pad) - by_box).abs() < 1e-9);
}

fn close(a: Pt, b: Pt) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn a_rotated_part_moves_its_pads_and_courtyard() {
    let board = led_board();
    let mut r1 = board.placed().part("R1").unwrap();
    r1.pose.set_at_mm(Pt::new(10.0, 10.0));
    r1.pose.set_rotation(0.0);
    let pad2 = r1.footprint.pads[1].clone();
    assert!(close(r1.pad_centre(&pad2), Pt::new(10.51, 10.0)));
    assert!((r1.courtyard().width() - 1.86).abs() < 1e-9);
    r1.pose.set_rotation(90.0);
    assert!(close(r1.pad_centre(&pad2), Pt::new(10.0, 9.49)));
    assert_eq!(r1.pad_angle(&pad2), 90.0);
    assert!((r1.courtyard().height() - 1.86).abs() < 1e-9);
}

#[test]
fn the_placer_and_the_fab_check_measure_one_body_for_a_footprint_with_no_courtyard() {
    // #457: a footprint that draws neither a courtyard nor a fabrication layer, on the
    // back and turned, with pads off its origin. The placer's body (`PartAt::body`) and
    // the one the fab check measures on the written board are one box, at a right angle
    // and at any other.
    use netsmith_geom::{Constraint, ConstraintMeasure, Constraints};
    let mut board = led_board();
    let bare = crate::footprint::Footprint::parse(
        "T:Fingers",
        r#"(footprint "Fingers"
            (property "Reference" "REF**" (at 0 -3 0) (layer "F.SilkS"))
            (pad "1" connect rect (at 0 0.55) (size 0.7 3.2) (layers "F.Cu" "F.Mask"))
            (pad "2" connect rect (at -1 0) (size 0.7 4.3) (layers "F.Cu" "F.Mask")))"#,
    )
    .unwrap();
    assert!(bare.body_is_courtyard);
    for rotation in [90.0, 30.0] {
        let r1 = board.placed.designed.part_mut("R1").unwrap();
        r1.footprint = bare.clone();
        let r1 = board.placed.pose_mut("R1").unwrap();
        r1.side = Side::Back;
        r1.set_at_mm(Pt::new(15.0, 12.0));
        r1.set_rotation(rotation);
        let placer = board.placed.part("R1").unwrap().body();
        let o = board.placed.designed.outline.min;
        let want = |measure| Constraint {
            id: "r1".into(),
            source: "t.nsm:1".into(),
            parts: vec!["R1".into()],
            measure,
            lo: f64::NEG_INFINITY,
            hi: f64::INFINITY,
        };
        let constraints = Constraints {
            list: vec![
                want(ConstraintMeasure::Left),
                want(ConstraintMeasure::Right),
                want(ConstraintMeasure::Top),
                want(ConstraintMeasure::Bottom),
            ],
            sides: Vec::new(),
            relations: Vec::new(),
            distances: Vec::new(),
            one_layer: Vec::new(),
            severity: netsmith_geom::DrcSeverity::Error,
        };
        let art = netsmith_geom::Artwork::parse(&board.kicad_pcb()).unwrap();
        let checked: Vec<f64> = constraints
            .measure(&art)
            .iter()
            .map(|m| m.measured.unwrap_or_else(|| panic!("{}", m.message)))
            .collect();
        let expected = [
            placer.min.x - o.x,
            placer.max.x - o.x,
            placer.min.y - o.y,
            placer.max.y - o.y,
        ];
        for (c, e) in checked.iter().zip(expected) {
            assert!(
                (c - e).abs() < 1e-6,
                "turned {rotation}: the check measures {checked:?} and the placer {expected:?}"
            );
        }
    }
}

#[test]
fn a_net_that_names_a_missing_pad_says_which() {
    let mut design = led_design();
    design.nets[0].pins[0].pin = "7".into();
    let err = crate::stage::ToPlace::of(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &fixtures(),
        &PlaceOptions::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "net GND joins pad 7 of D1, but footprint LED_SMD:LED_0603_1608Metric has only pads 1, 2"
    );
}

#[test]
fn a_part_with_no_footprint_is_named() {
    let mut design = led_design();
    design.parts[2].kind = "Gizmo".into();
    let err = crate::stage::ToPlace::of(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &fixtures(),
        &PlaceOptions::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "R1: there is no KiCad symbol for a `Gizmo` yet"
    );
}

#[test]
fn a_missing_library_file_names_the_footprint_and_path() {
    let empty = FootprintLibrary::at("/nonexistent/footprints");
    let text = crate::stage::ToPlace::of(
        &led_design(),
        &netsmith_kicad::Mapping::standard(),
        &empty,
        &PlaceOptions::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(text.starts_with("D1: footprint `LED_SMD:LED_0603_1608Metric` not found"));
    assert!(text.contains("/nonexistent/footprints/LED_SMD.pretty/LED_0603_1608Metric.kicad_mod"));
}

#[test]
fn what_the_design_prints_on_the_silkscreen_is_what_a_part_shows() {
    use netsmith_core::{PartSilk, SilkPrint};
    let mut design = led_design();
    design.features.silks = vec![
        PartSilk {
            path: "r1".into(),
            print: SilkPrint::Nothing,
        },
        PartSilk {
            path: "j1".into(),
            print: SilkPrint::Text("PWR 5V".into()),
        },
    ];
    for part in &mut design.parts {
        part.path = part.refdes.to_lowercase();
    }
    let board = unplaced_board(&design);
    let rules = &board.placed.designed.rules;
    let r1 = board.placed().part("R1").unwrap();
    assert_eq!((r1.silk_text(), &r1.silk), (None, &Silk::Nothing));
    let j1 = board.placed().part("J1").unwrap();
    assert_eq!(j1.silk_text(), Some("PWR 5V"));
    let d1 = board.placed().part("D1").unwrap();
    assert_eq!((d1.silk_text(), &d1.silk), (Some("D1"), &Silk::Designator));
    // The text is as wide as its letters, not as the designator's.
    let expected = 6.0 * j1.text_height(rules) * 0.95 + rules.min_text_thickness;
    assert!((j1.text_width(rules) - expected).abs() < 1e-9);
    let expected = 2.0 * d1.text_height(rules) * 0.95 + rules.min_text_thickness;
    assert!((d1.text_width(rules) - expected).abs() < 1e-9);
}

/// A slot turned with its pad and its part, in a hole off its pad's centre: the file's
/// `(at ...)` is the hole, the copper is off it by the drill's offset turned with the pad.
const OFFSET_SLOT: &str = r#"(footprint "Slot"
    (pad "1" thru_hole oval (at 2 1 30) (size 2.4 1.2) (drill oval 1.6 0.6 (offset 0.3 0))
        (layers "*.Cu" "*.Mask")))"#;

#[test]
fn a_slot_lies_at_its_pads_and_parts_turn_and_its_hole_is_off_the_copper_by_the_offset() {
    let footprint = crate::footprint::Footprint::parse("L:Slot", OFFSET_SLOT).unwrap();
    let board = led_board();
    let mut fp = board.placed.designed.parts[0].clone();
    fp.footprint = footprint;
    let mut part = PartAt::new(
        &fp,
        Pose {
            at: crate::board::NmPt::of_mm(Pt::new(10.0, 10.0)),
            turn: crate::board::micro_degrees(45.0),
            ..board.placed.poses[0]
        },
    );
    let pad = part.footprint.pads[0].clone();
    // The copper is the hole plus the offset turned by the pad's 30 degrees.
    let file_at = Pt::new(2.0, 1.0);
    assert!(close(pad.at, file_at + Pt::new(0.3, 0.0).rotate(30.0)));
    assert!(close(pad.hole_at().unwrap(), file_at));
    let same_capsule = |(a, b, r): (Pt, Pt, f64), centre: Pt, axis: Pt| {
        assert!((r - 0.3).abs() < 1e-9, "{r}");
        let (p, q) = (centre - axis, centre + axis);
        assert!(
            (close(a, p) && close(b, q)) || (close(a, q) && close(b, p)),
            "{a:?} {b:?}, wanted {p:?} {q:?}"
        );
    };
    // On the front the slot's long side (1.6, along the pad's x) lies at 30 + 45 degrees,
    // and its centre is where the file puts the pad.
    let reach = (1.6 - 0.6) / 2.0;
    same_capsule(
        part.hole(&pad).unwrap(),
        part.to_board(file_at),
        Pt::new(reach, 0.0).rotate(75.0),
    );
    assert!(close(
        part.pad_centre(&pad),
        part.to_board(file_at + Pt::new(0.3, 0.0).rotate(30.0))
    ));
    // On the back the footprint is mirrored, then turned.
    part.pose.side = Side::Back;
    let axis = Pt::new(reach, 0.0).rotate(30.0);
    same_capsule(
        part.hole(&pad).unwrap(),
        part.to_board(file_at),
        Pt::new(-axis.x, axis.y).rotate(45.0),
    );
}

#[test]
fn a_six_layer_board_lists_its_track_impedance_from_the_build_up() {
    let process = crate::rules::six_layer_process();
    let lines = crate::impedance_notes(&process.stackup, &|_| Vec::new(), 0.2, 50.0);
    assert!(
        lines[0].starts_with("track impedance: from build-up JLC06161H-3313"),
        "{lines:?}"
    );
    // The outer layers and the two signal layers, not the planes.
    let layers: Vec<&str> = lines[1..]
        .iter()
        .map(|l| l.trim_start().split(':').next().unwrap())
        .collect();
    assert_eq!(layers, ["F.Cu", "In2.Cu", "In3.Cu", "B.Cu"]);
    assert!(lines[1].contains("microstrip over In1.Cu"), "{}", lines[1]);
    assert!(
        lines[2].contains("stripline between In1.Cu"),
        "{}",
        lines[2]
    );
    // In2.Cu's other neighbour is In3.Cu, a signal layer.
    assert!(lines[2].contains("In3.Cu is not a plane"), "{}", lines[2]);
    assert!(!lines[1].contains("not a plane"), "{}", lines[1]);
    // A two-layer board records no build-up and has no lines.
    let two = crate::rules::process_from(&[]);
    assert!(crate::impedance_notes(&two.stackup, &|_| Vec::new(), 0.2, 50.0).is_empty());
}

/// The width a `target_notes` line gives, in mm, to the micrometre it is written in: the number
/// before ` mm wide tracks give`.
fn width_of_line(line: &str) -> f64 {
    let head = line.split(" mm wide tracks give").next().unwrap();
    head.rsplit(' ').next().unwrap().parse().unwrap()
}

#[test]
fn a_stated_single_target_gets_a_line_for_each_layer_with_a_width_that_gives_it() {
    let process = crate::rules::six_layer_process();
    let inner = process.stackup.inner.clone().unwrap();
    let target = netsmith_core::ImpedanceTarget {
        path: "rf_line".to_string(),
        nets: vec!["RF".to_string()],
        ohms: 50.0,
        spacing: None,
        skew: None,
    };
    let lines = crate::target_notes(&process.stackup, &[target], &|_, _| 0.2);
    assert_eq!(
        lines[0],
        "track impedance target: net `RF` (rf_line), 50 ohm single-ended"
    );
    // The outer layers and the two signal layers, not the planes.
    let layers: Vec<&str> = lines[1..]
        .iter()
        .map(|l| l.trim_start().split(':').next().unwrap())
        .collect();
    assert_eq!(layers, ["F.Cu", "In2.Cu", "In3.Cu", "B.Cu"]);
    // The outer width is the one the solder mask lowers the impedance for: the figure of the
    // line is the formula's, with the mask and the calculator's copper.
    let w = width_of_line(&lines[1]);
    let d = crate::TrackDielectric {
        thickness: inner.dielectrics[0].thickness,
        epsilon: inner.dielectrics[0].epsilon,
    };
    let z = crate::coated_microstrip(w, inner.outer_copper.unwrap(), d, inner.mask.unwrap())
        .unwrap()
        .impedance;
    assert!((z - 50.0).abs() < 0.5, "{w} mm is {z} ohm");
    // The inner width is a stripline's.
    let w = width_of_line(&lines[2]);
    let (above, below) = (
        crate::TrackDielectric {
            thickness: inner.dielectrics[1].thickness,
            epsilon: inner.dielectrics[1].epsilon,
        },
        crate::TrackDielectric {
            thickness: inner.dielectrics[2].thickness,
            epsilon: inner.dielectrics[2].epsilon,
        },
    );
    let z = crate::stripline(w, inner.copper, above, below)
        .unwrap()
        .impedance;
    assert!((z - 50.0).abs() < 0.5, "{w} mm is {z} ohm");
    assert!(
        lines[1].contains("the 0.2 mm tracks the router draws give "),
        "{}",
        lines[1]
    );
    assert!(lines[2].contains("In3.Cu is not a plane"), "{}", lines[2]);
}

#[test]
fn a_stated_pair_gets_the_width_that_gives_its_differential_impedance_at_its_spacing() {
    let process = crate::rules::six_layer_process();
    let inner = process.stackup.inner.clone().unwrap();
    let target = netsmith_core::ImpedanceTarget {
        path: "usb_z".to_string(),
        nets: vec!["DP".to_string(), "DM".to_string()],
        ohms: 90.0,
        spacing: Some(0.15),
        skew: None,
    };
    let lines = crate::target_notes(&process.stackup, &[target], &|_, _| 0.2);
    assert_eq!(
        lines[0],
        "track impedance target: nets `DP` and `DM` (usb_z), 90 ohm differential, the tracks 0.15 mm apart (edge to edge)"
    );
    let w = width_of_line(&lines[1]);
    let d = crate::TrackDielectric {
        thickness: inner.dielectrics[0].thickness,
        epsilon: inner.dielectrics[0].epsilon,
    };
    let z = crate::coated_coupled_microstrip(
        w,
        0.15,
        inner.outer_copper.unwrap(),
        d,
        inner.mask.unwrap(),
    )
    .unwrap()
    .differential();
    assert!((z - 90.0).abs() < 0.5, "{w} mm is {z} ohm");
}

#[test]
fn a_track_drawn_off_its_target_is_said_to_be_outside_jlcpcbs_test_tolerance() {
    let process = crate::rules::six_layer_process();
    let target = netsmith_core::ImpedanceTarget {
        path: "rf_line".to_string(),
        nets: vec!["RF".to_string()],
        ohms: 50.0,
        spacing: None,
        skew: None,
    };
    // The width that is 50 ohm on the front.
    let lines = crate::target_notes(&process.stackup, std::slice::from_ref(&target), &|_, _| 0.2);
    let exact = width_of_line(&lines[1]);
    let lines = crate::target_notes(
        &process.stackup,
        std::slice::from_ref(&target),
        &move |_, layer| {
            if layer == "F.Cu" { exact } else { 0.5 }
        },
    );
    assert!(
        lines[1].contains("ohm (+0 %, within JLCPCB's test tolerance of 10 %)"),
        "{}",
        lines[1]
    );
    // 0.5 mm is far under 50 ohm on the back.
    assert!(
        lines[4].contains("outside JLCPCB's test tolerance of 10 %"),
        "{}",
        lines[4]
    );
    // A board with no build-up, or a design with no target, has no lines.
    let two = crate::rules::process_from(&[]);
    assert!(crate::target_notes(&two.stackup, &[target], &|_, _| 0.2).is_empty());
    assert!(crate::target_notes(&process.stackup, &[], &|_, _| 0.2).is_empty());
}

#[test]
fn the_impedance_header_says_that_the_mask_and_the_calculators_copper_are_counted() {
    let process = crate::rules::six_layer_process();
    let lines = crate::impedance_notes(&process.stackup, &|_| Vec::new(), 0.2, 50.0);
    assert!(
        lines[0].contains("The solder mask over an outer track is counted (0.03048 mm of er 3.8"),
        "{}",
        lines[0]
    );
    // ACME's process states neither, and the header says the mask is not counted.
    let acme = crate::rules::acme_process(8);
    let lines = crate::impedance_notes(&acme.stackup, &|_| Vec::new(), 0.2, 50.0);
    assert!(
        lines[0].contains("The solder mask is not counted"),
        "{}",
        lines[0]
    );
}

#[test]
fn parts_turned_off_the_right_angles_are_measured_by_their_turned_courtyards() {
    // Two copies of R1 at 45 degrees, side by side across their length and 0.3 mm apart (the
    // strips reach past a turned courtyard by up to half their width): the boxes that hold
    // their courtyards overlap, the turned courtyards do not (issue #996).
    let mut board = led_board();
    let r1_part = board.placed().part("R1").unwrap().part.clone();
    let r1_pose = Pose {
        turn: crate::board::micro_degrees(45.0),
        side: Side::Front,
        at: crate::board::NmPt::of_mm(board.placed.designed.outline.centre()),
        ..*board.placed.pose_mut("R1").unwrap()
    };
    let r1 = PartAt::new(&r1_part, r1_pose);
    let court = r1.footprint.courtyard;
    let across = |by: f64| {
        let mut r9 = r1_part.clone();
        r9.refdes = "R9".into();
        let mut pose = r1_pose;
        pose.set_at_mm(r1.to_board(Pt::new(court.centre().x, court.max.y + by - court.min.y)));
        pose.set_at_mm(pose.at_mm() - r1.to_board(court.centre()) + r1.pose.at_mm());
        (r9, pose)
    };
    let push = |board: &mut crate::stage::Routed, (part, pose): (crate::Part, Pose)| {
        board.placed.push_part(part, pose);
    };
    let pop = |board: &mut crate::stage::Routed| {
        board.placed.designed.parts.pop();
        board.placed.poses.pop();
    };
    let clash = |board: &crate::stage::Routed| {
        board.placed().check_placement().into_iter().any(|p| {
            matches!(&p, PlacementProblem::Overlap { a, b, .. }
                if (a == "R1" && b == "R9") || (a == "R9" && b == "R1"))
        })
    };
    board.placed.retain_parts(|p| p.refdes != "R1");
    push(&mut board, (r1_part.clone(), r1_pose));
    push(&mut board, across(0.3));
    let r9 = board.placed().part("R9").unwrap();
    assert!(r1.courtyard().overlaps(&r9.courtyard()));
    assert!(r1.courtyards().len() > 1);
    assert!(!clash(&board), "{:?}", board.placed().check_placement());
    // Nearer than the courtyard's width, they overlap.
    pop(&mut board);
    push(&mut board, across(-0.3));
    assert!(clash(&board), "{:?}", board.placed().check_placement());
}

fn impedance_target(
    nets: &[&str],
    ohms: f64,
    spacing: Option<f64>,
) -> netsmith_core::ImpedanceTarget {
    netsmith_core::ImpedanceTarget {
        path: "z".to_string(),
        nets: nets.iter().map(|n| n.to_string()).collect(),
        ohms,
        spacing,
        skew: None,
    }
}

#[test]
fn a_net_with_an_impedance_target_is_drawn_at_the_width_that_gives_it() {
    let mut board = four_layer_board();
    let net = "net-led.anode";
    board
        .placed
        .designed
        .set_impedance_targets(vec![impedance_target(&[net], 50.0, None)]);
    let front = board.designed().target_width(net, LayerId::Top).unwrap();
    // To the 0.01 mm a width is written in, and 50 ohm within JLCPCB's tolerance.
    assert!(((front * 100.0).round() / 100.0 - front).abs() < 1e-12);
    let z =
        crate::impedance_at(&board.placed.designed.process.stackup, "F.Cu", front, None).unwrap();
    assert!(
        (z - 50.0).abs() < 50.0 * crate::TEST_TOLERANCE,
        "{front} mm is {z} ohm"
    );
    assert_eq!(board.designed().track_width(net), front);
    assert_eq!(board.designed().track_width_on(net, LayerId::Bottom), front);
    // The planes of the board are no layer a track is on.
    assert_eq!(board.designed().target_width(net, LayerId::Inner(1)), None);
    assert_eq!(board.designed().impedance_findings(), Vec::<String>::new());
    // Its net class has that width, and the design rules check holds its tracks to it.
    let classes = board.designed().net_classes();
    assert!(
        classes
            .iter()
            .any(|c| c.width == front && c.nets == [net.to_string()]),
        "{classes:?}"
    );
    let held = board.designed().target_track_widths();
    assert!(
        held.contains(&(net.to_string(), "F.Cu".to_string(), front)),
        "{held:?}"
    );
    // A net with no target is drawn as before.
    assert_eq!(
        board.designed().track_width("3V3"),
        board.placed.designed.rules.track_width
    );
}

#[test]
fn a_pair_with_an_impedance_target_keeps_its_spacing_and_is_a_class_with_its_gap() {
    let mut board = four_layer_board();
    let (p, n) = ("3V3", "net-led.anode");
    board
        .placed
        .designed
        .set_impedance_targets(vec![impedance_target(&[p, n], 90.0, Some(0.15))]);
    assert_eq!(board.designed().pair_spacing(p), Some((n, 0.15)));
    assert_eq!(board.designed().pair_spacing(n), Some((p, 0.15)));
    assert_eq!(board.designed().clearance(p), 0.15);
    assert_eq!(
        board.designed().clearance("GND"),
        board.placed.designed.rules.clearance
    );
    assert_eq!(board.designed().widest_clearance(), 0.15);
    let width = board.designed().track_width(p);
    assert_eq!(board.designed().track_width(n), width);
    let classes = board.designed().net_classes();
    let class = classes
        .iter()
        .find(|c| c.nets.contains(&p.to_string()))
        .unwrap();
    assert_eq!(class.pair_gap, Some(0.15));
    assert!(class.nets.contains(&n.to_string()), "{classes:?}");
    assert_eq!(board.designed().impedance_findings(), Vec::<String>::new());
    // Two tracks at the pair's width and spacing run coupled; one far off does not.
    let track = |net: &str, y: f64| {
        Track::straight(net, LayerId::Top, Pt::new(2.0, y), Pt::new(12.0, y), width)
    };
    board.tracks = vec![track(p, 5.0), track(n, 5.0 + width + 0.15)];
    let c = &board.pair_couplings()[0];
    assert!((c.share() - 1.0).abs() < 1e-9, "{c:?}");
    let (lo, hi) = c.gaps.unwrap();
    assert!(
        (lo - 0.15).abs() < 1e-9 && (hi - 0.15).abs() < 1e-9,
        "{c:?}"
    );
    assert!(
        board.process_extras().iter().any(|l| l.starts_with(
            "track impedance pair: nets `3V3` and `net-led.anode` (z): 10.0 mm of the 10.0 mm"
        )),
        "{:?}",
        board.process_extras()
    );
    board.tracks = vec![track(p, 5.0), track(n, 6.5)];
    let c = &board.pair_couplings()[0];
    assert_eq!((c.within, c.gaps), (0.0, None), "{c:?}");
}

#[test]
fn a_target_the_board_cannot_give_is_a_finding() {
    // A two-layer board records no build-up.
    let mut two = led_board();
    let net = two.placed.designed.nets[0].name.clone();
    two.placed
        .designed
        .set_impedance_targets(vec![impedance_target(&[&net], 50.0, None)]);
    assert!(two.placed.designed.impedance_widths.is_empty());
    let found = two.designed().impedance_findings();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("records no build-up"), "{found:?}");
    assert_eq!(
        two.designed().track_width(&net),
        two.placed.designed.rules.track_width
    );
    // A pair whose spacing is under the process's clearance.
    let mut board = four_layer_board();
    board
        .placed
        .designed
        .set_impedance_targets(vec![impedance_target(
            &["3V3", "net-led.anode"],
            90.0,
            Some(0.05),
        )]);
    let found = board.designed().impedance_findings();
    assert!(
        found
            .iter()
            .any(|f| f.contains("is under the process's clearance")),
        "{found:?}"
    );
    // A target so high that its width is under the narrowest track the process makes, or that
    // no width gives at all: the tracks are drawn at least that wide, and the finding says so.
    board
        .placed
        .designed
        .set_impedance_targets(vec![impedance_target(&["net-led.anode"], 140.0, None)]);
    let found = board.designed().impedance_findings();
    assert!(
        found.iter().any(
            |f| f.contains("narrower than the narrowest track the process makes")
                || f.contains("no width gives 140 ohm")
        ),
        "{found:?}"
    );
    assert!(
        board.designed().track_width("net-led.anode")
            >= board.placed.designed.rules.min_track_width
    );
    // A net two targets name is sized by the first.
    board.placed.designed.set_impedance_targets(vec![
        impedance_target(&["net-led.anode"], 50.0, None),
        impedance_target(&["net-led.anode"], 60.0, None),
    ]);
    let found = board.designed().impedance_findings();
    assert!(
        found.iter().any(|f| f.contains("has a target in `z` too")),
        "{found:?}"
    );
}

/// The four-layer board with its tracks taken away and one straight 10 mm track of `net` on
/// `layer`, 0.35 mm wide, on a `TrackPath` at 2.4 GHz with a loss budget of `budget` dB, and the
/// build-up's loss tangent `tan_d` (issue #1405).
fn lossy(layer: LayerId, tan_d: Option<f64>, budget: Option<f64>) -> crate::stage::Routed {
    let mut board = four_layer_board();
    board.tracks.clear();
    let net = board.placed.designed.nets[0].name.clone();
    board.tracks.push(Track::straight(
        &net,
        layer,
        Pt::new(0.0, 0.0),
        Pt::new(10.0, 0.0),
        0.35,
    ));
    board
        .placed
        .designed
        .process
        .stackup
        .inner
        .as_mut()
        .unwrap()
        .loss_tangent = tan_d;
    board.placed.designed.intent_mut().track_paths = vec![netsmith_core::TrackPath {
        path: "rf".into(),
        nets: vec![net],
        parts: Vec::new(),
        ohms: 50.0,
        budget_length: None,
        budget_loss: budget,
        frequency: Some(2.4e9),
        corner: netsmith_core::TrackCorner::Rounded,
        fence: None,
    }];
    board
}

#[test]
fn a_track_paths_loss_is_its_tracks_length_times_their_loss_per_mm_against_its_budget() {
    let board = lossy(LayerId::Top, Some(0.02), Some(0.5));
    let per_mm = crate::loss_per_mm(&board.placed.designed.process.stackup, "F.Cu", 0.35, 2.4e9)
        .unwrap()
        .total();
    let got = board
        .track_path_loss(&board.designed().intent().track_paths[0])
        .unwrap()
        .unwrap();
    assert!((got - 10.0 * per_mm).abs() < 1e-12, "{got} {per_mm}");
    let line = &board.track_path_lines()[0];
    assert!(
        line.contains(&format!(
            "{got:.3} dB of track loss at 2.4 GHz, within its loss budget of 0.5 dB"
        )),
        "{line}"
    );
    let board = lossy(LayerId::Top, Some(0.02), Some(0.05));
    let line = &board.track_path_lines()[0];
    assert!(line.contains("OVER its loss budget of 0.05 dB"), "{line}");
}

#[test]
fn a_track_path_with_no_loss_tangent_or_no_frequency_says_why_its_loss_is_not_judged() {
    let board = lossy(LayerId::Top, None, Some(0.5));
    let line = &board.track_path_lines()[0];
    assert!(
        line.contains("its loss budget of 0.5 dB is not judged: no loss at 2.4 GHz: build-up")
            && line.contains("records no loss tangent"),
        "{line}"
    );
    let mut board = lossy(LayerId::Top, Some(0.02), Some(0.5));
    board.placed.designed.intent_mut().track_paths[0].frequency = None;
    assert_eq!(
        board.track_path_loss(&board.designed().intent().track_paths[0]),
        None
    );
    let line = &board.track_path_lines()[0];
    assert!(
        line.contains("is not judged: the path states no `.frequency`"),
        "{line}"
    );
}

/// The LED board with R1 alone at (30, 20) on the front, unturned, its footprint two pads: `1` a
/// 1.0 by 0.6 mm rectangle at (-1, 0) and `2` a 0.8 mm circle at (1, 0), and the other parts
/// far off.
fn two_pad_board() -> crate::stage::Routed {
    let mut board = led_board();
    board.vias.clear();
    for pose in &mut board.placed.poses {
        pose.set_at_mm(Pt::new(-100.0, -100.0));
    }
    let r1 = board.placed.pose_mut("R1").unwrap();
    r1.set_at_mm(Pt::new(30.0, 20.0));
    r1.set_rotation(0.0);
    r1.side = Side::Front;
    let r1 = board.placed.designed.part_mut("R1").unwrap();
    let template = r1.footprint.pads[0].clone();
    let pad = |number: &str, shape, x: f64, w: f64, h: f64| crate::footprint::Pad {
        number: number.into(),
        shape,
        at: Pt::new(x, 0.0),
        angle: 0.0,
        width: w,
        height: h,
        drill: None,
        extent: None,
        ..template.clone()
    };
    r1.footprint.pads = vec![
        pad("1", crate::footprint::PadShape::Rect, -1.0, 1.0, 0.6),
        pad("2", crate::footprint::PadShape::Circle, 1.0, 0.8, 0.8),
    ];
    board
}

fn via_at(board: &crate::stage::Routed, x: f64, y: f64) -> Via {
    Via {
        net: board.placed.designed.nets[0].name.clone(),
        at: Pt::new(30.0 + x, 20.0 + y),
        diameter: 0.4,
        drill: 0.2,
        span: None,
    }
}

#[test]
fn a_via_is_in_a_pad_when_its_centre_is_on_the_copper_and_touches_it_when_its_hole_does() {
    // Issue #1578. Pad 1 spans x from -1.5 to -0.5; pad 2 is a circle of radius 0.4 at x = 1.
    let mut board = two_pad_board();
    let vias = [
        (-1.0, 0.0),  // 0: the middle of pad 1: in it
        (-0.5, 0.0),  // 1: on pad 1's edge: in it
        (-0.45, 0.0), // 2: 0.05 mm outside pad 1's edge: its 0.1 mm hole touches it
        (-0.35, 0.0), // 3: 0.15 mm outside: neither
        (-0.4, 0.0),  // 4: 0.1 mm outside: the hole meets the edge at a point, neither
        (1.35, 0.35), // 5: in the corner of pad 2's box, 0.095 mm off its circle: touches
        (1.0, 0.3),   // 6: on pad 2's circle, inside: in it
        (10.0, 10.0), // 7: far off
    ];
    board.vias = vias.iter().map(|&(x, y)| via_at(&board, x, y)).collect();
    let r1 = |n: &str| PadRef {
        refdes: "R1".into(),
        number: n.into(),
    };
    assert_eq!(
        board.vias_in_pads(),
        vec![(0, r1("1")), (1, r1("1")), (6, r1("2"))]
    );
    assert_eq!(board.vias_touching_pads(), vec![(2, r1("1")), (5, r1("2"))]);
    // The box of the round pad holds via 5's centre: its copper does not.
    let part = board.placed.parts().find(|p| p.refdes == "R1").unwrap();
    let round = &part.footprint.pads[1];
    assert!(
        part.pad_bounds(round)
            .contains(&Rect::new(board.vias[5].at, board.vias[5].at))
    );
    let extras = board.process_extras();
    assert!(
        extras.iter().any(|l| l.starts_with(
            "3 vias in pads: the board house's filled and capped option is needed (extra cost); on R1 (pads R1.1, R1.2)"
        )),
        "{extras:?}"
    );
    // With the process's 0.1 mm reach (issue #1579), vias 3 and 4, whose holes are 0.05 mm and
    // 0 mm from pad 1, are in the line too; a reach of 0 takes the holes that cross an edge.
    assert!(
        extras.iter().any(|l| l.starts_with(
            "4 vias whose hole touches or comes within 0.1 mm of a pad's edge: on R1 (pads R1.1, R1.2, of any net and layer); each centre is off the pad's copper"
        )),
        "{extras:?}"
    );
    let touching = board.drilled_vias_touching_pads();
    assert_eq!(
        (touching.count, touching.parts, touching.reach),
        (4, vec!["R1".to_string()], 0.1)
    );
    assert_eq!(board.vias_near_pads(0.0), board.vias_touching_pads());

    // Turned by 45 degrees with its part, pad 1's box grows past its copper: a via in the
    // box's corner is on neither.
    board.placed.pose_mut("R1").unwrap().set_rotation(45.0);
    let r1_part = board.placed.part("R1").unwrap();
    let pad1 = r1_part.footprint.pads[0].clone();
    let corner = r1_part.pad_bounds(&pad1).max;
    let at = Pt::new(corner.x - 0.05, corner.y - 0.05);
    assert!(r1_part.pad_copper_distance(&pad1, at) > 0.2);
    board.vias = vec![Via {
        at,
        ..via_at(&board, 0.0, 0.0)
    }];
    assert!(board.vias_in_pads().is_empty());
    assert!(board.vias_touching_pads().is_empty());
    // The pad's centre, turned, is still on it.
    let centre = board
        .placed
        .parts()
        .find(|p| p.refdes == "R1")
        .unwrap()
        .pad_centre(&pad1);
    board.vias = vec![Via {
        at: centre,
        ..via_at(&board, 0.0, 0.0)
    }];
    assert_eq!(board.vias_in_pads(), vec![(0, r1("1"))]);
    // On the back, mirrored, the same.
    board.placed.pose_mut("R1").unwrap().side = Side::Back;
    let centre = board.placed.part("R1").unwrap().pad_centre(&pad1);
    board.vias = vec![Via {
        at: centre,
        ..via_at(&board, 0.0, 0.0)
    }];
    assert_eq!(board.vias_in_pads(), vec![(0, r1("1"))]);
}

#[test]
fn a_pads_copper_distance_follows_its_shape() {
    let base = crate::footprint::Pad {
        number: "1".into(),
        kind: crate::footprint::PadKind::Smd,
        shape: crate::footprint::PadShape::RoundRect,
        at: Pt::new(0.0, 0.0),
        angle: 0.0,
        width: 2.0,
        height: 1.0,
        drill: None,
        layers: vec!["F.Cu".into()],
        corner_ratio: 0.25,
        extent: None,
        clearance: None,
        mask_margin: None,
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    // A rounded corner of radius 0.25: the box's corner is off the copper.
    let corner = base.copper_distance(Pt::new(1.0, 0.5));
    assert!(near(corner, 0.25 * 2f64.sqrt() - 0.25), "{corner}");
    assert!(near(base.copper_distance(Pt::new(1.1, 0.0)), 0.1));
    assert!(near(base.copper_distance(Pt::new(0.9, 0.0)), 0.0));
    // An oval is a capsule; a rectangle has square corners.
    let oval = crate::footprint::Pad {
        shape: crate::footprint::PadShape::Oval,
        ..base.clone()
    };
    assert!(near(
        oval.copper_distance(Pt::new(1.0, 0.5)),
        0.5 * 2f64.sqrt() - 0.5
    ));
    let rect = crate::footprint::Pad {
        shape: crate::footprint::PadShape::Rect,
        ..base.clone()
    };
    assert!(near(rect.copper_distance(Pt::new(1.0, 0.5)), 0.0));
    // A custom pad's primitives are their box.
    let custom = crate::footprint::Pad {
        shape: crate::footprint::PadShape::Rect,
        extent: Some(Rect::new(Pt::new(0.0, 0.0), Pt::new(3.0, 1.0))),
        ..base.clone()
    };
    assert!(near(custom.copper_distance(Pt::new(2.5, 0.8)), 0.0));
    assert!(near(custom.copper_distance(Pt::new(3.2, 0.5)), 0.2));
    // The pad's own turn: 90 degrees stands it up.
    let turned = crate::footprint::Pad {
        angle: 90.0,
        ..rect
    };
    assert!(near(turned.copper_distance(Pt::new(0.0, 0.9)), 0.0));
    assert!(near(turned.copper_distance(Pt::new(0.9, 0.0)), 0.4));
}

#[test]
fn a_via_whose_hole_comes_near_a_pad_of_any_net_and_face_is_counted_once() {
    // Issue #1579: R1's pad 1 spans x from -1.5 to -0.5, pad 2 is a circle of radius 0.4 at
    // x = 1; the vias' holes are 0.1 mm in radius.
    let mut board = two_pad_board();
    let r1 = |n: &str| PadRef {
        refdes: "R1".into(),
        number: n.into(),
    };
    let vias = [
        (-0.35, 0.0), // 0: its hole 0.05 mm from pad 1: near
        (-0.1, 0.0),  // 1: its hole 0.3 mm from pad 1: not near
        (1.0, 0.0),   // 2: in pad 2, its hole off pad 1: a via in a pad, not near
    ];
    board.vias = vias.iter().map(|&(x, y)| via_at(&board, x, y)).collect();
    // Any net: the vias are on the first net, the pads on R1's own.
    assert_eq!(board.vias_near_pads(0.1), vec![(0, r1("1"))]);
    assert_eq!(board.vias_near_pads(0.35), vec![(0, r1("1")), (1, r1("1"))]);
    assert_eq!(board.vias_in_pads(), vec![(2, r1("2"))]);
    let near = board.drilled_vias_touching_pads();
    assert_eq!((near.count, near.pads), (1, vec!["R1.1".to_string()]));
    // On the back, the through vias come as near: any face.
    let part = board.placed.pose_mut("R1").unwrap();
    part.side = Side::Back;
    let mirrored: Vec<Via> = vias.iter().map(|&(x, y)| via_at(&board, -x, y)).collect();
    board.vias = mirrored;
    assert_eq!(board.vias_near_pads(0.1), vec![(0, r1("1"))]);
    assert_eq!(board.drilled_vias_touching_pads().count, 1);
    // A board that states its reach is counted with it.
    board.placed.designed.process.via_hole_pad_reach = Some(0.35);
    assert_eq!(board.drilled_vias_touching_pads().count, 2);
}

#[test]
fn a_pose_holds_whole_nanometres_and_millionths_of_a_degree() {
    let mut pose = Pose::default();
    // A place the annealer left off a whole nanometre is rounded to the nearest one.
    pose.set_at_mm(Pt::new(23.450_000_4, -1.000_000_6));
    assert_eq!(pose.at, NmPt::new(23_450_000, -1_000_001));
    // Read back, it is the nearest f64 of the decimal, as a literal is.
    assert_eq!(pose.at_mm(), Pt::new(23.45, -1.000_001));
    // A sum that is an ulp off the decimal reads back as the decimal.
    pose.set_at_mm(Pt::new(20.0 + 3.45, 0.1 + 0.2));
    assert_eq!(pose.at_mm(), Pt::new(23.45, 0.3));
    pose.set_rotation(90.000_000_4);
    assert_eq!((pose.turn, pose.rotation()), (90_000_000, 90.0));
    pose.set_rotation(-12.345_678_9);
    assert_eq!((pose.turn, pose.rotation()), (-12_345_679, -12.345_679));
    pose.move_mm(Pt::new(0.000_000_6, 0.0));
    assert_eq!(pose.at.x, 23_450_001);
}
