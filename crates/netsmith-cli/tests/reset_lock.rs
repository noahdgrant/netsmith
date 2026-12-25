//! One lock everywhere (switch plan B): on the reset road (`NETSMITH_RESET=1`, or `--reset`)
//! each command reads the new lock beside the source, refuses an old one with the command that
//! converts it, and `project lock --update` converts it; `--locked` refuses a stale lock.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../netsmith-realize/tests/fixtures/ports/led.nsm");
/// The lock committed beside the LED port: what converting the example's lock gives.
const PORT_LOCK: &str = include_str!("../../netsmith-realize/tests/fixtures/ports/led.lock.toml");
/// The example's lock, of the old format.
const OLD_LOCK: &str = include_str!("../../../examples/led.lock.toml");

/// A project of the LED port with the example's old lock beside it.
fn project(label: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(root.join("src/main.nsm"), LED).unwrap();
    fs::write(root.join("src/main.lock.toml"), OLD_LOCK).unwrap();
    root
}

/// netsmith on the reset road, with no KiCad and the std it embeds.
fn netsmith(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(args)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .env("NETSMITH_RESET", "1")
        .env_remove("NETSMITH_RESET_STD")
        .output()
        .unwrap()
}

fn text(run: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    )
}

fn lock(root: &Path) -> String {
    fs::read_to_string(root.join("src/main.lock.toml")).unwrap()
}

/// The lock with its footprints left out, which the port's committed lock does not record.
fn without_footprints(lock: &str) -> String {
    let kept: Vec<&str> = lock
        .split("\n\n")
        .filter(|table| !table.starts_with("[LedExample.footprints]"))
        .collect();
    let mut text = kept.join("\n\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

const REFUSED: &str =
    "is a lock of netsmith 0.12 and before; convert it with `netsmith project lock --update`";

#[test]
fn an_old_lock_is_refused_until_update_converts_it() {
    let root = project("reset-lock-convert");
    for args in [
        &["board", "build", "src/main.nsm"][..],
        &["board", "fab", "--reset", "src/main.nsm"],
        &["view", "schematic", "src/main.nsm", "--format", "svg"],
        &["board", "nets", "src/main.nsm"],
    ] {
        let run = netsmith(&root, args);
        assert!(!run.status.success(), "{args:?}: {}", text(&run));
        assert!(text(&run).contains(REFUSED), "{args:?}: {}", text(&run));
        assert_eq!(lock(&root), OLD_LOCK, "{args:?} writes nothing");
    }
    let check = netsmith(&root, &["project", "lock", "--check"]);
    assert_eq!(check.status.code(), Some(1), "{}", text(&check));
    assert!(text(&check).contains("the lock of netsmith 0.12 and before -> the new lock"));

    let update = netsmith(&root, &["project", "lock", "--update"]);
    assert!(update.status.success(), "{}", text(&update));
    assert!(text(&update).contains("updated "), "{}", text(&update));
    let converted = lock(&root);
    assert_eq!(without_footprints(&converted), PORT_LOCK, "{converted}");
    assert!(converted.contains("\n[LedExample.footprints]\n"), "{converted}");

    let check = netsmith(&root, &["project", "lock", "--check"]);
    assert!(check.status.success(), "{}", text(&check));
    let locked = netsmith(&root, &["board", "build", "--reset", "--locked", "src/main.nsm"]);
    assert!(locked.status.success(), "{}", text(&locked));
}

#[test]
fn each_command_reads_the_new_lock_and_locked_refuses_a_stale_one() {
    let root = project("reset-lock-read");
    fs::write(root.join("src/main.lock.toml"), PORT_LOCK).unwrap();
    for args in [
        &["view", "schematic", "src/main.nsm", "--format", "svg"][..],
        &["board", "nets", "src/main.nsm"],
        &["project", "lint"],
        &["board", "build", "--reset", "--locked", "src/main.nsm"],
    ] {
        let run = netsmith(&root, args);
        assert!(run.status.success(), "{args:?}: {}", text(&run));
        assert_eq!(lock(&root), PORT_LOCK, "{args:?} keeps the lock");
    }

    // A pick the build no longer makes: `--locked` refuses the lock, and `--check` fails.
    let stale = PORT_LOCK.replace("mpn = \"KT-0603R\"", "mpn = \"NOT-A-PART\"");
    fs::write(root.join("src/main.lock.toml"), &stale).unwrap();
    let build = netsmith(&root, &["board", "build", "--reset", "--locked", "src/main.nsm"]);
    assert!(!build.status.success(), "{}", text(&build));
    let fab = netsmith(&root, &["board", "fab", "--reset", "--locked", "src/main.nsm"]);
    assert!(!fab.status.success(), "{}", text(&fab));
    assert!(
        text(&fab).contains("the lock's NOT-A-PART for `.led` no longer fits"),
        "{}",
        text(&fab)
    );
    let check = netsmith(&root, &["project", "lock", "--check"]);
    assert_eq!(check.status.code(), Some(1), "{}", text(&check));
    assert!(
        text(&check).contains("LedExample: pick `led`: NOT-A-PART (Hubei KENTO Elec) -> KT-0603R"),
        "{}",
        text(&check)
    );
    assert_eq!(lock(&root), stale);
    let update = netsmith(&root, &["project", "lock", "--update"]);
    assert!(update.status.success(), "{}", text(&update));
    assert_eq!(without_footprints(&lock(&root)), PORT_LOCK, "{}", lock(&root));

    // `fab` writes the lock when there is none, as `build` does.
    fs::remove_file(root.join("src/main.lock.toml")).unwrap();
    let missing = netsmith(&root, &["board", "fab", "--reset", "--locked", "src/main.nsm"]);
    assert!(!missing.status.success(), "{}", text(&missing));
    let fab = netsmith(&root, &["board", "fab", "--reset", "src/main.nsm"]);
    assert!(fab.status.success(), "{}", text(&fab));
    assert_eq!(without_footprints(&lock(&root)), PORT_LOCK, "{}", lock(&root));
}
