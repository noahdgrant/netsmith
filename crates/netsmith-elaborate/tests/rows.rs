//! The rules-table rows elaboration reports: every `Elaborate` row of the semantics crate's
//! `tests/rows.rs` has an owner here, the test file of the package that reports it (section 4
//! of `docs/research/elaborate-design.md`), and that file holds the row's message.
//!
//! Every owning file must exist ([`EVERY_FILE`], set by the gate, EP8), and hold its row's
//! message.

/// The semantics crate's list of rows and their owners.
const SEMANTICS_ROWS: &str = include_str!("../../netsmith-semantics/tests/rows.rs");

/// Each `Elaborate` row, by its page and message, and the test file (`tests/<file>.rs`) that
/// tests it, with the package.
const OWNERS: &[(&str, &str, &str)] = &[
    // EP3
    (
        "03-enums.md",
        r#"contradiction on `.classes`: it is already {B, C}; a set member is stated once"#,
        "e04_flow",
    ),
    // EP3
    (
        "04-relations.md",
        r#"contradiction on `.v`: 3.3V (line 4) and 5V (line 9) do not overlap"#,
        "e04_flow",
    ),
    // EP2
    (
        "05-connections.md",
        r#"these pins are one net but name it differently: `A` on `.supply.pos`, `B` on `.r.a`"#,
        "e05_nets",
    ),
    // EP2
    (
        "05-connections.md",
        r#"`.u.en` is joined to nothing; join it, mark it unused, or its pin table says whether it may float"#,
        "e07_pins",
    ),
    // Decided 2026-12-22
    (
        "05-connections.md",
        r#"two nets are named GND: .a.neg's and .b.neg's; join them or rename one"#,
        "e05_nets",
    ),
    // EP2
    (
        "07-pin-tables.md",
        r#"`.u.en` (EN, input) is joined to nothing; join it, or mark it unused"#,
        "e07_pins",
    ),
    // EP2
    (
        "07-pin-tables.md",
        r#"`.u.nc` is a no-connect pin and must stay open"#,
        "e07_pins",
    ),
    // EP5. Its other message, for two members found by `board(T)` (open question 13,
    // `10-board-two` in `e10_questions`), has no row and awaits the owner's review.
    (
        "07b-pin-functions.md",
        r#".pa5 carries `.spi1.sclk` (line 12) and `.uart0.tx` (line 14); a pin carries one line"#,
        "e07b_lines",
    ),
    // EP3
    (
        "11-functions.md",
        r#"`.reg.control` exists only when `.reg.enable` is `Enable::External`, and it is `Tied`"#,
        "e11_branches",
    ),
];

/// Whether every owning file must exist: every package has written its file (EP8 set it).
const EVERY_FILE: bool = true;

/// The `Elaborate` rows of the semantics crate's list: `(page, message)`.
fn elaborate_rows() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for line in SEMANTICS_ROWS.lines() {
        let line = line.trim();
        if !line.starts_with("row(") || !line.ends_with("Elaborate),") {
            continue;
        }
        let rest = &line["row(".len()..];
        let Some((page, rest)) = rest.split_once(", ") else {
            panic!("a row with no page: {line}");
        };
        let page = page.trim_matches('"').to_string();
        let message = rest
            .strip_suffix(", Elaborate),")
            .and_then(|m| m.strip_prefix("r#\""))
            .and_then(|m| m.strip_suffix("\"#"))
            .unwrap_or_else(|| panic!("a row whose message is not a raw string: {line}"));
        rows.push((page, message.to_string()));
    }
    rows
}

#[test]
fn every_elaborate_row_has_an_owner() {
    let rows = elaborate_rows();
    assert_eq!(rows.len(), 9, "{rows:#?}");
    let owned: Vec<(String, String)> = OWNERS
        .iter()
        .map(|(p, m, _)| (p.to_string(), m.to_string()))
        .collect();
    for row in &rows {
        assert!(owned.contains(row), "no owner for {row:?}");
    }
    for o in &owned {
        assert!(rows.contains(o), "an owner with no row: {o:?}");
    }
}

#[test]
fn every_owning_file_holds_its_message() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for (page, message, file) in OWNERS {
        let path = dir.join(format!("{file}.rs"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            if EVERY_FILE {
                panic!("{file}.rs, the owner of {page}'s row, is missing");
            }
            continue;
        };
        assert!(
            text.contains(message),
            "{file}.rs owns {page}'s row and does not hold its message: {message}"
        );
    }
}
