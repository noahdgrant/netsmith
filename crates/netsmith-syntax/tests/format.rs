//! The formatter (`netsmith_syntax::format`): it keeps what a source says and every comment,
//! and a second format changes nothing. It is run over every example of the spec, every file of
//! `std/` and every port of `netsmith-realize`'s fixtures, and over small sources that show
//! each rule of the house style (`docs/spec/13-imports-and-files.md`, 4.7).

use std::path::{Path, PathBuf};

use crate::common::spec_examples;
use netsmith_syntax::{FormatError, fingerprint, format, format_fragment, parse_file, parse_fragment};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A syntax tree's debug text with its spans and its comments' lines left out.
fn program(debug: &str) -> String {
    let mut out = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(at) = rest.find("Span { start: ") {
        out.push_str(&rest[..at]);
        rest = &rest[at + rest[at..].find('}').unwrap() + 1..];
    }
    out.push_str(rest);
    // A comment's line moves with the blank lines; its text and its kind stay.
    out.split(", line: ")
        .enumerate()
        .map(|(i, piece)| if i == 0 { piece } else { piece.trim_start_matches(|c: char| c.is_ascii_digit()) })
        .collect()
}

fn tree(src: &str, whole_file: bool) -> String {
    // The formatter drops the spaces at the ends of lines, comments' too.
    let src: String = src
        .split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    if whole_file {
        let (f, d) = parse_file(&src);
        assert!(d.is_empty(), "{d:?}");
        program(&format!("{f:?}"))
    } else {
        let (f, d) = parse_fragment(&src);
        assert!(d.is_empty(), "{d:?}");
        program(&format!("{f:?}"))
    }
}

fn fmt(src: &str, whole_file: bool) -> Result<String, FormatError> {
    if whole_file {
        format(src)
    } else {
        format_fragment(src)
    }
}

/// Formats `src` and checks the promises: the same tree, the same comments, and a second format
/// that changes nothing. Returns the formatted text, or the failure.
fn check(name: &str, src: &str, whole_file: bool) -> Result<String, String> {
    let once = fmt(src, whole_file).map_err(|e| format!("{name}: {e}"))?;
    if tree(src, whole_file) != tree(&once, whole_file) {
        return Err(format!("{name}: the tree changed"));
    }
    let twice = fmt(&once, whole_file).map_err(|e| format!("{name}: again: {e}"))?;
    if twice != once {
        return Err(format!(
            "{name}: a second format changes it:\n{}",
            first_difference(&once, &twice)
        ));
    }
    Ok(once)
}

fn first_difference(a: &str, b: &str) -> String {
    for (n, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            return format!("line {}:\n- {x}\n+ {y}", n + 1);
        }
    }
    format!("{} lines against {}", a.lines().count(), b.lines().count())
}

fn nsm_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            nsm_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "nsm")
            && !path.to_string_lossy().ends_with(".physical.nsm")
        {
            out.push(path);
        }
    }
}

/// Formats every file of the folders, and says how many the formatter would change.
fn every_file_of(dirs: &[&str], least: usize) {
    let mut files = Vec::new();
    for dir in dirs {
        nsm_files(&repo().join(dir), &mut files);
    }
    assert!(files.len() >= least, "{} files", files.len());
    let mut failures = Vec::new();
    let mut changed = 0;
    for path in &files {
        let src = std::fs::read_to_string(path).unwrap();
        match check(&path.display().to_string(), &src, true) {
            Ok(out) => changed += usize::from(out != src),
            Err(e) => failures.push(e),
        }
    }
    println!("{changed} of {} files would change", files.len());
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn every_example_of_the_spec_keeps_its_program() {
    let mut failures = Vec::new();
    let mut changed = 0;
    let examples = spec_examples();
    for example in &examples {
        let whole_file = example.file.extension().is_some_and(|x| x == "nsm");
        let name = format!("{}:{}", example.file.display(), example.line);
        match check(&name, &example.code, whole_file) {
            Ok(out) => changed += usize::from(out != example.code),
            Err(e) => failures.push(e),
        }
    }
    println!("{changed} of {} examples would change", examples.len());
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn every_file_of_std_keeps_its_program() {
    every_file_of(&["std"], 17);
}

#[test]
fn every_port_keeps_its_program() {
    every_file_of(
        &[
            "examples",
            "examples",
        ],
        20,
    );
}

fn formats(src: &str, expected: &str) {
    let out = check("source", src, true).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out, expected, "\n{out}");
}

#[test]
fn a_block_is_indented_four_spaces_and_tokens_are_spaced() {
    formats(
        "board B{\n  .r:Resistor{ .resistance&=10kohm+/-1%;.package&=\"0603\" }\n\t.a~>.r~>.b\n  .x == min( .a , .b )\n}\n",
        "board B {\n    .r: Resistor { .resistance &= 10kohm +/- 1%; .package &= \"0603\" }\n    .a ~> .r ~> .b\n    .x == min(.a, .b)\n}\n",
    );
}

#[test]
fn the_spaces_the_parser_reads_are_kept() {
    // `except { .gnd .vdd }` lists two members; `.a.b` is one path; a set and a variant set
    // keep their braces tight.
    formats(
        "board B {\n    .a ~ .b except { .gnd .vdd }\n    .a.b ~ .c\n    for p in {.p1, .p2} {\n        p ~ .gnd\n    }\n    .f &= Finish::{Enig, Osp}\n}\n",
        "board B {\n    .a ~ .b except { .gnd .vdd }\n    .a.b ~ .c\n    for p in {.p1, .p2} {\n        p ~ .gnd\n    }\n    .f &= Finish::{Enig, Osp}\n}\n",
    );
}

#[test]
fn a_continued_line_keeps_its_place_under_the_first() {
    formats(
        "part P {\n  order (.mpn, .manufacturer,\n         .package) from \"p\"\n  .x == .a\n      + .b\n}\n",
        "part P {\n    order (.mpn, .manufacturer,\n           .package) from \"p\"\n    .x == .a\n        + .b\n}\n",
    );
    // A continued line written under the first is indented one step.
    formats(
        "board B {\n    .x == .a\n    + .b\n}\n",
        "board B {\n    .x == .a\n        + .b\n}\n",
    );
}

#[test]
fn the_rows_of_a_pin_table_are_aligned() {
    formats(
        "part P {\n    pins {\n        // pin kind name pads\n        .vin.pos power \"VIN\" \"5\" abs_max 65V from .vin.neg\n        .vin.neg power \"GND\" \"2\"\n        .enable input \"EN\" \"10\" may_float\n        .sw.pos power \"SW\" \"6\" \"7\" \"8\"\n\n        .pg open_drain \"PG\" \"9\"\n    }\n}\n",
        "part P {\n    pins {\n        // pin kind name pads\n        .vin.pos power \"VIN\" \"5\"  abs_max 65V from .vin.neg\n        .vin.neg power \"GND\" \"2\"\n        .enable  input \"EN\"  \"10\" may_float\n        .sw.pos  power \"SW\"  \"6\" \"7\" \"8\"\n\n        .pg open_drain \"PG\" \"9\"\n    }\n}\n",
    );
}

#[test]
fn the_rows_of_an_order_table_are_aligned() {
    formats(
        "part P {\n    order (.mpn, .package, .dropout) {\n        \"A-1\" \"SOT-23-5\" ..250mV source \"a, p.3\" lcsc \"C1\" basic\n        \"A-22\" \"DFN-8\" 100mV..300mV source \"a, p.4\"\n    }\n}\n",
        "part P {\n    order (.mpn, .package, .dropout) {\n        \"A-1\"  \"SOT-23-5\" ..250mV      source \"a, p.3\" lcsc \"C1\" basic\n        \"A-22\" \"DFN-8\"    100mV..300mV source \"a, p.4\"\n    }\n}\n",
    );
}

#[test]
fn comments_are_kept_and_those_at_line_ends_aligned() {
    formats(
        "//! The file.\nimport std::sources::Rail // the rail\n/// A board.\nboard B {   \n    .a: Rail // one\n    .bb: Rail    // two\n\n    // alone\n    .c: Rail  //   three  \n}\n",
        "//! The file.\n\nimport std::sources::Rail  // the rail\n\n/// A board.\nboard B {\n    .a: Rail   // one\n    .bb: Rail  // two\n\n    // alone\n    .c: Rail  //   three\n}\n",
    );
    // A run's comments stay at the first one's column when they all fit there.
    formats(
        "board B {\n    .a: Rail        // one\n    .bb: Rail // two\n}\n",
        "board B {\n    .a: Rail        // one\n    .bb: Rail       // two\n}\n",
    );
}

#[test]
fn blank_lines_are_one_at_most_and_none_at_a_block_s_ends() {
    formats(
        "\n\nimport std::sources::Rail\nboard A {\n\n    .a: Rail\n\n\n    .b: Rail\n\n}\nboard B {\n}\n\n\n",
        "import std::sources::Rail\n\nboard A {\n    .a: Rail\n\n    .b: Rail\n}\n\nboard B {\n}\n",
    );
}

#[test]
fn a_source_that_does_not_parse_is_not_formatted() {
    assert!(matches!(
        format("board B {\n    .a ~\n"),
        Err(FormatError::Parse(_))
    ));
}

#[test]
fn the_fingerprint_leaves_out_plain_comments() {
    let a = "board B {\n    .a: Rail  // one\n}\n";
    let b = "board B {\n    .a: Rail  // another\n}\n";
    let c = "board B {\n    .a: Rail\n    .b: Rail\n}\n";
    let d = "/// A board.\nboard B {\n    .a: Rail\n}\n";
    assert_eq!(fingerprint(a), fingerprint(b));
    assert_ne!(fingerprint(a), fingerprint(c));
    assert_ne!(fingerprint(a), fingerprint(d));
}

#[test]
fn a_comment_added_before_a_text_leaves_the_fingerprint_as_it_was() {
    // A text's pieces carry byte offsets, which a comment on an earlier line moves.
    let a = "import std::sources::Rail\nboard B {\n    .a: Rail { .pos.net &= \"VIN {1}\" }\n}\n";
    let b = a.replace("Rail\nboard", "Rail // a note\nboard");
    let c = a.replace("\"VIN {1}\"", "\"VIN {2}\"");
    assert_eq!(fingerprint(a), fingerprint(&b));
    assert_ne!(fingerprint(a), fingerprint(&c));
}
