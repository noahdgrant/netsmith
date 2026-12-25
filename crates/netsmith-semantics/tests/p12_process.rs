//! The built-in process (P9, `docs/spec/physical/09-the-process.md`): `Process`'s members, the
//! stackup's types and the enums, written in the language (`builtins.nsm`) and known to every
//! file without an import; and `Angle`, the type of its two angles (the physical side's
//! question 3).

use netsmith_semantics::Checked;
use netsmith_semantics::ir::{DefKind, Program, Ty};
use netsmith_semantics::print;

use crate::common::fragment;

/// JLCPCB's two-layer process with 1 oz copper, as `std/mfg/jlcpcb.nsm`'s `TwoLayer` and
/// `JlcTwoLayer1oz` give it, written as P9 says (the next port's `std-next/mfg/`).
pub const TWO_LAYER: &str = r#"
generic TwoLayer provides Process {
    .fabricator &= "JLCPCB"
    .source &= "https://jlcpcb.com/capabilities/pcb-capabilities"
    .min_drill &= 0.15mm..
    .min_via_diameter &= 0.25mm..
    .min_hole_to_hole &= 0.45mm..
    .min_via_hole_to_hole &= 0.2mm..
    .min_edge_clearance &= 0.2mm..
    .min_silk_width &= 0.15mm..
    .min_text_height &= 1mm..
    .min_silk_to_pad &= 0.15mm..
    .min_silk_to_silk &= 0.15mm..
    .min_fiducials &= 2..
    .fiducial_diameter ?= 1mm
    .fiducial_mask_ratio &= 2..
    .min_fiducial_edge &= 3.35mm..
    .min_test_point_pad &= 0.8mm..
    .min_test_point_pitch &= 1.27mm..
    .min_test_point_body &= 0.5mm..
    .min_test_point_edge &= 3.2mm..
    .min_power_test_point_pad &= 1mm..
    .tall_part_height ?= 6.4mm
    .min_test_point_tall_body &= 2mm..
    .fiducial_round_angle ?= 90deg
    .fine_pitch ?= 0.4mm
    .min_via_ring &= 0.05mm..
    .min_hole_clearance &= 0.2mm..
    .min_plated_hole_clearance &= 0.28mm..
    .min_pad_to_pad &= 0.15mm..
    .min_mask_to_track &= 0.09mm..
    .min_npth_drill &= 0.5mm..
    .min_plated_slot &= 0.5mm..
    .min_npth_slot &= 1mm..
    .via_drill ?= 0.2mm
    .via_diameter ?= 0.45mm
    .via_in_pad &= 0mm..0.55mm
    .min_single_sided_assembly_size &= 10mm..
    .min_double_sided_assembly_size &= 70mm..
    .assembly_size_source &= "https://jlcpcb.com/capabilities/pcb-assembly-capabilities, Economic PCBA (one face) and Standard PCBA (both faces), read 2026-11-19"
    .min_v_cut_edge_clearance &= 0.4mm..
    .v_cut_edge_clearance_source &= "https://jlcpcb.com/capabilities/pcb-capabilities, Outline, V-cut: copper clearance from V-cut board edges, read 2026-11-24"
    .track_width_tolerance &= 20%
    .hole_plating &= 0.018mm
    .finishes &= Finish::{HaslLeaded, HaslLeadFree, Enig, Osp}
    .finish ?= Finish::HaslLeadFree
    .stackup.layers &= 2
    // The house offers 0.4 mm to 2 mm and makes 1.6 mm unless the board chooses (bounds, so
    // the default stays, page 04 4.4.2).
    .stackup.thickness >= 0.4mm
    .stackup.thickness <= 2mm
    .stackup.thickness ?= 1.6mm
    .stackup.copper_weight ?= 1
}

interface JlcTwoLayer1oz provides TwoLayer {
    .min_track &= 0.1mm..
    .min_clearance &= 0.1mm..
    .min_annular_ring &= 0.18mm..
    .min_mask_bridge &= 0.13mm..
    .stackup.copper_weight &= 1
}
"#;

fn clean(src: &str) -> Checked {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    checked
}

fn def<'a>(p: &'a Program, name: &str) -> &'a netsmith_semantics::ir::Def {
    p.defs.iter().find(|d| d.name == name).expect(name)
}

/// A member's type as `print` writes it.
fn ty_of(p: &Program, d: &str, member: &str) -> String {
    let d = def(p, d);
    let m = d.member(d.member_named(member).unwrap_or_else(|| panic!(".{member}")));
    let ty = print::ty(p, &m.ty);
    if m.optional {
        format!("{ty} optional")
    } else {
        ty
    }
}

fn variants(p: &Program, e: Option<netsmith_semantics::ids::EnumId>) -> Vec<String> {
    p.enum_(e.expect("built in"))
        .variants
        .iter()
        .map(|v| v.name.clone())
        .collect()
}

#[test]
fn the_built_in_process_checks_clean_and_has_its_members() {
    let checked = clean("");
    let p = &checked.program;
    let process = p.builtins.process.expect("Process");
    assert_eq!(p.def(process).kind, DefKind::Generic);
    for (member, ty) in [
        ("fabricator", "Text"),
        ("fictional", "Bool"),
        ("min_track", "(q m^1)"),
        ("min_plane_hole_clearance", "(q m^1) optional"),
        ("via_in_pad", "(q m^1)"),
        ("track_width_tolerance", "(q)"),
        ("min_fiducials", "(q)"),
        ("fiducial_round_angle", "(q deg^1)"),
        ("min_round_track_angle", "(q deg^1) optional"),
        ("max_temperature_rise", "(q K^1 difference) optional"),
        ("assembly_size_source", "Text optional"),
        ("finishes", "{Finish}"),
        ("finish", "Finish"),
        ("rule_area_reach", "(q m^1)"),
        ("stackup", "Stackup"),
    ] {
        assert_eq!(ty_of(p, "Process", member), ty, ".{member}");
    }
    // Every member of P9 3.2 and 3.3, and the stackup (the built-ins of a part aside).
    assert_eq!(
        def(p, "Process")
            .members
            .iter()
            .filter(|m| !matches!(m.origin, netsmith_semantics::ir::Origin::BuiltIn))
            .count(),
        58
    );
    for (member, ty) in [
        ("layers", "(q)"),
        ("thickness", "(q m^1)"),
        ("inner_copper", "(q m^1) optional"),
        ("dielectric_count", "(q)"),
        ("mask_colour", "MaskColour optional"),
    ] {
        assert_eq!(ty_of(p, "Stackup", member), ty, "Stackup.{member}");
    }
    assert!(ty_of(p, "Stackup", "dielectrics").contains("DielectricLayer"));
    assert!(ty_of(p, "DielectricLayer", "plies").contains("Ply"));
    assert_eq!(ty_of(p, "Ply", "kind"), "PlyKind");
    assert_eq!(ty_of(p, "Ply", "glass"), "Text optional");
    // `HdiProcess` provides `Process` and adds the laser and buried vias (P9 3.5).
    let hdi = p.builtins.hdi_process.expect("HdiProcess");
    assert_eq!(p.def(hdi).provides, [process]);
    assert_eq!(ty_of(p, "HdiProcess", "buried_vias"), "Bool");
    assert_eq!(ty_of(p, "HdiProcess", "min_track"), "(q m^1)");
    // The enums of P9 2.
    assert_eq!(variants(p, p.builtins.ply_kind), ["Prepreg", "Core"]);
    assert_eq!(variants(p, p.builtins.finish).len(), 8);
    assert_eq!(variants(p, p.builtins.finish)[1], "HaslLeadFree");
    assert_eq!(
        variants(p, p.builtins.mask_colour),
        ["Green", "Red", "Yellow", "Blue", "Purple", "Black", "White"]
    );
}

#[test]
fn a_two_layer_process_and_a_board_on_it_check_clean() {
    let checked = clean(&format!(
        "{TWO_LAYER}\nboard Node {{\n    .process: TwoLayer\n    .process.stackup.thickness &= 1.6mm\n    .process.min_track &= 0.15mm..\n    .process.stackup.mask_colour &= MaskColour::Black\n}}\n"
    ));
    let p = &checked.program;
    let jlc = def(p, "JlcTwoLayer1oz");
    assert_eq!(jlc.kind, DefKind::Interface);
    // A provider has every member of `Process` through `TwoLayer`.
    assert!(jlc.member_named("hole_plating").is_some());
    assert!(jlc.member_named("stackup").is_some());
}

/// P9 2's four-layer provider: a dielectric layer said by its index, and its plies.
#[test]
fn a_build_up_is_said_by_the_index_of_each_layer_and_ply() {
    clean(
        r#"
generic FourLayer provides Process {
    .stackup.layers &= 4
    .stackup.inner_copper &= 0.0152mm
    .min_plane_hole_clearance &= 0.3mm..
}

interface JlcFourLayerA04161H7628 provides FourLayer {
    .stackup.thickness &= 1.6mm
    .stackup.build &= "JLC04161H-7628"
    .stackup.dielectrics[0].plies[0].kind &= PlyKind::Prepreg
    .stackup.dielectrics[0].plies[0].glass &= "7628"
    .stackup.dielectrics[0].plies[0].thickness &= 0.2104mm
    .stackup.dielectrics[0].plies[0].epsilon &= 4.4
    .stackup.dielectrics[1].plies[0].kind &= PlyKind::Core
    .stackup.dielectrics[1].plies[0].thickness &= 1.065mm
    .stackup.dielectrics[1].plies[0].epsilon &= 4.6
    .stackup.dielectrics[2].ply_count &= 2
    .stackup.dielectrics[2].plies[1].kind &= PlyKind::Prepreg
}
"#,
    );
}

#[test]
fn a_check_reads_the_board_s_process_through_board() {
    clean(
        r#"
generic TrackImpedance {
    .width: Length
    check .width >= min(board(Process).min_track)
        else error "{self}: {.width} is narrower than the process makes, {min(board(Process).min_track)}"
}

generic RadioModule {
    check board(Process).stackup.layers >= 4
        else warning "{self}: this board has {board(Process).stackup.layers} layers"
    check board(HdiProcess).buried_vias else note "{self}: no buried vias"
}
"#,
    );
}

#[test]
fn a_built_in_name_is_known_without_an_import_and_a_file_may_define_its_own() {
    clean(
        "module M {\n    .f: Finish\n    .fs: {Finish}\n    .c: MaskColour\n    .k: PlyKind\n    .s: Stackup\n}\n",
    );
    // A file's own definition of the name is the one it reads.
    let checked = clean("enum Finish {\n    Matte\n}\nmodule M {\n    .f: Finish\n    .f &= Finish::Matte\n}\n");
    assert_eq!(ty_of(&checked.program, "M", "f"), "Finish");
}

#[test]
fn an_angle_is_in_degrees_and_is_not_a_number() {
    let checked = clean("module M {\n    .turn: Angle\n    .turn &= 90deg..180deg\n}\n");
    assert_eq!(ty_of(&checked.program, "M", "turn"), "(q deg^1)");
    let wrong = fragment("module M {\n    .turn: Angle\n    .turn &= 90\n}\n");
    assert!(!wrong.is_ok(), "an Angle narrowed by a Number");
    let prefixed = fragment("module M {\n    .turn: Angle\n    .turn &= 9mdeg\n}\n");
    assert!(!prefixed.is_ok(), "deg takes no prefix");
    assert!(matches!(
        &def(&checked.program, "M").members[0].ty,
        Ty::Quantity(_)
    ));
}

// The areas on nets (P9 4.8): `Plane`, `Pour`, `Layer` and `PadConnection`.

#[test]
fn an_area_is_a_built_in_interface_with_one_pin_joined_to_its_net() {
    let checked = clean(
        r#"
interface Supply {
    .pos: Pin power
    .neg: Pin power
}

module Stage {
    .gnd: Supply
    /// A module states an area of its own, as it states a part.
    .shield: Pour { .layer &= Layer::Bottom; .pads &= PadConnection::Solid }
    .shield.copper ~ .gnd.neg
}

board Node {
    .gnd: Supply
    .ground: Plane { .layer &= Layer::Inner1 }
    .ground.copper ~ .gnd.neg
    .top: Pour { .layer &= Layer::Top; .clearance &= 0.3mm..; .stitch_pitch &= ..8mm }
    .top.copper ~ .gnd.neg
    .stage: Stage
    .stage.gnd ~ .gnd
}
"#,
    );
    let p = &checked.program;
    for area in ["Plane", "Pour"] {
        assert_eq!(def(p, area).kind, DefKind::Interface, "{area}");
        assert_eq!(ty_of(p, area, "copper"), "Pin", "{area}");
        assert_eq!(ty_of(p, area, "layer"), "Layer", "{area}");
        assert_eq!(ty_of(p, area, "clearance"), "(q m^1) optional", "{area}");
        assert_eq!(ty_of(p, area, "pads"), "PadConnection optional", "{area}");
        assert_eq!(ty_of(p, area, "stitch_pitch"), "(q m^1) optional", "{area}");
    }
    let layers = variants(p, p.builtins.layer);
    assert_eq!(layers.len(), 32);
    assert_eq!(
        (layers[0].as_str(), layers[1].as_str(), layers[30].as_str(), layers[31].as_str()),
        ("Top", "Inner1", "Inner30", "Bottom")
    );
    assert_eq!(
        variants(p, p.builtins.pad_connection),
        ["Thermal", "Solid", "None", "ThruHoleOnly"]
    );
}

/// Page 12 4.2 rule 6: an area is the board's copper, which no part backs, so a part, an
/// interface and a generic state none.
#[test]
fn an_area_outside_a_module_or_a_board_is_an_error() {
    for holder in ["part", "interface", "generic"] {
        let checked = fragment(&format!(
            "{holder} Holder {{\n    .ground: Plane {{ .layer &= Layer::Inner1 }}\n}}\n"
        ));
        assert!(
            checked.render().contains(
                "an area is copper of the board, which no part backs: state `.ground` in a module or a board"
            ),
            "{holder}: {}",
            checked.render()
        );
    }
}
