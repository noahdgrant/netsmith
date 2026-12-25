//! The power tree on the reset road (switch plan E, #1861), over the port of `two_boards`: each
//! board's rails from its resolve's operating point, the regulator between them, the mate
//! between the boards in the system's tree, and the rails of the compare's digest.

use std::fs;
use std::path::Path;

use netsmith_editor::Backend;
use netsmith_editor::api::{Budget, EdgeKind, PowerNode, PowerTree};
use netsmith_fabricate::project::Target;
use netsmith_pipeline::Language;
use netsmith_testkit::TempDir;
use netsmith_workspace::Workspace;

const TWO_BOARDS: &str =
    include_str!("../../netsmith-realize/tests/fixtures/ports/two_boards.nsm");

/// A project of `main` as its one top-level file, and the reset road's editor of it.
fn open(root: &Path, main: &str) -> Workspace {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), main).unwrap();
    Workspace::open_deferred(Target::resolve_from(root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"))
        .with_language(Language::Reset(Box::default()))
}

fn node<'t>(tree: &'t PowerTree, id: &str) -> &'t PowerNode {
    tree.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| {
        panic!(
            "no rail {id} in {:?}",
            tree.nodes.iter().map(|n| &n.id).collect::<Vec<_>>()
        )
    })
}

/// Whether `range` is `lo..hi`, to a part in a million.
fn about(range: Option<&netsmith_editor::api::Range>, lo: f64, hi: f64) -> bool {
    range.is_some_and(|r| (r.lo - lo).abs() <= 1e-6 * hi.abs() && (r.hi - hi).abs() <= 1e-6 * hi.abs())
}

#[test]
fn the_power_board_has_its_5v_and_3v3_rails_with_the_regulator_between_them() {
    let root = TempDir::new("reset-power-board");
    let editor = open(&root, TWO_BOARDS);
    let tree = editor.power("TwoBoards/power").unwrap();
    assert_eq!(tree.title, "TwoBoards/power");
    let vin = node(&tree, "VIN");
    assert!(about(vin.voltage.as_ref(), 4.75, 5.25), "{:?}", vin.voltage);
    // Held from outside the board: what supplies it is the board's own rail, with no limit.
    assert_eq!(vin.supplies.iter().map(|d| d.who.as_str()).collect::<Vec<_>>(), ["input"]);
    assert_eq!(vin.budget, Budget::Unlimited);
    let v3 = node(&tree, "3V3");
    assert!(about(v3.voltage.as_ref(), 3.135, 3.465), "{:?}", v3.voltage);
    assert_eq!(v3.supplies.iter().map(|d| d.who.as_str()).collect::<Vec<_>>(), ["stage.vout"]);
    // What the LED board draws leaves through the header's first contact.
    let out = v3.loads.iter().find(|d| d.who == "power_out.p1").expect("the header's load");
    assert!(out.range.as_ref().is_some_and(|r| r.lo > 0.0 && r.hi < 0.02), "{out:?}");
    // The regulator's rating is the rail's limit, and the LED is well inside it.
    assert!(about(v3.capacity.as_ref(), 0.0, 0.1), "{:?}", v3.capacity);
    assert!(v3.capacity_from.as_deref().is_some_and(|f| f.starts_with("stage.regulator")));
    assert_eq!(v3.budget, Budget::Within);

    let [edge] = &tree.edges[..] else {
        panic!("one edge: {:?}", tree.edges);
    };
    assert_eq!((edge.from.as_str(), edge.to.as_str()), ("VIN", "3V3"));
    assert_eq!(edge.label, "stage (LdoStage)");
    assert_eq!(edge.kind, EdgeKind::Converts);
    let at = edge.at.as_ref().expect("where the stage is declared");
    assert_eq!(at.file, "src/main.nsm");
    let line = TWO_BOARDS.lines().nth(at.line as usize - 1).unwrap();
    assert!(line.contains(".stage: LdoStage"), "{line}");
    assert_eq!(tree.stages.len(), 1);
    assert!(tree.issues.is_empty(), "{:?}", tree.issues);
}

#[test]
fn the_led_boards_3v3_is_fed_through_the_mate() {
    let root = TempDir::new("reset-power-mate");
    let editor = open(&root, TWO_BOARDS);
    let led = editor.power("TwoBoards/led").unwrap();
    let v3 = node(&led, "3V3");
    assert!(about(v3.voltage.as_ref(), 3.135, 3.465), "{:?}", v3.voltage);
    // The socket's first contact gives the board what its resistor and LED draw.
    let supply = v3.supplies.iter().find(|d| d.who == "power_in.p1").expect("the socket");
    let draw = v3.loads.iter().find(|d| d.who == "r1.a").expect("the resistor");
    let (s, d) = (supply.range.as_ref().unwrap(), draw.range.as_ref().unwrap());
    assert!((s.lo + d.hi).abs() < 1e-9 && (s.hi + d.lo).abs() < 1e-9, "{s:?} {d:?}");
    assert!(led.edges.is_empty() && led.issues.is_empty(), "{led:?}");

    // The system's tree has both boards and the mate from the regulator's 3V3 to the LED's.
    let system = editor.power("TwoBoards").unwrap();
    assert_eq!(system.title, "TwoBoards");
    for id in ["power:VIN", "power:3V3", "led:3V3"] {
        node(&system, id);
    }
    assert_eq!(node(&system, "led:3V3").board.as_deref(), Some("led"));
    let mate = system
        .edges
        .iter()
        .find(|e| e.kind == EdgeKind::Join)
        .expect("the mate");
    assert_eq!((mate.from.as_str(), mate.to.as_str()), ("power:3V3", "led:3V3"));
    assert_eq!(mate.label, "power.power_out.mating ~ led.power_in.mating");
    assert!(
        system
            .edges
            .iter()
            .any(|e| e.from == "power:VIN" && e.to == "power:3V3" && e.kind == EdgeKind::Converts)
    );
    assert!(system.issues.is_empty(), "{:?}", system.issues);
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[test]
fn a_compare_on_the_reset_road_has_the_rails_of_the_power_tree() {
    let root = TempDir::new("reset-power-compare");
    open(&root, TWO_BOARDS);
    let setup = [
        vec!["init", "-q"],
        vec!["symbolic-ref", "HEAD", "refs/heads/main"],
        vec!["config", "user.name", "Test Author"],
        vec!["config", "user.email", "test@example.com"],
        vec!["config", "commit.gpgsign", "false"],
        vec!["add", "-A"],
        vec!["commit", "-q", "-m", "first"],
    ];
    if setup.iter().any(|args| git(&root, args).is_none()) {
        eprintln!("skipped: git is not on the PATH");
        return;
    }
    // The LED draws less: the 3V3 rail's demand falls.
    let dimmer = TWO_BOARDS.replace(
        ".led: Led { .current &= 5mA..20mA }",
        ".led: Led { .current &= 5mA..10mA }",
    );
    assert_ne!(dimmer, TWO_BOARDS);
    let editor = open(&root, &dimmer);
    let silent: netsmith_editor::Observer = std::sync::Arc::new(|_| {});
    let compared = editor
        .compare("HEAD", None, &silent, &netsmith_editor::Cancel::new())
        .unwrap();
    let power = compared
        .boards
        .iter()
        .find(|b| b.name == "TwoBoards/power")
        .expect("the power board");
    let v3 = power
        .rails
        .changed
        .iter()
        .find(|r| r.net == "3V3")
        .unwrap_or_else(|| panic!("{:?}", power.rails));
    assert!(v3.demand.is_some() && v3.voltage.is_none(), "{v3:?}");
    assert!(power.rails.added.is_empty() && power.rails.removed.is_empty());
}
