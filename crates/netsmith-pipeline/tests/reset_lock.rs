//! One lock everywhere (switch plan B): on the reset road `project lock --update` converts each
//! example's old lock beside its port to the lock committed beside the port, picks and
//! designators included, folds a pin file into it, and refreshes the new lock; every other
//! reader refuses an old lock with the command that converts it.

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_check::Loader;
use netsmith_pipeline::pick_lock::{Numbering, Parts, Refresh};
use netsmith_pipeline::reset::{self, Settings, lock};
use netsmith_pipeline::{Language, Libraries, outcome_in, render_problems};
use netsmith_solve::Catalogs;
use netsmith_testkit::TempDir;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures() -> PathBuf {
    root().join("crates/netsmith-realize/tests/fixtures")
}

/// The ports of a file of `examples/`, by their stem.
const PORTS: &[&str] = &[
    "led",
    "linear_regulator",
    "status_indicator",
    "buck_converter",
    "led_panel",
    "two_boards",
    "four_layer",
    "six_layer",
    "ten_layer",
    "outline_and_pours",
];

/// The ports of a project of `examples/`: the project, and its source's path in the example
/// (less `.nsm`); the port's source is `src/` and the last part of that path.
const PROJECTS: &[(&str, &str)] = &[
    ("enclosure_sensor", "enclosure_sensor"),
    ("two_buck", "two_buck"),
    ("schematic_bench", "schematic_bench"),
    ("rp2350_minimal", "src/main"),
    ("easyduino_esp32s3", "src/main"),
    ("orbit", "src/main"),
];

/// Copies the files of `from` into `to`, with its sub-folders when `deep`, less the locks.
fn copy(from: &Path, to: &Path, deep: bool) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if deep {
                copy(&path, &to.join(&name), true);
            }
        } else if !name.ends_with(".lock.toml") {
            fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

/// A port in `dir` with its example's old lock beside it: the source, and the lock committed
/// beside the port.
fn with_old_lock(dir: &TempDir, port: &str) -> (PathBuf, String) {
    let (source, committed, example) = match PROJECTS.iter().find(|p| p.0 == port) {
        Some(&(project, at)) => {
            let to = dir.path().join(project);
            copy(&fixtures().join("projects").join(project), &to, true);
            let file = at.rsplit('/').next().unwrap();
            (
                to.join(format!("src/{file}.nsm")),
                fixtures().join(format!("projects/{project}/src/{file}.lock.toml")),
                root().join(format!("examples/{project}/{at}.lock.toml")),
            )
        }
        None => {
            let to = dir.path().join("ports");
            copy(&fixtures().join("ports"), &to, false);
            (
                to.join(format!("{port}.nsm")),
                fixtures().join(format!("ports/{port}.lock.toml")),
                root().join(format!("examples/{port}.lock.toml")),
            )
        }
    };
    fs::copy(&example, reset::lock_path(&source)).unwrap();
    (source, fs::read_to_string(committed).unwrap())
}

fn refreshed(source: &Path, parts: &Parts, libraries: Option<&Libraries>) -> Refresh {
    let text = fs::read_to_string(source).unwrap();
    let name = source.display().to_string();
    let mut loader = Loader::std();
    loader.attach_path(&name, source);
    lock::refresh(
        &lock::Source {
            path: source,
            name: &name,
            text: &text,
            loader: &loader,
            catalogs: &Catalogs::jlcpcb(),
        },
        parts,
        Numbering::Keep,
        libraries,
        &Settings::default(),
    )
    .unwrap_or_else(|e| panic!("{}: {e}", source.display()))
}

fn converts(ports: &[&str]) {
    let mut wrong = Vec::new();
    for &port in ports {
        let dir = TempDir::new(&format!("reset-lock-{port}"));
        let (source, committed) = with_old_lock(&dir, port);
        let found = refreshed(&source, &Parts::All, None);
        assert!(!found.is_current(), "{port}: an old lock is not current");
        assert!(
            found.diff[0].ends_with("the lock of netsmith 0.12 and before -> the new lock"),
            "{port}: {:?}",
            found.diff
        );
        if found.text() != committed {
            wrong.push(format!("{port}:\n{}\n(the committed lock:\n{committed})", found.text()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `--update` converts each example's old lock to the port's: its picks (two_buck's three bulk
/// capacitors move, as the ports' test says) and its designators (a group of one takes its
/// index: `reg.input_cap` is `reg.input_cap[0]`).
#[test]
fn update_converts_the_old_locks_of_the_files_of_examples() {
    converts(PORTS);
}

#[test]
fn update_converts_the_old_locks_of_the_projects_of_examples() {
    let projects: Vec<&str> = PROJECTS.iter().map(|p| p.0).collect();
    converts(&projects);
}

/// A converted lock that read the footprints records them, and is then current; every other
/// reader of the reset road refuses the old lock, naming `project lock --update`.
#[test]
fn a_converted_lock_is_current_and_an_old_one_is_refused() {
    let dir = TempDir::new("reset-lock-led");
    let (source, committed) = with_old_lock(&dir, "led");
    let file = reset::lock_path(&source);

    let refused = reset::read_lock_beside(&source).expect_err("an old lock");
    assert_eq!(refused, lock::old_format(&file));
    assert!(refused.contains("`netsmith project lock --update`"), "{refused}");
    let text = fs::read_to_string(&source).unwrap();
    let name = source.display().to_string();
    let mut loader = Loader::std();
    loader.attach_path(&name, &source);
    let built = outcome_in(
        &Language::Reset(Box::default()),
        &name,
        &text,
        &loader,
        &Catalogs::jlcpcb(),
        None,
        &|_| {},
    )
    .map(drop)
    .expect_err("a build refuses an old lock");
    assert!(render_problems(&built).contains("project lock --update"));

    let libraries = Libraries::sample();
    let found = refreshed(&source, &Parts::All, Some(&libraries));
    found.write().unwrap();
    let written = fs::read_to_string(&file).unwrap();
    assert!(
        written.contains("\n[LedExample.footprints]\nled = { footprint = "),
        "{written}"
    );
    let mut bare = netsmith_resolve::read_lock(&written).unwrap();
    bare.boards.values_mut().for_each(|b| b.footprints.clear());
    assert_eq!(netsmith_resolve::write_lock(&bare), committed);
    let again = refreshed(&source, &Parts::All, Some(&libraries));
    assert!(again.is_current(), "{:?}", again.diff);
    assert!(reset::read_lock_beside(&source).unwrap().is_some());
}

/// A pick held on purpose stays on `--update` and is listed; `--part` names it for a new pick.
/// A pick that changed is a line of the diff.
#[test]
fn update_keeps_a_held_pick_and_check_says_what_changed() {
    let dir = TempDir::new("reset-lock-held");
    let (source, committed) = with_old_lock(&dir, "led");
    let file = reset::lock_path(&source);
    // The 1% 330 ohm resistor, held to another of its rows by a person.
    let held = committed.replace(
        "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF3300TCE\" }",
        "r1 = { held = \"the bench's\", manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF3300TCE\" }",
    );
    assert_ne!(held, committed);
    fs::write(&file, &held).unwrap();
    let found = refreshed(&source, &Parts::All, None);
    assert!(found.is_current(), "{:?}", found.diff);
    assert_eq!(found.held.len(), 1, "{:?}", found.held);
    assert_eq!(found.held[0].line(), "LedExample: `r1`: 0402WGF3300TCE (UNI-ROYAL): the bench's");
    let named = refreshed(&source, &Parts::Only(vec!["r1".into()]), None);
    assert_eq!(named.text(), committed, "the held line goes");
    assert!(named.held.is_empty());

    // A pick the build would not make is a line of the diff, and `--update` takes the new one.
    let moved = committed.replace("mpn = \"KT-0603R\"", "mpn = \"NOT-A-PART\"");
    fs::write(&file, &moved).unwrap();
    let found = refreshed(&source, &Parts::All, None);
    assert_eq!(
        found.diff,
        ["LedExample: pick `led`: NOT-A-PART (Hubei KENTO Elec) -> KT-0603R (Hubei KENTO Elec)"]
    );
    assert_eq!(found.text(), committed);
}

/// The pin file beside a source is folded into the lock's pins, on the lines of its requests,
/// and writing the lock removes it; an entry the board has no line for is left out, with a line.
#[test]
fn update_folds_the_pin_file_into_the_lock() {
    let dir = TempDir::new("reset-lock-pins");
    let (source, committed) = with_old_lock(&dir, "easyduino_esp32s3");
    let pins = lock::pin_file(&source);
    fs::write(
        &pins,
        "version = 1\n\n[EasyduinoEsp32s3.pins.\"mcu.uart0.tx\"]\npin = \"txd0\"\nfunction = \"UART\"\nsource = \"hand\"\n\n[EasyduinoEsp32s3.pins.nowhere]\npin = \"p0\"\nfunction = \"GPIO\"\nsource = \"auto\"\n",
    )
    .unwrap();
    let found = refreshed(&source, &Parts::All, None);
    assert_eq!(found.text(), committed);
    assert!(
        found.diff.contains(&format!("{}: folded into the lock's pins", pins.display())),
        "{:?}",
        found.diff
    );
    assert!(
        found.diff.contains(
            &"EasyduinoEsp32s3: pin `nowhere` = `p0`: the board has no line `nowhere`; left out"
                .to_string()
        ),
        "{:?}",
        found.diff
    );
    found.write().unwrap();
    assert!(!pins.exists(), "the pin file is cut");
}
