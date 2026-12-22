//! The gate (P11; design 6): every fixture board resolves with no error but the one page 14
//! means its `Logger` to have, and its printed resolve (`print::resolved`) is the snapshot in
//! `tests/snapshots/<module>.<name>.txt`, so a change to what the solver gives shows as a diff.
//!
//! Rewrite the snapshots, then review their diff, with
//! `NETSMITH_RESOLVE_BLESS=1 cargo test -p netsmith-resolve --test main fixtures_gate::`.
//!
//! `measured` (ignored) prints what each board's resolve counted and how long it took: run it
//! by hand with `cargo test -p netsmith-resolve --test main fixtures_gate::measured --
//! --ignored --nocapture`.

use netsmith_resolve::{print, resolve};
use netsmith_semantics::Severity;

use crate::common::{BOARDS, def, fixtures, known_errors, manifest_dir, project, with_resolved};

/// Compares `printed` with the snapshot `name`, or rewrites it.
fn snapshot(name: &str, printed: &str) {
    let path = manifest_dir()
        .join("tests/snapshots")
        .join(format!("{name}.txt"));
    if std::env::var_os("NETSMITH_RESOLVE_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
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
            "{name}'s resolve differs from {} from line {}:\n  snapshot: {:?}\n  now:      {:?}\n\
             Rewrite with NETSMITH_RESOLVE_BLESS=1 cargo test -p netsmith-resolve --test main \
             fixtures_gate::, and review the diff.",
            path.display(),
            first + 1,
            want.lines().nth(first).unwrap_or("(the end)"),
            printed.lines().nth(first).unwrap_or("(the end)"),
        );
    }
}

/// One test per board, so the boards resolve side by side and a failure names its board.
macro_rules! gate {
    ($($test:ident: $module:literal, $name:literal;)*) => {
        $(
            #[test]
            fn $test() {
                gate($module, $name);
            }
        )*

        /// Every fixture board has its gate test.
        #[test]
        fn every_fixture_board_has_a_gate() {
            let gated: Vec<(&str, &str)> = vec![$(($module, $name)),*];
            assert_eq!(gated, BOARDS);
        }
    };
}

gate! {
    buck_supply: "src::boards::buck", "BuckSupply";
    buck_open: "src::boards::buck_open", "BuckOpen";
    indicator: "src::boards::indicator", "Indicator";
    sensor_node: "src::boards::sensor_node", "SensorNode";
    pair: "src::boards::pair", "Pair";
    stack: "src::boards::pair", "Stack";
    buck_load: "fx::boards::buck_load", "BuckLoad";
    buck_tps: "fx::boards::buck_tps", "BuckTps";
    indicator_led: "fx::boards::indicator_led", "Indicator";
    logger: "fx::boards::logger", "Logger";
    panel: "fx::boards::panel", "Panel";
}

/// The board resolves with no error but those it is meant to have, picks a row for every
/// order, judges, and prints as its snapshot.
fn gate(module: &'static str, name: &'static str) {
    let (errors, picked, orders, ok, printed) = with_resolved(module, name, |done| {
        let errors: Vec<(String, &str)> = done
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| (d.message.clone(), d.rule))
            .collect();
        (
            errors,
            done.picks.len(),
            done.elaborated.board.orders.len(),
            done.judged.ok,
            print::resolved(&fixtures().program, done),
        )
    });
    let known = known_errors(module, name);
    assert_eq!(errors, known, "{module}::{name}");
    assert_eq!(ok, known.is_empty(), "{module}::{name}");
    assert_eq!(picked, orders, "{module}::{name}");
    let file = format!("{}.{name}", module.rsplit("::").next().expect("a module"));
    snapshot(&file, &printed);
}

/// What each fixture board's resolve counts, and how long it takes: printed, never asserted.
#[test]
#[ignore = "prints timings; run by hand"]
fn measured() {
    let checked = fixtures();
    for &(module, name) in BOARDS {
        let started = std::time::Instant::now();
        let done = resolve(&project(checked), def(checked, module, name));
        let took = started.elapsed();
        println!("{module}::{name}: {took:?} {:?}", done.work);
    }
}
