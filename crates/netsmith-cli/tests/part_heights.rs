//! A part's height (P3 3.1; switch plan R5): `board fab` checks a
//! height limit with the heights the parts and their rows give, names a part whose height is not
//! given, makes that an error when constraints are strict, and refuses a part too tall for a
//! limit. The board is the LED port with an invented part that gives no height, under a lid.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../../examples/led.nsm");

/// The LED port with `spare`, an invented part of no height, and `extra` in the board.
fn source(extra: &str) -> String {
    LED.replacen(
        "board LedExample {\n",
        &format!(
            "part Box {{
    .kind ?= PartKind::Resistor
    .assembly ?= AssemblyMode::Hand
    pins {{ .a passive \"1\" \"1\"; .b passive \"2\" \"2\" }}
    order (.mpn, .manufacturer, .package) {{ \"BOX-1\" \"Acme\" \"0402\" source \"invented for netsmith's tests\" }}
}}

board LedExample {{
    .spare: Box
    .spare.a ~ .power_in.p1
    .spare.b ~ .power_in.p2
{extra}"
        ),
        1,
    )
}

/// A 30 by 20 mm board under a lid that allows `limit` on its top face.
fn physical(limit: &str) -> String {
    format!(
        "import std::pcb::{{Keepout, Outline}}

physical for LedExample {{
    case {{
        .outline: Outline {{ .width &= 30mm; .height &= 20mm }}
    }}
    .lid: Keepout {{ .x &= 0mm; .y &= 0mm; .width &= 30mm; .height &= 20mm; .layers &= \"top\"; .max_height &= {limit} }}
}}
"
    )
}

fn project(label: &str, extra: &str, limit: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(root.join("src/main.nsm"), source(extra)).unwrap();
    fs::write(root.join("src/main.physical.nsm"), physical(limit)).unwrap();
    root
}

/// `board fab` with `args`, with no KiCad and the std it embeds.
fn fab(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["board", "fab", "src/main.nsm", "--out", "fab"])
        .args(args)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .env_remove("NETSMITH_STD")
        .env_remove("NETSMITH_RESET_STD")
        .output()
        .unwrap()
}

fn text(run: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    )
}

const UNCHECKED: &str = "height of `spare` (U1) is unchecked: the keepout `lid` limits parts on the top face to 10.00 mm and the part states no height";

#[test]
fn a_part_that_gives_no_height_is_named_and_the_rows_heights_are_checked() {
    let root = project("heights-unknown", "", "10mm");
    let run = fab(&root, &[]);
    assert!(run.status.success(), "{}", text(&run));
    assert!(text(&run).contains(&format!("warning: {UNCHECKED}")), "{}", text(&run));
    let notes = fs::read_to_string(root.join("fab/LedExample/fab-notes.txt")).unwrap();
    // The other three parts' heights are their rows', with the row named (P3 3.1.1).
    for want in [
        "note: 3 of 4 parts have a known height (0 stated in the design, 3 from catalog rows, 0 the package standard's maximum)",
        "note: height of D1 (`led`) is 0.70 mm, from the `height` of catalog row KT-0603R (C2286)",
        "note: height of J1 (`power_in`) is 8.90 mm, from the `height` of catalog row PH2.54-1X2P-H25 (C42431798)",
        "note: height of R1 (`r1`) is 0.40 mm, from the `height` of catalog row 0402WGF3300TCE (C25104)",
    ] {
        assert!(notes.contains(want), "{want}\n{notes}");
    }
    assert!(notes.contains(&format!("warning: {UNCHECKED}")), "{notes}");
}

#[test]
fn strict_makes_a_height_not_given_an_error() {
    let root = project("heights-strict", "", "10mm");
    let run = fab(&root, &["--strict"]);
    assert!(!run.status.success(), "{}", text(&run));
    assert!(
        text(&run).contains(&format!(
            "error: LedExample: {UNCHECKED} (say `.spare.height &= 8mm`, with the real number); this is an error because constraints are strict"
        )),
        "{}",
        text(&run)
    );
    // A height the circuit states for it is checked, and the strict run passes.
    let root = project("heights-stated", "    .spare.height &= 0.5mm\n", "10mm");
    let run = fab(&root, &["--strict"]);
    assert!(run.status.success(), "{}", text(&run));
    assert!(!text(&run).contains("is unchecked"), "{}", text(&run));
}

/// `netsmith` with `args`, as [`fab`] runs it.
fn netsmith(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(args)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .env_remove("NETSMITH_STD")
        .env_remove("NETSMITH_RESET_STD")
        .output()
        .unwrap()
}

#[test]
fn layout_check_warns_of_a_height_not_given_and_strict_makes_it_an_error() {
    let root = project("heights-layout-check", "", "10mm");
    let set = netsmith(
        &root,
        &["layout", "set", "spare", "--file", "src/main.nsm", "--at", "15,10", "--lock"],
    );
    assert!(set.status.success(), "{}", text(&set));
    let check = |strict: bool| {
        let mut args = vec!["layout", "check", "--file", "src/main.nsm"];
        if strict {
            args.push("--strict");
        }
        netsmith(&root, &args)
    };
    let run = check(false);
    assert!(run.status.success(), "{}", text(&run));
    assert!(text(&run).contains("is unchecked"), "{}", text(&run));
    // `--strict` makes every warning an error (the owner, 2026-12-27).
    let run = check(true);
    assert_eq!(run.status.code(), Some(1), "{}", text(&run));
    assert!(text(&run).contains("is unchecked"), "{}", text(&run));
}

#[test]
fn a_row_too_tall_for_the_limit_is_refused() {
    // The header's row is 8.9 mm, over a lid of 8 mm: the check fails, where before P3 it had
    // no height to fail on.
    let root = project("heights-tall", "    .spare.height &= 0.5mm\n", "8mm");
    let run = fab(&root, &[]);
    assert!(!run.status.success(), "{}", text(&run));
    assert!(
        text(&run).contains(
            "`power_in` (J1) stands 8.90 mm tall on the top face, and the keepout `lid` allows 8.00 mm there (0.90 mm too tall)"
        ),
        "{}",
        text(&run)
    );
}
