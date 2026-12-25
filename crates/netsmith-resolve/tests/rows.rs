//! The rules-table rows the solver and the judge report: every `Solve` and `Judge` row of the
//! semantics crate's `tests/rows.rs` has an owner here, the test file of the package that
//! reports it (section 1.5 of `docs/research/resolve-design.md`), and that file holds the
//! row's message. A row whose message ends in `...` is matched by its prefix in the test, and
//! its owning file holds the row's whole text as a constant.
//!
//! Every owning file must exist once the gate (P11) sets [`EVERY_FILE`].

/// The semantics crate's list of rows and their owners.
const SEMANTICS_ROWS: &str = include_str!("../../netsmith-semantics/tests/rows.rs");

/// Each `Solve` and `Judge` row, by its page and message, and the test file (`tests/<file>.rs`)
/// that tests it, with the package.
const OWNERS: &[(&str, &str, &str)] = &[
    // P3
    (
        "04-relations.md",
        r#".out works out to 3V..3.6V, which is not inside 3.135V..3.465V"#,
        "s04_relations",
    ),
    // P3
    (
        "04-relations.md",
        r#".r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW"#,
        "s04_relations",
    ),
    // P10
    (
        "06-definitions.md",
        r#"no provider of BuckConverter works for .reg: ..."#,
        "s06_providers",
    ),
    // P8
    (
        "07-pin-tables.md",
        r#"no order code of Ldo9 fits: ..."#,
        "s07_orders",
    ),
    // #1885
    (
        "07-pin-tables.md",
        r#"`.hdr.p1.current` reads `.cell.rail.pos.current` of the DC analysis, which reads it back"#,
        "d07_reads",
    ),
    // P5
    (
        "07b-pin-functions.md",
        r#"the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ..."#,
        "s07b_lines",
    ),
    // P9
    (
        "07b-pin-functions.md",
        r#"SERIAL0 runs as a UART or an I2C master, not both"#,
        "j07b_shared",
    ),
    // P8
    (
        "08-catalogs.md",
        r#"no row of led fits .led: the nearest, KT-0603R, fails because .led.current ..."#,
        "s08_catalogs",
    ),
    // P5
    (
        "12-built-ins.md",
        r#"`.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn"#,
        "s12_mpn",
    ),
];

/// Whether every owning file must exist: every package has written its file (set by P11).
const EVERY_FILE: bool = true;

/// The rows of the semantics crate's list owned by `owner` (`Solve`, `Judge`):
/// `(page, message)`.
fn rows_of(owner: &str) -> Vec<(String, String)> {
    let suffix = format!(", {owner}),");
    let mut rows = Vec::new();
    for line in SEMANTICS_ROWS.lines() {
        let line = line.trim();
        if !line.starts_with("row(") || !line.ends_with(&suffix) {
            continue;
        }
        let rest = &line["row(".len()..];
        let Some((page, rest)) = rest.split_once(", ") else {
            panic!("a row with no page: {line}");
        };
        let page = page.trim_matches('"').to_string();
        let message = rest
            .strip_suffix(suffix.as_str())
            .and_then(|m| m.strip_prefix("r#\""))
            .and_then(|m| m.strip_suffix("\"#"))
            .unwrap_or_else(|| panic!("a row whose message is not a raw string: {line}"));
        rows.push((page, message.to_string()));
    }
    rows
}

#[test]
fn every_solve_and_judge_row_has_an_owner() {
    let solve = rows_of("Solve");
    let judge = rows_of("Judge");
    assert_eq!((solve.len(), judge.len()), (8, 1), "{solve:#?} {judge:#?}");
    let rows: Vec<(String, String)> = solve.into_iter().chain(judge).collect();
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
