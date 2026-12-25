//! `netsmith import part from-symbol --reset` (#453): the draft part file in the reset language,
//! checked on the reset road once each kind is decided. The old language's draft is the
//! command line's test (`crates/netsmith-cli/tests/part_from_symbol.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_testkit::TempDir;
use netsmith_tools::Language;
use netsmith_tools::part_draft::{draft, draft_in};

use crate::common;

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// The draft of `symbol` in the file `file` below `examples/`, in `language`.
fn drafted(file: &str, symbol: &str, language: Language) -> String {
    let path = examples().join(file);
    let text = fs::read_to_string(&path).unwrap();
    let found = netsmith_kicad::symbol_in(&text, file, symbol).unwrap_or_else(|e| panic!("{e}"));
    draft_in(&found, file, symbol, language)
}

const CHARGER: &str = "power_manifold_charger/reference/charger-module.kicad_sch";
const BENCH: &str = "schematic_bench/libs/bench.kicad_sym";

/// `text` as `part.nsm` in a folder of its own, checked on the reset road.
fn check(text: &str) -> netsmith_semantics::Checked {
    let dir = TempDir::new("part-draft-reset");
    let folder = dir.join("parts");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("part.nsm");
    fs::write(&path, text).unwrap();
    common::reset::checked(&path)
}

#[test]
fn the_old_draft_is_unchanged_by_the_reset_language() {
    let path = examples().join(BENCH);
    let text = fs::read_to_string(&path).unwrap();
    let found = netsmith_kicad::symbol_in(&text, BENCH, "DualOpAmp").unwrap();
    assert_eq!(
        draft(&found, BENCH, "DualOpAmp"),
        draft_in(&found, BENCH, "DualOpAmp", Language::Old)
    );
}

#[test]
fn a_reset_draft_whose_kinds_the_symbol_decides_checks_clean() {
    let text = drafted(BENCH, "DualOpAmp", Language::Reset);
    assert!(text.contains("part Dualopamp {"), "{text}");
    assert!(
        text.contains("        //pin      kind   name   pads\n        .pin1      output \"PIN1\" \"1\"\n        .pin_neg_a input  \"-\"    \"2\"\n"),
        "{text}"
    );
    // It parses, so it is in the formatter's layout.
    assert_eq!(netsmith_syntax::format(&text).unwrap(), text);
    // The order codes are a comment to fill in, with their source.
    assert!(
        text.contains("    // order (.mpn, .manufacturer) {\n")
            && text.contains("source \"<the datasheet or record, its revision and page>\""),
        "{text}"
    );
    let checked = check(&text);
    assert!(checked.diagnostics.is_empty(), "{}\n{text}", checked.render());
}

#[test]
fn a_reset_draft_does_not_parse_until_each_undecided_kind_is_written() {
    let text = drafted(CHARGER, "TLV7022DDFR", Language::Reset);
    assert!(text.contains("part Tlv7022ddfr {"), "{text}");
    let (_, errors) = netsmith_syntax::parse_file(&text);
    assert!(!errors.is_empty(), "TODO_KIND parses:\n{text}");
    let decided = text.replace("TODO_KIND", "input    ");
    let checked = check(&decided);
    assert!(checked.diagnostics.is_empty(), "{}\n{decided}", checked.render());
}
