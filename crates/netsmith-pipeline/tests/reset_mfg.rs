//! std's processes (`std/mfg/`, step 10 of the new std): each checks clean on a board
//! of its own, and the seam (`netsmith_pipeline::reset::process`) builds it into a
//! `netsmith_core::Process`. A board that says nothing gets the provider std lists first (P9 4.1
//! rule 6).

use std::path::{Path, PathBuf};

use netsmith_core::Process;
use netsmith_elaborate::model::InstId;
use netsmith_pipeline::reset::{self, process};
use netsmith_resolve::{Preferences, Project, resolve};
use netsmith_semantics::{Checked, ModulePath, Severity, check};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A process of std: its module (`jlcpcb`), its type and the type it provides.
struct Offer {
    module: String,
    name: String,
}

/// Every interface of `std/mfg/<module>.nsm` that provides a process, in the file's order.
fn offers(module: &str) -> Vec<Offer> {
    let path = root().join(format!("std/mfg/{module}.nsm"));
    let text = std::fs::read_to_string(&path).expect("std's mfg reads");
    text.lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("interface ")?;
            let (name, provides) = rest.split_once(" provides ")?;
            let provides = provides.trim_end_matches(" {");
            ["TwoLayer", "FourLayer", "SixLayer", "Process"]
                .contains(&provides)
                .then(|| Offer {
                    module: module.to_string(),
                    name: name.to_string(),
                })
        })
        .collect()
}

/// The source of a file of boards `P0`, `P1`... beside std, board `i` with `bodies[i]`.
fn boards(bodies: &[String]) -> String {
    let mut text = String::new();
    for (i, body) in bodies.iter().enumerate() {
        text.push_str(&format!("board P{i} {{\n{body}}}\n\n"));
    }
    text
}

/// The file `text` checked on the reset road beside std, as `mfg_test/boards.nsm`.
fn checked(text: &str) -> (Checked, ModulePath) {
    let dir = netsmith_testkit::TempDir::new("reset-mfg");
    let folder = dir.path().join("mfg_test");
    std::fs::create_dir_all(&folder).expect("a folder");
    let path = folder.join("boards.nsm");
    std::fs::write(&path, text).expect("written");
    let std = reset::std_set(&root()).expect("the reset road's std reads");
    let (sources, module) = reset::sources_of(&path, text, std).expect("the sources read");
    let checked = check(&sources, &reset::options());
    assert!(checked.is_ok(), "{}", checked.render());
    (checked, module)
}

/// The process the seam builds for each board `P0`, `P1`... of `text`, each board resolved
/// with no error.
fn new_processes(text: &str, count: usize) -> Vec<Process> {
    let (checked, module) = checked(text);
    (0..count)
        .map(|i| {
            let name = format!("P{i}");
            let unit = checked
                .program
                .def_named(&module, &name)
                .expect("the board");
            let project = Project {
                checked: &checked,
                prefs: Preferences::default(),
                lock: None,
                locked: false,
            };
            let done = resolve(&project, unit);
            let errors: Vec<String> = done
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| d.message.clone())
                .collect();
            assert!(errors.is_empty(), "{name}: {errors:#?}");
            process::process_of(&checked, &done, InstId::BOARD)
                .unwrap_or_else(|e| panic!("{name}: {e:#?}"))
                .unwrap_or_else(|| panic!("{name} has a process"))
        })
        .collect()
}

/// Every offer of the modules, on a board of its own: it checks and resolves clean, and the seam
/// builds it as a process of its name.
fn each_offer_builds(modules: &[&str]) {
    let offers: Vec<Offer> = modules.iter().flat_map(|m| offers(m)).collect();
    assert!(!offers.is_empty());
    let mut text = String::new();
    for o in &offers {
        text.push_str(&format!("import std::mfg::{}::{}\n", o.module, o.name));
    }
    let bodies: Vec<String> = offers
        .iter()
        .map(|o| format!("    .process: {}\n", o.name))
        .collect();
    text.push('\n');
    text.push_str(&boards(&bodies));
    let mine = new_processes(&text, offers.len());
    for (o, m) in offers.iter().zip(&mine) {
        assert_eq!(m.name, o.name);
    }
    println!("{} processes are built", offers.len());
}

#[test]
fn jlcpcbs_and_acmes_processes_build() {
    each_offer_builds(&["jlcpcb", "acme"]);
}

#[test]
fn the_build_ups_build() {
    each_offer_builds(&["jlcpcb_buildups"]);
}

/// The process a board gets from the generic it writes, with `body` beside `.process`.
fn picked(generic: &str, body: &[&str]) -> Vec<Process> {
    let bodies: Vec<String> = body
        .iter()
        .map(|b| format!("    .process: {generic}\n{b}"))
        .collect();
    let text = format!("import std::mfg::jlcpcb::{generic}\n\n{}", boards(&bodies));
    new_processes(&text, bodies.len())
}

fn build(p: &Process) -> &str {
    p.stackup.inner.as_ref().map_or("", |i| i.build.as_str())
}

#[test]
fn a_board_that_says_nothing_gets_the_provider_std_lists_first() {
    let two = picked(
        "TwoLayer",
        &["", "    .process.stackup.copper_weight &= 2\n"],
    );
    // 1 oz, the one the examples' design files hold, and 2 oz by its narrowing.
    assert_eq!(two[0], crate::reset::two_layer());
    assert_eq!((two[1].stackup.copper_weight, two[1].min_track), (2.0, 0.16));

    let four = picked(
        "FourLayer",
        &[
            "",
            "    .process.stackup.thickness &= 1.2mm\n",
            "    .process.stackup.build &= \"JLC04121H-7628\"\n",
            "    .process.stackup.build &= \"JLC04161H-3313\"\n",
        ],
    );
    let builds: Vec<&str> = four.iter().map(build).collect();
    assert_eq!(
        builds,
        ["JLC04161H-7628", "JLC04121H-7628", "JLC04121H-7628", "JLC04161H-3313"]
    );
    assert_eq!(four[1].stackup.thickness, (1.2, 1.2));
    assert_eq!(four[0].name, "FourLayer");

    let six = picked("SixLayer", &["", "    .process.stackup.thickness &= 0.8mm\n"]);
    let builds: Vec<&str> = six.iter().map(build).collect();
    assert_eq!(builds, ["JLC06161H-3313", "JLC06081H-2116"]);
}

#[test]
fn an_acme_process_is_fictional() {
    let text = "import std::mfg::acme::{EightLayer, TenLayer}\n\nboard P0 {\n    .process: EightLayer\n}\n\nboard P1 {\n    .process: TenLayer\n}\n";
    for p in new_processes(text, 2) {
        assert!(p.fictional && p.is_fictional(), "{}", p.name);
        assert_eq!(p.fabricator, "ACME");
    }
}

#[test]
fn an_hdi_board_states_its_own_build_up() {
    // The HDI pages publish no build-up, so std has no provider of `HdiFourLayer`: the board's
    // own states one (std::mfg::jlcpcb).
    let text = "import std::mfg::jlcpcb::HdiFourLayer\n\ninterface MyHdi provides HdiFourLayer {\n    .stackup.thickness &= 1.6mm\n    .stackup.copper_weight &= 1\n    .stackup.build &= \"MY-HDI-4\"\n    .stackup.inner_copper &= 0.0152mm\n    .stackup.dielectrics[0].plies[0].kind &= PlyKind::Prepreg\n    .stackup.dielectrics[0].plies[0].glass &= \"1080\"\n    .stackup.dielectrics[0].plies[0].thickness &= 0.0764mm\n    .stackup.dielectrics[0].plies[0].epsilon &= 3.91\n    .stackup.dielectrics[1].plies[0].kind &= PlyKind::Core\n    .stackup.dielectrics[1].plies[0].thickness &= 1.3mm\n    .stackup.dielectrics[1].plies[0].epsilon &= 4.6\n    .stackup.dielectrics[2].plies[0].kind &= PlyKind::Prepreg\n    .stackup.dielectrics[2].plies[0].glass &= \"1080\"\n    .stackup.dielectrics[2].plies[0].thickness &= 0.0764mm\n    .stackup.dielectrics[2].plies[0].epsilon &= 3.91\n}\n\nboard P0 {\n    .process: MyHdi\n}\n";
    let p = &new_processes(text, 1)[0];
    let hdi = p.hdi.as_ref().expect("an HDI process has its vias");
    assert_eq!((hdi.order, hdi.buried), (1, false));
    assert_eq!((hdi.laser_drill, hdi.max_laser_dielectric), (0.1, 0.127));
    assert_eq!(p.min_track, 0.0762);
    assert_eq!(build(p), "MY-HDI-4");
    assert_eq!(p.stackup.inner.as_ref().map(|i| i.dielectrics.len()), Some(3));
}
