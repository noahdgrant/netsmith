//! The artwork built from the model (`Routed::artwork`, steps e1 and e2 of
//! `docs/research/staged-board-design.md`) is the one read from the board's file
//! (`Artwork::parse` of `Routed::kicad_pcb`) on every example's board, as placed and as routed. `netsmith-pcb`'s own
//! tests hold the two to that on the placer's fixtures; this test adds the examples' boards,
//! which only a whole run of `fab` makes.
//!
//! It fabs every example that `scripts/check-no-kicad.sh` fabs (the top-level `examples/*.nsm`
//! but `carrier_and_cards.nsm`, which is never built, and each project with a physical file),
//! with `--save-placed`, which leaves each board's `<board>.placed.json`. `fab` stops at the
//! first board the router leaves unfinished, so a source of one board is fabbed with a route
//! budget of one unit (it stops right after placing), and one of several (all of them small) with
//! a budget that finishes each. Each placed board is compared as it is (the
//! router's seed, with the routes file's copper), then routed by `netsmith dev route`'s code with
//! a budget of 20 million units (a count, so the board is the same on every machine; a board it
//! leaves unfinished still has copper of every kind) and compared again.
//!
//! It is `#[ignore]`d: it places every example and routes it, several minutes of a debug build.
//! Run it by hand with the fab witness, before a step of the staged-board migration that switches
//! a caller to the builder:
//!
//!     cargo test -p netsmith-cli --test main model_artwork:: -- --ignored

use std::path::{Path, PathBuf};
use std::process::Command;

use netsmith_fabricate::placed::{RouteRequest, from_json, route};
use netsmith_pcb::stage::{Placed, Routed};
use netsmith_testkit::TempDir;

/// The router's work budget for each board.
const ROUTE_BUDGET: u64 = 20_000_000;

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// Where `netsmith board fab` runs and what it is given, for each example it fabs: a file of
/// `examples/` or a project's folder.
fn fabbed() -> Vec<(PathBuf, Vec<String>, String)> {
    let mut out = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(examples())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if has_physical_file(&path) {
                out.push((path, Vec::new(), name));
            }
        } else if name.ends_with(".nsm")
            && !name.ends_with(".physical.nsm")
            && name != "carrier_and_cards.nsm"
        {
            out.push((examples(), vec![name.clone()], name));
        }
    }
    out
}

/// Whether a project has a physical file outside its `libs/` and `reference/`, as
/// `check-no-kicad.sh` asks before it fabs one.
fn has_physical_file(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            name != "libs" && name != "reference" && has_physical_file(&path)
        } else {
            name.ends_with(".physical.nsm")
        }
    })
}

/// How many boards `netsmith board build` makes of an example (run in `cwd` with `args`).
fn board_count(cwd: &Path, args: &[String], out: &Path) -> usize {
    let run = Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["board", "build"])
        .args(args)
        .args(["--locked", "--format", "json", "--out"])
        .arg(out)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .env_remove("KICAD_CLI")
        .output()
        .unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap_or_else(|e| {
        panic!(
            "{}: `board build` gave no JSON: {e}\n{}",
            cwd.display(),
            String::from_utf8_lossy(&run.stderr)
        )
    });
    doc["boards"].as_array().map_or(0, Vec::len)
}

/// Every `*.placed.json` under `dir`.
fn placed_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            placed_files(&path, out);
        } else if path.to_string_lossy().ends_with(".placed.json") {
            out.push(path);
        }
    }
}

/// What differs between the artwork built from the model and the one read from the tree, or
/// `None` when nothing does.
fn difference(board: &Routed) -> Option<String> {
    let model = board
        .artwork()
        .unwrap_or_else(|e| panic!("{}: {e}", board.name));
    let tree = netsmith_geom::Artwork::parse(&board.kicad_pcb())
        .unwrap_or_else(|e| panic!("{}: {e}", board.name));
    if model == tree {
        return None;
    }
    fn first<T: PartialEq + std::fmt::Debug>(what: &str, a: &[T], b: &[T]) -> Option<String> {
        if let Some(i) = (0..a.len().min(b.len())).find(|&i| a[i] != b[i]) {
            return Some(format!(
                "{what}[{i}]:\n    model: {:?}\n    tree:  {:?}",
                a[i], b[i]
            ));
        }
        (a.len() != b.len()).then(|| format!("{what}: {} and {}", a.len(), b.len()))
    }
    let found: Vec<String> = [
        first("copper", &model.copper, &tree.copper),
        first("pads", &model.pads, &tree.pads),
        first("vias", &model.vias, &tree.vias),
        first("tracks", &model.tracks, &tree.tracks),
        first("zones", &model.zones, &tree.zones),
        first("graphics", &model.graphics, &tree.graphics),
        first("texts", &model.texts, &tree.texts),
        first("footprints", &model.footprints, &tree.footprints),
        first("stackup", &model.stackup, &tree.stackup),
        first("skipped", &model.skipped, &tree.skipped),
    ]
    .into_iter()
    .flatten()
    .collect();
    Some(if found.is_empty() {
        "the board's settings (origin, thickness, margins, tenting)".to_string()
    } else {
        found.join("\n  ")
    })
}

#[test]
#[ignore = "places and routes every example, minutes of a debug build: run it by hand (see the module's doc)"]
fn every_examples_board_has_the_artwork_of_its_tree_placed_and_routed() {
    let dir = TempDir::new("model-artwork");
    let mut failures = Vec::new();
    let mut boards = 0;
    for (cwd, args, name) in fabbed() {
        let out = dir.join("fab").join(&name);
        let expected = board_count(&cwd, &args, &dir.join("build").join(&name));
        let budget = if expected == 1 { "1" } else { "20M" };
        // `--locked` writes no pick lock beside the sources.
        let run = Command::new(env!("CARGO_BIN_EXE_netsmith"))
            .args(["board", "fab"])
            .args(&args)
            .args(["--locked", "--save-placed", "--route-budget", budget, "--out"])
            .arg(&out)
            .current_dir(&cwd)
            .env("NETSMITH_NO_KICAD", "1")
            .env_remove("KICAD_CLI")
            .output()
            .unwrap();
        let mut files = Vec::new();
        placed_files(&out, &mut files);
        files.sort();
        assert_eq!(
            files.len(),
            expected,
            "{name}: fab saved a placed board of {} of its {expected} boards\n{}\n{}",
            files.len(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let saved = from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let seed = Routed::seed(Placed::from_board(saved.board.clone()));
            if let Some(d) = difference(&seed) {
                failures.push(format!("{name} {} as placed:\n  {d}", seed.name));
            }
            let request = RouteRequest {
                route_budget: Some(ROUTE_BUDGET),
                ..RouteRequest::default()
            };
            let routed = route(saved, &dir.join("route").join(&name), &request, &|_| {})
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let routed = Routed::unrouted(Placed::from_board(routed.board));
            println!(
                "{name} {}: {} tracks, {} vias, {} teardrops, {} zones",
                routed.name,
                routed.tracks.len(),
                routed.vias.len(),
                routed.teardrops.len(),
                routed.zones.len()
            );
            if let Some(d) = difference(&routed) {
                failures.push(format!("{name} {} as routed:\n  {d}", routed.name));
            }
            boards += 1;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    println!("{boards} boards: the same artwork from the model as from the tree");
}
