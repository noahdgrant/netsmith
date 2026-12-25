//! The physical files on the reset road (switch plan, track C): the bridge that reads a board's
//! physical file in its old form (C1), which took the place of the warning that nothing read it
//! (C0).

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_check::Loader;
use netsmith_pipeline::{Language, Outcome, outcome_in, render_problems};
use netsmith_solve::Catalogs;
use netsmith_testkit::TempDir;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The LED port, which states its process.
fn led_port() -> String {
    fs::read_to_string(root().join("crates/netsmith-realize/tests/fixtures/ports/led.nsm"))
        .expect("the port reads")
}

/// The file at `path` on the reset road, with no lock and no KiCad library.
fn built(path: &Path) -> Result<Outcome, String> {
    let text = fs::read_to_string(path).expect("the source reads");
    let name = path.display().to_string();
    outcome_in(
        &Language::Reset(Box::default()),
        &name,
        &text,
        &Loader::std(),
        &Catalogs::default(),
        None,
        &|_| {},
    )
    .map_err(|problems| render_problems(&problems))
}

// C1. The bridge.

/// A board with no physical file is built as before, with no outline.
#[test]
fn a_board_with_no_physical_file_has_no_outline() {
    let dir = TempDir::new("reset-physical-none");
    let source = dir.path().join("led.nsm");
    fs::write(&source, led_port()).unwrap();
    let outcome = built(&source).unwrap_or_else(|e| panic!("{e}"));
    assert!(outcome.boards[0].design.features.outline.is_none());
}

/// The physical file beside the board is read by the bridge (C1): its outline, a hole the case
/// declares (a part with no pins, numbered after the board's designators, in the natural order
/// of the paths), a keepout, a place and the line that states it.
#[test]
fn the_bridge_reads_the_physical_file_beside_the_board() {
    let dir = TempDir::new("reset-physical-read");
    let source = dir.path().join("led.nsm");
    fs::write(&source, led_port()).unwrap();
    fs::write(
        dir.path().join("led.physical.nsm"),
        "import std::parts::mechanical::MountingHole\nimport std::pcb::{Keepout, Outline}\n\nphysical for LedExample {\n    case {\n        .outline: Outline { .width &= 20mm; .height &= 10mm }\n        /// The one hole.\n        .hole1: MountingHole\n    }\n    .hole1.place.x &= 3mm\n    .hole1.place.y &= 3mm\n    .led.place.right <= .outline.width - 1mm\n    .clear: Keepout { .x &= 10mm; .y &= 0mm; .width &= 4mm; .height &= 4mm; .layers &= \"top\" }\n}\n",
    )
    .unwrap();
    let outcome = built(&source).unwrap_or_else(|e| panic!("{e}"));
    let board = &outcome.boards[0];
    let design = &board.design;
    let outline = design.features.outline.as_ref().expect("an outline");
    assert_eq!((outline.width, outline.height), ((20.0, 20.0), (10.0, 10.0)));
    let hole = design
        .parts
        .iter()
        .find(|p| p.path == "hole1")
        .expect("the hole is a part");
    assert_eq!((hole.refdes.as_str(), hole.kind.as_str()), ("H1", "MountingHole"));
    assert!(hole.pins.is_empty());
    let paths: Vec<&str> = design.parts.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(paths, ["hole1", "led", "power_in", "r1"]);
    assert_eq!(board.sourcing.len(), design.parts.len());
    assert_eq!(
        board.trace.reset().expect("the reset road's trace").origins.len(),
        design.parts.len()
    );
    assert!(design.features.hand_fitted.contains(&"hole1".to_string()));
    let led = design
        .features
        .constraints
        .iter()
        .find(|c| c.path == "led")
        .expect("the LED's place");
    assert_eq!((led.bounds[0].lo, led.bounds[0].hi), (f64::NEG_INFINITY, 19.0));
    let file = format!("{}", dir.path().join("led.physical.nsm").display());
    assert_eq!(led.bounds[0].source, format!("{file}:12"));
    assert_eq!(
        design.features.line_texts[&format!("{file}:12")],
        ".led.place.right <= .outline.width - 1mm"
    );
    let keepout = &design.features.keepouts[0];
    assert_eq!((keepout.name.as_str(), keepout.layers.as_slice()), ("clear", &["top".to_string()][..]));
    assert!(design.notes.iter().any(|n| n.path == "hole1" && n.text == "The one hole."));
    // The lock records the hole's designator with the board's.
    let lock = outcome.reset_lock.expect("a lock");
    assert_eq!(lock.boards["LedExample"].designators["hole1"], "H1");
}

/// A unit for a board the source does not build, and a statement the bridge does not read,
/// are errors that name the line: nothing the file states is lost without a word.
#[test]
fn the_bridge_refuses_what_it_does_not_read() {
    let dir = TempDir::new("reset-physical-refused");
    let source = dir.path().join("led.nsm");
    fs::write(&source, led_port()).unwrap();
    let physical = dir.path().join("led.physical.nsm");
    fs::write(&physical, "physical for Elsewhere {\n}\n").unwrap();
    let refused = built(&source).err().expect("a stray unit is refused");
    assert!(
        refused.contains("led.physical.nsm:1: `physical for Elsewhere` names no board"),
        "{refused}"
    );
    fs::write(
        &physical,
        "physical for LedExample {\n    .led within 8mm of .r1.p1\n}\n",
    )
    .unwrap();
    let refused = built(&source).err().expect("a `within` is refused");
    assert!(
        refused.contains("led.physical.nsm:2: the reset road's bridge does not read a `within` statement"),
        "{refused}"
    );
    fs::write(&physical, "import std::pcb::Region\n\nphysical for LedExample {\n}\n").unwrap();
    let refused = built(&source).err().expect("a name not in the table is refused");
    assert!(refused.contains("`Region` is not in it"), "{refused}");
}

/// A unit's `case SomeCase` reads the enclosure its import names, from the project's
/// `src/<module>.physical.nsm` (switch plan C2), and a statement of the enclosure is named by its
/// own file.
#[test]
fn the_bridge_reads_the_enclosure_an_import_names() {
    let dir = TempDir::new("reset-physical-enclosure");
    let project = dir.path().join("led");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(project.join("src/main.nsm"), led_port()).unwrap();
    fs::write(
        project.join("src/case.physical.nsm"),
        "import std::parts::mechanical::MountingHole\nimport std::pcb::{Cutout, Outline}\n\nenclosure SmallCase {\n    .outline: Outline { .width &= 30mm; .height &= 20mm; .corner_radius &= 2mm }\n    .slot: Cutout { .x &= 5mm; .y &= 5mm; .width &= 4mm; .height &= 2mm }\n    .hole1: MountingHole\n    .hole1.place.x &= 4mm\n    .hole1.place.y &= 4mm\n}\n",
    )
    .unwrap();
    fs::write(
        project.join("src/main.physical.nsm"),
        "import src::case::SmallCase\n\nphysical for LedExample {\n    case SmallCase\n    .led.place.side &= \"bottom\"\n}\n",
    )
    .unwrap();
    let outcome = built(&project.join("src/main.nsm")).unwrap_or_else(|e| panic!("{e}"));
    let features = &outcome.boards[0].design.features;
    assert_eq!(features.outline.as_ref().expect("an outline").corner_radius, 2.0);
    assert_eq!(features.cutouts[0].name, "slot");
    let hole = features
        .constraints
        .iter()
        .find(|c| c.path == "hole1")
        .expect("the hole's place");
    assert_eq!(hole.bounds[0].source, "src/case.physical.nsm:8");
    let led = features
        .constraints
        .iter()
        .find(|c| c.path == "led")
        .expect("the LED's side");
    assert_eq!(led.side.as_deref(), Some("bottom"));
}

// C3. The panel.

/// The `led_panel` port's physical file states the panel as its `.panel` member (P2 4.6), and
/// the reset road gives `fab` the panel the old road gives it from the example's `panel
/// LedPanel` (`examples/led_panel.nsm`): its name, its grid and rail, and std's `VCutPanel`
/// figures.
#[test]
fn the_bridge_reads_the_panel_the_old_road_builds() {
    let port = root().join("crates/netsmith-realize/tests/fixtures/ports/led_panel.nsm");
    let new = built(&port).unwrap_or_else(|e| panic!("{e}"));
    let example = root().join("examples/led_panel.nsm");
    let old = outcome_in(
        &Language::Old,
        "led_panel.nsm",
        &fs::read_to_string(&example).expect("the example reads"),
        &Loader::std(),
        &Catalogs::jlcpcb(),
        None,
        &|_| {},
    )
    .unwrap_or_else(|p| panic!("{}", render_problems(&p)));
    assert_eq!(old.panels.len(), 1);
    assert_eq!(new.panels, old.panels);
    assert_eq!(new.panels[0].name, "LedPanel");
}

/// The LED port with `physical` beside it, on the reset road.
fn led_with_physical(physical: &str) -> Result<Outcome, String> {
    let dir = TempDir::new("reset-physical-panel");
    let source = dir.path().join("led.nsm");
    fs::write(&source, led_port()).unwrap();
    fs::write(dir.path().join("led.physical.nsm"), physical).unwrap();
    built(&source)
}

/// A panel that states no `.name` is named after its board, followed by `Panel`; what it does
/// not state is std's (no rail); a value std's `VCutPanel` does not allow, a member it does
/// not have and a panel inside the case are errors that name the line.
#[test]
fn a_panel_with_no_name_is_named_after_its_board() {
    let panel = |body: &str| {
        format!(
            "import std::mfg::jlcpcb::VCutPanel\n\nphysical for LedExample {{\n    .panel: VCutPanel {{ {body} }}\n}}\n"
        )
    };
    let outcome =
        led_with_physical(&panel(".columns &= 2; .rows &= 4")).unwrap_or_else(|e| panic!("{e}"));
    let spec = &outcome.panels[0];
    assert_eq!(
        (spec.name.as_str(), spec.cell.as_str()),
        ("LedExamplePanel", "LedExample")
    );
    assert_eq!((spec.columns, spec.rows, spec.rail), (2, 4, 0.0));
    assert_eq!((spec.rules.min_rail, spec.rules.max_size), (5.0, 475.0));

    let refused = led_with_physical(&panel(".columns &= 2; .rows &= 2; .rail &= 10mm"))
        .err()
        .expect("a rail std does not allow");
    assert!(
        refused.contains("led.physical.nsm:4: `.panel.rail` is 10mm, and `VCutPanel` states 0mm..8mm"),
        "{refused}"
    );
    let refused = led_with_physical(&panel(".columns &= 2; .rows &= 2; .gap &= 1mm"))
        .err()
        .expect("a member std does not have");
    assert!(
        refused.contains("led.physical.nsm:4: `.panel.gap`: a `VCutPanel` has no member `gap`"),
        "{refused}"
    );
    let refused = led_with_physical(&panel(".rows &= 2"))
        .err()
        .expect("a panel with no columns");
    assert!(refused.contains("has no value for `columns`"), "{refused}");
    let refused = led_with_physical(
        "import std::mfg::jlcpcb::VCutPanel\n\nphysical for LedExample {\n    case {\n        .panel: VCutPanel { .columns &= 2; .rows &= 2 }\n    }\n}\n",
    )
    .err()
    .expect("a panel in the case");
    assert!(
        refused.contains("led.physical.nsm:5: `.panel` is the board's panel, which belongs in the unit, outside the `case { }` section"),
        "{refused}"
    );
}

/// A part's facts (P3 3.1) on the reset road: each part's height from its row, named as the
/// row's (`Built::catalog_heights`); a protrusion the circuit states; and the old form of the
/// physical file, which still states a height and a protrusion, over both.
#[test]
fn the_parts_facts_come_from_the_circuit_and_the_file_states_them_over_it() {
    let dir = TempDir::new("reset-physical-facts");
    let source = dir.path().join("led.nsm");
    let port = led_port().replacen(
        "board LedExample {\n",
        "board LedExample {\n    .power_in.pin_protrusion &= 1.5mm\n    .power_in.standoff &= 0.2mm\n",
        1,
    );
    fs::write(&source, &port).unwrap();
    let outcome = built(&source).unwrap_or_else(|e| panic!("{e}"));
    let board = &outcome.boards[0];
    let features = &board.design.features;
    let heights: Vec<(&str, f64)> = features
        .heights
        .iter()
        .map(|h| (h.path.as_str(), h.height))
        .collect();
    assert_eq!(heights, [("led", 0.7), ("power_in", 8.9), ("r1", 0.4)]);
    let rows: Vec<(&str, &str, Option<&str>)> = board
        .catalog_heights
        .iter()
        .map(|c| (c.path.as_str(), c.refdes.as_str(), c.lcsc.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("led", "D1", Some("C2286")),
            ("power_in", "J1", Some("C42431798")),
            ("r1", "R1", Some("C25104")),
        ]
    );
    assert_eq!(board.catalog_heights[1].row(), "PH2.54-1X2P-H25 (C42431798)");
    let protrusions: Vec<(&str, f64)> = features
        .protrusions
        .iter()
        .map(|p| (p.path.as_str(), p.length))
        .collect();
    assert_eq!(protrusions, [("power_in", 1.5)]);
    assert!(features.protrusions[0].source.ends_with("led.nsm:10"), "{:?}", features.protrusions);
    assert_eq!(features.standoffs.len(), 1);
    assert_eq!(features.standoffs[0].standoff, 0.2);

    // The old form of the physical file states them over the circuit's: one protrusion, and a
    // height that is the file's, not the row's.
    fs::write(
        dir.path().join("led.physical.nsm"),
        "physical for LedExample {\n    .power_in.height &= 9.5mm\n    .power_in.pin_protrusion &= 0.5mm\n}\n",
    )
    .unwrap();
    let outcome = built(&source).unwrap_or_else(|e| panic!("{e}"));
    let board = &outcome.boards[0];
    let features = &board.design.features;
    let power_in = features.heights.iter().find(|h| h.path == "power_in").unwrap();
    assert_eq!(power_in.height, 9.5);
    assert!(board.catalog_heights.iter().all(|c| c.path != "power_in"));
    let protrusions: Vec<(&str, f64)> = features
        .protrusions
        .iter()
        .map(|p| (p.path.as_str(), p.length))
        .collect();
    assert_eq!(protrusions, [("power_in", 0.5)]);
}
