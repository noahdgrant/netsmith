//! One lock everywhere (switch plan B): `project lock --update` converts each
//! example's old lock beside its port to the lock committed beside the port, picks and
//! designators included, folds a pin file into it, and refreshes the new lock; every other
//! reader refuses an old lock with the command that converts it.

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_pipeline::pick_lock::{Numbering, Parts, Refresh};
use netsmith_pipeline::stages::Settings;
use netsmith_pipeline::pick_lock::refresh;
use netsmith_pipeline::{BuildPolicy, Libraries, Loader, outcome_in, render_problems};
use netsmith_testkit::TempDir;

use crate::common::each_port;
use crate::ports::bare_lock;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The old road's lock of the example `stem`, from before the switch (frozen in
/// `tests/fixtures/old-locks/` until PR 2 deletes the old lock format and its conversion).
fn old_lock(stem: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/old-locks/{stem}.lock.toml"))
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

/// The ports of a project of `examples/`: the project, and its source's name in `src/` (less
/// `.nsm`).
const PROJECTS: &[(&str, &str)] = &[
    ("enclosure_sensor", "enclosure_sensor"),
    ("two_buck", "two_buck"),
    ("schematic_bench", "schematic_bench"),
    ("rp2350_minimal", "main"),
    ("easyduino_esp32s3", "main"),
    ("orbit", "main"),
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
/// beside the example, less its footprints and its held notes ([`bare_lock`]), which a
/// conversion with no KiCad library does not give.
fn with_old_lock(dir: &TempDir, port: &str) -> (PathBuf, String) {
    let examples = root().join("examples");
    let (source, committed) = match PROJECTS.iter().find(|p| p.0 == port) {
        Some(&(project, file)) => {
            let to = dir.path().join(project);
            copy(&examples.join(project), &to, true);
            (
                to.join(format!("src/{file}.nsm")),
                examples.join(format!("{project}/src/{file}.lock.toml")),
            )
        }
        None => {
            let to = dir.path().join("examples");
            copy(&examples, &to, false);
            (to.join(format!("{port}.nsm")), examples.join(format!("{port}.lock.toml")))
        }
    };
    fs::copy(old_lock(port), netsmith_pipeline::pick_lock::lock_path(&source)).unwrap();
    (source, bare_lock(&fs::read_to_string(committed).unwrap()))
}

fn refreshed(source: &Path, parts: &Parts, libraries: Option<&Libraries>) -> Refresh {
    let text = fs::read_to_string(source).unwrap();
    let name = source.display().to_string();
    let mut loader = Loader::new();
    loader.attach_path(&name, source);
    refresh::refresh(
        &refresh::Source {
            path: source,
            name: &name,
            text: &text,
            loader: &loader,
            policy: &BuildPolicy::new(),
        },
        parts,
        Numbering::Keep,
        libraries,
        &Settings::default(),
    )
    .unwrap_or_else(|e| panic!("{}: {e}", source.display()))
}

each_port!(
    /// `--update` converts each example's old lock to the port's: its picks (two_buck's three
    /// bulk capacitors move, as the ports' test says) and its designators (a group of one takes
    /// its index: `reg.input_cap` is `reg.input_cap[0]`), of a file of `examples/` and of a
    /// project.
    mod update_converts_the_old_lock_of_each_example = converts
);

/// The ports the tests of [`each_port`] name are [`PORTS`] and [`PROJECTS`].
fn ports_tested(stems: &[&str]) {
    let mut ours: Vec<&str> = PORTS.iter().copied().chain(PROJECTS.iter().map(|p| p.0)).collect();
    let mut tested = stems.to_vec();
    ours.sort_unstable();
    tested.sort_unstable();
    assert_eq!(tested, ours);
}

fn converts(port: &str) {
    let dir = TempDir::new(&format!("lock-{port}"));
    let (source, committed) = with_old_lock(&dir, port);
    let found = refreshed(&source, &Parts::All, None);
    assert!(!found.is_current(), "{port}: an old lock is not current");
    assert!(
        found.diff[0].ends_with("the lock of netsmith 0.12 and before -> the new lock"),
        "{port}: {:?}",
        found.diff
    );
    assert!(
        found.text() == committed,
        "{port}:\n{}\n(the committed lock:\n{committed})",
        found.text()
    );
}

#[test]
fn a_converted_lock_is_current_and_an_old_one_is_refused() {
    let dir = TempDir::new("lock-led");
    let (source, committed) = with_old_lock(&dir, "led");
    let file = netsmith_pipeline::pick_lock::lock_path(&source);

    let refused = netsmith_pipeline::pick_lock::read_lock_beside(&source).expect_err("an old lock");
    assert_eq!(refused, refresh::old_format(&file));
    assert!(refused.contains("`netsmith project lock --update`"), "{refused}");
    let text = fs::read_to_string(&source).unwrap();
    let name = source.display().to_string();
    let mut loader = Loader::new();
    loader.attach_path(&name, &source);
    let built = outcome_in(
        &Default::default(),
        &name,
        &text,
        &loader,
        &BuildPolicy::new(),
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
    assert!(netsmith_pipeline::pick_lock::read_lock_beside(&source).unwrap().is_some());
}

/// A pick held on purpose stays on `--update` and is listed; `--part` names it for a new pick.
/// A pick that changed is a line of the diff.
#[test]
fn update_keeps_a_held_pick_and_check_says_what_changed() {
    let dir = TempDir::new("lock-held");
    let (source, committed) = with_old_lock(&dir, "led");
    let file = netsmith_pipeline::pick_lock::lock_path(&source);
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
    let dir = TempDir::new("lock-pins");
    let (source, committed) = with_old_lock(&dir, "easyduino_esp32s3");
    let pins = refresh::pin_file(&source);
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
