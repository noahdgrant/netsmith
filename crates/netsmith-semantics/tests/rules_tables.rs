//! The meta-test: every row of every `### Errors` table in `docs/spec/*.md` has an owner in
//! `rows.rs`, every owner is a row of a table, an owning test file holds its row's message
//! once the file exists, and every row the parser owns comes through `check`.

use std::collections::BTreeSet;

use netsmith_semantics::diag::SYNTAX;

use crate::common::{fragment, manifest_dir, table_rows};
use crate::rows::{Owner, ROWS, TEST_FILES};

#[test]
fn the_tables_are_read() {
    let rows = table_rows();
    let pages: BTreeSet<&str> = rows.iter().map(|r| r.page.as_str()).collect();
    assert_eq!(pages.len(), 15, "a page lost its Errors table: {pages:?}");
    assert!(
        rows.iter()
            .any(|r| r.page == "01-values.md" && r.message == "unknown unit 'parsec'")
    );
    assert!(rows.iter().any(|r| r.message == "write 'ohm'"));
}

#[test]
fn every_table_row_has_an_owner() {
    let missing: Vec<String> = table_rows()
        .iter()
        .filter(|t| {
            !ROWS
                .iter()
                .any(|r| r.page == t.page && r.message == t.message)
        })
        .map(|t| format!("{} line {}: {:?}", t.page, t.line, t.message))
        .collect();
    assert!(
        missing.is_empty(),
        "rows with no owner in tests/rows.rs:\n{}",
        missing.join("\n")
    );
}

#[test]
fn every_owned_row_is_in_a_table() {
    let tables = table_rows();
    let stale: Vec<String> = ROWS
        .iter()
        .filter(|r| {
            !tables
                .iter()
                .any(|t| t.page == r.page && t.message == r.message)
        })
        .map(|r| format!("{}: {:?}", r.page, r.message))
        .collect();
    assert!(
        stale.is_empty(),
        "rows of tests/rows.rs that no table has:\n{}",
        stale.join("\n")
    );
    let mut seen = BTreeSet::new();
    for r in ROWS {
        assert!(seen.insert((r.page, r.message)), "{r:?} is listed twice");
    }
}

#[test]
fn every_owning_file_is_a_package_file() {
    for r in ROWS {
        if let Owner::Test(file) = r.owner {
            assert!(TEST_FILES.contains(&file), "{r:?}: {file} is no package's file");
        }
    }
}

/// An owning file holds its message, as written or as a Rust string literal escapes it,
/// once the file exists.
#[test]
fn an_owning_file_holds_its_messages() {
    let mut failures = Vec::new();
    for r in ROWS {
        let Owner::Test(file) = r.owner else {
            continue;
        };
        let path = manifest_dir().join("tests").join(format!("{file}.rs"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let escaped = r.message.replace('\\', "\\\\").replace('"', "\\\"");
        if !text.contains(r.message) && !text.contains(&escaped) {
            failures.push(format!("tests/{file}.rs does not hold {:?} ({})", r.message, r.page));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each row the parser owns is the one `syntax` diagnostic `check` gives its example. Its
/// example may also name types it does not define, which the checker reports beside it.
#[test]
fn every_parser_row_comes_through_check() {
    let mut failures = Vec::new();
    for r in ROWS {
        let Owner::Parser { src, in_part } = r.owner else {
            continue;
        };
        let src = if in_part {
            format!("part P {{\n    {src}\n}}\n")
        } else {
            src.to_string()
        };
        let checked = fragment(&src);
        let got: Vec<(&str, &str)> = checked
            .diagnostics
            .iter()
            .filter(|d| d.rule == SYNTAX)
            .map(|d| (d.rule, d.message.as_str()))
            .collect();
        if got != [(SYNTAX, r.message)] || checked.is_ok() {
            failures.push(format!(
                "{} {src:?}: expected [(\"syntax\", {:?})], got {got:?}",
                r.page, r.message
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
