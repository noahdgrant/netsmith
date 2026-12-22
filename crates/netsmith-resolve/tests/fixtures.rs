//! The fixtures of design section 7 (P0): every file is loaded and checks clean, every
//! fixture board elaborates with no diagnostics, every catalog row loads, and a resolve of a
//! board through the stubs does no work.

use netsmith_resolve::Work;
use netsmith_semantics::{CatalogOrigin, ModulePath, load_rows};

use crate::common::{BOARDS, check_fixtures, def, elaborate_board, resolve_board, sources};

#[test]
fn every_fixture_file_is_loaded() {
    let set = sources();
    let fx: Vec<String> = set
        .modules
        .keys()
        .filter(|m| m.segments().first().is_some_and(|s| s == "fx"))
        .map(ModulePath::to_string)
        .collect();
    assert_eq!(
        fx,
        [
            "fx::boards::buck_load",
            "fx::boards::buck_tps",
            "fx::boards::indicator_led",
            "fx::boards::logger",
            "fx::boards::panel",
            "fx::bus",
            "fx::parts",
        ]
    );
    let catalogs: Vec<(&str, CatalogOrigin)> = set
        .catalogs
        .iter()
        .map(|c| (c.family.as_str(), c.origin))
        .collect();
    assert_eq!(
        catalogs,
        [
            ("capacitor", CatalogOrigin::Std),
            ("inductor", CatalogOrigin::Std),
            ("resistor", CatalogOrigin::Std),
            ("led", CatalogOrigin::Std),
            ("capacitor", CatalogOrigin::Project),
            ("inductor", CatalogOrigin::Project),
            ("resistor", CatalogOrigin::Project),
        ]
    );
}

#[test]
fn every_fixture_file_checks_clean() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

#[test]
fn every_catalog_row_loads() {
    let checked = check_fixtures();
    let counts: Vec<(&str, usize)> = ["capacitor", "inductor", "led", "resistor"]
        .into_iter()
        .map(|family| {
            let (rows, diags) = load_rows(&checked, family);
            assert!(
                diags.is_empty(),
                "{family}: {}",
                netsmith_semantics::diag::render(&checked.sources, &diags)
            );
            assert!(rows.iter().all(|r| !r.source.is_empty()));
            (family, rows.len())
        })
        .collect();
    // Std's one row of each passive, and this crate's rows (design section 7).
    assert_eq!(
        counts,
        [("capacitor", 6), ("inductor", 4), ("led", 4), ("resistor", 12)]
    );
}

#[test]
fn every_fixture_board_elaborates_with_no_diagnostics() {
    for (module, name) in BOARDS {
        let (checked, done) = elaborate_board(module, name);
        assert!(
            done.diagnostics.is_empty(),
            "{name}: {}",
            netsmith_semantics::diag::render(&checked.sources, &done.diagnostics)
        );
        assert_eq!(done.board.def, def(&checked, module, name));
    }
}

/// Until the packages fill the stubs, a resolve elaborates the contract view and solves
/// nothing: it counts no work but the quantity graph's evaluator units (P2).
#[test]
fn a_resolve_through_the_stubs_does_no_work() {
    let (checked, done) = resolve_board("src::boards::indicator", "Indicator");
    assert_eq!(done.unit, def(&checked, "src::boards::indicator", "Indicator"));
    assert_eq!(
        Work {
            work: 0,
            ..done.work
        },
        Work::default()
    );
    assert!(done.picks.is_empty());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
}
