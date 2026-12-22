//! Every error of a file is reported, and the parser goes on after each.

use crate::common::{file_errors, messages_of};
use netsmith_syntax::ast::ItemKind;
use netsmith_syntax::{parse_file, print};

#[test]
fn several_errors_in_one_file_are_all_reported() {
    let src = r#"
module A {
    .x = 5V
    .y &= 3parsec
    .z:
    .ok: Voltage
    .w &= (1V
}

module B { .fine: Voltage; .q &= }

part C {
    .r &= 10kΩ
    .s: Resistance
}
"#;
    let (f, diags) = parse_file(src);
    let messages = messages_of(&diags);
    assert_eq!(
        messages,
        [
            "there is no '='; to say what .x may be write '&=', to say what it is write '=='",
            "unknown unit 'parsec'",
            "expected a type, found the end of the line",
            "expected `)`, found `}`",
            "expected an expression, found `}`",
            "write 'ohm'",
        ],
    );
    let names: Vec<String> = f
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            ItemKind::Definition(d) => Some(d.name.name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["A", "B", "C"]);
    let printed = print::file(&f);
    assert!(printed.contains("(decl .ok: Voltage)"), "{printed}");
    assert!(printed.contains("(decl .fine: Voltage)"), "{printed}");
    assert!(printed.contains("(decl .s: Resistance)"), "{printed}");
}

#[test]
fn a_bad_item_is_skipped_to_the_next_definition() {
    let src = "garbage here { .x &= 1V }\nmore garbage\nmodule Good { .x: Voltage }\n";
    let (f, diags) = parse_file(src);
    assert_eq!(diags.len(), 1, "{:?}", messages_of(&diags));
    assert_eq!(print::file(&f), "<error>\n(module Good { (decl .x: Voltage) })");
}

#[test]
fn an_unclosed_block_is_reported() {
    assert_eq!(
        file_errors("module A {\n    .x: Voltage\n"),
        ["this `{` is not closed"]
    );
}

#[test]
fn a_stray_closer_is_reported() {
    assert_eq!(
        file_errors("module A { .x: Voltage }\n}\nmodule B {}"),
        ["this `}` closes nothing"]
    );
}

#[test]
fn junk_after_a_statement_is_reported_once() {
    assert_eq!(
        file_errors("module A {\n    .x: Voltage Current Time\n    .y: Voltage\n}"),
        ["expected the end of the statement (a new line or `;`), found `Current`"]
    );
}

#[test]
fn errors_in_text_and_in_a_block_do_not_stop_the_file() {
    let src = "module A {\n    .l ?= \"{.a\"\n    .m ?= \"ok\"\n}\nmodule B { .n &= 1V }";
    let (f, diags) = parse_file(src);
    assert_eq!(
        messages_of(&diags),
        ["the message opens { at column 1 and does not close it"]
    );
    assert!(print::file(&f).contains("(module B { (&= .n 1V) })"));
}

#[test]
fn a_lexer_error_is_reported_once() {
    // The lexer reports `!`; the parser does not report the error token again.
    assert_eq!(
        file_errors("module A { .x == !.y }"),
        ["there is no `!`: write `not`"]
    );
}

/// One way to write each thing: a comma between variants and `\"` inside `{ }` are errors
/// that name the one spelling.
#[test]
fn a_second_spelling_is_an_error_that_names_the_first() {
    let (_, diags) = parse_file("enum Enable { Tied, External }\n");
    assert_eq!(
        messages_of(&diags),
        ["variants are separated by a new line or `;`, not `,`"],
    );
    let (_, diags) = parse_file("enum Enable { Tied; External }\n");
    assert!(diags.is_empty());

    let (_, diags) = parse_file(
        "module M {\n    check .x else error \"{.q else \\\"none\\\"}\"\n}\n",
    );
    assert_eq!(
        messages_of(&diags),
        ["inside `{ }` a text is written with plain quotes: `\"not stated\"`, not `\\\"not stated\\\"`"],
    );
}
