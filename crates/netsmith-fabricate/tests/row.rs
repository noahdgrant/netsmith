//! The `row` statement of a physical file (ADR 0048, "Syntax decisions" 10), from the file to
//! the package: the placer holds the pitch and the common line, and a pad moved by hand is a
//! finding that names the statement's line and the two neighbours. The board is invented: a
//! module of one-pin-pair headers that stand for a row of test pads, seven where the board is
//! fabricated and twelve where only the designators are read.

use netsmith_testkit::TempDir;
use std::fs;

use netsmith_fabricate::fab::{FabOptions, Fabricated, fab_with_options};
use netsmith_pipeline::{Libraries, build_with};
use netsmith_check::Loader;
use netsmith_fab::KicadCliExe;
use netsmith_solve::Catalogs;

/// A board of `n` one-pin-pair headers in a module.
fn board(n: usize) -> String {
    let pads: String = (1..=n).map(|k| format!("    .tp{k}: Header1x2\n")).collect();
    format!(
        "\
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

module Pads {{
{pads}}}

board Widget {{
    .process: TwoLayer {{
        .stackup.thickness &= 1.6mm
    }}
    .pads: Pads
}}
"
    )
}

/// The physical file of [`board`]`(n)` in an outline of `width` by `height` mm, with the row of
/// its `n` headers on line 11 (a finding must say so).
fn physical(n: usize, width: u32, height: u32) -> String {
    format!(
        "\
import std::pcb::Outline

physical for Widget {{
    case {{
        .outline: Outline {{
            .width &= {width}mm
            .height &= {height}mm
        }}
    }}

    row .pads.tp1 .. .pads.tp{n} along x pitch 5mm +/- 0.05mm
}}
"
    )
}

/// The headers the fab tests place. A pose the placer's legalising pass tries moves the whole
/// row with the part, so its work grows with the headers and the outline: twelve headers in 80
/// by 40 mm took 2 to 3 minutes a test on CI, and seven in 50 by 20 mm show the same.
const FAB_PADS: usize = 7;

/// The fab tests' board and its physical file.
fn fab_board() -> (String, String) {
    (board(FAB_PADS), physical(FAB_PADS, 50, 20))
}

fn have_libraries() -> bool {
    KicadCliExe::locate_runnable().is_some()
}

fn fab(
    name: &str,
    layout: &str,
    catalogs: &Catalogs,
) -> (TempDir, Result<Vec<Fabricated>, String>) {
    let (board, physical) = fab_board();
    let dir = TempDir::unused(&format!("row-test-{name}"));
    let file = dir.join("source").join("widget.pcb.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    if !layout.is_empty() {
        fs::write(&file, layout).unwrap();
    }
    let made = fab_with_options(
        "widget.nsm",
        &board,
        &Loader::std().with_physical("widget.nsm", "widget.physical.nsm", &physical),
        &dir.join("fab"),
        catalogs,
        &Libraries::standard(),
        None,
        &FabOptions {
            layout: Some(file),
            ..FabOptions::default()
        },
    );
    (dir, made)
}

#[test]
fn the_placer_holds_a_row_and_the_package_counts_each_pair() {
    if !have_libraries() {
        return;
    }
    let (_dir, made) = fab("met", "", &Catalogs::jlcpcb());
    let made = made.unwrap_or_else(|e| panic!("{e}"));
    let notes = &made[0].notes;
    // Six pairs of neighbours, a pitch and a common line each.
    assert!(
        notes.contains("design rules check: passed")
            && notes.contains("constraints: 12 of 12 satisfied"),
        "{notes}"
    );
}

#[test]
fn a_pad_moved_by_hand_is_a_finding_with_the_row_s_line_and_the_two_neighbours() {
    if !have_libraries() {
        return;
    }
    // The layout file's place wins over the placer, and the check measures it: `tp7` is 2 mm
    // too far from `tp6`, and each is off the common line of its neighbours.
    let moved = "version = 1\n[Widget.parts.\"pads.tp6\"]\nat = [30.0, 10.0]\n[Widget.parts.\"pads.tp7\"]\nat = [37.0, 10.0]\n";
    let (_dir, made) = fab("moved", moved, &Catalogs::jlcpcb());
    let e = made.expect_err("tp7 is 7 mm from tp6");
    assert!(
        e.contains("error [constraint] constraint pads.tp7.place.x - pads.tp6.place.x (widget.physical.nsm:11) is violated")
            && e.contains("is 7 mm along x, and it allows 4.95 to 5.05 mm (1.95 mm over)"),
        "{e}"
    );
    // The two neighbours by designator and path: `tp6` is J6 and `tp7` is J7 in natural order.
    assert!(
        e.contains("J7 (`pads.tp7`") && e.contains("J6 (`pads.tp6`"),
        "{e}"
    );
}

#[test]
fn parts_are_numbered_in_natural_order_so_the_names_and_the_labels_agree() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    // Twelve, so that J10 to J12 come after J9 and not after J1.
    let loader =
        Loader::std().with_physical("widget.nsm", "widget.physical.nsm", &physical(12, 80, 40));
    let built = build_with(
        "widget.nsm",
        &board(12),
        &loader,
        &Catalogs::jlcpcb(),
        &Libraries::standard(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let design = &built[0].design;
    let refdes = |path: &str| {
        design
            .parts
            .iter()
            .find(|p| p.path == path)
            .unwrap_or_else(|| panic!("no part {path}"))
            .refdes
            .clone()
    };
    for n in 1..=12 {
        assert_eq!(refdes(&format!("pads.tp{n}")), format!("J{n}"));
    }
}
