//! Rust-style comments in a physical file.

use netsmith_lang::ast::*;
use netsmith_lang::parse;

fn message(src: &str) -> (String, usize, usize) {
    let e = parse(src).unwrap_err();
    let (line, col) = e.line_col(src);
    (e.message, line, col)
}

#[test]
fn plain_comments_are_whitespace() {
    let src = "// line\nphysical for D { // trailing\n    //// banner\n    .a: R\n    .b: R\n}\n";
    let file = parse(src).unwrap();
    assert_eq!(file.physicals[0].items.len(), 2);
}

#[test]
fn a_block_comment_is_an_error_that_points_at_its_opening() {
    let (msg, line, col) = message("physical for D {\n    .x &= 1mm /* gap */ + 2mm\n}\n");
    assert_eq!(msg, "block comments do not exist; use `//`");
    assert_eq!((line, col), (2, 15));

    let (msg, line, col) = message("physical for D {}\n/* never closed\n");
    assert_eq!(msg, "block comments do not exist; use `//`");
    assert_eq!((line, col), (2, 1));
}

#[test]
fn doc_comments_attach_to_files_enclosures_and_declarations() {
    let src = "\
//! The file.
//! Two lines.

/// A case.
///
/// With a blank doc line.
enclosure P {
    //! Inside the case.
    /// A hole.
    .a: MountingHole
    .b: MountingHole
}
";
    let file = parse(src).unwrap();
    assert_eq!(file.inner_docs, ["The file.", "Two lines."]);
    let case = &file.definitions[0];
    assert_eq!(case.docs, ["A case.", "", "With a blank doc line."]);
    assert_eq!(case.inner_docs, ["Inside the case."]);
    let Item::Decl(a) = &case.items[0] else {
        panic!()
    };
    assert_eq!(a.docs, ["A hole."]);
    let Item::Decl(b) = &case.items[1] else {
        panic!()
    };
    assert!(b.docs.is_empty());
    assert_eq!(file.to_source(), src);
}

#[test]
fn misplaced_doc_comments_are_errors_that_point_at_the_comment() {
    let (msg, line, col) = message("physical for D {\n    /// about nothing\n    .x &= 1mm\n}\n");
    assert!(msg.contains("only be attached to declarations"), "{msg}");
    assert_eq!((line, col), (2, 5));

    let (msg, line, _) = message("physical for D {\n    .a: R\n    /// dangling\n}\n");
    assert!(msg.contains("not followed by a declaration"), "{msg}");
    assert_eq!(line, 3);

    let (msg, ..) = message("/// about an import\nimport std::x::Y\n");
    assert!(msg.contains("not followed by a definition"), "{msg}");

    let (msg, ..) = message("physical for D {\n    .a: R\n    //! too late\n}\n");
    assert!(msg.contains("belong at the very start"), "{msg}");

    let (msg, ..) = message("enclosure P {}\n//! too late for the file\n");
    assert!(msg.contains("belong at the very start"), "{msg}");

    let (msg, ..) = message("physical for D {\n    .a: R /// trailing\n}\n");
    assert!(msg.contains("found a doc comment"), "{msg}");
}
