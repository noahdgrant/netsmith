//! A consigned part (ADR 0083): the owner buys it and ships it to the board
//! house, which places and solders it. It is in `cpl.csv` and `bom.csv`, needs no `lcsc`, is
//! printed as `consigned` by `build`. The boards and the parts are invented.

use netsmith_fabricate::fab::fab;
use netsmith_pipeline::{Libraries, build, outcome_with};
use netsmith_pipeline::Loader;
use netsmith_pipeline::BuildPolicy;
use netsmith_testkit::TempDir;
use std::fs;

use crate::common::road::{self, Bench, RESISTOR_HEADER};

/// A part that the project's own row has with no `lcsc`, as a processor that the supplier does
/// not stock and the owner buys elsewhere.
const ROWS: &str = "ZZR-1234,ZZR,1.234kohm +/- 0.1%,100mW,0402,,,,,https://example.invalid/zzr-1234,,\n";

fn board(mode: &str) -> String {
    format!(
        r#"
import std::parts::connector::Header1x2
import std::parts::passive::Resistor
import std::sources::Rail
import std::mfg::jlcpcb::TwoLayer

module Pair {{
    .supply: Rail
    .assembly_mode: AssemblyMode
    .a: Resistor {{ .resistance &= 1.23kohm..1.24kohm }}
    .b: Resistor {{ .resistance &= 1.23kohm..1.24kohm }}
    .a.assembly &= .assembly_mode
    .supply.pos ~> .a ~> .b ~> .supply.neg
}}

board Invented {{
    .process: TwoLayer {{
        .stackup.thickness &= 1.6mm
    }}
    .supply: Rail {{
        .voltage &= 5V +/- 5%
        .pos.net &= "VCC"
        .neg.net &= "GND"
    }}
    .pair: Pair {{
{mode}
    }}
    .supply ~ .pair.supply
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
}}
"#
    )
}

// ---- the statement ----

#[test]
fn a_part_the_board_marks_consigned_is_assembled_by_the_board_house_with_no_number_needed() {
    // `.b` is a part of the module that the board cannot reach: give it to the hand by the
    // module's own value, and `.a` is consigned. Here both are stated in one definition.
    let src = board("        .assembly_mode &= AssemblyMode::Consigned").replace(
        ".a.assembly &= .assembly_mode\n",
        ".a.assembly &= .assembly_mode\n    .b.assembly &= AssemblyMode::Hand\n",
    );
    let bench = bench();
    let outcome = outcome_with(&bench.name, &src, &Loader::new(), &BuildPolicy::new(), None)
        .unwrap_or_else(|e| panic!("{}", netsmith_pipeline::render_problems(&e)));
    let b = &outcome.boards[0];
    let consigned: Vec<_> = b
        .sourcing
        .iter()
        .filter(|s| s.assembly == netsmith_core::Assembly::Consigned)
        .collect();
    assert_eq!(consigned.len(), 1, "{:#?}", b.sourcing);
    assert!(consigned[0].assembled() && !consigned[0].needs_part_number());
    assert_eq!(consigned[0].mpn.as_deref(), Some("ZZR-1234"));
    assert_eq!(consigned[0].sku, None);
}

// ---- the build ----

#[test]
fn the_report_prints_a_consigned_part_as_consigned() {
    // The report names each part's footprint, which needs KiCad's libraries (the `kicad` job).
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let src = board("        .assembly_mode &= AssemblyMode::Consigned").replace(
        ".a.assembly &= .assembly_mode\n",
        ".a.assembly &= .assembly_mode\n    .b.assembly &= AssemblyMode::Hand\n",
    );
    let bench = bench();
    let boards = build(&bench.name, &src, &BuildPolicy::new()).unwrap_or_else(|e| panic!("{e}"));
    let line = boards[0]
        .report
        .lines()
        .find(|l| l.trim_start().starts_with("R1"))
        .unwrap_or_else(|| panic!("{}", boards[0].report));
    assert!(line.trim_end().ends_with("consigned"), "{line}");
    assert!(boards[0].report.contains("hand-soldered"));
}

// ---- fab ----

fn run(source: &str, dir: &std::path::Path) -> Result<Vec<netsmith_fabricate::fab::Fabricated>, String> {
    let bench = bench();
    fab(
        &bench.name,
        source,
        dir,
        &BuildPolicy::new(),
        &Libraries::standard(),
        None,
    )
}

#[test]
fn fab_places_a_consigned_part_lists_it_in_bom_and_cpl_and_asks_for_no_number() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let dir = TempDir::unused("fab-consigned");
    // `.a` is consigned and has no `lcsc`; `.b` is by hand. Without `consigned` the same
    // board is refused for the number of `.a`.
    let hand_b = |mode: &str| {
        board(mode).replace(
            ".a.assembly &= .assembly_mode\n",
            ".a.assembly &= .assembly_mode\n    .b.assembly &= AssemblyMode::Hand\n",
        )
    };
    let err = run(&hand_b(""), &dir).expect_err("a part to assemble needs a number");
    assert!(
        err.contains("no offer in any of the project's supply channels") && err.contains("R1"),
        "{err}"
    );

    let dir = TempDir::unused("fab-consigned-ok");
    let made = run(
        &hand_b("        .assembly_mode &= AssemblyMode::Consigned"),
        &dir,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let out = dir.join("Invented");
    let bom = fs::read_to_string(out.join("bom.csv")).unwrap();
    assert!(
        bom.lines()
            .any(|l| l.starts_with("ZZR-1234,R1,") && l.ends_with(",")),
        "{bom}"
    );
    assert!(!bom.contains("R2"), "{bom}");
    let cpl = fs::read_to_string(out.join("cpl.csv")).unwrap();
    assert!(cpl.lines().any(|l| l.starts_with("R1,")), "{cpl}");
    assert!(!cpl.lines().any(|l| l.starts_with("R2,")), "{cpl}");
    let notes = fs::read_to_string(out.join("fab-notes.txt")).unwrap();
    assert!(
        notes.contains("consigned: R1 (ZZR-1234, 1 part)")
            && notes.contains("you ship these parts to JLCPCB"),
        "{notes}"
    );
    assert!(notes.contains("hand-solder: J1, R2"), "{notes}");
    assert!(!notes.contains("unassembled"), "{notes}");
    assert!(made[0].notes.contains("consigned: R1"), "{}", made[0].notes);
}

/// A folder with the project's file of `resistor` rows ([`ROWS`]) beside the source.
fn bench() -> Bench {
    road::bench("consigned", "invented.nsm", &[("resistor", &format!("{RESISTOR_HEADER}\n{ROWS}"))])
}
