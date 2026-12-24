//! The reset road (#1781, `netsmith_pipeline::reset`): the ported examples of `netsmith-realize`
//! (`crates/netsmith-realize/tests/fixtures/ports`) built through the stages of the reset
//! language to the designs its parity test (`tests/parity.rs` there) holds against the old
//! road's, with the locks committed beside them; the adapter's sourcing and guidelines; and the
//! default process.
//!
//! `UPDATE_RESET_LOCKS=1` rewrites the ports' locks, whose diff is then reviewed; the ports'
//! design files beside them (`<stem>.design.json`, what `board build --reset --emit-design`
//! writes) are rewritten by `scripts/check-example-designs.sh --update`.

use std::path::{Path, PathBuf};

use netsmith_core::design_file;
use netsmith_pipeline::reset::{self, Road, Settings};
use netsmith_pipeline::{Outcome, render_problems};
use netsmith_realize::{Held, realize};
use netsmith_resolve::model::SourceLock;
use netsmith_resolve::{Preferences, Project, resolve};
use netsmith_semantics::check;

/// The ported examples: each by its stem and its board.
const PORTS: &[(&str, &str)] = &[
    ("led", "LedExample"),
    ("linear_regulator", "RegulatorExample"),
    ("status_indicator", "IndicatorExample"),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ports_dir() -> PathBuf {
    root().join("crates/netsmith-realize/tests/fixtures/ports")
}

/// The preferences the parity test resolves a port with: the part numbers of its example's
/// lock (`examples/<stem>.lock.toml`), as `netsmith-realize`'s `example_picks` reads them.
fn example_prefs(stem: &str) -> Preferences {
    let path = root().join(format!("examples/{stem}.lock.toml"));
    let text = std::fs::read_to_string(&path).expect("the example's lock reads");
    let mut preferred = Vec::new();
    let mut in_part = false;
    for line in text.lines() {
        if line.starts_with('[') {
            in_part = line.contains(".parts.\"");
        } else if let (true, Some(mpn)) = (in_part, line.strip_prefix("mpn = \"")) {
            preferred.push((None, mpn.trim_end_matches('"').to_string()));
        }
    }
    Preferences {
        preferred,
        ..Preferences::default()
    }
}

/// The file at `path` on the reset road, with `prefs`, `lock` and the default settings, and no
/// KiCad library.
fn built(path: &Path, prefs: Preferences, lock: Option<&SourceLock>) -> Outcome {
    let std = reset::std_set(&root()).expect("the reset road's std reads");
    let text = std::fs::read_to_string(path).expect("the source reads");
    let (sources, module) = reset::sources_of(path, &text, std).expect("the sources read");
    let name = path.display().to_string();
    reset::outcome(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs,
            lock,
            settings: &Settings::default(),
        },
        None,
        &|_| {},
    )
    .unwrap_or_else(|problems| panic!("{}", render_problems(&problems)))
}

fn port(stem: &str) -> PathBuf {
    ports_dir().join(format!("{stem}.nsm"))
}

#[test]
fn the_ports_locks_are_the_picks_of_the_examples_locks() {
    let update = std::env::var("UPDATE_RESET_LOCKS").as_deref() == Ok("1");
    let mut stale = Vec::new();
    for &(stem, board) in PORTS {
        let outcome = built(&port(stem), example_prefs(stem), None);
        let lock = outcome.reset_lock.expect("the reset road gives its lock");
        assert!(lock.boards.contains_key(board), "{stem}: {board}");
        let text = netsmith_resolve::write_lock(&lock);
        let file = reset::lock_path(&port(stem));
        if update {
            std::fs::write(&file, &text).expect("the lock is written");
        } else if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
            stale.push(format!("{}:\n{text}", file.display()));
        }
    }
    assert!(
        stale.is_empty(),
        "stale locks (UPDATE_RESET_LOCKS=1 rewrites them):\n{}",
        stale.join("\n")
    );
}

/// What the parity test realizes for a port: the port resolved preferring its example's part
/// numbers, realized with no designators held and the committed design file's process.
fn parity_design(stem: &str) -> String {
    let path = port(stem);
    let text = std::fs::read_to_string(&path).expect("the port reads");
    let std = reset::std_set(&root()).expect("the std reads");
    let (sources, module) = reset::sources_of(&path, &text, std).expect("the sources read");
    let checked = check(&sources, &reset::options());
    assert!(checked.is_ok(), "{}", checked.render());
    let committed = design_file::read(root().join(format!("examples/{stem}.design.json")))
        .expect("the committed design reads");
    let process = committed[0].process.clone();
    let board = PORTS.iter().find(|p| p.0 == stem).expect("a port").1;
    let unit = checked
        .program
        .def_named(&module, board)
        .expect("the port's board");
    let project = Project {
        checked: &checked,
        prefs: example_prefs(stem),
        lock: None,
        locked: false,
    };
    let done = resolve(&project, unit);
    let realized = realize(&checked, &done, &Held::new(), process.as_ref())
        .unwrap_or_else(|e| panic!("{stem}: {e:?}"));
    let designs: Vec<_> = realized.into_iter().map(|r| r.design).collect();
    design_file::to_json(&designs)
}

#[test]
fn the_reset_road_builds_each_port_to_the_design_the_parity_test_holds() {
    for &(stem, _) in PORTS {
        let lock_text =
            std::fs::read_to_string(reset::lock_path(&port(stem))).expect("the port's lock");
        let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
        // As `board build --reset` builds it: the lock beside it and no preferences.
        let outcome = built(&port(stem), Preferences::default(), Some(&lock));
        let designs: Vec<_> = outcome.boards.iter().map(|b| b.design.clone()).collect();
        assert_eq!(
            design_file::to_json(&designs),
            parity_design(stem),
            "{stem}: the reset road's design is not the one the parity test holds"
        );
        // `board build --reset --emit-design` wrote it beside the port, and
        // scripts/check-example-designs.sh holds that file to the binary's build.
        let committed = ports_dir().join(format!("{stem}.design.json"));
        assert_eq!(
            std::fs::read_to_string(&committed).ok(),
            Some(parity_design(stem)),
            "{}: run scripts/check-example-designs.sh --update",
            committed.display()
        );
        // The lock it would write is the one it read.
        assert_eq!(
            netsmith_resolve::write_lock(&outcome.reset_lock.expect("a lock")),
            lock_text,
            "{stem}"
        );
    }
}

#[test]
fn the_default_process_is_the_one_the_examples_design_files_hold() {
    for &(stem, _) in PORTS {
        let committed = design_file::read(root().join(format!("examples/{stem}.design.json")))
            .expect("the committed design reads");
        assert_eq!(committed[0].process, Some(reset::two_layer()), "{stem}");
    }
}

#[test]
fn the_adapter_sources_each_part_from_the_first_channel_that_buys_it() {
    let lock_text = std::fs::read_to_string(reset::lock_path(&port("led"))).expect("a lock");
    let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
    let outcome = built(&port("led"), Preferences::default(), Some(&lock));
    let board = &outcome.boards[0];
    assert_eq!(board.label(), "LedExample");
    let r1 = board
        .sourcing
        .iter()
        .find(|s| s.refdes == "R1")
        .expect("R1");
    assert_eq!(r1.mpn.as_deref(), Some("0402WGF3300TCE"));
    assert!(r1.sku.as_deref().is_some_and(|s| s.starts_with('C')), "{r1:?}");
    assert_eq!(
        r1.channel.map(|c| c.word()),
        Some("jlcpcb-assembly"),
        "{r1:?}"
    );
    assert_eq!(r1.library, Some(netsmith_solve::Library::Basic), "{r1:?}");
    assert!(r1.generic.is_none() && r1.resolved_row.is_none());
    let j1 = board
        .sourcing
        .iter()
        .find(|s| s.refdes == "J1")
        .expect("J1");
    assert_eq!(j1.assembly, netsmith_design::Assembly::Hand);
    // The trace is the reset road's, with the instance of each part.
    let trace = board.trace.reset().expect("the reset road's trace");
    assert_eq!(trace.origins.len(), board.design.parts.len());
    let at = trace.declared(0).expect("the first part is declared");
    assert_eq!(at.file, "ports/led.nsm");
    // The lock records the designators the design stage gave.
    let held = &outcome.reset_lock.expect("a lock").boards["LedExample"].designators;
    assert_eq!(held.get("r1").map(String::as_str), Some("R1"));
}

#[test]
fn a_failing_warning_check_is_a_guideline_named_after_the_check() {
    let dir = netsmith_testkit::TempDir::new("reset-guideline");
    let folder = dir.path().join("extra");
    std::fs::create_dir_all(&folder).expect("a folder");
    // The ports' parts, as the ports have them.
    let parts = std::fs::read_to_string(ports_dir().join("parts.nsm")).expect("parts.nsm");
    std::fs::write(folder.join("parts.nsm"), parts).expect("parts.nsm is written");
    let board = folder.join("warned.nsm");
    std::fs::write(
        &board,
        r#"import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import extra::parts::Header1x2

board Warned {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
    .supply.pos ~> .r1 ~> .led ~> .supply.neg

    check too_high: .supply.voltage <= 3V else warning "the supply is {.supply.voltage}"
}
"#,
    )
    .expect("the board is written");
    let outcome = built(&board, example_prefs("led"), None);
    let guidelines = &outcome.boards[0].guidelines;
    // std's own named warning is one too: the 0402 resistor is above half its rating.
    let rules: Vec<&str> = guidelines.iter().map(|g| g.rule).collect();
    assert_eq!(rules, ["too_high", "power_margin"], "{guidelines:?}");
    assert!(
        guidelines[0].message.starts_with("the supply is"),
        "{guidelines:?}"
    );
    assert_eq!(
        outcome.boards[0].guideline_warnings()[0],
        format!("Warned: too_high guideline: {}", guidelines[0].message)
    );
}

#[test]
fn a_folder_named_as_a_root_of_the_std_is_refused() {
    let dir = netsmith_testkit::TempDir::new("reset-root");
    let folder = dir.path().join("std");
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join("x.nsm");
    std::fs::write(&file, "").expect("written");
    let std = reset::std_set(&root()).expect("the std reads");
    let refused = reset::sources_of(&file, "", std).expect_err("refused");
    assert!(refused.contains("module root `std`"), "{refused}");
}

/// A catalog provider (`CatalogResistor provides Resistor`, every family a generic) has no row
/// of its own in the standard mapping, and maps as the std generic it provides: the same symbol
/// and footprint as the old road's `Resistor` and `Capacitor`. `CatalogLdo`'s `LdoIc` has no
/// row of the old mapping, which names it `LinearRegulator`, and maps by the package table.
#[test]
fn a_catalog_provider_maps_as_the_family_it_provides() {
    let standard = netsmith_kicad::Mapping::standard();
    for &(stem, _) in PORTS {
        let lock_text =
            std::fs::read_to_string(reset::lock_path(&port(stem))).expect("the port's lock");
        let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
        let outcome = built(&port(stem), Preferences::default(), Some(&lock));
        let designs: Vec<_> = outcome.boards.iter().map(|b| b.design.clone()).collect();
        let mapping = reset::add_packages(&standard, &designs).expect("the rows add");
        let mut providers = 0;
        for part in designs.iter().flat_map(|d| &d.parts) {
            if !part.kind.starts_with("Catalog") {
                continue;
            }
            let [family] = part.provides.as_slice() else {
                panic!("{stem}: {} provides {:?}", part.path, part.provides);
            };
            let family = family.as_str();
            // `CatalogLdo provides LdoIc`, today's `LinearRegulator`, which the old mapping
            // names by its old name only: it maps by the package table, as a project's part.
            if family == "LdoIc" {
                continue;
            }
            providers += 1;
            assert_eq!(Some(family), part.kind.strip_prefix("Catalog"), "{stem}: {}", part.path);
            assert!(standard.map(&part.kind, part.package.as_deref()).is_err());
            let mine = mapping
                .map(&part.kind, part.package.as_deref())
                .expect("the provider maps");
            let theirs = standard
                .map(family, part.package.as_deref())
                .expect("the family maps");
            assert_eq!(
                (mine.lib_id, mine.footprint, mine.pin_names),
                (theirs.lib_id, theirs.footprint, theirs.pin_names),
                "{stem}: {}",
                part.path
            );
        }
        assert!(providers > 0, "{stem}: a catalog provider");
    }
}
