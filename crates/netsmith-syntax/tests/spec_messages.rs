//! Every message a spec page's rules table gives for a syntax error is the parser's, word for
//! word. Each case names its page; the test reads the page's table, so a message changed on
//! one side only fails here.

use crate::common::{errors, file_errors, spec_dir};

/// The messages of a page's tables: the third column of each row, without the backticks
/// around it.
fn table_messages(page: &str) -> Vec<String> {
    let text = std::fs::read_to_string(spec_dir().join(page)).expect("the page reads");
    text.lines()
        .filter(|l| l.starts_with('|') && !l.starts_with("|---"))
        .filter_map(|l| {
            // The cells are split at `|` outside backticks: a cell's code may hold a `|`.
            let mut cells = Vec::new();
            let mut cell = String::new();
            let mut ticks = false;
            for c in l.chars() {
                match c {
                    '`' => {
                        ticks = !ticks;
                        cell.push(c);
                    }
                    '|' if !ticks => cells.push(std::mem::take(&mut cell)),
                    _ => cell.push(c),
                }
            }
            let message = cells.get(3)?.trim();
            let message = message
                .strip_prefix("`` ")
                .and_then(|m| m.strip_suffix(" ``"))
                .or_else(|| message.strip_prefix("``").and_then(|m| m.strip_suffix("``")))
                .or_else(|| message.strip_prefix('`').and_then(|m| m.strip_suffix('`')))
                .unwrap_or(message);
            Some(message.to_string())
        })
        .collect()
}

/// Wraps a fragment's statements in a part, for what is only read inside one.
fn in_part(body: &str) -> String {
    format!("part P {{\n    {body}\n}}\n")
}

/// `(page, source, message, in a part)`: the source is the page's example, in the context it
/// needs; with `true` it is the body of a part.
const CASES: &[(&str, &str, &str, bool)] = &[
    ("01-values.md", ".x &= 3parsec", "unknown unit 'parsec'", false),
    ("01-values.md", ".x &= 10kΩ", "write 'ohm'", false),
    ("01-values.md", ".x &= 5mdegC", "degC takes no prefix", false),
    (
        "01-values.md",
        ".x &= 3.3 V",
        "write the unit right after the number: 3.3V",
        false,
    ),
    (
        "02-members.md",
        ".MaxVoltage: Voltage",
        "a member name is lower_snake_case: `.max_voltage`",
        false,
    ),
    ("03-enums.md", ".fitted &= Bool::true", "write true or false", false),
    (
        "04-relations.md",
        ".x = 5V",
        "there is no '='; to say what .x may be write '&=', to say what it is write '=='",
        false,
    ),
    (
        "07-pin-tables.md",
        "order (.mpn, .package) { \"LDO9-33-SOT\" \"SOT-23-5\" }",
        "every order code states its source",
        true,
    ),
    (
        "07b-pin-functions.md",
        "offer .uart0: Uart { .tx output on .pa2 }",
        "a line's kind is the interface's; drop 'output'",
        true,
    ),
    (
        "09-check.md",
        "check .a <= .b else \"too high\"",
        "write error, warning or note before the message",
        false,
    ),
    (
        "09-check.md",
        "check .a <= .b else error \"rated {.temp_max\"",
        "the message opens { at column 7 and does not close it",
        false,
    ),
    (
        "09-check.md",
        "accept .reg.no_dcr_limit",
        "give the reason for accepting it as text",
        false,
    ),
    (
        "10-circuit-questions.md",
        ".x == sum(check in .caps: check.capacitance)",
        "`check` begins a statement, so it cannot be a bound name; choose another name",
        false,
    ),
    (
        "11-functions.md",
        ".e == if .x > 1V then 2",
        "an if gives a value in both cases: add else",
        false,
    ),
    (
        "11-functions.md",
        "if .c then 2 else 1 <= .x",
        "this `<=` compares only the else branch: write `(if c then a else b) <= x`, or `else (b <= x)`",
        false,
    ),
    (
        "11-functions.md",
        ".e == match .d { A => 1, B => 2 }",
        "arms are separated by a new line or `;`, not `,`",
        false,
    ),
    (
        "12-built-ins.md",
        "#[kind(capacitor)]",
        "the language has no attributes: write .kind ?= PartKind::Capacitor",
        false,
    ),
    (
        "13-imports-and-files.md",
        ".r: std::parts::passive::Resistor",
        "import Resistor, then write `.r: Resistor`",
        false,
    ),
    (
        "13-imports-and-files.md",
        "/// documents nothing\n\n.r: Resistor",
        "a doc comment goes on the line before what it documents",
        false,
    ),
];

#[test]
fn the_parser_gives_the_spec_messages() {
    let mut failures = Vec::new();
    for &(page, src, message, part) in CASES {
        // A cell is the message, or holds it in backticks: "`write 'ohm'` (or `u`, ...)".
        let quoted = format!("`{message}`");
        if !table_messages(page)
            .iter()
            .any(|m| m == message || m.contains(&quoted))
        {
            failures.push(format!("{page} has no row with the message {message:?}"));
        }
        let got = if part {
            file_errors(&in_part(src))
        } else {
            errors(src)
        };
        if got != [message] {
            failures.push(format!("{src:?}: expected [{message:?}], got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_tables_are_read() {
    assert!(
        table_messages("01-values.md")
            .iter()
            .any(|m| m == "unknown unit 'parsec'")
    );
}
