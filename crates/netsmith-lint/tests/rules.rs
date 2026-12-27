//! Each rule of the linter (issue #1104, the switch plan's D2) on a source that has its fault and
//! on one that does not, `// lint: off`, and the refusals.

use std::collections::BTreeSet;

use netsmith_lint::Project;
use netsmith_lint::{Lint, Rule};
use netsmith_pipeline::std_lib;
use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{SourceFile, SourceSet};

fn std_set() -> SourceSet {
    std_lib::std_sources().unwrap_or_else(|e| panic!("{e}"))
}

/// The findings of a project of the files `files` (`(name, text)`, in the folder `proj`).
fn lint_files(files: &[(&str, &str)], whole: bool) -> Result<Vec<Lint>, String> {
    let mut set = std_set();
    let mut paths = Vec::new();
    for (name, text) in files {
        let path = ModulePath(vec!["proj".into(), name.to_string()]);
        set.modules.insert(
            path.clone(),
            SourceFile {
                name: format!("proj/{name}.nsm"),
                text: text.to_string(),
            },
        );
        paths.push(path);
    }
    let options = std_lib::options();
    let project = Project {
        sources: &set,
        options: &options,
        files: if whole { paths } else { paths[..1].to_vec() },
        whole,
        off: BTreeSet::new(),
    };
    netsmith_lint::lint(&project).map_err(|e| e.to_string())
}

fn findings(text: &str) -> Vec<String> {
    lint_files(&[("main", text)], true)
        .unwrap_or_else(|e| panic!("{e}"))
        .iter()
        .map(Lint::render)
        .collect()
}

/// A board with nothing to say against it: the base the faults are added to.
const CLEAN: &str = r#"import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2

module Lamp {
    .rail: Rail
    .r: Resistor
    .led: Led { .current &= 5mA..15mA }
    .rail.pos ~> .r ~> .led ~> .rail.neg
}

board Probe {
    .supply: Rail { .voltage &= 5V +/- 5% }
    .lamp: Lamp
    .power_in: Header1x2
    .supply ~ .lamp.rail
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
}
"#;

#[test]
fn a_clean_board_has_no_finding() {
    assert_eq!(findings(CLEAN), Vec::<String>::new());
}

#[test]
fn an_import_the_file_never_writes_is_found() {
    let text = CLEAN.replace(
        "import std::parts::passive::{Led, Resistor}",
        "import std::parts::passive::{Led, Resistor, Capacitor}",
    );
    assert_eq!(
        findings(&text),
        ["proj/main.nsm:2:45: lint.unused_import: `Capacitor` is imported from `std::parts::passive` and never used in this file; delete it from the import"]
    );
}

#[test]
fn a_module_no_board_reaches_is_found_and_one_a_board_uses_is_not() {
    let text = format!(
        "{CLEAN}\nmodule Spare {{\n    .rail: Rail\n    .r: Resistor\n    .rail.pos ~> .r ~> .rail.neg\n}}\n"
    );
    assert_eq!(
        findings(&text),
        ["proj/main.nsm:21:8: lint.unused_definition: the module `Spare` is never used: no board of the project reaches it; use it, or delete it"]
    );
}

#[test]
fn an_enum_and_a_function_nothing_reaches_are_found() {
    let text = format!(
        "{CLEAN}\nenum Mood {{\n    Calm\n    Bright\n}}\n\nfn double(a: Current): Current = a * 2\n"
    );
    assert_eq!(
        findings(&text),
        [
            "proj/main.nsm:21:6: lint.unused_definition: the enum `Mood` is never used: no board of the project reaches it; use it, or delete it",
            "proj/main.nsm:26:4: lint.unused_definition: the function `double` is never used: no board of the project reaches it; use it, or delete it",
        ]
    );
    // Read by the module a board uses, both are used.
    let used = text
        .replace(
            "    .led: Led { .current &= 5mA..15mA }",
            "    .led: Led { .current &= double(5mA)..15mA }\n    .mood: Mood\n    .mood &= Mood::Calm",
        );
    assert_eq!(findings(&used), Vec::<String>::new());
}

#[test]
fn a_provider_of_a_generic_a_board_uses_is_reached_with_no_import() {
    let lamps = r#"import std::sources::Rail
import std::parts::passive::{Led, Resistor}

generic Light {
    .rail: Rail
}

module RedLight provides Light {
    .r: Resistor
    .led: Led { .current &= 5mA..15mA }
    .rail.pos ~> .r ~> .led ~> .rail.neg
}
"#;
    let main = CLEAN
        .replace("    .lamp: Lamp\n", "    .lamp: Lamp\n    .light: Light\n")
        .replace(
            "    .supply ~ .lamp.rail\n",
            "    .supply ~ .lamp.rail\n    .supply ~ .light.rail\n",
        )
        .replace(
            "import std::parts::connector::Header1x2\n",
            "import std::parts::connector::Header1x2\nimport proj::lamps::Light\n",
        );
    let found = lint_files(&[("main", &main), ("lamps", lamps)], true)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found, []);
}

#[test]
fn a_member_with_pins_nothing_joins_is_found() {
    let text = CLEAN.replace("    .rail: Rail\n", "    .rail: Rail\n    .spare: Rail\n");
    assert_eq!(
        findings(&text),
        ["proj/main.nsm:7:6: lint.unused_definition: `.spare` is declared and never joined: no join, chain or `unused` names it; join it, or delete it"]
    );
    // `unused` says it is meant to stay unjoined.
    let meant = text.replace("    .spare: Rail\n", "    .spare: Rail\n    unused .spare\n");
    assert_eq!(findings(&meant), Vec::<String>::new());
}

#[test]
fn a_value_member_nothing_states_or_reads_is_found() {
    let text = CLEAN.replace("    .rail: Rail\n", "    .rail: Rail\n    .limit: Current\n");
    assert_eq!(
        findings(&text),
        ["proj/main.nsm:7:6: lint.unused_definition: `.limit` is declared and never used: no statement states or reads it; state it, read it, or delete it"]
    );
    // A board that narrows it uses it.
    let stated = text.replace("    .lamp: Lamp\n", "    .lamp: Lamp { .limit &= 15mA }\n");
    assert_eq!(findings(&stated), Vec::<String>::new());
}

#[test]
fn one_file_of_a_project_is_not_judged_for_its_definitions() {
    let text = format!(
        "{CLEAN}\nmodule Spare {{\n    .rail: Rail\n    .r: Resistor\n    .rail.pos ~> .r ~> .rail.neg\n}}\n"
    );
    let found = lint_files(&[("main", &text)], false).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found, []);
}

#[test]
fn a_comment_turns_a_rule_off_on_its_line_or_the_next() {
    let text = CLEAN.replace(
        "import std::parts::passive::{Led, Resistor}",
        "import std::parts::passive::{Led, Resistor, Capacitor}   // lint: off unused_import",
    );
    assert_eq!(findings(&text), Vec::<String>::new());
    let above = CLEAN.replace(
        "import std::parts::passive::{Led, Resistor}",
        "// lint: off unused_import\nimport std::parts::passive::{Led, Resistor, Capacitor}",
    );
    assert_eq!(findings(&above), Vec::<String>::new());
    // Another rule's comment turns nothing off.
    let other = CLEAN.replace(
        "import std::parts::passive::{Led, Resistor}",
        "import std::parts::passive::{Led, Resistor, Capacitor}   // lint: off unused_definition",
    );
    assert_eq!(findings(&other).len(), 1);
}

#[test]
fn a_comment_that_names_a_cut_or_unknown_rule_is_refused() {
    let cut = CLEAN.replace("board Probe {", "board Probe {   // lint: off naming");
    let e = lint_files(&[("main", &cut)], true).unwrap_err();
    assert!(e.contains("proj/main.nsm:12:") && e.contains("rule of the language (page 02)"), "{e}");
    let typo = CLEAN.replace("board Probe {", "board Probe {   // lint: off unused_imports");
    let e = lint_files(&[("main", &typo)], true).unwrap_err();
    assert!(e.contains("`unused_imports` names no rule"), "{e}");
    assert_eq!(netsmith_lint::rule_named("redundant").map_err(|_| ()), Err(()));
    assert_eq!(netsmith_lint::rule_named("unused_import"), Ok(Rule::UnusedImport));
}

#[test]
fn a_project_that_does_not_check_is_refused() {
    let text = CLEAN.replace("    .lamp: Lamp\n", "    .lamp: Lmap\n");
    let e = lint_files(&[("main", &text)], true).unwrap_err();
    assert!(e.contains("does not check"), "{e}");
}
