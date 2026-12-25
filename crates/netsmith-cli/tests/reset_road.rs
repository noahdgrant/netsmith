//! `board build --reset` as the real thing (switch plan, item A): the binary builds a project of
//! the reset language with the std it embeds, records each part's footprint in the new lock and
//! says when one changed (ADR 0145), and says when a file is in the old language.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../netsmith-realize/tests/fixtures/ports/led.nsm");
/// Its `panel` is of the old language only.
const OLD_PANEL: &str = include_str!("../../../examples/led_panel.nsm");

/// The board's resistor is drawn with the project's own footprint.
const KICAD_TOML: &str = "\
[[library]]
name = \"own\"
footprints = \"libs/own.pretty\"

[[member]]
path = \"r1\"
footprint = \"own:R_0402\"
";

const FOOTPRINT: &str = r#"(footprint "R_0402" (version 20241229) (generator "pcbnew") (layer "F.Cu")
  (property "Reference" "REF**" (at 0 -1.2 0) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
  (property "Value" "R_0402" (at 0 1.2 0) (layer "F.Fab") (effects (font (size 1 1) (thickness 0.15))))
  (attr smd)
  (fp_rect (start -0.93 -0.47) (end 0.93 0.47) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
  (pad "1" smd roundrect (at -0.51 0) (size 0.54 0.64) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25))
  (pad "2" smd roundrect (at 0.51 0) (size 0.54 0.64) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25))
)
"#;

/// A project of the LED port, with a physical file beside it that the reset road does not
/// read as a module.
fn project(label: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("libs/own.pretty")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(root.join("kicad.toml"), KICAD_TOML).unwrap();
    fs::write(root.join("src/main.nsm"), LED).unwrap();
    write_footprint(&root, FOOTPRINT);
    root
}

fn write_footprint(root: &Path, text: &str) {
    fs::write(root.join("libs/own.pretty/R_0402.kicad_mod"), text).unwrap();
}

/// netsmith with no KiCad and no std but the one it embeds.
fn netsmith(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(args)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .env_remove("NETSMITH_RESET_STD")
        .env_remove("NETSMITH_RESET")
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

fn r1_line(root: &Path) -> String {
    let lock = fs::read_to_string(root.join("src/main.lock.toml")).unwrap();
    lock.lines()
        .find(|l| l.starts_with("r1 = { footprint = "))
        .unwrap_or_else(|| panic!("no footprint of r1 in\n{lock}"))
        .to_string()
}

#[test]
fn a_project_builds_with_the_embedded_std_and_its_lock_keeps_the_footprints() {
    let root = project("reset-road-build");
    let build = ["board", "build", "--reset", "src/main.nsm"];
    let first = netsmith(&root, &build);
    assert!(first.status.success(), "{}", text(&first));
    let lock = fs::read_to_string(root.join("src/main.lock.toml")).unwrap();
    assert!(lock.contains("\n[LedExample.footprints]\n"), "{lock}");
    let before = r1_line(&root);
    assert!(before.contains("footprint = \"own:R_0402\", hash = \""), "{before}");
    let again = netsmith(&root, &["board", "build", "--reset", "--locked", "src/main.nsm"]);
    assert!(again.status.success(), "{}", text(&again));

    // A pad resized: `build` tells it and leaves the lock, and `--locked` refuses it.
    write_footprint(
        &root,
        &FOOTPRINT.replacen("(size 0.54 0.64)", "(size 0.60 0.70)", 1),
    );
    let told = netsmith(&root, &build);
    assert!(told.status.success(), "{}", text(&told));
    assert!(
        text(&told).contains(
            "LedExample: `r1`: footprint changed: `own:R_0402` is not the one the lock records"
        ),
        "{}",
        text(&told)
    );
    assert_eq!(r1_line(&root), before);
    let locked = netsmith(&root, &["board", "build", "--reset", "--locked", "src/main.nsm"]);
    assert!(!locked.status.success(), "{}", text(&locked));
    assert!(text(&locked).contains("footprint changed"), "{}", text(&locked));
}

#[test]
fn a_file_in_the_old_language_says_so() {
    let dir = TempDir::new("reset-road-old");
    let folder = dir.join("boards");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("led.nsm"), OLD_PANEL).unwrap();
    let run = netsmith(&folder, &["board", "build", "--reset", "led.nsm"]);
    assert!(!run.status.success(), "{}", text(&run));
    assert!(
        text(&run).contains(
            "this file is in the language of netsmith 0.12 and before; see docs/MIGRATING.md"
        ),
        "{}",
        text(&run)
    );
}
