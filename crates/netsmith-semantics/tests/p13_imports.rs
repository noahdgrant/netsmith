//! Page 13 (4.1–4.3, 4.6.2) and 06 2: files and modules, imports, the names of types, and
//! the manifest's cut keys (WP1).

use netsmith_semantics::{
    Checked, LangItems, ModulePath, Options, SourceFile, SourceSet, check, ir::DefKind,
};
use netsmith_testkit::TempDir;

use crate::common::{check_proof, from_dir};

/// A set of modules from `(path, text)` pairs.
fn set(files: &[(&str, &str)]) -> SourceSet {
    let mut set = SourceSet::default();
    for (path, text) in files {
        set.modules.insert(
            ModulePath::parse(path),
            SourceFile {
                name: format!("{}.nsm", path.replace("::", "/")),
                text: text.to_string(),
            },
        );
    }
    set
}

fn run(files: &[(&str, &str)]) -> Checked {
    check(&set(files), &Options::default())
}

/// The diagnostics of `rule`: their messages.
fn of(checked: &Checked, rule: &str) -> Vec<String> {
    checked
        .diagnostics
        .iter()
        .filter(|d| d.rule == rule)
        .map(|d| d.message.clone())
        .collect()
}

/// Every message of every rule of this package.
fn all(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

const RULES: &[&str] = &[
    "13-unknown-module",
    "13-unknown-name",
    "13-imported-twice",
    "13-imported-defined",
    "13-not-imported",
    "13-whole-module",
    "13-unknown-type",
    "13-not-a-definition",
    "13-defined-twice",
    "13-file-name",
    "13-cut-manifest-key",
    "13-manifest",
];

#[test]
fn an_unknown_module() {
    let checked = run(&[
        ("src::power", "module Bypassed {}\n"),
        ("src::main", "import src::powr::Bypassed\n"),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "there is no module `src::powr`; did you mean `src::power`?".to_string(),
            "13-unknown-module"
        )]
    );
    assert!(checked.render().contains("src/main.nsm:1:8:"), "{}", checked.render());
}

#[test]
fn an_unknown_module_with_nothing_near() {
    let checked = run(&[("src::main", "import elsewhere::far::X\n")]);
    assert_eq!(
        of(&checked, "13-unknown-module"),
        ["there is no module `elsewhere::far`"]
    );
}

#[test]
fn an_unknown_name() {
    let checked = run(&[
        ("std::parts::passive", "part Resistor {}\npart Led {}\n"),
        ("src::main", "import std::parts::passive::Resistors\n"),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "`std::parts::passive` has no `Resistors`; did you mean `Resistor`?".to_string(),
            "13-unknown-name"
        )]
    );
}

#[test]
fn a_name_imported_twice() {
    let checked = run(&[
        ("a", "interface X {}\n"),
        ("b", "interface X {}\n"),
        ("src::main", "//! Two imports of one name.\nimport a::X\nimport b::X\n"),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "`X` is already imported from `a` (line 2)".to_string(),
            "13-imported-twice"
        )]
    );
}

#[test]
fn a_name_not_in_scope() {
    let checked = run(&[
        ("std::parts::passive", "part Resistor {}\n"),
        ("src::main", "module M {\n    .r: Resistor\n}\n"),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "`Resistor` is not imported; it is in `std::parts::passive`".to_string(),
            "13-not-imported"
        )]
    );
    assert!(checked.render().contains("src/main.nsm:2:9:"), "{}", checked.render());
}

#[test]
fn a_name_not_in_scope_is_reported_wherever_a_type_is_written() {
    let checked = run(&[
        (
            "lib",
            "part Capacitor {}\nenum Color {\n    Red\n}\ngeneric Thing {}\n",
        ),
        (
            "src::main",
            "module M {\n    .c: 2 x Capacitor\n    .k: Color\n    .s: {Color}\n    count(parts_on(.c[0].a, Capacitor)) >= 1\n    .k &= Color::Red\n}\nfn f(t: Thing): Bool = true\n",
        ),
    ]);
    assert_eq!(
        of(&checked, "13-not-imported"),
        [
            "`Capacitor` is not imported; it is in `lib`",
            "`Color` is not imported; it is in `lib`",
            "`Color` is not imported; it is in `lib`",
            "`Capacitor` is not imported; it is in `lib`",
            "`Color` is not imported; it is in `lib`",
            "`Thing` is not imported; it is in `lib`",
        ]
    );
}

#[test]
fn a_name_defined_in_two_modules_names_both() {
    let checked = run(&[
        ("a", "interface X {}\n"),
        ("b", "interface X {}\n"),
        ("src::main", "module M {\n    .x: X\n}\n"),
    ]);
    assert_eq!(
        of(&checked, "13-not-imported"),
        ["`X` is not imported; it is in `a` and `b`"]
    );
}

#[test]
fn a_failed_import_says_nothing_more_where_the_name_is_used() {
    let checked = run(&[
        ("lib", "part Resistor {}\n"),
        (
            "src::main",
            "import lib::Resistors\nimport nowhere::Rail\nmodule M {\n    .r: Resistors\n    .v: Rail\n}\n",
        ),
    ]);
    let rules: Vec<_> = all(&checked).into_iter().map(|(_, r)| r).collect();
    assert_eq!(rules, ["13-unknown-name", "13-unknown-module"]);
}

#[test]
fn what_is_imported_and_defined_resolves() {
    let checked = run(&[
        ("lib", "part Resistor {}\nenum Color {\n    Red\n}\n"),
        (
            "src::main",
            "import lib::{Resistor, Color}\nmodule M {\n    .r: Resistor\n    .k: Color\n    .n: N\n    .k &= Color::Red\n}\ninterface N {}\n",
        ),
    ]);
    assert!(all(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn imports_may_form_a_cycle() {
    let checked = run(&[
        ("src::a", "import src::b::B\ninterface A {\n    .b: B\n}\n"),
        ("src::b", "import src::a::A\ninterface B {}\nmodule M {\n    .a: A\n}\n"),
    ]);
    assert!(all(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn a_built_in_type_needs_no_import() {
    let checked = run(&[(
        "src::main",
        "module M {\n    .on: Bool\n    .name: Text\n    .mode: AssemblyMode\n    .kind: PartKind\n    .p: Process\n}\n",
    )]);
    assert!(all(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn a_type_parameter_is_not_imported() {
    let checked = run(&[
        ("lib", "generic BuckIc {}\n"),
        (
            "src::main",
            "import lib::BuckIc\nmodule Buck<Ic: BuckIc> {\n    .ic: Ic\n}\n",
        ),
    ]);
    assert!(all(&checked).is_empty(), "{}", checked.render());
}

// Awaiting the owner's review: the spec gives no message for a name no module defines.
#[test]
fn a_type_no_module_defines() {
    let checked = run(&[
        ("lib", "generic BuckConverter {}\n"),
        (
            "src::main",
            "import lib::BuckConverter\nmodule Buck provides BuckConvertor {}\n",
        ),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "there is no type `BuckConvertor`; did you mean `BuckConverter`?".to_string(),
            "13-unknown-type"
        )]
    );
}

// Awaiting the owner's review (open question 22): importing a name the file defines.
#[test]
fn a_name_imported_that_the_file_defines() {
    let checked = run(&[
        ("lib", "interface Rail {}\n"),
        ("src::main", "import lib::Rail\n\ninterface Rail {}\n"),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "`Rail` is defined in this file (line 3); it needs no import".to_string(),
            "13-imported-defined"
        )]
    );
}

// Awaiting the owner's review: 13 4.1.2 and 06 2 give no message for a name defined twice.
#[test]
fn a_name_defined_twice_in_a_module() {
    let checked = run(&[(
        "src::main",
        "interface Rail {}\nenum Rail {\n    A\n}\nfn f(x: Bool): Bool = x\nmodule f {}\n",
    )]);
    assert_eq!(
        of(&checked, "13-defined-twice"),
        [
            "`Rail` is already defined in this file (line 1)",
            "`f` is already defined in this file (line 5)",
        ]
    );
    // Every item is still in the program, the second too (beside the built-ins, which have
    // no module or the built-in one).
    let builtin = checked.program.builtins.module;
    let mine = |m: Option<netsmith_semantics::ids::ModuleId>| m.is_some() && m != builtin;
    let defs = checked.program.defs.iter().filter(|d| mine(d.module));
    assert_eq!(defs.count(), 2);
    let enums = checked.program.enums.iter().filter(|e| mine(e.module));
    assert_eq!(enums.count(), 1);
    assert_eq!(checked.program.fns.len(), 1);
}

// Awaiting the owner's review: a name in `provides` or a bound that is not a definition.
#[test]
fn provides_naming_an_enum() {
    let checked = run(&[(
        "src::main",
        "enum Color {\n    Red\n}\nmodule M<T: Color> provides Color {}\n",
    )]);
    assert_eq!(
        of(&checked, "13-not-a-definition"),
        [
            "`Color` is an enum; a bound is a generic",
            "`Color` is an enum; what a definition provides is a generic",
        ]
    );
}

#[test]
fn the_head_of_a_definition_is_resolved() {
    let set = set(&[
        (
            "lib",
            "generic Part {}\ngeneric BuckIc {}\ngeneric BuckConverter {}\n",
        ),
        (
            "src::main",
            "import lib::{BuckIc, BuckConverter}\nmodule Buck<Ic: BuckIc> provides BuckConverter {}\npart Cap {}\npart Chip provides BuckIc {}\n",
        ),
    ]);
    let options = Options {
        lang: LangItems {
            part: Some(netsmith_semantics::ItemPath::new("lib", "Part")),
            board: None,
            mating: None,
        },
    };
    let checked = check(&set, &options);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let id = |name: &str| {
        p.defs
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("{name} is a definition"))
    };
    let names = |ids: &[netsmith_semantics::ids::DefId]| -> Vec<String> {
        ids.iter().map(|&d| p.def(d).name.clone()).collect()
    };
    let buck = &p.defs[id("Buck")];
    assert_eq!(buck.kind, DefKind::Module);
    assert_eq!(names(&buck.provides), ["BuckConverter"]);
    assert_eq!(buck.params.len(), 1);
    assert_eq!(buck.params[0].name, "Ic");
    assert_eq!(names(&[buck.params[0].bound.expect("a bound")]), ["BuckIc"]);
    assert_eq!(names(&p.defs[id("Cap")].provides), ["Part"]);
    assert_eq!(names(&p.defs[id("Chip")].provides), ["BuckIc", "Part"]);
    // The generic `Part` provides nothing.
    assert!(p.defs[id("Part")].provides.is_empty());
}

#[test]
fn every_module_and_item_is_in_the_program() {
    let checked = check_proof();
    let p = &checked.program;
    let paths: Vec<String> = p.modules.iter().map(|m| m.path.to_string()).collect();
    assert_eq!(
        paths,
        [
            "proof::bus",
            "proof::env",
            "proof::passive",
            "proof::regulator",
            "proof::sources",
            "<built-in>"
        ]
    );
    let env = &p.modules[1];
    let defs: Vec<&str> = env.defs.iter().map(|&d| p.def(d).name.as_str()).collect();
    assert_eq!(
        defs,
        [
            "Environment",
            "Commercial",
            "Industrial",
            "Automotive",
            "Part",
            "Board"
        ]
    );
    let enums: Vec<&str> = env
        .enums
        .iter()
        .map(|&e| p.enum_(e).name.as_str())
        .collect();
    assert_eq!(enums, ["Qualification", "Life"]);
    for (i, m) in p.modules.iter().enumerate() {
        for &d in &m.defs {
            assert_eq!(p.def(d).module.map(|m| m.index()), Some(i));
        }
    }
    let capacitor = p
        .def_named(&ModulePath::parse("proof::passive"), "CatalogCapacitor")
        .expect("CatalogCapacitor is a definition");
    let part = p
        .def_named(&ModulePath::parse("proof::env"), "Part")
        .expect("Part is a definition");
    assert!(p.def(capacitor).provides.contains(&part));
    let buck = p
        .def_named(&ModulePath::parse("proof::regulator"), "Buck")
        .expect("Buck is a definition");
    let provides: Vec<&str> = p
        .def(buck)
        .provides
        .iter()
        .map(|&d| p.def(d).name.as_str())
        .collect();
    assert_eq!(provides, ["BuckConverter"]);
}

// ---------------------------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------------------------

#[test]
fn a_folder_is_a_set_of_modules() {
    let dir = TempDir::new("semantics-from-dir");
    std::fs::create_dir_all(dir.path().join("power")).expect("a folder");
    std::fs::write(dir.path().join("main.nsm"), "module Main {}\n").expect("a file");
    std::fs::write(dir.path().join("power/buck.nsm"), "module Buck {}\n").expect("a file");
    std::fs::write(dir.path().join("notes.md"), "not source\n").expect("a file");
    let set = from_dir(dir.path(), "src");
    let modules: Vec<(String, String)> = set
        .modules
        .iter()
        .map(|(p, f)| (p.to_string(), f.name.clone()))
        .collect();
    assert_eq!(
        modules,
        [
            ("src::main".to_string(), "src/main.nsm".to_string()),
            ("src::power::buck".to_string(), "src/power/buck.nsm".to_string()),
        ]
    );
    assert_eq!(set.modules[&ModulePath::parse("src::main")].text, "module Main {}\n");
    assert!(SourceSet::from_dir(&dir.path().join("missing"), "src").is_err());
}

// Awaiting the owner's review: 13 4.1.1 gives no message for a file name's case.
#[test]
fn a_file_name_is_lower_case() {
    let dir = TempDir::new("semantics-file-names");
    std::fs::create_dir_all(dir.path().join("Power")).expect("a folder");
    std::fs::write(dir.path().join("Power/BuckStage.nsm"), "module Buck {}\n").expect("a file");
    std::fs::write(dir.path().join("main.nsm"), "module Main {}\n").expect("a file");
    let checked = check(&from_dir(dir.path(), "src"), &Options::default());
    assert_eq!(
        of(&checked, "13-file-name"),
        [
            "a file name is lower case with underscores: `Power` should be `power`",
            "a file name is lower case with underscores: `BuckStage` should be `buck_stage`",
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// The manifest
// ---------------------------------------------------------------------------------------------

fn with_manifest(text: &str) -> Checked {
    let mut set = set(&[("src::main", "module Main {}\n")]);
    set.manifest = Some(SourceFile {
        name: "netsmith.toml".to_string(),
        text: text.to_string(),
    });
    check(&set, &Options::default())
}

#[test]
fn a_cut_manifest_key() {
    let checked = with_manifest("environment = \"std::env::Environment\"\n");
    assert_eq!(
        all(&checked),
        [(
            "netsmith.toml: `environment` is gone; declare the environment in the board (.env: Environment)"
                .to_string(),
            "13-cut-manifest-key"
        )]
    );
    assert!(checked.render().starts_with("netsmith.toml:1:1:"), "{}", checked.render());
}

#[test]
fn a_cut_key_in_the_project_table() {
    let checked = with_manifest(
        "[project]\nname = \"blink\"\nenvironment = \"std::env::Environment\"\nassembly = \"hand\"\n",
    );
    assert_eq!(
        of(&checked, "13-cut-manifest-key"),
        [
            "netsmith.toml: `environment` is gone; declare the environment in the board (.env: Environment)",
            // Awaiting the owner's review: the spec gives no message for `assembly`.
            "netsmith.toml: `assembly` is gone; give a part's assembly in the source (.assembly ?= AssemblyMode::Hand)",
        ]
    );
}

#[test]
fn a_manifest_with_no_cut_key_is_quiet() {
    let checked = with_manifest(
        "[project]\nname = \"blink\"\ntop_level = [\"src/main.nsm\"]\n\n[dependencies]\nshared = { path = \"../shared\" }\n",
    );
    assert!(all(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn a_manifest_that_is_not_toml() {
    let checked = with_manifest("[project\n");
    assert_eq!(of(&checked, "13-manifest").len(), 1, "{}", checked.render());
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(all(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn there_is_no_import_of_a_whole_module() {
    // Review 2, finding 22 (13 4.2.1). Awaiting the owner's wording.
    let checked = run(&[
        ("src::power", "module Bypassed {}\n"),
        ("src::sub::d", "import src::power\nmodule D {}\n"),
    ]);
    assert_eq!(
        all(&checked),
        [(
            "there is no import of a whole module; name what `src::power` gives: `import src::power::{Name}`".to_string(),
            "13-whole-module"
        )]
    );
    let checked = run(&[
        ("src::parts::passive", "part Resistor {}\n"),
        ("src::parts::other", "part Other {}\n"),
        ("src::main", "import src::parts::passive\n"),
    ]);
    assert_eq!(of(&checked, "13-whole-module").len(), 1, "{}", checked.render());
    assert_eq!(of(&checked, "13-unknown-name"), Vec::<String>::new());
}
