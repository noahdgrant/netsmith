//! Source text in, a package JLCPCB can take out. KiCad is not needed to make one; the tests
//! that cross-check netsmith's files and design rules check against KiCad's skip when it is
//! not installed.

use netsmith_testkit::TempDir;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use netsmith_pipeline::Libraries;
use netsmith_fabricate::fab::{FabOptions, fab, fab_with_options};
use netsmith_fab::{KicadCli, KicadCliExe};
use netsmith_pipeline::BuildPolicy;

const LED: &str = include_str!("../../../examples/led.nsm");
const REGULATOR: &str = include_str!("../../../examples/linear_regulator.nsm");
const FOUR_LAYER: &str = include_str!("../../../examples/four_layer.nsm");
const SIX_LAYER: &str = include_str!("../../../examples/six_layer.nsm");
const TEN_LAYER: &str = include_str!("../../../examples/ten_layer.nsm");
const BUCK_CONVERTER: &str = include_str!("../../../examples/buck_converter.nsm");
const TWO_BOARDS: &str = include_str!("../../../examples/two_boards.nsm");
const OUTLINE_AND_POURS: &str = include_str!("../../../examples/outline_and_pours.nsm");
const OUTLINE_AND_POURS_PHYSICAL: &str =
    include_str!("../../../examples/outline_and_pours.physical.nsm");
const OUTLINE_AND_POURS_LAYOUT: &str = include_str!("../../../examples/outline_and_pours.pcb.toml");

fn kicad() -> Option<KicadCliExe> {
    KicadCliExe::locate_runnable()
}

fn out(name: &str) -> TempDir {
    TempDir::unused(&format!("fab-test-{name}"))
}

/// A file of the board's Gerber zip.
fn from_zip(dir: &std::path::Path, board: &str, file: &str) -> String {
    use std::io::Read as _;
    let zip = fs::File::open(dir.join(board).join(format!("{board}-gerbers.zip"))).unwrap();
    let mut archive = zip::ZipArchive::new(zip).unwrap();
    let mut text = String::new();
    archive
        .by_name(&format!("gerber/{file}"))
        .unwrap_or_else(|e| panic!("{file}: {e}"))
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn read(dir: &std::path::Path, board: &str, file: &str) -> String {
    fs::read_to_string(dir.join(board).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn the_led_board_becomes_a_complete_package() {
    let Some(cli) = kicad() else { return };
    let dir = out("led");
    let made = fab(
        "led.nsm",
        LED,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].board, "LedExample");

    for file in [
        "LedExample-gerbers.zip",
        "LedExample.kicad_pcb",
        "LedExample.kicad_pro",
        "LedExample.svg",
        "bom.csv",
        "cpl.csv",
        "fab-notes.txt",
    ] {
        assert!(
            dir.join("LedExample").join(file).is_file(),
            "{file} was not written"
        );
    }

    // Real, sourced parts, in JLCPCB's column names. The header is hand-soldered.
    assert_eq!(
        read(&dir, "LedExample", "bom.csv"),
        // The comment is the part's `.label`, which std writes with its unit (page 12).
        "Comment,Designator,Footprint,LCSC Part #\nKT-0603R,D1,LED_0603_1608Metric,C2286\n330ohm,R1,R_0402_1005Metric,C25104\n"
    );
    let cpl = read(&dir, "LedExample", "cpl.csv");
    assert!(
        cpl.starts_with("Designator,Mid X,Mid Y,Layer,Rotation\n"),
        "{cpl}"
    );
    assert!(
        cpl.contains("D1,") && cpl.contains("R1,") && !cpl.contains("J1"),
        "{cpl}"
    );
    let notes = read(&dir, "LedExample", "fab-notes.txt");
    assert!(notes.contains("hand-solder: J1"), "{notes}");
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(
        notes.contains("process: JLCPCB TwoLayer (numbers from https://jlcpcb.com/capabilities/pcb-capabilities)"),
        "{notes}"
    );
    assert!(
        notes.contains("track 0.1 mm")
            && notes.contains("1.6 mm thick")
            && notes.contains("finish HASL lead-free;"),
        "{notes}"
    );
    assert!(
        notes.contains("rotation unverified") && notes.contains("D1"),
        "{notes}"
    );

    for layer in [
        "F_Cu",
        "B_Cu",
        "F_Mask",
        "F_Paste",
        "F_Silkscreen",
        "Edge_Cuts",
    ] {
        assert!(
            made[0].gerber_files.iter().any(|f| f.contains(layer)),
            "no {layer} in {:?}",
            made[0].gerber_files
        );
    }
    assert!(made[0].gerber_files.iter().any(|f| f.ends_with("PTH.drl")));
}

#[test]
fn who_assembles_a_part_decides_the_bom_the_placement_file_and_the_notes() {
    let Some(cli) = kicad() else { return };
    // The LED board with a hole, a fiducial and programming pads that nobody fits, and its
    // LED soldered by hand though it is surface mount.
    let source = LED
        .replace(
            "import std::parts::connector::Header1x2\n",
            "import std::parts::connector::{Header1x2, ProgrammingPads6}\n\
             import std::parts::mechanical::{Fiducial, MountingHole}\n",
        )
        .replace(
            "board LedExample",
            "module Mech {\n    .hole: MountingHole\n    .fid: Fiducial\n}\n\nboard LedExample",
        )
        .replace(
            ".led: Led {",
            ".led: Led { .assembly &= AssemblyMode::Hand;",
        )
        .replace(
            "    .supply.pos ~> .r1",
            "    .mech: Mech\n    .pads: ProgrammingPads6\n\
             \x20   .pads.p1 ~ .supply.pos\n    .pads.p2 ~ .supply.neg\n    .supply.pos ~> .r1",
        );
    let dir = out("assembly");
    let made = fab(
        "led.nsm",
        &source,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made.len(), 1);
    // Only the resistor is the fab's.
    assert_eq!(
        read(&dir, "LedExample", "bom.csv"),
        // The comment is the part's `.label`, which std writes with its unit (page 12).
        "Comment,Designator,Footprint,LCSC Part #\n330ohm,R1,R_0402_1005Metric,C25104\n"
    );
    let cpl = read(&dir, "LedExample", "cpl.csv");
    assert!(
        cpl.contains("R1,") && !cpl.contains("D1,") && !cpl.contains("U"),
        "{cpl}"
    );
    let notes = read(&dir, "LedExample", "fab-notes.txt");
    // `pads` (J1, not fitted) sorts before `power_in` (J2, the header, soldered by hand).
    assert!(notes.contains("hand-solder: D1, J2\n"), "{notes}");
    assert!(
        notes.contains("not fitted (no BOM line, no placement): FID1, H1, J1\n"),
        "{notes}"
    );
    assert!(notes.contains("design rules check: passed"), "{notes}");
}

/// The LED board with its LED and resistor in a module that offers who assembles them
/// (ADR 0042), and `choice` added where the board uses it.
fn offered_assembly_board(choice: &str) -> String {
    format!(
        "import std::parts::connector::Header1x2\n\
         import std::parts::passive::{{Resistor, Led}}\n\
         import std::sources::Rail\n\
         import std::mfg::jlcpcb::TwoLayer\n\
         module Lamp {{\n\
         \x20   .supply: Rail\n\
         \x20   .assembly_mode: AssemblyMode\n\
         \x20   .led: Led {{ .current &= 5mA..15mA }}\n\
         \x20   .r1: Resistor\n\
         \x20   .led.assembly &= .assembly_mode\n\
         \x20   .r1.assembly &= .assembly_mode\n\
         \x20   .led.current == (.supply.voltage - .led.forward_voltage) / .r1.resistance\n\
         \x20   .supply.pos ~> .r1 ~> .led ~> .supply.neg\n\
         }}\n\
         board OfferedAssembly {{\n\
         \x20   .process: TwoLayer {{ .stackup.thickness &= 1.6mm }}\n\
         \x20   .supply: Rail {{\n\
         \x20       .voltage &= 5V +/- 5%\n\
         \x20       .pos.net &= \"VCC\"\n\
         \x20       .neg.net &= \"GND\"\n\
         \x20   }}\n\
         \x20   .lamp: Lamp\n\
         \x20   .supply ~ .lamp.supply\n\
         \x20   .power_in: Header1x2\n\
         \x20   .supply.pos ~ .power_in.p1\n\
         \x20   .supply.neg ~ .power_in.p2\n\
         {choice}}}\n"
    )
}

#[test]
fn a_module_that_offers_assembly_lets_the_board_move_its_parts_out_of_the_bom() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    // Unset: the module's parts are the board house's, as parts are.
    let dir = out("offered-unset");
    fab(
        "offered.nsm",
        &offered_assembly_board(""),
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let bom = read(&dir, "OfferedAssembly", "bom.csv");
    assert!(bom.contains(",D1,") && bom.contains(",R1,"), "{bom}");
    let notes = read(&dir, "OfferedAssembly", "fab-notes.txt");
    assert!(notes.contains("hand-solder: J1\n"), "{notes}");

    // The board chooses `hand`: the module's parts are in neither file and in the notes.
    let dir = out("offered-hand");
    fab(
        "offered.nsm",
        &offered_assembly_board("    .lamp.assembly_mode &= AssemblyMode::Hand\n"),
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let bom = read(&dir, "OfferedAssembly", "bom.csv");
    assert_eq!(bom, "Comment,Designator,Footprint,LCSC Part #\n");
    let cpl = read(&dir, "OfferedAssembly", "cpl.csv");
    assert!(!cpl.contains("D1,") && !cpl.contains("R1,"), "{cpl}");
    let notes = read(&dir, "OfferedAssembly", "fab-notes.txt");
    assert!(notes.contains("hand-solder: D1, J1, R1\n"), "{notes}");
}

/// A board made with 2 oz copper (ADR 0113): the regulator example with
/// `.stackup.copper_weight &= 2`, and every rule at the 2 oz provider's limit. It is routed and
/// passes the design rules check, which `fab` gates on, with no KiCad; no track is narrower than
/// 2 oz's least track. `no-kicad` in CI fabs every example at 1 oz.
#[test]
fn a_board_at_2_oz_is_routed_to_the_2_oz_rules_and_passes_the_check() {
    let heavy = REGULATOR.replacen(
        ".stackup.thickness &= 1.6mm",
        ".stackup.thickness &= 1.6mm; .stackup.copper_weight &= 2",
        1,
    );
    assert_ne!(heavy, REGULATOR, "the example states its thickness");
    let dir = out("two-oz");
    let made = fab(
        "heavy.nsm",
        &heavy,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let board = &made[0].board;
    let notes = read(&dir, board, "fab-notes.txt");
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(
        notes.contains("process: JLCPCB TwoLayer (numbers from")
            && notes.contains("track 0.16 mm, space 0.16 mm")
            && notes.contains("annular ring 0.254 mm")
            && notes.contains("mask bridge 0.2 mm")
            && notes.contains("2 layers, 1.6 mm thick, 2 oz copper"),
        "{notes}"
    );
    // Every track is at least 2 oz's least track, and the project file holds 2 oz's rules.
    let pcb = read(&dir, board, &format!("{board}.kicad_pcb"));
    let mut widths = 0;
    for segment in pcb.split("(segment").skip(1) {
        let width: f64 = segment
            .split("(width ")
            .nth(1)
            .and_then(|w| w.split(')').next())
            .and_then(|w| w.trim().parse().ok())
            .expect("a segment has a width");
        assert!(width >= 0.16 - 1e-9, "a track {width} mm wide at 2 oz");
        widths += 1;
    }
    assert!(widths > 0, "the board has tracks");
    assert!(
        pcb.contains("(thickness 0.07)"),
        "2 oz copper is 0.07 mm thick"
    );
    let pro = read(&dir, board, &format!("{board}.kicad_pro"));
    assert!(
        pro.contains("\"min_clearance\": 0.16") && pro.contains("\"min_track_width\": 0.16"),
        "{pro}"
    );
}

#[test]
fn the_regulator_board_becomes_a_complete_package() {
    let Some(cli) = kicad() else { return };
    let dir = out("regulator");
    let made = fab(
        "reg.nsm",
        REGULATOR,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made[0].board, "RegulatorExample");
    assert_eq!(
        read(&dir, "RegulatorExample", "bom.csv"),
        // The comment is the part's `.label`, which std writes with its value and rating (page 12).
        "Comment,Designator,Footprint,LCSC Part #\n10uF 10V,C1,C_0402_1005Metric,C315248\n22uF 6.3V,C2,C_0603_1608Metric,C59461\nXC6206P332MR-G,U1,SOT-23,C5446\n"
    );
    let notes = read(&dir, "RegulatorExample", "fab-notes.txt");
    assert!(notes.contains("hand-solder: J1, J2"), "{notes}");
    assert!(
        notes.contains("rotation unverified") && notes.contains("U1"),
        "{notes}"
    );
}

#[test]
fn the_four_layer_board_becomes_a_package_with_its_inner_layers() {
    let Some(cli) = kicad() else { return };
    let dir = out("four-layer");
    let made = fab(
        "four.nsm",
        FOUR_LAYER,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made[0].board, "FourLayerExample");
    // The gate passed with the planes filled by KiCad, and the notes say what was made.
    let notes = read(&dir, "FourLayerExample", "fab-notes.txt");
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(
        notes.contains("copper layers: 4 (F.Cu, In1.Cu, In2.Cu, B.Cu)"),
        "{notes}"
    );
    assert!(
        notes.contains("4 layers (In1.Cu is a plane on GND, In2.Cu is a plane on 3V3)"),
        "{notes}"
    );
    // The track impedance of the outer layers, each over its plane (issue #759).
    assert!(
        notes.contains("track impedance: from build-up JLC04161H-7628")
            && notes.contains("  F.Cu: microstrip over In1.Cu (0.2104 mm of 7628 prepreg, er 4.4): a 50 ohm track is")
            && notes.contains("  B.Cu: microstrip over In2.Cu")
            && !notes.contains("not a plane on this board"),
        "{notes}"
    );
    for layer in ["F_Cu", "In1_Cu", "In2_Cu", "B_Cu", "Edge_Cuts"] {
        assert!(
            made[0]
                .gerber_files
                .iter()
                .any(|f| f.ends_with(&format!("-{layer}.gbr"))),
            "no {layer} in {:?}",
            made[0].gerber_files
        );
    }
    // The inner Gerber holds the pour, which netsmith fills itself: each piece of the plane as
    // dark copper, then its holes (what it keeps clear of) in clear polarity.
    let gnd = from_zip(&dir, "FourLayerExample", "FourLayerExample-In1_Cu.gbr");
    assert!(
        gnd.contains("G36*") && gnd.contains("%TO.N,GND*%") && gnd.contains("%LPC*%"),
        "{gnd}"
    );
    assert!(
        notes.contains("zone fill: netsmith filled GND on In1.Cu, 3V3 on In2.Cu itself"),
        "{notes}"
    );
    // The board file holds netsmith's fill in each plane (issue #1184), as a teardrop (a zone
    // KiCad 9 names `$teardrop_padvia$`) holds its copper (issue #431, S11), so KiCad opens it
    // poured; netsmith reads that fill as its own and makes it again (the notes above).
    let pcb = read(&dir, "FourLayerExample", "FourLayerExample.kicad_pcb");
    assert!(pcb.contains("(zone"));
    for zone in pcb
        .split("\n\t(zone")
        .skip(1)
        .filter(|z| !z.contains("(keepout"))
    {
        assert!(
            zone.contains("(filled_polygon") && zone.contains("(fill yes"),
            "a zone that is written unfilled: {}",
            &zone[..zone.len().min(200)]
        );
    }
}

#[test]
fn the_six_layer_board_becomes_a_package_with_no_kicad_and_the_notes_say_what_each_layer_is() {
    let dir = out("six-layer");
    let made = fab(
        "six.nsm",
        SIX_LAYER,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made[0].board, "SixLayerExample");
    let notes = read(&dir, "SixLayerExample", "fab-notes.txt");
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(
        notes.contains("copper layers: 6 (F.Cu, In1.Cu, In2.Cu, In3.Cu, In4.Cu, B.Cu)"),
        "{notes}"
    );
    assert!(
        notes.contains(
            "6 layers (In1.Cu is a plane on GND, In2.Cu is a signal layer, with no tracks, In3.Cu is a signal layer, with no tracks, In4.Cu is a plane on 3V3), 1.6 mm thick, 1 oz copper, build-up JLC06161H-3313"
        ),
        "{notes}"
    );
    // The impedance lines quote the widths the routed copper has (issue #1589): the routed
    // tracks are all on the front, and the layers with none say so.
    let line = |layer: &str| {
        notes
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("{layer}: ")))
            .unwrap_or_else(|| panic!("{layer}: {notes}"))
    };
    assert!(
        line("F.Cu").contains("mm track (") && !line("F.Cu").contains("no tracks on it"),
        "{notes}"
    );
    for layer in ["In2.Cu", "In3.Cu", "B.Cu"] {
        assert!(line(layer).contains("no tracks on it; the router's default "), "{notes}");
    }
    for layer in ["F_Cu", "In1_Cu", "In2_Cu", "In3_Cu", "In4_Cu", "B_Cu"] {
        assert!(
            made[0]
                .gerber_files
                .iter()
                .any(|f| f.ends_with(&format!("-{layer}.gbr"))),
            "no {layer} in {:?}",
            made[0].gerber_files
        );
    }
    // The planes hold their pour; a signal layer holds no pour and no track, only the
    // through-hole pads' copper.
    let gnd = from_zip(&dir, "SixLayerExample", "SixLayerExample-In1_Cu.gbr");
    assert!(gnd.contains("G36*") && gnd.contains("%TO.N,GND*%"), "{gnd}");
    let signal = from_zip(&dir, "SixLayerExample", "SixLayerExample-In2_Cu.gbr");
    assert!(
        signal.contains("%TF.FileFunction,Copper,L3,Inr*%") && !signal.contains("G36*"),
        "{signal}"
    );
    let pcb = read(&dir, "SixLayerExample", "SixLayerExample.kicad_pcb");
    assert!(pcb.contains("(10 \"In4.Cu\" power)") && pcb.contains("(6 \"In2.Cu\" signal)"));
}

/// The package of a board on a fictional fabricator's process (ADR 0112) is written as for any
/// other: `layers` copper Gerbers, the stackup of the build-up, the scene; its notes say it is
/// not for ordering.
fn fictional_package(name: &str, source: &str, board: &str, layers: u32, build: &str) {
    let dir = out(name);
    let made = fab(
        &format!("{name}.nsm"),
        source,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made[0].board, board);
    let notes = read(&dir, board, "fab-notes.txt");
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(
        notes.contains("fictional fabricator: ACME does not exist")
            && notes.contains("so this package cannot be ordered")
            && notes.contains("a fictional process: this package is not for ordering")
            && !notes.contains("order it with these"),
        "{notes}"
    );
    assert!(
        notes.contains(&format!("{layers} layers (In1.Cu is a plane on GND"))
            && notes.contains(&format!("build-up {build}")),
        "{notes}"
    );
    let copper: Vec<String> = std::iter::once("F_Cu".to_string())
        .chain((1..=layers - 2).map(|n| format!("In{n}_Cu")))
        .chain(std::iter::once("B_Cu".to_string()))
        .collect();
    for layer in &copper {
        assert!(
            made[0]
                .gerber_files
                .iter()
                .any(|f| f.ends_with(&format!("-{layer}.gbr"))),
            "no {layer} in {:?}",
            made[0].gerber_files
        );
    }
    assert!(
        !made[0]
            .gerber_files
            .iter()
            .any(|f| f.ends_with(&format!("-In{}_Cu.gbr", layers - 1))),
        "{:?}",
        made[0].gerber_files
    );
    let pcb = read(&dir, board, &format!("{board}.kicad_pcb"));
    let last = format!("In{}.Cu", layers - 2);
    assert!(
        pcb.contains(&format!("(layer \"dielectric {}\"", layers - 1))
            && pcb.contains(&format!("\"{last}\" power)")),
        "the stackup of {layers} layers"
    );
    assert!(dir.join(board).join(format!("{board}.glb")).is_file());
}

#[test]
fn a_ten_layer_board_of_the_fictional_fabricator_becomes_a_package_not_for_ordering() {
    fictional_package(
        // A file name is lower case with underscores (page 13).
        "ten_layer",
        TEN_LAYER,
        "TenLayerExample",
        10,
        "ACME-10L-1.6",
    );
}

#[test]
fn an_eight_layer_board_of_the_fictional_fabricator_becomes_a_package_not_for_ordering() {
    // The ten-layer example's last plane, on its eighth inner layer, is on the sixth of eight;
    // an inner layer with no area is a signal layer (P9 4.8 rule 2).
    let eight = TEN_LAYER
        .replace("TenLayer", "EightLayer")
        .replace("Layer::Inner8", "Layer::Inner6");
    // A file name is lower case with underscores (page 13).
    fictional_package("eight_layer", &eight, "EightLayerExample", 8, "ACME-8L-1.6");
}

#[test]
fn the_ten_layer_example_agrees_with_kicads_own_plot() {
    cross_checked("ten_layer", TEN_LAYER);
}

#[test]
fn the_six_layer_example_agrees_with_kicads_own_plot() {
    cross_checked("six_layer", SIX_LAYER);
}

#[test]
fn making_a_package_twice_gives_identical_files() {
    let Some(cli) = kicad() else { return };
    let (a, b) = (out("same-a"), out("same-b"));
    for dir in [&a, &b] {
        fab(
            "led.nsm",
            LED,
            dir,
            &BuildPolicy::new(),
            &Libraries::standard(),
            Some(&cli),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    }
    for file in [
        "LedExample-gerbers.zip",
        "bom.csv",
        "cpl.csv",
        "LedExample.kicad_pcb",
    ] {
        let path = |d: &Path| d.join("LedExample").join(file);
        assert_eq!(
            fs::read(path(&a)).unwrap(),
            fs::read(path(&b)).unwrap(),
            "{file} differs"
        );
    }
}

/// Every hole, test point and the fiducial of the standard mapping, made with no KiCad
/// footprint library to read: the footprints are generated, and the board file carries their
/// geometry (ADR 0097, step 3).
#[test]
fn holes_test_points_and_a_fiducial_are_fabricated_with_no_kicad_footprint_library() {
    use netsmith_kicad::{Search, Sexp};
    use netsmith_pcb::{Footprint, FootprintLibrary};

    let nowhere = TempDir::new("no-footprint-library");
    let machine = Search::under(nowhere.path());
    let footprints = FootprintLibrary::installed_by(&machine);
    assert!(
        footprints.load("Resistor_SMD:R_0402_1005Metric").is_ok(),
        "the generators answer without an install"
    );
    assert!(
        footprints
            .load("Connector_USB:USB_C_Receptacle_GCT_USB4085")
            .is_err(),
        "no footprint library of KiCad's is in reach"
    );
    let libraries = Libraries::with_mapping(
        netsmith_kicad::Mapping::standard(),
        netsmith_kicad::SymbolLib::at(netsmith_testkit::sample_symbols()),
        footprints,
    );
    let source = LED
        .replace(
            "import std::parts::connector::Header1x2\n",
            "import std::parts::connector::Header1x2\n\
             import std::parts::mechanical::{Fiducial, MountingHole, PlatedHole, TestPoint}\n",
        )
        .replace(
            "board LedExample",
            "module Mech {\n    .m3: MountingHole\n    .m2: MountingHole { .package &= \"M2\" }\n\
             \x20   .fid: Fiducial\n}\n\nboard LedExample",
        )
        .replace(
            "    .supply.pos ~> .r1",
            "    .mech: Mech\n\
             \x20   .p3: PlatedHole\n    .p2: PlatedHole { .package &= \"M2\" }\n\
             \x20   .tp10: TestPoint { .package &= \"D1.0mm\" }\n\
             \x20   .tp15: TestPoint\n\
             \x20   .tp20: TestPoint { .package &= \"D2.0mm\" }\n\
             \x20   .p3.p1 ~ .supply.neg\n    .p2.p1 ~ .supply.neg\n\
             \x20   .tp10.p1 ~ .supply.pos\n    .tp15.p1 ~ .supply.pos\n    .tp20.p1 ~ .supply.neg\n\
             \x20   .supply.pos ~> .r1",
        );
    let dir = out("mechanical-no-footprints");
    fab(
        "led.nsm",
        &source,
        &dir,
        &BuildPolicy::new(),
        &libraries,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    // The board file holds each footprint with the pads, the holes and the courtyard that the
    // generator gives it.
    let pcb = Sexp::parse(&read(&dir, "LedExample", "LedExample.kicad_pcb")).unwrap();
    let ids = [
        "MountingHole:MountingHole_3.2mm_M3",
        "MountingHole:MountingHole_2.2mm_M2",
        "MountingHole:MountingHole_3.2mm_M3_Pad",
        "MountingHole:MountingHole_2.2mm_M2_Pad",
        "Fiducial:Fiducial_1mm_Mask2mm",
        "TestPoint:TestPoint_Pad_D1.0mm",
        "TestPoint:TestPoint_Pad_D1.5mm",
        "TestPoint:TestPoint_Pad_D2.0mm",
    ];
    for id in ids {
        let node = pcb
            .find_all("footprint")
            .find(|f| f.args().first().and_then(|a| a.text()) == Some(id))
            .unwrap_or_else(|| panic!("the board has no {id}"));
        let written = Footprint::parse(id, &node.to_kicad_string()).unwrap();
        let made = netsmith_pcb::generated_footprint(id).unwrap();
        assert_eq!(written.pads.len(), made.pads.len(), "{id}");
        for (w, m) in written.pads.iter().zip(&made.pads) {
            assert_eq!(
                (w.kind, w.shape, w.at, w.angle, &w.layers),
                (m.kind, m.shape, m.at, 0.0, &m.layers),
                "{id}"
            );
            assert_eq!(
                (w.width, w.height, w.drill),
                (m.width, m.height, m.drill),
                "{id}"
            );
        }
        assert_eq!(written.courtyard, made.courtyard, "{id}");
    }
}

/// An SMA connector and the programming pads, made with no KiCad footprint library to read: the
/// footprints are netsmith's own, written from the makers' drawings (ADR 0097, step 3), and the
/// board file carries their pads.
#[test]
fn a_coax_and_programming_pads_are_fabricated_with_no_kicad_footprint_library() {
    use netsmith_kicad::{Search, Sexp};
    use netsmith_pcb::{Footprint, FootprintLibrary};

    let nowhere = TempDir::new("no-footprint-library-connectors");
    let machine = Search::under(nowhere.path());
    let footprints = FootprintLibrary::installed_by(&machine);
    assert!(
        footprints
            .load("Connector_Coaxial:SMA_Amphenol_132134_Vertical")
            .is_err(),
        "no footprint library of KiCad's is in reach"
    );
    let libraries = Libraries::with_mapping(
        netsmith_kicad::Mapping::standard(),
        netsmith_kicad::SymbolLib::at("/nonexistent").with_generators(),
        footprints,
    );
    // std's `coax` catalog has no row yet, so the coax is a part of the source with std's pin
    // table and package and an invented order code.
    let source = LED
        .replace(
            "import std::parts::connector::Header1x2\n",
            "import std::parts::connector::{Connector, Header1x2, ProgrammingPads6}\n\n\
             part TestCoax provides Connector {\n    pins \"SMA_Amphenol_132134\" {\n        \
             .signal passive \"SIGNAL\" \"1\"\n        .shield passive \"SHIELD\" \"2\"\n    }\n    \
             order (.mpn, .package) {\n        \"ACME-SMA\" \"SMA_Amphenol_132134\" source \"invented for netsmith's tests\"\n    }\n}\n",
        )
        .replace(
            "    .supply.pos ~> .r1",
            "    .rf: TestCoax\n    .pads: ProgrammingPads6\n\
             \x20   .rf.signal ~ .supply.pos\n    .rf.shield ~ .supply.neg\n\
             \x20   .pads.p1 ~ .supply.pos\n    .pads.p2 ~ .supply.neg\n\
             \x20   .supply.pos ~> .r1",
        );
    let dir = out("connectors-no-footprints");
    fab(
        "led.nsm",
        &source,
        &dir,
        &BuildPolicy::new(),
        &libraries,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let pcb = Sexp::parse(&read(&dir, "LedExample", "LedExample.kicad_pcb")).unwrap();
    let own = FootprintLibrary::at("/nonexistent");
    for id in [
        "netsmith:SMA_Amphenol_132134_Vertical",
        "netsmith:Tag-Connect_TC2030-IDC-NL_2x03_P1.27mm_Vertical",
    ] {
        let node = pcb
            .find_all("footprint")
            .find(|f| f.args().first().and_then(|a| a.text()) == Some(id))
            .unwrap_or_else(|| panic!("the board has no {id}"));
        let written = Footprint::parse(id, &node.to_kicad_string()).unwrap();
        let made = own.load(id).unwrap();
        assert_eq!(written.pads.len(), made.pads.len(), "{id}");
        for (w, m) in written.pads.iter().zip(&made.pads) {
            // The pad's angle is the footprint's own on the board, the placer's choice.
            assert_eq!(
                (w.number.as_str(), w.kind, w.shape, w.at, &w.layers),
                (m.number.as_str(), m.kind, m.shape, m.at, &m.layers),
                "{id}"
            );
            assert_eq!(
                (w.width, w.height, w.drill),
                (m.width, m.height, m.drill),
                "{id}"
            );
        }
        assert_eq!(written.courtyard, made.courtyard, "{id}");
    }
}

#[test]
fn a_part_with_no_part_number_is_refused_and_nothing_is_written() {
    let Some(cli) = kicad() else { return };
    let dir = out("no-lcsc");
    // The project's own rows of an LED and a resistor, with no supplier number, and the board
    // narrowed to them.
    let bench = crate::common::road::bench(
        "no-lcsc-rows",
        "led.nsm",
        &[
            (
                "led",
                "mpn,manufacturer,color,forward_voltage,max_forward_current,test_current,package,temp_min,temp_max,height,source,lcsc,lcsc_class\n\
                 ACME-LED,ACME,Red,1.8V..2.4V,25mA,20mA,0603,,,0.7mm,invented for netsmith's tests,,\n",
            ),
            (
                "resistor",
                &format!(
                    "{}\nACME-R330,ACME,330ohm +/- 1%,62.5mW,0402,,-55degC,155degC,0.4mm,invented for netsmith's tests,,\n",
                    crate::common::road::RESISTOR_HEADER
                ),
            ),
        ],
    );
    let source = LED.replace(
        "    .r1: Resistor\n",
        "    .r1: Resistor { .mpn &= \"ACME-R330\" }\n    .led.mpn &= \"ACME-LED\"\n",
    );
    let err = fab(
        &bench.name,
        &source,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .expect_err("a part with no offer in any channel must stop the package");
    assert!(
        err.contains("have no offer in any of the project's supply channels")
            && err.contains("D1")
            && err.contains("R1"),
        "{err}"
    );
    assert!(
        !dir.join("LedExample")
            .join("LedExample-gerbers.zip")
            .exists()
    );
}

#[test]
fn a_requirement_nothing_can_meet_stops_before_any_file_is_written() {
    let Some(cli) = kicad() else { return };
    let dir = out("tight");
    let tight = LED.replace(".current &= 5mA..15mA", ".current &= 9.9mA..10.1mA");
    let err = fab(
        "led.nsm",
        &tight,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .expect_err("the solver cannot satisfy this");
    assert!(
        // The resolve names the family and the nearest rows (page 08 4.3.4).
        err.contains("no row of led fits .led"),
        "{err}"
    );
    assert!(
        !dir.exists(),
        "nothing should be written for a board that cannot be built"
    );
}

#[test]
fn a_board_with_no_process_is_refused_and_told_what_to_add() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let dir = out("no-process");
    // The process statement, from its doc comment to the brace that closes its block.
    let start = LED.find("    /// Made by JLCPCB").unwrap();
    let end = start + LED[start..].find('}').unwrap() + 1;
    let source = format!("{}{}", &LED[..start], &LED[end..]);
    let err = fab(
        "led.nsm",
        &source,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .expect_err("fab needs a process");
    assert!(
        err.contains("`LedExample` does not say how it is made")
            && err.contains("import std::mfg::jlcpcb::TwoLayer")
            && err.contains(".process: TwoLayer"),
        "{err}"
    );
    assert!(!dir.exists(), "nothing is written");
}

#[test]
fn a_board_that_has_not_chosen_a_thickness_is_refused() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let dir = out("no-thickness");
    // The new std's process has a default thickness (`?= 1.6mm`, P9 4.1), so the board leaves
    // it unchosen by narrowing it to a range that holds no default.
    let source = LED.replace(".stackup.thickness &= 1.6mm", ".stackup.thickness &= 1mm..1.2mm");
    let err = fab(
        "led.nsm",
        &source,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .expect_err("fab needs a thickness");
    assert!(err.contains(".process.stackup.thickness &= 1.6mm"), "{err}");
}

#[test]
fn each_board_of_a_system_gets_a_package_of_its_own_and_passes_the_design_rules() {
    let Some(cli) = kicad() else { return };
    let dir = out("system");
    let made = fab(
        "two_boards.nsm",
        TWO_BOARDS,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let labels: Vec<_> = made.iter().map(|m| m.board.as_str()).collect();
    assert_eq!(labels, ["TwoBoards/power", "TwoBoards/led"]);

    for (sub, name) in [("power", "PowerBoard"), ("led", "LedBoard")] {
        let board = dir.join("TwoBoards").join(sub);
        for file in [
            format!("{name}-gerbers.zip"),
            format!("{name}.kicad_pcb"),
            "bom.csv".to_string(),
            "cpl.csv".to_string(),
            "fab-notes.txt".to_string(),
        ] {
            assert!(board.join(&file).is_file(), "{sub}/{file} was not written");
        }
        let notes = fs::read_to_string(board.join("fab-notes.txt")).unwrap();
        assert!(
            notes.contains("design rules check: passed"),
            "{sub}: {notes}"
        );
    }
    let bom = fs::read_to_string(dir.join("TwoBoards/led/bom.csv")).unwrap();
    assert!(bom.contains("C25076") && bom.contains("C2286"), "{bom}");
}

#[test]
fn a_route_budget_stops_fab_but_writes_the_incomplete_board_and_lists_the_connections_left() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let dir = out("route-budget");
    // `--allow-drc-violations` makes no difference: connections left are an error either way.
    for allow_drc_violations in [false, true] {
        let err = fab_with_options(
            "led.nsm",
            LED,
            &netsmith_pipeline::Loader::new(),
            &dir,
            &BuildPolicy::new(),
            &Libraries::standard(),
            None,
            &FabOptions {
                route_budget: Some(0),
                allow_drc_violations,
                ..FabOptions::default()
            },
        )
        .expect_err("no budget to route");
        assert!(
            err.contains("3 connections could not be routed")
                && err.contains("stopped when the router's work budget of 0 units was spent")
                && err.contains("--route-budget"),
            "{err}"
        );
        for line in ["net GND: D1.1 to J1.2", "net VCC: J1.1 to R1.1"] {
            assert!(err.contains(line), "{line} is not named in {err}");
        }
        assert!(
            err.contains("INCOMPLETE") && err.contains("routing-failure.txt"),
            "{err}"
        );
    }
    // The part that is routed can be opened: the board file and the Gerbers are written, and
    // marked, and every connection left is listed with its net and its two pads.
    let board = dir.join("LedExample");
    for file in [
        "LedExample.kicad_pcb",
        "LedExample-gerbers.zip",
        "fab-notes.txt",
        "routing-failure.txt",
    ] {
        assert!(board.join(file).is_file(), "{file} was not written");
    }
    let report = fs::read_to_string(board.join("routing-failure.txt")).unwrap();
    assert!(report.starts_with("INCOMPLETE: "), "{report}");
    for line in ["net GND: D1.1 at (", "net VCC: J1.1 at (", ") to R1.1 at ("] {
        assert!(report.contains(line), "{line} is not in {report}");
    }
    assert_eq!(report.matches("\nnet ").count(), 3, "{report}");
    // With no budget, each line is left out of budget, and the same is written for a program.
    assert_eq!(
        report
            .matches(": not finished, the work budget was spent; in its way:")
            .count(),
        3,
        "{report}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(board.join("routing-report.json")).unwrap())
            .unwrap();
    assert_eq!(json["why"].as_array().map(Vec::len), Some(3), "{json}");
    assert_eq!(json["why"][0]["stage"], "out-of-budget", "{json}");
    assert!(json["crowding"]["counts"].is_array(), "{json}");
    let notes = fs::read_to_string(board.join("fab-notes.txt")).unwrap();
    assert!(
        notes.contains("ERROR: INCOMPLETE: 3 connection(s) have no copper")
            && notes.contains("ERROR: not routed: net GND: D1.1 to J1.2")
            && notes.contains("NOT clean, packaged anyway"),
        "{notes}"
    );
}

static PROGRESS: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[test]
fn fab_says_which_stage_it_is_in_so_that_a_long_run_is_not_silent() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let dir = out("progress");
    let _ = fab_with_options(
        "led.nsm",
        LED,
        &netsmith_pipeline::Loader::new(),
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
        &FabOptions {
            route_budget: Some(0),
            progress: Some(|m| PROGRESS.lock().unwrap().push(m.to_string())),
            ..FabOptions::default()
        },
    );
    let said = PROGRESS.lock().unwrap().join("\n");
    assert!(said.contains("LedExample: placing 3 parts"), "{said}");
    assert!(said.contains("placed on a "), "{said}");
    assert!(said.contains("LedExample: routing: 3 connections"), "{said}");
}

#[test]
fn an_offline_run_says_in_the_notes_that_stock_and_price_were_not_checked() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let notes_of = |name: &str, offline: bool| {
        let dir = out(name);
        let made = fab_with_options(
            "led.nsm",
            LED,
            &netsmith_pipeline::Loader::new(),
            &dir,
            &BuildPolicy::new(),
            &Libraries::standard(),
            None,
            &FabOptions {
                offline,
                ..FabOptions::default()
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        (made[0].notes.clone(), read(&dir, "LedExample", "fab-notes.txt"))
    };
    let (summary, file) = notes_of("offline", true);
    assert!(file.contains(netsmith_fabricate::fab::OFFLINE_NOTE), "{file}");
    assert!(summary.contains(netsmith_fabricate::fab::OFFLINE_NOTE), "{summary}");
    let (_, file) = notes_of("online", false);
    assert!(!file.contains("offline:"), "{file}");
}

/// `fab` of the outline-and-pours example with `layout` as its layout file, in a folder of
/// its own.
fn fab_with_layout(
    name: &str,
    layout: &str,
) -> (TempDir, Result<Vec<netsmith_fabricate::fab::Fabricated>, String>) {
    fab_with_physical(name, OUTLINE_AND_POURS_PHYSICAL, layout)
}

/// [`fab_with_layout`], with `physical` as the example's physical file.
fn fab_with_physical(
    name: &str,
    physical: &str,
    layout: &str,
) -> (TempDir, Result<Vec<netsmith_fabricate::fab::Fabricated>, String>) {
    let cli = KicadCliExe::locate_runnable().expect("the caller checked that KiCad is here");
    let dir = out(name);
    let file = dir.join("source").join("outline_and_pours.pcb.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, layout).unwrap();
    let made = fab_with_options(
        "outline_and_pours.nsm",
        OUTLINE_AND_POURS,
        &netsmith_pipeline::Loader::new().with_physical(
            "outline_and_pours.nsm",
            "outline_and_pours.physical.nsm",
            physical,
        ),
        &dir.join("fab"),
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
        &FabOptions {
            layout: Some(file),
            ..FabOptions::default()
        },
    );
    (dir, made)
}

#[test]
fn the_outline_and_pours_example_passes_kicads_check_with_its_layout_file() {
    if kicad().is_none() {
        return;
    }
    let (dir, made) = fab_with_layout("outline-pours", OUTLINE_AND_POURS_LAYOUT);
    let made = made.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made.len(), 1);
    assert!(
        made[0].notes.contains("design rules check: passed"),
        "{}",
        made[0].notes
    );
    let pcb = read(
        &dir.join("fab"),
        "OutlineAndPours",
        "OutlineAndPours.kicad_pcb",
    );
    // The outline is 50 by 36 with round corners, and the slot is cut inside it.
    assert_eq!(
        pcb.matches("(gr_arc").count(),
        8,
        "four corners of the outline and of the slot"
    );
    // The keepout is where the physical file says: (18, 2) from the outline's corner at (20, 20).
    assert!(pcb.contains("(xy 38 22)"), "the keepout's corner");
    assert!(pcb.contains("(fp_text user \"REV A\""), "the label");
    // The ground pours are filled copper in the Gerbers, and the board is four layers.
    assert!(made[0].gerber_files.iter().any(|f| f.contains("F_Cu")));
    // KiCad plots the same board, with its outline, slot, keepout, pours and fiducials, and
    // agrees with netsmith's files.
    let report = netsmith_fab::cross_check(
        &dir.join("fab/OutlineAndPours/OutlineAndPours.kicad_pcb"),
        &KicadCliExe::locate_runnable().expect("checked above"),
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(report.ok(), "{report}");
    let notes = read(&dir.join("fab"), "OutlineAndPours", "fab-notes.txt");
    assert!(
        notes.contains("F.Cu is a pour on GND, B.Cu is a pour on GND"),
        "{notes}"
    );
}

#[test]
fn a_layout_file_entry_for_a_part_that_is_gone_is_read_past_and_fab_goes_on() {
    // P4 4.3.1: a stale entry is a note, not an error; `fab` writes no layout file.
    if kicad().is_none() {
        return;
    }
    let layout = format!(
        "{OUTLINE_AND_POURS_LAYOUT}\n[OutlineAndPours.parts.\"stage.old_cap\"]\nat = [10.0, 10.0]\n"
    );
    let (dir, made) = fab_with_layout("stale-layout", &layout);
    made.unwrap_or_else(|e| panic!("{e}"));
    assert!(dir.join("fab").exists());
    assert_eq!(
        fs::read_to_string(dir.join("source").join("outline_and_pours.pcb.toml")).unwrap(),
        layout,
        "fab writes no layout file"
    );
}

#[test]
fn an_example_whose_keepout_has_no_place_is_stopped_by_the_placement_check() {
    if kicad().is_none() {
        return;
    }
    let physical =
        OUTLINE_AND_POURS_PHYSICAL.replace("        .x &= 18mm\n        .y &= 2mm\n", "");
    assert_ne!(physical, OUTLINE_AND_POURS_PHYSICAL);
    let (_dir, made) = fab_with_physical("no-place", &physical, "version = 1\n");
    let err = made.expect_err("the keepout has nowhere to be");
    assert!(
        err.contains("the keepout `antenna` has no position"),
        "{err}"
    );
}

#[test]
fn a_part_the_layout_file_puts_on_the_bottom_is_on_the_back_in_the_package() {
    if kicad().is_none() {
        return;
    }
    // The capacitor is put where the placer puts no through-hole part's pins: at (25, 28) the
    // placer's place for the header (which moved when a net's pins went into path order, ADR
    // 0140) left the header's pins under the capacitor's courtyard.
    let (dir, made) = fab_with_layout(
        "bottom-part",
        &format!(
            "{OUTLINE_AND_POURS_LAYOUT}\n[OutlineAndPours.parts.\"stage.input_cap\"]\nat = [10.0, 28.0]\nside = \"bottom\"\n"
        ),
    );
    let made = made.unwrap_or_else(|e| panic!("{e}"));
    assert!(
        made[0].notes.contains("design rules check: passed"),
        "{}",
        made[0].notes
    );
    let cpl = read(&dir.join("fab"), "OutlineAndPours", "cpl.csv");
    let bottom: Vec<&str> = cpl.lines().filter(|l| l.contains(",bottom,")).collect();
    assert_eq!(bottom.len(), 1, "{cpl}");
    let pcb = read(
        &dir.join("fab"),
        "OutlineAndPours",
        "OutlineAndPours.kicad_pcb",
    );
    assert!(pcb.contains("(layer \"B.Cu\")"), "a footprint on the back");
}

#[test]
fn without_kicad_the_check_runs_and_the_files_are_the_same_bytes() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    // The same board with and without KiCad: the design rules check passes, and the
    // Gerbers, the drill files, the placement file and the bill of materials are the same
    // bytes, because they are netsmith's own and so is the check (ADR 0037).
    let with = out("no-kicad-with");
    let without = out("no-kicad-without");
    let run = |dir: &Path, kicad: Option<&dyn KicadCli>| {
        fab_with_options(
            "led.nsm",
            LED,
            &netsmith_pipeline::Loader::new(),
            dir,
            &BuildPolicy::new(),
            &Libraries::standard(),
            kicad,
            &FabOptions::default(),
        )
    };
    run(&without, None).unwrap_or_else(|e| panic!("{e}"));
    let notes = read(&without, "LedExample", "fab-notes.txt");
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(!notes.contains("not run"), "{notes}");
    if let Some(cli) = kicad() {
        run(&with, Some(&cli)).unwrap_or_else(|e| panic!("{e}"));
        for file in [
            "LedExample-gerbers.zip",
            "bom.csv",
            "cpl.csv",
            "LedExample.kicad_pcb",
            "fab-notes.txt",
        ] {
            let path = |d: &Path| d.join("LedExample").join(file);
            assert_eq!(
                fs::read(path(&with)).unwrap(),
                fs::read(path(&without)).unwrap(),
                "{file} depends on KiCad"
            );
        }
    }
}

/// Fabricates `source` with the cross-check on: KiCad plots the same board and every layer,
/// drill file and placement must agree with netsmith's own.
fn cross_checked(name: &str, source: &str) {
    let Some(cli) = kicad() else { return };
    let dir = out(&format!("cross-{name}"));
    let made = fab_with_options(
        &format!("{name}.nsm"),
        source,
        &netsmith_pipeline::Loader::new(),
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
        &FabOptions {
            cross_check: true,
            ..FabOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for board in &made {
        assert!(
            board
                .notes
                .contains("cross-check against KiCad: the files agree"),
            "{}",
            board.notes
        );
        // With KiCad both checks run (issue #1158), and `fab-notes.txt` has the viewer's.
        assert!(
            board
                .notes
                .contains("cross-check against netsmith's viewer: the Gerbers agree"),
            "{}",
            board.notes
        );
        assert!(!board.notes.contains("viewer comparison alone"), "{}", board.notes);
    }
}

/// The vias `fab` puts side by side for a current one via does not carry (issue #431) are
/// `via_dangling` to KiCad, which counts a via on its top layer alone (issue #1207): the project
/// file `fab` writes makes the rule a warning, so KiCad's own check of the board has no error,
/// and the cross-check, which leaves a via of a cluster out, still agrees.
#[test]
fn kicads_check_of_a_via_cluster_board_calls_the_extra_vias_dangling_as_warnings_only() {
    let Some(cli) = kicad() else { return };
    let dir = out("cluster-dangling");
    let made = fab_with_options(
        "buck_converter.nsm",
        BUCK_CONVERTER,
        &netsmith_pipeline::Loader::new(),
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        Some(&cli),
        &FabOptions {
            cross_check: true,
            ..FabOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for board in &made {
        assert!(
            board
                .notes
                .contains("cross-check against KiCad: the files agree"),
            "{}",
            board.notes
        );
    }
    let name = "BuckConverterExample";
    let pro = read(&dir, name, &format!("{name}.kicad_pro"));
    assert!(pro.contains(r#""via_dangling": "warning""#), "{pro}");
    let json = cli
        .drc_json(&dir.join(name).join(format!("{name}.kicad_pcb")))
        .unwrap_or_else(|e| panic!("{e}"));
    let found = netsmith_fab::parse_kicad_drc(&json).unwrap();
    let dangling: Vec<_> = found.iter().filter(|k| k.kind == "via_dangling").collect();
    assert!(
        !dangling.is_empty(),
        "KiCad finds the extra vias of the cluster dangling:\n{found:#?}"
    );
    assert!(
        dangling.iter().all(|k| k.severity.word() == "warning"),
        "{dangling:#?}"
    );
    let errors: Vec<_> = found.iter().filter(|k| k.severity.word() == "error").collect();
    assert!(errors.is_empty(), "KiCad's check has no error: {errors:#?}");
}

/// No two zones of one net that overlap on a layer of the board `fab` writes share a priority:
/// KiCad 9.0.8 calls them an error, `zones_intersect` ("intersecting zones must have distinct
/// priorities"), and the teardrops round a via of the via-cluster board, where two tracks of one
/// net meet, were two such zones, each at KiCad's teardrop priority. With no KiCad: the check
/// above holds the same board to KiCad's own.
#[test]
fn the_zones_of_one_net_that_overlap_on_a_layer_have_distinct_priorities() {
    let dir = out("cluster-priorities");
    fab(
        "buck_converter.nsm",
        BUCK_CONVERTER,
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let name = "BuckConverterExample";
    let pcb = read(&dir, name, &format!("{name}.kicad_pcb"));
    let art = netsmith_geom::Artwork::parse(&pcb).unwrap_or_else(|e| panic!("{e}"));
    let zones: Vec<_> = art
        .zones
        .iter()
        .filter(|z| z.owner.is_empty() && z.keepout.is_none())
        .collect();
    assert!(
        zones.iter().filter(|z| z.teardrop).count() > 1,
        "the board has teardrops"
    );
    let mut pairs = 0;
    for (i, a) in zones.iter().enumerate() {
        for b in &zones[i + 1..] {
            let shared = a.layers.iter().any(|l| b.layers.contains(l));
            if a.net == b.net && shared && netsmith_geom::zones_overlap(a, b) {
                pairs += 1;
                assert_ne!(
                    a.priority, b.priority,
                    "two zones of {:?} on {:?} overlap with one priority",
                    a.net, a.layers
                );
            }
        }
    }
    assert!(pairs > 0, "the board has zones of one net that overlap");
}

/// `--cross-check` with no KiCad runs netsmith's viewer comparison alone (issue #1158): the
/// notes, `fab-notes.txt` too, say that it agrees and that it was the only one that ran.
#[test]
fn the_cross_check_without_kicad_runs_the_viewer_comparison_alone() {
    let dir = out("cross-viewer");
    let made = fab_with_options(
        "led.nsm",
        LED,
        &netsmith_pipeline::Loader::new(),
        &dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
        &FabOptions {
            cross_check: true,
            ..FabOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(made.len(), 1);
    let board = &made[0];
    for text in [
        board.notes.clone(),
        fs::read_to_string(board.dir.join("fab-notes.txt")).unwrap(),
    ] {
        assert!(
            text.contains("cross-check against netsmith's viewer: the Gerbers agree with the board model"),
            "{text}"
        );
        assert!(text.contains("top "), "{text}");
        assert!(text.contains("bottom "), "{text}");
        assert!(text.contains("viewer comparison alone"), "{text}");
        assert!(!text.contains("against KiCad"), "{text}");
    }
}

#[test]
fn the_led_example_agrees_with_kicads_own_plot() {
    cross_checked("led", LED);
}

#[test]
fn the_regulator_example_agrees_with_kicads_own_plot() {
    cross_checked("linear_regulator", REGULATOR);
}

#[test]
fn the_four_layer_example_agrees_with_kicads_own_plot() {
    cross_checked("four_layer", FOUR_LAYER);
}

/// A build-up whose dielectric layers are pressed from several plies (three sheets of 7628
/// between each outer layer and its plane) is written as KiCad writes one, a sublayer for each
/// ply after the first, and KiCad reads the board file and plots what netsmith plots.
#[test]
fn a_four_layer_board_of_several_plies_agrees_with_kicads_own_plot() {
    let source = FOUR_LAYER
        .replace(
            "import std::mfg::jlcpcb::FourLayer",
            "import std::mfg::jlcpcb_buildups::JlcFourLayer04161H7628C",
        )
        .replace(".process: FourLayer\n", ".process: JlcFourLayer04161H7628C\n");
    cross_checked("four_layer_plies", &source);
}

#[test]
fn the_two_board_example_agrees_with_kicads_own_plot() {
    cross_checked("two_boards", TWO_BOARDS);
}
