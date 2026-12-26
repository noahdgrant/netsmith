//! The placed-board cache (`docs/spec/physical/05-the-routes-file.md` §4): a board made from
//! the cache is the board a placing gives, a cache of other inputs is not used and says why, a
//! fab from a warm cache writes the bytes a fab from none does, and an unlocked entry is an
//! obstacle that moves only the part it covers (P4 4.2.1).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use netsmith_pipeline::Loader;
use netsmith_fabricate::fab::{FabOptions, fab_with_options};
use netsmith_fabricate::layout::{Placing, place, place_cached};
use netsmith_fabricate::placed_cache::PlacedCache;
use netsmith_pcb::Layout;
use netsmith_pipeline::{Libraries, build_with};
use netsmith_pipeline::BuildPolicy;
use netsmith_testkit::TempDir;

/// A board of `parts` resistors across a rail, with a header, on a 40 x 30 mm outline.
fn source(parts: usize) -> String {
    let mut body = String::new();
    for n in 1..=parts {
        body += &format!(
            "    .r{n}: Resistor {{ .resistance &= 15kohm +/- 1% }}\n    .rail.pos ~> .r{n} ~> .rail.neg\n"
        );
    }
    format!(
        "import std::parts::connector::Header1x2
import std::parts::passive::Resistor
import std::sources::Rail
import std::mfg::jlcpcb::TwoLayer

board Widget {{
    .process: TwoLayer {{
        .stackup.thickness &= 1.6mm
    }}
    .rail: Rail {{
        .voltage &= 5V +/- 5%
        .pos.net &= \"VCC\"
        .neg.net &= \"GND\"
    }}
    .power_in: Header1x2
    .rail.pos ~ .power_in.p1
    .rail.neg ~ .power_in.p2
{body}}}
"
    )
}

const PHYSICAL: &str = "import std::pcb::Outline

physical for Widget {
    case {
        .outline: Outline {
            .width &= 40mm
            .height &= 30mm
        }
    }
}
";

fn loader() -> Loader {
    Loader::new().with_physical("widget.nsm", "widget.physical.nsm", PHYSICAL)
}

fn design(parts: usize) -> netsmith_core::Design {
    build_with(
        "widget.nsm",
        &source(parts),
        &loader(),
        &BuildPolicy::new(),
        &Libraries::sample(),
    )
    .unwrap_or_else(|e| panic!("{e}"))[0]
        .design
        .clone()
}

/// The layout file beside a source in `dir`, which need not exist, and its cache.
fn cache_in(dir: &Path) -> (PathBuf, PlacedCache) {
    let file = dir.join("widget.pcb.toml");
    let cache = PlacedCache::beside_layout(&file);
    (file, cache)
}

fn placed(
    design: &netsmith_core::Design,
    layout: Option<&(Layout, String)>,
    cache: Option<&PlacedCache>,
) -> Placing {
    place_cached(design, layout, &crate::common::road::mapped(&Libraries::sample(), [design]), false, 8, cache)
        .unwrap_or_else(|e| panic!("{}", e.message()))
}

#[test]
fn a_board_from_a_warm_cache_is_the_board_a_placing_gives() {
    let dir = TempDir::new("placed-cache-warm");
    let (_, cache) = cache_in(&dir);
    let design = design(4);
    let cold = placed(&design, None, Some(&cache));
    let used = cold.cache.clone().expect("a cache was given");
    assert!(!used.hit && used.not_used.is_none() && used.not_kept.is_none(), "{used:?}");
    assert!(used.file.ends_with(".netsmith/placed/widget.Widget.toml"), "{used:?}");
    assert!(used.file.exists());
    assert!(dir.join(".netsmith/.gitignore").exists(), "the cache ignores itself");

    let warm = placed(&design, None, Some(&cache));
    assert!(warm.cache.as_ref().is_some_and(|c| c.hit), "{:?}", warm.cache);
    let fresh = place(&design, None, &crate::common::road::mapped(&Libraries::sample(), [&design]), false, 8)
        .unwrap_or_else(|e| panic!("{}", e.message()));
    for (what, other) in [("the cold run", &cold), ("a run with no cache", &fresh)] {
        assert_eq!(warm.board, other.board, "{what}");
        assert_eq!(warm.options, other.options, "{what}");
        assert_eq!(warm.seeds, other.seeds, "{what}");
    }
    // A read-only cache reads it too.
    let read = placed(&design, None, Some(&cache.clone().read_only()));
    assert!(read.cache.as_ref().is_some_and(|c| c.hit));
}

#[test]
fn a_cache_of_other_inputs_is_not_used_and_says_why() {
    let dir = TempDir::new("placed-cache-stale");
    let (_, cache) = cache_in(&dir);
    placed(&design(4), None, Some(&cache));
    // Another part: the design changed, so the board is placed again, and kept.
    let five = design(5);
    let again = placed(&five, None, Some(&cache));
    let used = again.cache.expect("a cache was given");
    assert!(!used.hit);
    assert_eq!(
        used.not_used.as_deref(),
        Some("the design, the layout file or the placer's options changed since"),
    );
    assert!(
        used.note().unwrap().ends_with(
            "is not used: the design, the layout file or the placer's options changed since; placing again"
        ),
        "{:?}",
        used.note()
    );
    assert!(placed(&five, None, Some(&cache)).cache.unwrap().hit);
    // Another budget is another input too.
    let budget = place_cached(
        &five,
        None,
        &crate::common::road::mapped(&Libraries::sample(), [&five]),
        false,
        netsmith_fabricate::layout::Seeding {
            budget: netsmith_fabricate::layout::place_limit(Some(20_000_000)),
            ..8.into()
        },
        Some(&cache.clone().read_only()),
    )
    .unwrap_or_else(|e| panic!("{}", e.message()));
    assert!(budget.cache.unwrap().not_used.is_some());
    // A file that is not one is not used, and the board is placed as with none.
    fs::write(cache.file("Widget"), "not = [a cache\n").unwrap();
    let broken = placed(&five, None, Some(&cache));
    let used = broken.cache.clone().unwrap();
    assert!(!used.hit && used.not_used.is_some(), "{used:?}");
    let fresh = place(&five, None, &crate::common::road::mapped(&Libraries::sample(), [&five]), false, 8)
        .unwrap_or_else(|e| panic!("{}", e.message()));
    assert_eq!(broken.board, fresh.board);
}

/// The layout file that puts the unlocked entry of `path` at `at` (mm from the outline's corner).
fn entry_at(path: &str, at: (f64, f64), turn: f64) -> (Layout, String) {
    let text = format!(
        "version = 2\n\n[Widget.parts.{path}]\nat = [{}, {}]\nturn = {turn}\n",
        at.0, at.1
    );
    (Layout::parse(&text, "widget.pcb.toml").unwrap(), "widget.pcb.toml".to_string())
}

#[test]
fn an_unlocked_entry_over_a_part_moves_that_part_and_no_other() {
    let dir = TempDir::new("placed-cache-drag");
    let (_, cache) = cache_in(&dir);
    let design = design(4);
    let first = placed(&design, None, Some(&cache)).board;
    let origin = first.designed.outline.min;
    let entry = |at: netsmith_pcb::Pose| {
        let mm = at.at_mm();
        entry_at("r1", (mm.x - origin.x, mm.y - origin.y), at.rotation())
    };
    // R1 kept where the placer put it (a capture, or a first drag): a new entry is a new input,
    // and the parts with none are where they were.
    let kept = entry(first.part("R1").unwrap().pose);
    let before = placed(&design, Some(&kept), Some(&cache)).board;
    for p in first.parts() {
        assert_eq!(before.part(&p.refdes).unwrap().pose.at, p.pose.at, "{}", p.refdes);
    }
    // R1 is dragged onto R2.
    let r2 = before.part("R2").unwrap().pose;
    let layout = entry(r2);
    let after = placed(&design, Some(&layout), Some(&cache));
    // The search for a seed reads no place of an unlocked entry: the cached placement is used.
    assert!(after.cache.as_ref().is_some_and(|c| c.hit), "{:?}", after.cache);
    let board = &after.board;
    assert_eq!(board.part("R1").unwrap().pose.at, r2.at, "R1 is where it was dragged");
    assert_ne!(board.part("R2").unwrap().pose.at, r2.at, "R2 gave way to the entry");
    assert!(
        board.placement_faults().is_empty(),
        "{:?}",
        board.placement_faults()
    );
    // Every part nobody touched keeps its pose.
    for p in before.parts().filter(|p| !["R1", "R2"].contains(&p.refdes.as_str())) {
        assert_eq!(board.part(&p.refdes).unwrap().pose.at, p.pose.at, "{}", p.refdes);
        assert_eq!(board.part(&p.refdes).unwrap().pose.turn, p.pose.turn, "{}", p.refdes);
    }
    // The same board with no cache: the cache changed nothing.
    let fresh = place(&design, Some(&layout), &crate::common::road::mapped(&Libraries::sample(), [&design]), false, 8)
        .unwrap_or_else(|e| panic!("{}", e.message()));
    assert_eq!(after.board, fresh.board);
}

/// What the fab of the tests says, to find the cache's note in it.
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn say(line: &str) {
    SAID.lock().unwrap().push(line.to_string());
}

/// Every file under `dir`, by its path from `dir`, with its bytes.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, into);
            } else {
                let name = path.strip_prefix(base).unwrap().display().to_string();
                into.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn a_fab_from_a_warm_cache_writes_the_bytes_a_fab_from_none_writes() {
    let dir = TempDir::new("placed-cache-fab");
    let (layout, cache) = cache_in(&dir);
    let out = dir.join("out");
    let fab = || {
        fab_with_options(
            "widget.nsm",
            &source(4),
            &loader(),
            &out,
            &BuildPolicy::new(),
            &Libraries::sample(),
            None,
            &FabOptions {
                layout: Some(layout.clone()),
                progress: Some(say),
                ..FabOptions::default()
            },
        )
        .unwrap_or_else(|e| panic!("{e}"))
    };
    fab();
    let cold = files(&out);
    assert!(cold.keys().any(|f| f.ends_with("fab-notes.txt")), "{:?}", cold.keys());
    assert!(cache.file("Widget").exists());
    fs::remove_dir_all(&out).unwrap();
    SAID.lock().unwrap().clear();
    fab();
    let warm = files(&out);
    let said = SAID.lock().unwrap().join("\n");
    assert!(
        said.contains("Widget: note: placed as the placement cache keeps it"),
        "{said}"
    );
    assert_eq!(
        cold.keys().collect::<Vec<_>>(),
        warm.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in &cold {
        assert!(&warm[name] == bytes, "{name} differs between a cold and a warm cache");
    }
}
