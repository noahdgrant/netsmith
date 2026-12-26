//! The pick lock (ADR 0100): `build` and `fab` write `<stem>.lock.toml` beside the source when it
//! does not exist, the solver then holds each locked part to its row, and a lock that no longer
//! matches is told, or with `--locked` refused before anything is written.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../../examples/led.nsm");

/// A second LED with its own resistor: a part the first lock does not have.
const SECOND_LED: &str = "
    .led2: Led {
        .current &= 5mA..15mA
    }
    .r2: Resistor {}
    .led2.current == (.supply.voltage - .led2.forward_voltage) / .r2.resistance
    .supply.pos ~> .r2 ~> .led2 ~> .supply.neg
";

/// The pick the solver makes for `r1` (the first row that fits) and one it does not make that fits
/// as well: a 0603 resistor of 390 ohm and the power rating of its package. The new lock records a
/// pick by its part number and maker (13 4.6), as the line of the lock's `picks` table.
const SOLVER_ROW: &str = "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF3300TCE\" }";
const OTHER_ROW: &str = "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0603WAF3900T5E\" }";
/// A row that cannot hold the LED's current: 2.2 kohm in 0402 overheats.
const FAILING_ROW: &str = "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF2201TCE\" }";

fn project(label: &str, source: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(root.join("src/main.nsm"), source).unwrap();
    root
}

fn with_second_led() -> String {
    let at = LED.rfind('}').unwrap();
    format!("{}{SECOND_LED}}}\n", &LED[..at])
}

fn netsmith(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(args)
        .current_dir(cwd)
        .env("KICAD_CLI", "/nonexistent/kicad-cli")
        .env("NETSMITH_KICAD_SYMBOLS", netsmith_testkit::sample_symbols())
        .env(
            "NETSMITH_KICAD_FOOTPRINTS",
            netsmith_testkit::sample_footprints(),
        )
        .output()
        .unwrap()
}

fn stderr(run: &std::process::Output) -> String {
    String::from_utf8_lossy(&run.stderr).to_string()
}

fn stdout(run: &std::process::Output) -> String {
    String::from_utf8_lossy(&run.stdout).to_string()
}

fn lock_file(root: &Path) -> std::path::PathBuf {
    root.join("src/main.lock.toml")
}

fn schematic(root: &Path) -> String {
    fs::read_to_string(root.join("out/LedExample/LedExample.kicad_sch")).unwrap()
}

#[test]
fn build_writes_the_lock_beside_the_source_and_two_runs_write_the_same_bytes() {
    let root = project("pick-lock-write", LED);
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let first =
        fs::read_to_string(lock_file(&root)).expect("the lock is written beside the source");
    // The new lock's tables (13 4.6): a pick by its part number and maker, the designators, the
    // footprints and the providers; the order codes are the catalog row's, not the lock's.
    for want in [
        "[LedExample.picks]",
        SOLVER_ROW,
        "\nled = { manufacturer = ",
        "[LedExample.designators]",
        "[LedExample.providers]",
    ] {
        assert!(first.contains(want), "{want}: {first}");
    }
    assert!(
        stdout(&run).contains("wrote ") && stdout(&run).contains("src/main.lock.toml\n"),
        "{}",
        stdout(&run)
    );
    // Pick again from nothing: the same bytes.
    fs::remove_file(lock_file(&root)).unwrap();
    let again = netsmith(&root, &["board", "build"]);
    assert!(again.status.success(), "{}", stderr(&again));
    assert_eq!(fs::read_to_string(lock_file(&root)).unwrap(), first);
}

#[test]
fn a_second_build_reads_the_lock_leaves_it_alone_and_makes_the_same_schematic() {
    let root = project("pick-lock-again", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    let lock = fs::read_to_string(lock_file(&root)).unwrap();
    let schematic_before = schematic(&root);
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    // The new road notes every build's checks that are not evaluated (the example states no
    // environment); no note is about the lock.
    assert!(!stderr(&run).contains("lock"), "{}", stderr(&run));
    assert!(!stdout(&run).contains("lock.toml"), "{}", stdout(&run));
    assert_eq!(fs::read_to_string(lock_file(&root)).unwrap(), lock);
    assert_eq!(schematic(&root), schematic_before);
    // And `--locked` accepts a lock that matches.
    let locked = netsmith(&root, &["board", "build", "--locked"]);
    assert!(locked.status.success(), "{}", stderr(&locked));
}

#[test]
fn a_locked_row_that_still_passes_is_the_pick_though_the_solver_would_pick_another() {
    let root = project("pick-lock-passes", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    let without = stdout(&netsmith(&root, &["board", "build"]));
    assert!(
        without.contains("R_0402") && !without.contains("R_0603"),
        "{without}"
    );

    let lock = fs::read_to_string(lock_file(&root)).unwrap();
    let held = lock.replace(SOLVER_ROW, OTHER_ROW);
    assert_ne!(held, lock);
    fs::write(lock_file(&root), &held).unwrap();
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(stdout(&run).contains("R_0603"), "{}", stdout(&run));
    // The lock is as the person left it, and no note is about it (the new road notes every
    // build's checks that are not evaluated).
    assert_eq!(fs::read_to_string(lock_file(&root)).unwrap(), held);
    assert!(!stderr(&run).contains("lock"), "{}", stderr(&run));
}

#[test]
fn a_locked_row_that_fails_is_reported_with_its_numbers_and_no_other_row_is_tried() {
    let root = project("pick-lock-fails", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    let lock = fs::read_to_string(lock_file(&root)).unwrap();
    fs::write(lock_file(&root), lock.replace(SOLVER_ROW, FAILING_ROW)).unwrap();
    fs::remove_dir_all(root.join("out")).unwrap();
    // The new road (13 4.6.3): a locked choice that no longer works is a note and another pick,
    // and an error with `--locked`, which is where the old road's error is now.
    let plain = netsmith(&root, &["board", "build"]);
    assert!(plain.status.success(), "{}", stderr(&plain));
    assert!(
        stderr(&plain).contains("the lock's 0402WGF2201TCE for `.r1` no longer fits; picked 0402WGF3300TCE"),
        "{}",
        stderr(&plain)
    );
    fs::remove_dir_all(root.join("out")).unwrap();
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(!run.status.success());
    let said = stderr(&run);
    // The locked row, named. The new road does not name the relation it breaks or its
    // numbers (`max_power`), which the old road did: taken for the owner's review, #1908.
    assert!(
        said.contains("the lock's 0402WGF2201TCE for `.r1` no longer fits"),
        "{said}"
    );
    assert!(
        !root.join("out").exists(),
        "nothing is written when the picks fail"
    );
}

// The new lock records a pick by its part number and maker, and no row name, order code or
// catalog (13 4.6): a part number the catalog no longer has is the one change of a pick to name.
#[test]
fn a_row_the_catalog_no_longer_has_or_whose_number_changed_is_named() {
    let root = project("pick-lock-gone", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    let lock = fs::read_to_string(lock_file(&root)).unwrap();

    // The part is its manufacturer part number (ADR 0143): another one is another part.
    fs::write(
        lock_file(&root),
        lock.replace("\"0402WGF3300TCE\"", "\"ZZ-OTHER\""),
    )
    .unwrap();
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(!run.status.success());
    assert!(
        stderr(&run).contains("the lock's ZZ-OTHER for `.r1` no longer fits; picked 0402WGF3300TCE"),
        "{}",
        stderr(&run)
    );
    let check = netsmith(&root, &["project", "lock", "--check"]);
    assert_eq!(check.status.code(), Some(1), "{}", stderr(&check));
}

#[test]
fn a_new_part_is_told_and_with_locked_it_is_an_error_before_anything_is_written() {
    let root = project("pick-lock-new", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    let lock = fs::read_to_string(lock_file(&root)).unwrap();
    fs::write(root.join("src/main.nsm"), with_second_led()).unwrap();

    // Without the flag the build goes on and says what is not in the lock; the lock stays.
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let said = stderr(&run);
    assert!(
        said.contains("note: the choices made differ from")
            && said.contains("`r2` is not in the lock")
            && said.contains("`led2` is not in the lock"),
        "{said}"
    );
    assert_eq!(fs::read_to_string(lock_file(&root)).unwrap(), lock);

    // With it nothing is written.
    fs::remove_dir_all(root.join("out")).unwrap();
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(!run.status.success());
    assert!(
        stderr(&run).contains("error: the build would change ")
            && stderr(&run).contains("and --locked keeps it")
            && stderr(&run).contains("`r2` is not in the lock"),
        "{}",
        stderr(&run)
    );
    assert!(!root.join("out").exists());
    assert_eq!(fs::read_to_string(lock_file(&root)).unwrap(), lock);
}

#[test]
fn a_part_that_is_gone_is_told() {
    let root = project("pick-lock-removed", &with_second_led());
    assert!(netsmith(&root, &["board", "build"]).status.success());
    fs::write(root.join("src/main.nsm"), LED).unwrap();
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(
        stderr(&run).contains("`r2` is in the lock as `")
            && stderr(&run).contains("is no longer a part of the board"),
        "{}",
        stderr(&run)
    );
}

#[test]
fn locked_with_no_lock_file_is_an_error_and_writes_nothing() {
    let root = project("pick-lock-none", LED);
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(!run.status.success());
    assert!(
        // The new road's words (13 4.6.3).
        stderr(&run).contains("main.lock.toml is not there, and --locked needs it"),
        "{}",
        stderr(&run)
    );
    assert!(!lock_file(&root).exists());
    assert!(!root.join("out").exists());
}

#[test]
fn a_file_that_is_not_a_lock_is_refused_naming_it() {
    let root = project("pick-lock-wrong", LED);
    fs::write(lock_file(&root), "version = 7\n").unwrap();
    let run = netsmith(&root, &["board", "build"]);
    assert_eq!(run.status.code(), Some(2));
    assert!(
        // The new lock has no version line: a file with one is a lock of the old road.
        stderr(&run).contains("main.lock.toml is a lock of netsmith 0.12 and before"),
        "{}",
        stderr(&run)
    );
    assert!(!root.join("out").exists());
}

#[test]
fn fab_writes_and_reads_the_lock_too() {
    let root = project("pick-lock-fab", LED);
    let run = netsmith(&root, &["board", "fab", "--allow-drc-violations"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let lock = fs::read_to_string(lock_file(&root)).expect("fab writes the lock too");
    assert!(lock.contains(SOLVER_ROW), "{lock}");
    // The lock of a build is the lock of a fab: the same picks, the same bytes.
    let other = project("pick-lock-fab-build", LED);
    assert!(netsmith(&other, &["board", "build"]).status.success());
    assert_eq!(fs::read_to_string(lock_file(&other)).unwrap(), lock);

    // `--locked` holds, and a lock tampered with is read.
    let run = netsmith(&root, &["board", "fab", "--allow-drc-violations", "--locked"]);
    assert!(run.status.success(), "{}", stderr(&run));
    fs::write(
        lock_file(&root),
        lock.replace("\"0402WGF3300TCE\"", "\"ZZ-OTHER\""),
    )
    .unwrap();
    let run = netsmith(&root, &["board", "fab", "--allow-drc-violations", "--locked"]);
    assert!(!run.status.success());
    assert!(
        stderr(&run).contains("the lock's ZZ-OTHER for `.r1` no longer fits"),
        "{}",
        stderr(&run)
    );
}

/// The LED example made with 2 oz copper (ADR 0113).
fn at_two_oz() -> String {
    let heavy = LED.replacen(
        ".stackup.thickness &= 1.6mm",
        ".stackup.thickness &= 1.6mm; .stackup.copper_weight &= 2",
        1,
    );
    assert_ne!(heavy, LED, "the example states its thickness");
    heavy
}

#[test]
fn the_lock_holds_a_process_to_its_provider_and_lock_update_picks_again() {
    let root = project("pick-lock-provider", LED);
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let lock = fs::read_to_string(lock_file(&root)).unwrap();
    assert!(
        // The new lock's table of providers (13 4.6).
        lock.contains("[LedExample.providers]\nprocess = \"std::mfg::jlcpcb::JlcTwoLayer1oz\"\n"),
        "{lock}"
    );

    // The board now asks for 2 oz: the lock holds the use to 1 oz. On the new road (13 4.6.3) a
    // locked choice that no longer works is a note and another pick, and with `--locked` an error.
    fs::write(root.join("src/main.nsm"), at_two_oz()).unwrap();
    let moved = "the lock's JlcTwoLayer1oz for `.process` no longer works; picked JlcTwoLayer2oz";
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(stderr(&run).contains(moved), "{}", stderr(&run));
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(!run.status.success());
    assert!(stderr(&run).contains(moved), "{}", stderr(&run));

    // A refresh picks again and says so; the build then takes 2 oz.
    let run = netsmith(&root, &["project", "lock", "--update"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(
        stdout(&run).contains(
            "LedExample: provider `process`: std::mfg::jlcpcb::JlcTwoLayer1oz -> std::mfg::jlcpcb::JlcTwoLayer2oz"
        ),
        "{}",
        stdout(&run)
    );
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(run.status.success(), "{}", stderr(&run));

    // A provider that is gone from scope is not a quiet pick of another: the build says so, and
    // with `--locked` it is an error (13 4.6.3).
    let lock = fs::read_to_string(lock_file(&root)).unwrap();
    fs::write(
        lock_file(&root),
        lock.replace("JlcTwoLayer2oz", "JlcTwoLayer9oz"),
    )
    .unwrap();
    let gone = "the lock's JlcTwoLayer9oz for `.process` no longer works";
    let run = netsmith(&root, &["board", "build"]);
    assert!(stderr(&run).contains(gone), "{}", stderr(&run));
    let run = netsmith(&root, &["board", "build", "--locked"]);
    assert!(!run.status.success());
    assert!(stderr(&run).contains(gone), "{}", stderr(&run));
}
