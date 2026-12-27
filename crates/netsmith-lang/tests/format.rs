//! The physical file's formatter (issue #1103): the layout of each construct and the comments it
//! keeps. The examples' physical files are checked by `scripts/check-example-fmt.sh` in CI, and
//! the guide's by its test.

use netsmith_lang::{FormatError, format, parse};

/// `src` formatted, which must also be formatted already.
fn fmt(src: &str) -> String {
    let out = format(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    assert_eq!(format(&out).as_deref(), Ok(out.as_str()), "not idempotent:\n{out}");
    out
}

/// `src` is the formatter's layout: it formats to itself.
fn kept(src: &str) {
    assert_eq!(fmt(src), src);
}

#[test]
fn indent_spaces_and_one_line_blocks() {
    assert_eq!(
        fmt("import std::pcb::Outline\nphysical for B{\n\t.o:Outline{.width&=30mm+/-0.1mm;.name&=\"edge\"}\n  .u1.place.x&=5mm\n}"),
        "import std::pcb::Outline\n\nphysical for B {\n    .o: Outline { .width &= 30mm +/- 0.1mm; .name &= \"edge\" }\n    .u1.place.x &= 5mm\n}\n"
    );
    // `±` is `+/-`, a sign touches its number, a range has no spaces, a row range has them.
    assert_eq!(
        fmt("physical for B {\n    .u1.place.x &= -4mm .. 8mm\n    .u2.place.y &= 2mm ± 0.1mm\n    .u3.place.x == .u1.place.x - .d\n    row .tp1 ..  .tp4 along x pitch 2.54mm\n}\n"),
        "physical for B {\n    .u1.place.x &= -4mm..8mm\n    .u2.place.y &= 2mm +/- 0.1mm\n    .u3.place.x == .u1.place.x - .d\n    row .tp1 .. .tp4 along x pitch 2.54mm\n}\n"
    );
    // An open range keeps a space before the `}` of its block.
    assert_eq!(
        fmt("physical for B {\n    .k: Keepout {\n        .height &= 0.4mm..\n    }\n}\n"),
        "physical for B {\n    .k: Keepout { .height &= 0.4mm.. }\n}\n"
    );
    kept("physical for B {\n    .decoupling[3].place.x &= 2mm\n}\n");
}

#[test]
fn a_block_over_several_lines_has_a_statement_to_a_line() {
    assert_eq!(
        fmt("physical for B { .a: H\n    .b: H; .c: H;\n    .d: H }\n"),
        "physical for B {\n    .a: H\n    .b: H\n    .c: H\n    .d: H\n}\n"
    );
    // The body of a unit, of an enclosure or of a `case` is over lines, also when written on one.
    assert_eq!(
        fmt("physical for B { .a: H; case { .c: H } }\n"),
        "physical for B {\n    .a: H\n    case {\n        .c: H\n    }\n}\n"
    );
    kept("enclosure E {}\n");
}

#[test]
fn a_statement_or_block_over_several_lines_is_joined_when_it_fits() {
    assert_eq!(
        fmt("physical for B {\n    .k: Keepout {\n        .x &= 1mm\n\n        .y &= 2mm\n    }  // the k\n}\n"),
        "physical for B {\n    .k: Keepout { .x &= 1mm; .y &= 2mm }  // the k\n}\n"
    );
    // A relation, an import's names and a polygon.
    assert_eq!(
        fmt("import std::pcb::{\n    Outline,\n    Cutout,\n}\nphysical for B {\n    .u1.place.x &=\n        3mm +/-\n        0.1mm\n}\n"),
        "import std::pcb::{Cutout, Outline}\n\nphysical for B {\n    .u1.place.x &= 3mm +/- 0.1mm\n}\n"
    );
    assert_eq!(
        fmt("physical for B {\n    case {\n        .outline: Outline {\n            polygon (0mm, 0mm) (25mm, 0mm)\n                (25mm, 15mm)\n        }\n    }\n}\n"),
        "physical for B {\n    case {\n        .outline: Outline { polygon (0mm, 0mm) (25mm, 0mm) (25mm, 15mm) }\n    }\n}\n"
    );
    // Blocks in a block: the outer one does not fit, and the inner ones are joined.
    let wide = "physical for B {\n    case {\n        .outline: Outline {\n            .width &= 30mm\n        }\n        .mounting_hole_one.place.x &= 22.5mm +/- 0.1mm\n        .mounting_hole_two.place.x &= 47mm\n    }\n}\n";
    assert_eq!(
        fmt(wide),
        "physical for B {\n    case {\n        .outline: Outline { .width &= 30mm }\n        .mounting_hole_one.place.x &= 22.5mm +/- 0.1mm\n        .mounting_hole_two.place.x &= 47mm\n    }\n}\n"
    );
}

#[test]
fn a_comment_or_doc_comment_keeps_its_block_broken() {
    kept("physical for B {\n    .k: Keepout {\n        // the place\n        .x &= 1mm\n    }\n}\n");
    kept("physical for B {\n    .k: Keepout {\n        .x &= 1mm  // the place\n        .y &= 2mm\n    }\n}\n");
    kept("physical for B {\n    case {\n        /// The hole.\n        .h: MountingHole\n    }\n}\n");
    // Inside a statement that is not joined, what can be is.
    assert_eq!(
        fmt("physical for B {\n    case {\n        // the hole\n        .h: MountingHole {\n            .place.x &= 2mm\n        }\n    }\n}\n"),
        "physical for B {\n    case {\n        // the hole\n        .h: MountingHole { .place.x &= 2mm }\n    }\n}\n"
    );
}

#[test]
fn a_long_block_breaks_a_statement_to_a_line() {
    let long = "physical for B {\n    .strap: Cutout { .x &= 30mm; .y &= 44mm; .width &= 8mm; .height &= 4mm; .corner_radius &= 1.25mm }\n}\n";
    assert_eq!(
        fmt(long),
        "physical for B {\n    .strap: Cutout {\n        .x &= 30mm\n        .y &= 44mm\n        .width &= 8mm\n        .height &= 4mm\n        .corner_radius &= 1.25mm\n    }\n}\n"
    );
}

#[test]
fn a_long_relation_breaks_after_its_operator_and_then_in_its_value() {
    let src = "physical for B {\n    .regulator_output_capacitor.place.x >= .regulator.output_inductor.place.x * 1.5 + .design_margin_here\n}\n";
    assert_eq!(
        fmt(src),
        "physical for B {\n    .regulator_output_capacitor.place.x >=\n        .regulator.output_inductor.place.x * 1.5 + .design_margin_here\n}\n"
    );
    let value = format!(
        "physical for B {{\n    .x &= {} + {} + {}\n}}\n",
        ".a_very_long_member_name.with_a_long_field",
        ".another_long_member_name.with_another_long_field",
        ".a_third_long_member_name.with_a_third_long_field",
    );
    assert_eq!(
        fmt(&value),
        "physical for B {\n    .x &=\n        .a_very_long_member_name.with_a_long_field +\n        .another_long_member_name.with_another_long_field +\n        .a_third_long_member_name.with_a_third_long_field\n}\n"
    );
}

#[test]
fn a_long_polygon_breaks_before_a_corner() {
    let src = "physical for B {\n    case {\n        .outline: Outline {\n            polygon (0mm, 0mm) (25mm, 0mm) round 2mm (25mm, 15mm) (40mm, 15mm) (40mm, 30mm) arc through (20mm, 34mm) (0mm, 30mm) round 3mm\n        }\n    }\n}\n";
    assert_eq!(
        fmt(src),
        "physical for B {\n    case {\n        .outline: Outline {\n            polygon (0mm, 0mm) (25mm, 0mm) round 2mm (25mm, 15mm) (40mm, 15mm)\n                (40mm, 30mm) arc through (20mm, 34mm) (0mm, 30mm) round 3mm\n        }\n    }\n}\n"
    );
}

#[test]
fn comments_are_kept_where_they_are() {
    kept(
        "//! The file.

// A note on the import.
import std::pcb::Outline  // the outline

// Before the unit.
/// The unit.
physical for B {
    //! Inside the unit.

    // Alone on a line.
    .o: Outline  // at the end of a line
    .w: Outline {
        // The only line of a block.
    }
    // Last in the block.
}
",
    );
    assert_eq!(
        fmt("physical for B {\n.o: Outline   // two spaces before me\n        // indented as the block\n}\n"),
        "physical for B {\n    .o: Outline  // two spaces before me\n    // indented as the block\n}\n"
    );
    // A `////` is plain, and keeps its text.
    kept("physical for B {\n    //// a banner ////\n    .o: Outline\n}\n");
}

#[test]
fn blank_lines_are_one_at_most_and_between_definitions() {
    assert_eq!(
        fmt("//! Doc.\nimport a::B\nenclosure P {\n\n\n    .x: B\n\n}\nenclosure Q {}\n\n\n\nphysical for R {}\n"),
        "//! Doc.\n\nimport a::B\n\nenclosure P {\n    .x: B\n}\n\nenclosure Q {}\n\nphysical for R {}\n"
    );
}

#[test]
fn imports_are_sorted_as_the_editor_sorts_them_with_their_comments() {
    assert_eq!(
        fmt("//! Doc.\nimport std::pcb::Outline\n// the parts\nimport std::parts::mechanical::{MountingHole, Label, Fiducial}\nimport src::case::SensorCase\n\nimport shared::Thing\nimport std::mfg::jlcpcb::VCutPanel\n\nphysical for B {}\n"),
        "//! Doc.\n\nimport std::mfg::jlcpcb::VCutPanel\n// the parts\nimport std::parts::mechanical::{Fiducial, Label, MountingHole}\nimport std::pcb::Outline\n\nimport shared::Thing\n\nimport src::case::SensorCase\n\nphysical for B {}\n"
    );
}

#[test]
fn a_member_type_is_apart_from_its_colon() {
    assert_eq!(
        fmt("physical for B {\n    .a:Outline\n    case SensorCase\n}\n"),
        "physical for B {\n    .a: Outline\n    case SensorCase\n}\n"
    );
}

#[test]
fn a_text_that_does_not_parse_is_refused() {
    let Err(FormatError::Parse(e)) = format("physical for B {\n    .o: Outline /* no */\n}\n") else {
        panic!("a block comment parses");
    };
    assert_eq!(e.message, "block comments do not exist; use `//`");
    // An empty file is formatted as one.
    assert_eq!(format("\n\n").as_deref(), Ok(""));
}

#[test]
fn the_formatted_text_is_the_same_program() {
    let src = "import std::pcb::Outline\nphysical for B {\n  case { .outline: Outline { .width &= 30mm +/- 0.1mm } }\n  .u1.place.x &= 5mm\n}\n";
    let a = parse(src).unwrap().to_source();
    let b = parse(&fmt(src)).unwrap().to_source();
    assert_eq!(a, b);
}
