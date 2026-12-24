//! std-next's processes (`std-next/mfg/`, step 10 of the new std): each checks clean on a board
//! of its own, the seam (`netsmith_pipeline::reset::process`) builds it into a
//! `netsmith_core::Process`, and that process is the one the old road builds from today's std
//! (`std/mfg/`) for the same process, field by field. A board that says nothing gets the
//! provider std lists first (P9 4.1 rule 6).
//!
//! A process of more than two layers has no layout on the reset road until the areas are built
//! (P9 4.8), so these read it with [`process::read_process`], which reads its build-up and gives
//! its inner layers no use; the old road's inner layers are signal layers here, and the use of
//! each is left out of the comparison.

use std::path::{Path, PathBuf};

use netsmith_check::Loader;
use netsmith_core::Process;
use netsmith_elaborate::model::InstId;
use netsmith_pipeline::outcome_with;
use netsmith_pipeline::reset::{self, process};
use netsmith_resolve::{Preferences, Project, resolve};
use netsmith_semantics::{Checked, ModulePath, Severity, check};
use netsmith_solve::Catalogs;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A process of std-next: its module (`jlcpcb`), its type and the type it provides.
struct Offer {
    module: String,
    name: String,
}

/// Every interface of `std-next/mfg/<module>.nsm` that provides a process, in the file's order.
fn offers(module: &str) -> Vec<Offer> {
    let path = root().join(format!("std-next/mfg/{module}.nsm"));
    let text = std::fs::read_to_string(&path).expect("std-next's mfg reads");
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

/// The source of a file of boards `P0`, `P1`... beside std-next, board `i` with `bodies[i]`.
fn boards(bodies: &[String]) -> String {
    let mut text = String::new();
    for (i, body) in bodies.iter().enumerate() {
        text.push_str(&format!("board P{i} {{\n{body}}}\n\n"));
    }
    text
}

/// The file `text` checked on the reset road beside std-next, as `mfg_test/boards.nsm`.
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
            process::read_process(&checked, &done, InstId::BOARD)
                .unwrap_or_else(|e| panic!("{name}: {e:#?}"))
                .unwrap_or_else(|| panic!("{name} has a process"))
        })
        .collect()
}

/// Today's std's name of a provider: `std::mfg::jlcpcb`'s four- and six-layer defaults had a
/// letter that ordered them by name (`JlcFourLayerA04161H7628`).
fn old_name(offer: &Offer) -> String {
    if offer.module != "jlcpcb" {
        return offer.name.clone();
    }
    for family in ["JlcFourLayer", "JlcSixLayer"] {
        if let Some(code) = offer.name.strip_prefix(family) {
            let letter = match &code[2..5] {
                "161" => "A",
                "081" => "B",
                "101" => "C",
                "121" => "D",
                "201" => "E",
                other => panic!("{other}"),
            };
            return format!("{family}{letter}{code}");
        }
    }
    offer.name.clone()
}

/// The process the old road builds from today's std for each offer, by the board that names it
/// (its inner layers signal layers), in order.
fn old_processes(offers: &[Offer], layers: &[u32]) -> Vec<Process> {
    let mut text = String::from(
        "import std::parts::connector::Header1x2\nimport std::sources::Rail\n",
    );
    for o in offers {
        text.push_str(&format!("import std::mfg::{}::{}\n", o.module, old_name(o)));
    }
    text.push('\n');
    for (i, o) in offers.iter().enumerate() {
        let inner: String = (1..layers[i].saturating_sub(1))
            .map(|k| format!("    .process.inner{k}.use &= \"signal\"\n"))
            .collect();
        text.push_str(&format!(
            "board P{i} {{\n    .process: {}\n{inner}    .input: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= \"VIN\" }}\n    .j1: Header1x2\n    .input.pos ~ .j1.p1\n    .input.neg ~ .j1.p2\n}}\n\n",
            old_name(o)
        ));
    }
    let outcome = outcome_with(
        "main.nsm",
        &text,
        &Loader::std(),
        &Catalogs::jlcpcb(),
        None,
    )
    .unwrap_or_else(|e| {
        panic!(
            "{:#?}",
            e.iter().map(|p| p.message.clone()).collect::<Vec<_>>()
        )
    });
    (0..offers.len())
        .map(|i| {
            let board = format!("P{i}");
            outcome
                .boards
                .iter()
                .find(|b| b.board == board)
                .and_then(|b| b.design.process.clone())
                .unwrap_or_else(|| panic!("{board} has a process on the old road"))
        })
        .collect()
}

/// The fields of two processes that differ, as JSON, after what the roads write differently by
/// design: the name (today's letters), the use of the inner layers (the areas, P9 4.8),
/// `fictional` (the old road's list, `is_fictional()` compared instead), and a thickness the
/// old process leaves a range: today's `TwoLayer` offers 0.4 to 2 mm and makes none until the
/// board chooses, where std-next's makes 1.6 mm unless the board says (P9 2), a thickness inside
/// that range.
fn differ(mine: &Process, theirs: &Process) -> Vec<String> {
    assert_eq!(mine.is_fictional(), theirs.is_fictional(), "{}", mine.name);
    let mut theirs = theirs.clone();
    let (lo, hi) = theirs.stackup.thickness;
    let (one, also) = mine.stackup.thickness;
    if lo < hi && one == also && (lo..=hi).contains(&one) {
        theirs.stackup.thickness = mine.stackup.thickness;
    }
    let theirs = &theirs;
    let normal = |p: &Process| {
        let mut p = p.clone();
        p.name = String::new();
        p.fictional = false;
        if let Some(inner) = &mut p.stackup.inner {
            inner.layers.clear();
        }
        serde_json::to_value(&p).expect("a process is JSON")
    };
    let (serde_json::Value::Object(mine), serde_json::Value::Object(theirs)) =
        (normal(mine), normal(theirs))
    else {
        panic!("a process is an object");
    };
    let fields: std::collections::BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
    fields
        .into_iter()
        .filter(|f| mine.get(*f) != theirs.get(*f))
        .map(|f| format!("{f}: {:?} != {:?}", mine.get(f), theirs.get(f)))
        .collect()
}

/// Every offer of the modules, on a board of its own: it checks and resolves clean, the seam
/// builds it, and it is the old road's process of the same offer.
fn each_offer_is_todays(modules: &[&str]) {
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
    let layers: Vec<u32> = mine.iter().map(|p| p.stackup.layers).collect();
    let theirs = old_processes(&offers, &layers);
    let mut wrong = Vec::new();
    for ((o, m), t) in offers.iter().zip(&mine).zip(&theirs) {
        assert_eq!(m.name, o.name);
        let d = differ(m, t);
        if !d.is_empty() {
            wrong.push(format!("{}:\n  {}", o.name, d.join("\n  ")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    println!("{} processes are today's", offers.len());
}

#[test]
fn jlcpcbs_and_acmes_processes_are_todays() {
    each_offer_is_todays(&["jlcpcb", "acme"]);
}

#[test]
fn the_build_ups_are_todays() {
    each_offer_is_todays(&["jlcpcb_buildups"]);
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
    assert_eq!(two[0], reset::two_layer());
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
