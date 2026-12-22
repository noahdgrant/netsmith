//! The gate (EP8; design section 4): every fixture board and system elaborates with no
//! diagnostics, and its printed run (`print::elaborated`) is the snapshot in
//! `tests/snapshots/<name>.txt`, so a change to what elaboration gives shows as a diff.
//!
//! Rewrite the snapshots, then review their diff, with
//! `NETSMITH_ELABORATE_BLESS=1 cargo test -p netsmith-elaborate --test main fixtures_gate::`.

use netsmith_elaborate::{Choices, print};

use crate::common::{BOARDS, board, manifest_dir};

/// The fixture systems, in `src::boards::pair`.
const SYSTEMS: &[&str] = &["Pair", "Stack"];

/// Every fixture unit: its module and its name.
fn units() -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&str, &str)> = BOARDS.to_vec();
    out.extend(SYSTEMS.iter().map(|s| ("src::boards::pair", *s)));
    out
}

/// Compares `printed` with the snapshot `name`, or rewrites it.
fn snapshot(name: &str, printed: &str) {
    let path = manifest_dir().join("tests/snapshots").join(format!("{name}.txt"));
    if std::env::var_os("NETSMITH_ELABORATE_BLESS").is_some() {
        std::fs::write(&path, printed).unwrap_or_else(|e| panic!("{} writes: {e}", path.display()));
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    if want != printed {
        let first = want
            .lines()
            .zip(printed.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| want.lines().count().min(printed.lines().count()));
        panic!(
            "{name}'s elaboration differs from {} from line {}:\n  snapshot: {:?}\n  now:      {:?}\n\
             Rewrite with NETSMITH_ELABORATE_BLESS=1 cargo test -p netsmith-elaborate --test main fixtures_gate::, and review the diff.",
            path.display(),
            first + 1,
            want.lines().nth(first).unwrap_or("(the end)"),
            printed.lines().nth(first).unwrap_or("(the end)"),
        );
    }
}

#[test]
fn every_fixture_unit_elaborates_clean_and_as_its_snapshot() {
    for (module, name) in units() {
        let (checked, done) = board(module, name, &Choices::none());
        assert!(
            done.diagnostics.is_empty(),
            "{name}: {}",
            netsmith_semantics::diag::render(&checked.sources, &done.diagnostics)
        );
        snapshot(name, &print::elaborated(&checked.program, &done));
    }
}
