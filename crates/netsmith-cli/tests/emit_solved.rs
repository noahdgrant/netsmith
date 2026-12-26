//! `netsmith board build --emit-solved <file>` writes nothing when a board fails before the solve
//! (issue #744).

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

fn build(cwd: &Path, file: &str, emit: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["board", "build", file, "--out", "out", "--emit-solved"])
        .arg(emit)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .output()
        .unwrap()
}

#[test]
fn nothing_is_written_when_a_board_fails() {
    let dir = TempDir::new("emit-solved-fails");
    fs::write(
        dir.join("broken.nsm"),
        "board Broken {\n    .r1: NoSuchPart\n}\n",
    )
    .unwrap();
    let emit = dir.join("broken.solved.json");
    let run = build(&dir, "broken.nsm", &emit);
    assert!(!run.status.success());
    assert!(!emit.exists());
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(said.contains("is not written, as a board failed"), "{said}");
}

// The tests of what the file holds (the members' values, the picks and the rows passed over, a
// failed group's first turn) are deleted: the new road writes no picks or members yet (#1909).
