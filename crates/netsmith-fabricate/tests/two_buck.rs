//! `examples/two_buck/`: a 12 V board with two buck stages, a linear post-regulator, input
//! protection and the parts around them (59 parts), made to time the solver on a board with
//! regulators in it (`docs/solver-timings.md`). The test builds it with no KiCad. It asserts no time: a wall-clock number in a test fails
//! on a busy machine and says nothing about the code (the timings are measured with
//! `NETSMITH_TIMINGS=1`, by hand).

use std::fs;
use std::path::PathBuf;

use netsmith_fabricate::project::Target;
use netsmith_pipeline::{Libraries, build_with};
use netsmith_kicad::{Search};
use netsmith_testkit::TempDir;

use crate::common::erc::{erc_built, with_the_machines_libraries};

fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/two_buck")
}

fn source(project: &std::path::Path) -> (String, String) {
    let target = Target::resolve_from(project, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(target.files.len(), 1, "one board file");
    let file = &target.files[0];
    let text = fs::read_to_string(&file.path).unwrap();
    (file.name.clone(), text)
}

#[test]
fn the_board_builds_with_no_kicad_and_has_about_sixty_parts() {
    let target = Target::resolve_from(&project(), None).unwrap_or_else(|e| panic!("{e}"));
    let (name, text) = source(&project());
    // A machine with no KiCad install: the IC is drawn from its pin table and every footprint
    // is a generator's (ADR 0097).
    let nowhere = TempDir::new("two-buck-no-kicad");
    let libraries = Libraries::for_project_by(Some(&project()), &Search::under(nowhere.path()))
        .unwrap_or_else(|e| panic!("{e}"));
    let built = build_with(
        &name,
        &text,
        &target.loader().unwrap(),
        &target.policy().unwrap(),
        &libraries,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(built.len(), 1);
    let board = &built[0];
    assert_eq!(board.design.name, "TwoBuck");
    let parts = board.design.parts.len();
    assert!((55..=65).contains(&parts), "{parts} parts");
    assert!(!board.schematic.is_empty());
    // Every generic part found a row; only the invented IC has none (two of them).
    let unsourced: Vec<_> = board
        .sourcing
        .iter()
        .filter(|s| s.sku.is_none() && s.kind != "Header1x2" && s.kind != "TestPoint")
        .map(|s| s.kind.as_str())
        .collect();
    assert_eq!(unsourced, ["BenchBuck", "BenchBuck"], "{unsourced:?}");
}

/// `examples/two_buck`, a project of 55 parts with an invented IC drawn from its pin table:
/// KiCad's ERC on its schematic (skipped where `kicad-cli` is not installed). It is the
/// regulator-heavy board that `docs/solver-timings.md` times.
#[test]
fn the_two_buck_example_passes_erc() {
    let root = project();
    let target =
        Target::resolve_from(&root, None).unwrap_or_else(|e| panic!("{e}"));
    let libraries = Libraries::for_project(Some(&root)).unwrap_or_else(|e| panic!("{e}"));
    let file = &target.files[0];
    let text = std::fs::read_to_string(&file.path).unwrap();
    let built = build_with(
        &file.name,
        &text,
        &target.loader().unwrap(),
        &target.policy().unwrap(),
        &libraries,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for b in built {
        let Some(found) = erc_built(&b) else {
            return;
        };
        assert_eq!(
            with_the_machines_libraries(found),
            Vec::<String>::new(),
            "{}",
            b.label()
        );
    }
}
