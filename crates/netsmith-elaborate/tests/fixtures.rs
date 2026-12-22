//! The fixtures of design section 5 (EP0): every file checks clean with the checker, and
//! every fixture board elaborates with no diagnostics.

use netsmith_elaborate::{Choices, Elaborator, print};
use netsmith_semantics::ModulePath;

use crate::common::{BOARDS, board, check_fixtures, def, sources};

#[test]
fn every_fixture_file_is_loaded() {
    let set = sources();
    let src: Vec<String> = set
        .modules
        .keys()
        .filter(|m| m.segments().first().is_some_and(|s| s == "src"))
        .map(ModulePath::to_string)
        .collect();
    assert_eq!(
        src,
        [
            "src::boards::buck",
            "src::boards::buck_open",
            "src::boards::indicator",
            "src::boards::pair",
            "src::boards::sensor_node",
            "src::ldo",
            "src::mating",
            "src::parts",
        ]
    );
    let families: Vec<&str> = set.catalogs.iter().map(|c| c.family.as_str()).collect();
    assert_eq!(families, ["capacitor", "inductor", "resistor"]);
}

#[test]
fn every_fixture_file_checks_clean() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

#[test]
fn every_fixture_board_elaborates_with_no_diagnostics() {
    for (module, name) in BOARDS {
        let (checked, done) = board(module, name, &Choices::none());
        assert!(
            done.diagnostics.is_empty(),
            "{name}: {}",
            netsmith_semantics::diag::render(&checked.sources, &done.diagnostics)
        );
        assert_eq!(done.board.def, def(&checked, module, name));
        // The print names the board, whatever the tree holds yet.
        assert!(print::board(&checked.program, &done.board).starts_with(&format!("(board {name}")));
    }
}

#[test]
fn an_elaborator_runs_twice_with_one_choices() {
    let checked = check_fixtures();
    let unit = def(&checked, "src::boards::buck", "BuckSupply");
    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    let first = e.run(&Choices::none());
    let second = e.run(&Choices::none());
    assert_eq!(first, second);
}

/// Open question 1: an offered `I2c`'s `.levels` is `own`, so its `.reference` takes no pool
/// pin; `Zmcu` joins it to its own `.vdd` inside itself, and the checker gives that join one
/// interface pair.
#[test]
fn zmcu_joins_its_offered_levels_inside_itself() {
    use netsmith_semantics::ir::{Step, Stmt};
    let checked = check_fixtures();
    let p = &checked.program;
    let zmcu = def(&checked, "src::parts", "Zmcu");
    let text = |steps: &[Step]| -> String {
        steps
            .iter()
            .map(|s| match s {
                Step::Member(d, m) => format!(".{}", p.member(*d, *m).name),
                _ => "?".to_string(),
            })
            .collect()
    };
    let joins: Vec<Vec<(String, String)>> = p
        .def(zmcu)
        .body
        .iter()
        .filter_map(|s| match s {
            Stmt::Join(j) => Some(
                j.interfaces
                    .iter()
                    .map(|(l, r)| (text(&l.steps), text(&r.steps)))
                    .collect(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(
        joins,
        [
            vec![(".twim0.levels.reference".to_string(), ".vdd".to_string())],
            vec![(".twim1.levels.reference".to_string(), ".vdd".to_string())],
        ]
    );
}
