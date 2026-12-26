//! The pin optimizer (ADR 0101, issue #109), measured and then end to end. The board is invented:
//! a 10-pin microcontroller whose pins all offer `GPIO` (no std part states `fn`), a 10-pin
//! connector joined to it in mirror order, every part held in place by the physical file, and
//! the back of the board closed to copper so that crossing lines cannot be resolved with vias.
//! The front is closed too, except for the strip between the rows and the pads' own reach: the
//! ends of the rows and the sides above and below them are keepouts that forbid tracks, so no
//! line can go round a row. That was needed once the router searched in eight directions and
//! routed even the first assignment round the ends of the rows (issue #415).
//! Only the pin map differs between runs. With the pins the first assignment gives (request `gK`
//! on `p0(K-1)`) the 10 nets cross each other 45 times; mirrored they cross none.

use std::fs;
use std::path::Path;


use netsmith_fabricate::fab::{FabOptions, PinsMode, PinsUse, fab_with_options};

use netsmith_pipeline::Libraries;
use netsmith_check::Loader;
use netsmith_kicad::{Mapping, SymbolLib};
use netsmith_pcb::FootprintLibrary;
use netsmith_solve::Catalogs;
use netsmith_testkit::{TempDir, sample_footprints, sample_symbols};

pub const KICAD_TOML: &str = "\
[[library]]
name = \"swap\"
footprints = \"libs/swap.pretty\"

[[part]]
kind = \"Zmcu\"
package = \"Row\"
default = true
footprint = \"swap:Row\"

[[part]]
kind = \"Con10\"
package = \"Row\"
default = true
footprint = \"swap:Con\"
";

/// Ten pads of 0.4 by 1.4 mm, 0.8 mm apart.
pub fn mcu_footprint() -> String {
    let mut text = String::from(
        "(footprint \"Row\" (version 20241229) (generator \"netsmith-test\") (layer \"F.Cu\") \
         (property \"Reference\" \"REF**\" (at 0 -3 0) (layer \"F.SilkS\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
         (property \"Value\" \"Row\" (at 0 3 0) (layer \"F.Fab\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
         (attr smd)",
    );
    for i in 0..10 {
        let x = -3.6 + 0.8 * f64::from(i);
        text.push_str(&format!(
            " (pad \"{}\" smd rect (at {x:.2} 0) (size 0.4 1.4) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\"))",
            i + 1
        ));
    }
    text.push_str(
        " (fp_rect (start -4.5 -1.2) (end 4.5 1.2) (stroke (width 0.05) (type solid)) (fill none) (layer \"F.CrtYd\")))\n",
    );
    text
}

/// Ten pads on the top face, 2.54 mm apart.
pub fn con_footprint() -> String {
    let mut text = String::from(
        "(footprint \"Con\" (version 20241229) (generator \"netsmith-test\") (layer \"F.Cu\") \
         (property \"Reference\" \"REF**\" (at 0 -3 0) (layer \"F.SilkS\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
         (property \"Value\" \"Con\" (at 0 3 0) (layer \"F.Fab\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
         (attr smd)",
    );
    for i in 0..10 {
        let x = -11.43 + 2.54 * f64::from(i);
        text.push_str(&format!(
            " (pad \"{}\" smd rect (at {x:.2} 0) (size 1.7 2.2) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\"))",
            i + 1
        ));
    }
    text.push_str(
        " (fp_rect (start -12.7 -1.5) (end 12.7 1.5) (stroke (width 0.05) (type solid)) (fill none) (layer \"F.CrtYd\")))\n",
    );
    text
}

/// The parts of the board, `Zmcu` first, with `fn` lists as no std part has today.
pub const PARTS: &str = "\
/// An invented microcontroller: every pin offers `GPIO`.
part Zmcu {
    .designator &= \"U\"
    peripheral UARTE0 on GPIO { UARTE0_TX:output UARTE0_RX:input }
    pins {
        .p00 bidirectional \"P0.00\" \"1\" fn GPIO
        .p01 bidirectional \"P0.01\" \"2\" fn GPIO
        .p02 bidirectional \"P0.02\" \"3\" fn GPIO
        .p03 bidirectional \"P0.03\" \"4\" fn GPIO
        .p04 bidirectional \"P0.04\" \"5\" fn GPIO
        .p05 bidirectional \"P0.05\" \"6\" fn GPIO
        .p06 bidirectional \"P0.06\" \"7\" fn GPIO
        .p07 bidirectional \"P0.07\" \"8\" fn GPIO
        .p08 bidirectional \"P0.08\" \"9\" fn GPIO
        .p09 bidirectional \"P0.09\" \"10\" fn GPIO
    }
    .package: Package
}

/// An invented ten-pin connector.
part Con10 {
    .designator &= \"J\"
    pins {
        .p1 passive \"1\" \"1\"
        .p2 passive \"2\" \"2\"
        .p3 passive \"3\" \"3\"
        .p4 passive \"4\" \"4\"
        .p5 passive \"5\" \"5\"
        .p6 passive \"6\" \"6\"
        .p7 passive \"7\" \"7\"
        .p8 passive \"8\" \"8\"
        .p9 passive \"9\" \"9\"
        .p10 passive \"10\" \"10\"
    }
    .package: Package
}
";

/// The physical file: the outline, and the two parts held where they are.
pub fn physical(width: f64, height: f64, mcu_y: f64) -> String {
    format!(
        "import std::pcb::{{Keepout, Outline}}

physical for Swaps {{
    case {{
        .outline: Outline {{
            .width &= {width}mm
            .height &= {height}mm
        }}
    }}
    // The back of the board is reserved: no track, via or copper on it.
    .back: Keepout {{
        .x &= 0mm
        .y &= 0mm
        .width &= {width}mm
        .height &= {height}mm
        .layers &= \"bottom\"
        .tracks &= \"forbid\"
        .vias &= \"forbid\"
        .copper &= \"forbid\"
        .parts &= \"allow\"
    }}
    // The front is closed round the rows (ends, above and below): no track goes round them.
    .left_end: Keepout {{
        .x &= 0mm
        .y &= 0mm
        .width &= {end}mm
        .height &= {height}mm
        .layers &= \"top\"
        .tracks &= \"forbid\"
        .parts &= \"allow\"
    }}
    .right_end: Keepout {{
        .x &= {right}mm
        .y &= 0mm
        .width &= {end}mm
        .height &= {height}mm
        .layers &= \"top\"
        .tracks &= \"forbid\"
        .parts &= \"allow\"
    }}
    .above: Keepout {{
        .x &= 0mm
        .y &= {above}mm
        .width &= {width}mm
        .height &= {above_h}mm
        .layers &= \"top\"
        .tracks &= \"forbid\"
        .parts &= \"allow\"
    }}
    .below: Keepout {{
        .x &= 0mm
        .y &= 0mm
        .width &= {width}mm
        .height &= 2.8mm
        .layers &= \"top\"
        .tracks &= \"forbid\"
        .parts &= \"allow\"
    }}
    .j.place.side &= \"top\"
    .j.place.rotation &= 0
    .j.place.x &= {cx}mm +/- 0.1mm
    .j.place.y &= 4mm +/- 0.1mm
    .u.place.side &= \"top\"
    .u.place.rotation &= 0
    .u.place.x &= {cx}mm +/- 0.1mm
    .u.place.y &= {mcu_y}mm +/- 0.1mm
}}
",
        cx = width / 2.0,
        above = mcu_y + 0.8,
        above_h = (height - mcu_y - 0.8).min(2.7),
        end = width / 2.0 - 12.7,
        right = width / 2.0 + 12.7
    )
}

/// The project libraries of the board in `dir`: the two footprints, and the sample libraries.
pub fn libraries(dir: &Path) -> Libraries {
    fs::create_dir_all(dir.join("libs/swap.pretty")).unwrap();
    fs::write(dir.join("kicad.toml"), KICAD_TOML).unwrap();
    fs::write(dir.join("libs/swap.pretty/Row.kicad_mod"), mcu_footprint()).unwrap();
    fs::write(dir.join("libs/swap.pretty/Con.kicad_mod"), con_footprint()).unwrap();
    Libraries::with_mapping(
        Mapping::for_project(Some(dir)).unwrap(),
        SymbolLib::at(sample_symbols()),
        FootprintLibrary::at(sample_footprints()),
    )
}

/// The size of the board the tests use: wide and short enough that the router, with no copper
/// on the back, cannot cross the lines the first assignment leaves.
const WIDTH: f64 = 28.0;
const HEIGHT: f64 = 11.0;
const MCU_Y: f64 = 7.5;


fn loader(pins: Option<&str>) -> Loader {
    let mut loader = Loader::std().with_physical(
        "swaps.nsm",
        "swaps.physical.nsm",
        &physical(WIDTH, HEIGHT, MCU_Y),
    );
    if let Some(text) = pins {
        loader.attach_pins("swaps.nsm", "swaps.pins.toml", text);
    }
    loader
}


#[test]
fn a_board_with_no_requests_is_made_exactly_as_before() {
    // The same parts and nets with every pin named by the source: nothing to move, with or
    // without the optimizer, and the same failure.
    let dir = TempDir::new("pin-swaps-libs-plain");
    let libs = libraries(dir.path());
    let mut text = format!(
        "import std::mfg::jlcpcb::TwoLayer\n\n{PARTS}\nboard Swaps {{\n    .process: TwoLayer {{ .stackup.thickness &= 1.6mm }}\n    .u: Zmcu {{ .assembly &= AssemblyMode::Hand }}\n    .j: Con10 {{ .assembly &= AssemblyMode::Hand }}\n"
    );
    for k in 1..=10 {
        text.push_str(&format!("    .u.p{:02} ~ .j.p{}\n", k - 1, 11 - k));
    }
    text.push_str("}\n");
    let run = |mode: Option<PinsMode>| {
        let dir = TempDir::unused("pin-swaps-plain");
        let pin_file = dir.join("swaps.pins.toml");
        let result = fab_with_options(
            "swaps.nsm",
            &text,
            &loader(None),
            &dir.join("fab"),
            &Catalogs::jlcpcb(),
            &libs,
            None,
            &FabOptions {
                    pins: mode.map(|mode| PinsUse::new(mode, pin_file.clone())),
                ..FabOptions::default()
            },
        );
        assert!(!pin_file.exists());
        assert!(!dir.join("fab/pins.proposed.toml").exists());
        result.expect_err("with the pins on p00 to p09 in order the board does not route")
    };
    let off = run(None);
    assert_eq!(off, run(Some(PinsMode::Auto)));
    assert_eq!(off, run(Some(PinsMode::Locked)));
}

#[test]
fn a_moved_request_for_a_class_records_the_channel_of_its_new_pin() {
    // #787: the proposal carries the function of the new pin, so the file it makes says it.
    use netsmith_fabricate::pin_swap::{Proposal, Score};
    let file = netsmith_check::PinFile::parse(
        "version = 1\n\n[B.pins.a]\npin = \"p02\"\nfunction = \"AIN0\"\nsource = \"auto\"\n",
    )
    .unwrap();
    let score = Score {
        crossings: 0,
        ratsnest_um: 0,
    };
    let proposal = Proposal {
        picks: [("a".to_string(), "p03".to_string())].into(),
        functions: [("a".to_string(), "AIN1".to_string())].into(),
        moves: Vec::new(),
        before: score,
        after: score,
    };
    let moved = proposal.applied_to(&file, "B");
    assert_eq!(
        moved.to_text(),
        "version = 1\n\n[B.pins.a]\npin = \"p03\"\nfunction = \"AIN1\"\nsource = \"auto\"\n"
    );
}
