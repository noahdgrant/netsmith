//! `project order` and the pick lock (ADR 0100, ADR 0035): an order holds the boards of each source
//! file it makes boards from to that file's lock, as `fab` on the file alone does, and `--locked`
//! refuses a change before anything is made. These run the program, with the sample KiCad
//! libraries and no KiCad.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../../examples/led.nsm");

/// The pick the solver makes for `r1` and one that fits as well that it does not make, as the
/// lines of the new lock's `picks` table (13 4.6: a pick by its part number and maker).
const SOLVER_ROW: &str = "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF3300TCE\" }";
const OTHER_ROW: &str = "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0603WAF3900T5E\" }";
const SOLVER_LCSC: &str = "C25104";
const OTHER_LCSC: &str = "C23151";
/// A row that cannot hold the LED's current: 2.2 kohm in 0402 overheats.
const FAILING_ROW: &str = "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF2201TCE\" }";

const ORDER: &str = "[order.kit.boards]\nLedExample = 4\nLedTwo = 6\n";

/// Two source files, each a board of its own (the second is the first with another name),
/// and an order of both.
fn project(label: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        format!(
            "[project]\nname = \"kit\"\ntop_level = [\"src/led.nsm\", \"src/led2.nsm\"]\n\n{ORDER}"
        ),
    )
    .unwrap();
    fs::write(root.join("src/led.nsm"), LED).unwrap();
    fs::write(
        root.join("src/led2.nsm"),
        netsmith_testkit::replaced(LED, "LedExample", "LedTwo"),
    )
    .unwrap();
    root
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

fn order(root: &Path, extra: &[&str]) -> std::process::Output {
    let mut args = vec!["project", "order", "kit", "--allow-drc-violations"];
    args.extend_from_slice(extra);
    netsmith(root, &args)
}

fn stderr(run: &std::process::Output) -> String {
    String::from_utf8_lossy(&run.stderr).to_string()
}

fn lock(root: &Path, stem: &str) -> std::path::PathBuf {
    root.join(format!("src/{stem}.lock.toml"))
}

fn bom_of(root: &Path, board: &str) -> String {
    fs::read_to_string(root.join(format!("fab/orders/kit/{board}/bom.csv"))).unwrap()
}

/// Writes the locks of both files (what `build` writes) and holds `r1` of `stem` to `row`.
fn locked_to(root: &Path, stem: &str, row: &str) {
    for file in ["src/led.nsm", "src/led2.nsm"] {
        let run = netsmith(root, &["board", "build", file]);
        assert!(run.status.success(), "{}", stderr(&run));
    }
    let text = fs::read_to_string(lock(root, stem)).unwrap();
    assert!(text.contains(SOLVER_ROW), "{text}");
    fs::write(lock(root, stem), text.replace(SOLVER_ROW, row)).unwrap();
}

#[test]
fn an_order_over_two_files_gets_the_rows_each_lock_holds() {
    let root = project("order-lock-rows");
    // Without a lock the solver picks the 0402 row for both boards.
    locked_to(&root, "led", OTHER_ROW);
    locked_to(&root, "led2", OTHER_ROW);
    let run = order(&root, &[]);
    assert!(run.status.success(), "{}", stderr(&run));
    for board in ["LedExample", "LedTwo"] {
        let bom = bom_of(&root, board);
        assert!(
            bom.contains(OTHER_LCSC) && !bom.contains(SOLVER_LCSC),
            "{board}: {bom}"
        );
    }
    // The order says nothing about the locks it kept, and writes no lock.
    assert!(!stderr(&run).contains("note:"), "{}", stderr(&run));
    // `fab` of each file alone gets the rows the order did.
    for file in ["src/led.nsm", "src/led2.nsm"] {
        let alone = netsmith(
            &root,
            &["board", "fab", file, "--allow-drc-violations", "--out", "alone"],
        );
        assert!(alone.status.success(), "{}", stderr(&alone));
    }
    for board in ["LedExample", "LedTwo"] {
        assert_eq!(
            fs::read_to_string(root.join(format!("alone/{board}/bom.csv"))).unwrap(),
            bom_of(&root, board),
            "{board}"
        );
    }
}

#[test]
fn a_board_whose_file_has_no_lock_is_picked_and_locked_as_fab_does() {
    let root = project("order-lock-mixed");
    locked_to(&root, "led", OTHER_ROW);
    fs::remove_file(lock(&root, "led2")).unwrap();
    let run = order(&root, &[]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(bom_of(&root, "LedExample").contains(OTHER_LCSC));
    // The file with no lock is picked freely, and the lock `fab` of that file writes is written.
    let bom = bom_of(&root, "LedTwo");
    assert!(
        bom.contains(SOLVER_LCSC) && !bom.contains(OTHER_LCSC),
        "{bom}"
    );
    let written = fs::read_to_string(lock(&root, "led2")).expect("an absent lock is written");
    let other = project("order-lock-mixed-fab");
    let fab = netsmith(&other, &["board", "fab", "src/led2.nsm", "--allow-drc-violations"]);
    assert!(fab.status.success(), "{}", stderr(&fab));
    assert_eq!(
        written,
        fs::read_to_string(lock(&other, "led2")).unwrap(),
        "the lock of an order is the lock of a fab"
    );
    // And the lock that was there is as it was left.
    assert!(
        fs::read_to_string(lock(&root, "led"))
            .unwrap()
            .contains(OTHER_ROW)
    );
}

#[test]
fn locked_refuses_a_lock_that_does_not_exist_before_anything_is_written() {
    let root = project("order-lock-absent");
    let run = order(&root, &["--locked"]);
    assert!(!run.status.success());
    let said = stderr(&run);
    assert!(
        // The new road's words (13 4.6.3).
        said.contains("led.lock.toml is not there, and --locked needs it")
            && said.contains("led2.lock.toml is not there, and --locked needs it"),
        "{said}"
    );
    assert!(!lock(&root, "led").exists() && !lock(&root, "led2").exists());
    assert!(!root.join("fab").exists(), "nothing is made");
}

#[test]
fn locked_refuses_a_stale_lock_and_leaves_every_file_alone() {
    let root = project("order-lock-stale");
    for file in ["src/led.nsm", "src/led2.nsm"] {
        assert!(netsmith(&root, &["board", "build", file]).status.success());
    }
    // The first file's lock is current; the second's has lost the entry of `r1`, as when a
    // part was added to the board after the lock was written.
    let current = fs::read_to_string(lock(&root, "led")).unwrap();
    let text = fs::read_to_string(lock(&root, "led2")).unwrap();
    // The new lock has a line for each part in each table (13 4.6): drop those of `r1`.
    let stale: String = text
        .lines()
        .filter(|l| !l.starts_with("r1 = "))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(stale, text);
    fs::write(lock(&root, "led2"), &stale).unwrap();

    let run = order(&root, &["--locked"]);
    assert!(!run.status.success());
    let said = stderr(&run);
    assert!(
        // The new road's words (13 4.6.3).
        said.contains("the build would change ")
            && said.contains("led2.lock.toml")
            && said.contains("`r1` is not in the lock")
            && said.contains("and --locked keeps it")
            && !said.contains("led.lock.toml"),
        "{said}"
    );
    assert!(!root.join("fab").exists(), "nothing is made");
    assert_eq!(fs::read_to_string(lock(&root, "led")).unwrap(), current);
    assert_eq!(fs::read_to_string(lock(&root, "led2")).unwrap(), stale);

    // Without `--locked` the same order is made, says so, and does not rewrite the lock.
    let run = order(&root, &[]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(
        stderr(&run).contains("note: the choices made differ from")
            && stderr(&run).contains("`r1` is not in the lock"),
        "{}",
        stderr(&run)
    );
    assert_eq!(fs::read_to_string(lock(&root, "led2")).unwrap(), stale);
}

#[test]
fn locked_accepts_current_locks_and_two_runs_make_the_same_bytes() {
    let root = project("order-lock-current");
    let first = order(&root, &[]);
    assert!(first.status.success(), "{}", stderr(&first));
    let locks = (
        fs::read_to_string(lock(&root, "led")).unwrap(),
        fs::read_to_string(lock(&root, "led2")).unwrap(),
    );
    let bom = (bom_of(&root, "LedExample"), bom_of(&root, "LedTwo"));
    let summary = fs::read_to_string(root.join("fab/orders/kit/order-bom.csv")).unwrap();
    let again = order(&root, &["--locked"]);
    assert!(again.status.success(), "{}", stderr(&again));
    assert_eq!(
        locks,
        (
            fs::read_to_string(lock(&root, "led")).unwrap(),
            fs::read_to_string(lock(&root, "led2")).unwrap()
        )
    );
    assert_eq!(bom, (bom_of(&root, "LedExample"), bom_of(&root, "LedTwo")));
    assert_eq!(
        summary,
        fs::read_to_string(root.join("fab/orders/kit/order-bom.csv")).unwrap()
    );
}

#[test]
fn a_locked_row_that_fails_stops_the_order_with_the_solvers_message() {
    let root = project("order-lock-fails");
    locked_to(&root, "led2", FAILING_ROW);
    // A locked choice that no longer works stops an order made `--locked` (13 4.6.3); without
    // the flag it is a note and another pick, as for `build`.
    let run = order(&root, &["--locked"]);
    assert!(!run.status.success());
    let said = stderr(&run);
    // The new road does not name the relation the row breaks or its numbers (`max_power`),
    // which the old road did: taken for the owner's review, #1908.
    assert!(
        said.contains("led2.lock.toml, and --locked keeps it")
            && said.contains("`r1` is in the lock as `0402WGF2201TCE`; the build picks `"),
        "{said}"
    );
}

#[test]
fn a_file_with_no_board_in_the_order_is_not_read() {
    let root = project("order-lock-unused");
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"kit\"\ntop_level = [\"src/led.nsm\", \"src/led2.nsm\"]\n\n[order.kit.boards]\nLedExample = 4\n",
    )
    .unwrap();
    // The lock of the file the order does not use is not a lock at all.
    fs::write(lock(&root, "led2"), "this is not a lock\n").unwrap();
    let run = order(&root, &["--locked"]);
    // `--locked` still wants the lock of the file it does read.
    assert!(!run.status.success());
    assert!(
        stderr(&run).contains("led.lock.toml is not there, and --locked needs it")
            && !stderr(&run).contains("led2"),
        "{}",
        stderr(&run)
    );
    let run = order(&root, &[]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(lock(&root, "led").exists());
    assert!(root.join("fab/orders/kit/LedExample/bom.csv").is_file());
    assert!(!root.join("fab/orders/kit/LedTwo").exists());
}
