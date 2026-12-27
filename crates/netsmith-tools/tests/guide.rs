//! The language guide and the agent skills cannot rot: every example in the guide is run.
//!
//! The language is the spec's (`docs/spec`, whose examples its own tests run); the guide is what
//! is not the language: one file for each chapter, `docs/language/NN-topic.md`, read in file-name
//! order (issue #615), with `docs/LANGUAGE.md` the index of both. A message that names a block
//! names the chapter file and the line in it, `docs/language/02-tutorial.md:41`.
//!
//! Every example is built as the pipeline builds a source
//! (`netsmith_pipeline::stages`): its std is the checkout's ([`netsmith_pipeline::std_lib::std_set`]), and the block is
//! `main.nsm` in a folder of its own ([`netsmith_pipeline::sources::sources_of`]) with the module blocks it imports and
//! the catalog files of its set beside it. Fenced blocks are marked by what they promise:
//!
//! - ` ```nsm ` is a complete file and must check.
//! - ` ```nsm solve ` must also resolve, realize and export (what `netsmith board build` does),
//!   on the sample KiCad libraries.
//! - ` ```nsm solve report ` must build, and the next ` ```text ` block is the board report.
//! - ` ```nsm solve place ` must also place on the sample libraries with no finding of the
//!   placement check (`fab` would stop on one); ` ```nsm solve place refused ` must build and
//!   not place, and the next ` ```text ` block is the findings as `fab` prints them.
//! - ` ```nsm solve warns ` must build, and the next ` ```text ` block is the guideline
//!   warnings, one per line, as the command line prints them after `warning: `.
//! - ` ```nsm solve notes ` must build, and the next ` ```text ` block is the notes that name a
//!   net whose tracks are a lower bound, one per line, as the command line prints them after
//!   `note: `.
//! - ` ```nsm fails ` must not build, and the next ` ```text ` block is the exact message.
//! - ` ```nsm-physical ` directly after an ` ```nsm ` block is that block's physical file
//!   (ADR 0048, `main.physical.nsm` beside `main.nsm`, in its old form until P2 is built): the
//!   block is built with it. Whatever the ` ```nsm ` block promises (a message in the next
//!   ` ```text ` block, which then follows the physical block) holds for the two files together.
//! - ` file=examples/led.nsm ` on any of them makes the block equal that file.
//! - ` ```csv file=catalogs/resistor.csv ` is a project's catalog file (page 08): it adds its
//!   rows to std's family of that name, for the `nsm` blocks that use the same `set=` (default:
//!   none). ` ```csv fails ` must not load, and the next ` ```text ` block is the exact message.
//!   An `nsm` block names its set with ` catalogs=<set> `.
//! - ` ```csv file=preferred.csv ` is a project's preferred-parts file (issue #802), not a
//!   catalog: it must load, and every `mpn` it names must be a row of the standard catalogs.
//! - ` module=src::power ` makes the block a module (`power.nsm` beside `main.nsm`) that other
//!   blocks may import; on an ` ```nsm-physical ` block, an enclosure file
//!   (`snap_case.physical.nsm`) that physical files import.
//! - ` ```nsm-fragment ` is a piece of a file and is not run.
//! - Every complete ` ```nsm ` block that checks lints with no finding (`netsmith project lint`,
//!   issue #1104), the block and the ` module= ` blocks it imports, unless it says ` lints `:
//!   then the next ` ```text ` block is its findings, one per line as the command line prints
//!   them after `warning: `, and the block shows nothing else (it is checked only). The one
//!   listed exception: an example shows one construct and is no whole design, so the rule
//!   `unused_definition` is off for every block but a ` lints ` one.
//! - Every complete ` ```nsm ` block that parses is in the layout of `netsmith project fmt`, and
//!   every ` ```nsm-physical ` one in the physical file's; `GUIDE_BLESS=1` formats them.
//!
//! Run with `GUIDE_BLESS=1` to rewrite the message blocks from what the tool prints, and with
//! `GUIDE_CHAPTER=03` to run the examples of one chapter (its file name's start) alone.
//!
//! An example that must fail may not depend on what the standard catalogs hold: a rating just
//! above the largest row, or a value no row has, stops failing when a row is added. Use a rating
//! or a value far beyond any real part, or a requirement that contradicts itself.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use netsmith_pipeline::stages::Road;
use netsmith_pipeline::stages::Settings;
use netsmith_pipeline::{Libraries, Outcome, render_problems};
use netsmith_semantics::source::ModulePath;
use netsmith_semantics::SourceSet;
use netsmith_testkit::TempDir;

/// The words a fence may say after its first one.
const FENCE_WORDS: [&str; 8] = [
    "solve", "report", "place", "refused", "warns", "notes", "fails", "lints",
];

/// The keys a fence may give (`file=`, `catalogs=`, `set=`, `module=`).
const FENCE_KEYS: [&str; 4] = ["file", "catalogs", "set", "module"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// One fenced block of the guide.
struct Block {
    /// The words after the opening fence.
    info: Vec<String>,
    text: String,
    /// The chapter the block is in, as the path from the repository root.
    file: String,
    /// The 1-based line of the opening fence, in that file.
    line: usize,
    /// The range of lines (0-based, end exclusive) holding `text`.
    body: (usize, usize),
}

impl Block {
    /// Where the block is, for a message: `docs/language/02-tutorial.md:41`.
    fn at(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }

    fn is(&self, word: &str) -> bool {
        self.info.first().is_some_and(|w| w == word)
    }

    fn has(&self, word: &str) -> bool {
        self.info.iter().any(|w| w == word)
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.info
            .iter()
            .find_map(|w| w.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
    }
}

fn blocks(file: &str, markdown: &str) -> Vec<Block> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if let Some(info) = lines[i].strip_prefix("```") {
            let start = i + 1;
            let mut end = start;
            while end < lines.len() && !lines[end].starts_with("```") {
                end += 1;
            }
            out.push(Block {
                info: info.split_whitespace().map(str::to_string).collect(),
                text: lines[start..end].join("\n"),
                file: file.to_string(),
                line: i + 1,
                body: (start, end),
            });
            i = end + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// The chapters of the guide, in order, with the path of each from the repository root.
fn chapters() -> Vec<(String, String)> {
    let chapters = netsmith_testkit::guide_chapters();
    assert!(
        chapters.len() >= 5,
        "docs/language/ holds only {} chapters",
        chapters.len()
    );
    chapters
}

/// The text of the whole guide, the chapters one after the other.
fn guide() -> String {
    netsmith_testkit::guide_text()
}

/// Every fenced block of the guide, the chapters in order. A block is read with the blocks
/// next to it (the message block that follows it), but only those of its own chapter.
fn guide_blocks() -> Vec<Block> {
    chapters()
        .iter()
        .flat_map(|(file, text)| blocks(file, text))
        .collect()
}

/// Whether `GUIDE_CHAPTER` leaves the chapter `file` to run: all of them when it is not set.
fn chosen(file: &str) -> bool {
    match std::env::var("GUIDE_CHAPTER") {
        Ok(start) => file
            .trim_start_matches("docs/language/")
            .starts_with(start.as_str()),
        Err(_) => true,
    }
}

/// Whether every chapter runs, so that the counts of what ran are the guide's.
fn every_chapter() -> bool {
    std::env::var_os("GUIDE_CHAPTER").is_none()
}

/// The std of the road, read once from the checkout's std folder.
fn std_set() -> &'static SourceSet {
    static SET: OnceLock<SourceSet> = OnceLock::new();
    SET.get_or_init(|| netsmith_pipeline::std_lib::std_set(&root()).expect("the std of the checkout reads"))
}

/// The module blocks of the guide, by module path (`src::power`): the ` ```nsm ` ones, and the
/// ` ```nsm-physical ` ones, which are enclosure files (`src/case.physical.nsm`).
fn modules(blocks: &[Block]) -> HashMap<String, &Block> {
    blocks
        .iter()
        .filter(|b| b.is("nsm") || b.is("nsm-physical"))
        .filter_map(|b| b.value("module").map(|m| (m.to_string(), b)))
        .collect()
}

/// The module blocks `text` imports, and theirs.
fn imported<'a>(text: &str, modules: &HashMap<String, &'a Block>) -> Vec<(String, &'a Block)> {
    let mut todo = vec![text.to_string()];
    let mut added = BTreeSet::new();
    let mut out = Vec::new();
    while let Some(text) = todo.pop() {
        for line in text.lines() {
            let Some(path) = line.trim().strip_prefix("import ") else {
                continue;
            };
            let path = path.split(['{', ' ']).next().unwrap_or("").trim_end_matches("::");
            for (key, block) in modules {
                if (path == key || path.starts_with(&format!("{key}::"))) && added.insert(key.clone())
                {
                    out.push((key.clone(), *block));
                    todo.push(block.text.clone());
                }
            }
        }
    }
    out
}

/// A block's folder: `src/main.nsm` with `text`, the module blocks it imports beside it
/// (`src::power` is `src/power.nsm`), its physical file, and the catalog files of its `set` in
/// `catalogs/` beside `src/`. It is in no project, so a message names `main.nsm`.
struct Folder {
    dir: TempDir,
}

impl Folder {
    fn new(text: &str, blocks: &[Block], set: &str, physical: Option<&str>) -> Folder {
        let dir = TempDir::new("guide");
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("main.nsm"), text).unwrap();
        let both = format!("{text}\n{}", physical.unwrap_or(""));
        for (module, block) in imported(&both, &modules(blocks)) {
            let below = module
                .strip_prefix("src::")
                .unwrap_or_else(|| panic!("{}: a module block is in `src`", block.at()));
            let ext = if block.is("nsm-physical") { "physical.nsm" } else { "nsm" };
            let path = src.join(format!("{}.{ext}", below.replace("::", "/")));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, &block.text).unwrap();
        }
        if let Some(physical) = physical {
            fs::write(src.join("main.physical.nsm"), physical).unwrap();
        }
        for b in blocks
            .iter()
            .filter(|b| b.is("csv") && !b.has("fails") && !is_preferred(b))
            .filter(|b| b.value("set").unwrap_or("") == set)
        {
            let file = b
                .value("file")
                .unwrap_or_else(|| panic!("{}: a csv block needs file=", b.at()));
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("{}\n", b.text)).unwrap();
        }
        Folder { dir }
    }

    fn main(&self) -> PathBuf {
        self.dir.join("src/main.nsm")
    }

    /// The sources the road checks, and the module of `main.nsm`.
    fn sources(&self) -> Result<(SourceSet, ModulePath), String> {
        let path = self.main();
        let text = fs::read_to_string(&path).unwrap();
        netsmith_pipeline::sources::sources_of(&path, &text, std_set().clone())
    }

    /// The block built as `board build` builds it: with the sample libraries when `libraries`,
    /// else with none (the editor's build). The problems as the command line prints them.
    fn build(&self, libraries: bool) -> Result<Outcome, String> {
        let (sources, module) = self.sources()?;
        let physical = self.physical().map_err(|e| e.join("\n"))?;
        let sample = libraries.then(Libraries::sample);
        netsmith_pipeline::stages::outcome_with(
            &Road {
                name: "main.nsm",
                sources: &sources,
                module: &module,
                prefs: Default::default(),
                lock: None,
                settings: &Settings::default(),
            },
            physical.as_ref(),
            sample.as_ref(),
            &|_| {},
        )
        .map_err(|problems| with_kicad_at_its_place(&render_problems(&problems)))
    }

    /// The physical file beside `main.nsm`, as the bridge reads it.
    fn physical(&self) -> Result<Option<netsmith_pipeline::physical::Physical>, Vec<String>> {
        let path = self.dir.join("src/main.physical.nsm");
        let Ok(text) = fs::read_to_string(&path) else {
            return Ok(None);
        };
        let src = self.dir.join("src");
        let find = |module: &str| -> Result<Option<netsmith_pipeline::physical::File>, String> {
            let Some(below) = module.strip_prefix("src::") else {
                return Ok(None);
            };
            let relative = below.replace("::", "/");
            for ext in ["physical.nsm", "nsm"] {
                if let Ok(text) = fs::read_to_string(src.join(format!("{relative}.{ext}"))) {
                    return Ok(Some(netsmith_pipeline::physical::File {
                        name: format!("{relative}.{ext}"),
                        text,
                    }));
                }
            }
            Ok(None)
        };
        let file = netsmith_pipeline::physical::File {
            name: "main.physical.nsm".to_string(),
            text,
        };
        netsmith_pipeline::physical::Physical::read(file, &find).map(Some)
    }
}

/// What `fab` would stop on after placing `design` on `libraries`, one line each, as it
/// prints them: the placer's refusal, or the findings of the placement check. The mapping is
/// the libraries' with the packages of the design's rows, as the road exports it.
fn placement_findings(design: &netsmith_core::Design, libraries: &Libraries) -> Vec<String> {
    let mapping = match netsmith_pipeline::stages::add_packages(&libraries.mapping, [design]) {
        Ok(mapping) => mapping,
        Err(e) => return vec![format!("error: {}: {e}", design.name)],
    };
    let placed = netsmith_placer::board_from_design_placed(
        design,
        &mapping,
        &libraries.footprints,
        &netsmith_pcb::place_options(design, None),
    );
    match placed {
        Err(e) => vec![format!("error: {}: {e}", design.name)],
        Ok(board) => {
            let mut found: Vec<String> = board
                .check_placement()
                .iter()
                .map(|p| format!("error: {}: {p}", design.name))
                .collect();
            // The requirements on where parts go, measured on the board as `fab` does.
            if let Some(constraints) = netsmith_pipeline::constraints::of_design(design, false) {
                match netsmith_geom::Artwork::parse(&netsmith_pcb::stage::Routed::unrouted(board.clone()).kicad_pcb()) {
                    Ok(art) => found.extend(
                        constraints
                            .findings(&art)
                            .iter()
                            .map(|f| format!("error: {}: {}", design.name, f.message)),
                    ),
                    Err(e) => found.push(format!("error: {}: {e}", design.name)),
                }
            }
            found
        }
    }
}

fn with_kicad_at_its_place(message: &str) -> String {
    message.replace(&netsmith_testkit::sample_root().display().to_string(), "/usr/share/kicad")
}

fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string()
    };
    norm(a) == norm(b)
}

#[test]
fn every_manifest_in_the_guide_is_a_manifest() {
    let mut found = 0;
    for b in guide_blocks()
        .iter()
        .filter(|b| b.is("toml") && b.text.starts_with("[project]"))
    {
        found += 1;
        netsmith_fabricate::project::Manifest::parse(&b.text)
            .unwrap_or_else(|e| panic!("{}: {e}", b.at()));
    }
    assert!(found >= 3, "found only {found} manifests");
}

/// Whether a `csv` block is a project's preferred-parts file and not a catalog.
fn is_preferred(b: &Block) -> bool {
    b.value("file") == Some(netsmith_fabricate::project::PREFERRED)
}

/// The preferred-parts file the guide shows (issue #802) is one that netsmith reads, and the
/// parts it names are real rows: a row of a catalog of the standard library has each `mpn`.
#[test]
fn the_preferred_parts_file_in_the_guide_is_one() {
    let blocks = guide_blocks();
    let shown: Vec<&Block> = blocks.iter().filter(|b| is_preferred(b)).collect();
    assert!(!shown.is_empty(), "the guide shows a preferred-parts file");
    let standard: BTreeSet<String> = netsmith_pipeline::std_lib::std_sources()
        .unwrap()
        .catalogs
        .iter()
        .flat_map(|catalog| {
            let records = netsmith_core::csv::parse_csv(&catalog.text).unwrap();
            let column = records[0].1.iter().position(|h| h == "mpn");
            records
                .into_iter()
                .skip(1)
                .filter_map(move |(_, fields)| Some(fields.get(column?)?.trim().to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    for b in shown {
        netsmith_core::Preferred::parse("preferred.csv", &b.text)
            .unwrap_or_else(|e| panic!("{}: {e}", b.at()));
        let records = netsmith_core::csv::parse_csv(&b.text).unwrap();
        let column = records[0].1.iter().position(|h| h == "mpn").unwrap();
        for (_, fields) in &records[1..] {
            let mpn = fields[column].trim();
            assert!(
                standard.contains(mpn),
                "{}: no standard catalog has `{mpn}`",
                b.at()
            );
        }
    }
}

/// The routes file the guide shows (issue #599) is one that netsmith reads, and writes back as
/// it is shown, one shape a line.
#[test]
fn the_routes_file_in_the_guide_is_a_routes_file() {
    let blocks = guide_blocks();
    let block = blocks
        .iter()
        .find(|b| b.is("toml") && b.text.contains(".nets."))
        .expect("the guide shows a routes file");
    let routes = netsmith_pcb::Routes::parse(&block.text, "the guide")
        .unwrap_or_else(|e| panic!("{}: {e}", block.at()));
    let shown: Vec<&str> = block
        .text
        .lines()
        .map(|l| l.split(" #").next().unwrap().trim_end())
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    assert_eq!(
        routes.to_text().trim(),
        shown.join("\n").trim(),
        "{}",
        block.at()
    );
}

/// The orders of the guide's manifest are the ones the text describes, and the error it shows
/// for a board that is not there is what `resolve` says.
#[test]
fn the_orders_in_the_guide_are_read_and_their_error_is_the_real_one() {
    use netsmith_fabricate::order::resolve;
    let guide = guide();
    let blocks = guide_blocks();
    let manifest = blocks
        .iter()
        .find(|b| b.is("toml") && b.text.contains("[order.devkit.boards]"))
        .expect("the guide has a manifest with an order");
    let m = netsmith_fabricate::project::Manifest::parse(&manifest.text).unwrap();
    let names: Vec<&str> = m.orders.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["devkit", "spares"]);

    let boards: Vec<String> = ["DevKit/carrier", "DevKit/power_card", "Unit"]
        .map(String::from)
        .to_vec();
    let spares = resolve(&m.orders[1], &boards).unwrap();
    assert_eq!(
        spares
            .iter()
            .map(|s| (s.label.as_str(), s.quantity))
            .collect::<Vec<_>>(),
        [("DevKit/carrier", 5), ("DevKit/power_card", 5)]
    );
    // The guide's example with `Unitt` for `Unit`, on line 8 of the manifest.
    let typo =
        netsmith_fabricate::project::Manifest::parse(&manifest.text.replace("Unit =", "Unitt =")).unwrap();
    let e = resolve(&typo.orders[0], &boards).unwrap_err();
    let shown = guide
        .lines()
        .find(|l| l.starts_with("netsmith.toml:") && l.contains("Unitt"))
        .expect("the guide shows the error");
    assert_eq!(e.trim_end(), shown, "{e}");
}


/// Rewrites, in each chapter, the lines `start..end` (0-based, end exclusive) with the text
/// given: the last block first, so that the line numbers of the ones before it hold.
fn write_back(rewrites: &[(String, usize, usize, String)]) {
    for (file, text) in chapters() {
        let mut mine: Vec<_> = rewrites.iter().filter(|r| r.0 == file).collect();
        if mine.is_empty() {
            continue;
        }
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        mine.sort_by_key(|r| std::cmp::Reverse(r.1));
        for (_, start, end, new) in mine {
            lines.splice(*start..*end, new.lines().map(str::to_string));
        }
        fs::write(root().join(&file), lines.join("\n") + "\n").unwrap();
    }
}

#[test]
fn every_fence_says_what_it_is() {
    for b in guide_blocks() {
        let known = [
            "nsm",
            "nsm-physical",
            "nsm-fragment",
            "text",
            "sh",
            "toml",
            "csv",
        ];
        assert!(
            b.info.first().is_some_and(|w| known.contains(&w.as_str())),
            "{}: a fenced block must start with one of {known:?}, not {:?}",
            b.at(),
            b.info
        );
        for word in &b.info[1..] {
            let key = word.split_once('=').map(|(k, _)| k);
            assert!(
                match key {
                    Some(key) => FENCE_KEYS.contains(&key),
                    None => FENCE_WORDS.contains(&word.as_str()),
                },
                "{}: `{word}` is no word of a fence: the words are {FENCE_WORDS:?}, the keys {FENCE_KEYS:?}",
                b.at()
            );
        }
    }
}

/// A block's next ```text block: the one at `after + k`, of the same chapter.
fn text_after<'a>(blocks: &'a [Block], after: usize, b: &Block) -> &'a Block {
    blocks
        .get(after)
        .filter(|next| next.file == b.file && next.is("text"))
        .unwrap_or_else(|| panic!("{}: the next block must be a ```text block", b.at()))
}

#[test]
fn every_complete_example_checks_solves_and_fails_as_the_guide_says() {
    let blocks = guide_blocks();
    let sets: BTreeSet<&str> = blocks
        .iter()
        .filter(|b| b.is("csv") && !is_preferred(b))
        .map(|b| b.value("set").unwrap_or(""))
        .collect();
    let bless = std::env::var_os("GUIDE_BLESS").is_some();
    // (file, first line, last line, new text) of message blocks to rewrite.
    let rewrites: RefCell<Vec<(String, usize, usize, String)>> = RefCell::new(Vec::new());
    let wrong = RefCell::new(Vec::new());
    let mut ran = 0;
    let mut with_physical = 0;
    let compare = |next: &Block, what: &str, at: &str, said: String| {
        if bless {
            rewrites.borrow_mut().push((next.file.clone(), next.body.0, next.body.1, said.trim_end().to_string()));
        } else if !same(&next.text, &said) {
            wrong.borrow_mut().push(format!("{at}: the {what} differ.\n--- guide\n{}\n--- tool\n{said}", next.text));
        }
    };

    for (n, b) in blocks.iter().enumerate() {
        if !chosen(&b.file) {
            continue;
        }
        let at = b.at();
        if b.is("nsm-physical") && b.value("module").is_none() {
            assert!(
                n > 0 && blocks[n - 1].file == b.file && blocks[n - 1].is("nsm"),
                "{at}: an nsm-physical block is the physical file of the nsm block right before it"
            );
            if let Some(file) = b.value("file") {
                let real = fs::read_to_string(root().join(file)).expect("the named file exists");
                assert!(same(&b.text, &real), "{at}: the block differs from {file}");
            }
        }
        if b.is("csv") && b.has("fails") {
            let file = b.value("file").expect("a csv block needs file=");
            let mut set = std_set().clone();
            let family = Path::new(file).file_stem().unwrap().to_str().unwrap();
            set.catalogs.push(netsmith_semantics::CatalogFile {
                family: family.to_string(),
                name: file.to_string(),
                text: format!("{}\n", b.text),
                origin: netsmith_semantics::CatalogOrigin::Project,
            });
            let checked = netsmith_semantics::check(&set, &netsmith_pipeline::std_lib::options());
            assert!(!checked.is_ok(), "{at}: this file should not load and it does");
            compare(text_after(&blocks, n + 1, b), "messages", &at, checked.render());
            continue;
        }
        if !b.is("nsm") {
            continue;
        }
        ran += 1;
        if let Some(file) = b.value("file") {
            let real = fs::read_to_string(root().join(file)).expect("the named file exists");
            assert!(same(&b.text, &real), "{at}: the block differs from {file}");
        }
        // The physical file of this block, if the block after it is one; the message block
        // follows it.
        let physical = blocks
            .get(n + 1)
            .filter(|next| next.file == b.file && next.is("nsm-physical") && next.value("module").is_none());
        with_physical += usize::from(physical.is_some());
        let after = n + 1 + usize::from(physical.is_some());
        let set = b.value("catalogs").unwrap_or("");
        assert!(
            set.is_empty() || sets.contains(set),
            "{at}: there is no csv block in the set `{set}`"
        );
        let folder = Folder::new(&b.text, &blocks, set, physical.map(|p| p.text.as_str()));
        // A block with several checks (`warns notes`) has one ```text block for each, in the
        // order the checks are made.
        let mut taken = 0;
        let mut next_text = || {
            taken += 1;
            text_after(&blocks, after + taken - 1, b)
        };

        if b.has("fails") {
            match folder.build(true) {
                Ok(_) => wrong.borrow_mut().push(format!("{at}: this block should fail and it builds")),
                Err(message) => compare(next_text(), "messages", &at, message),
            }
        } else if b.has("solve") {
            let built = match folder.build(true) {
                Ok(built) => built,
                Err(e) => {
                    wrong.borrow_mut().push(format!("{at}: should build:\n{e}"));
                    continue;
                }
            };
            let warnings: Vec<String> = built
                .boards
                .iter()
                .flat_map(|x| x.guideline_warnings())
                .collect();
            if b.has("warns") {
                if warnings.is_empty() {
                    wrong.borrow_mut().push(format!("{at}: this block should warn and does not"));
                } else {
                    compare(next_text(), "warnings", &at, warnings.join("\n"));
                }
            }
            if b.has("notes") {
                let notes: Vec<String> = built
                    .boards
                    .iter()
                    .flat_map(|x| x.notes.iter())
                    .filter(|n| n.contains("a lower bound"))
                    .cloned()
                    .collect();
                if notes.is_empty() {
                    wrong.borrow_mut().push(format!("{at}: this block should say a net is not sized and does not"));
                } else {
                    compare(next_text(), "notes", &at, notes.join("\n"));
                }
            }
            if b.has("place") {
                let libraries = Libraries::sample();
                let findings: Vec<String> = built
                    .boards
                    .iter()
                    .flat_map(|x| placement_findings(&x.design, &libraries))
                    .collect();
                if b.has("refused") {
                    if findings.is_empty() {
                        wrong.borrow_mut().push(format!("{at}: this block should be refused by the placement check and is not"));
                    } else {
                        compare(next_text(), "findings", &at, findings.join("\n"));
                    }
                } else if !findings.is_empty() {
                    wrong.borrow_mut().push(format!("{at}: this block should place cleanly:\n{}", findings.join("\n")));
                }
            }
            if b.has("report") {
                let report: String = built.boards.iter().map(|x| x.report.clone()).collect();
                compare(next_text(), "report", &at, report);
            }
        } else {
            match folder.sources() {
                Err(e) => wrong.borrow_mut().push(format!("{at}: the sources do not read: {e}")),
                Ok((sources, _)) => {
                    let checked = netsmith_semantics::check(&sources, &netsmith_pipeline::std_lib::options());
                    if !checked.is_ok() {
                        wrong.borrow_mut().push(format!("{at}: should check:\n{}", checked.render()));
                    }
                }
            }
        }
    }
    if every_chapter() {
        assert!(ran >= 20, "the guide runs only {ran} examples");
        assert!(
            with_physical >= 5,
            "the guide runs only {with_physical} examples with a physical file"
        );
    }
    if bless {
        write_back(&rewrites.borrow());
    }
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// The guide's examples are what the linter asks a source to be (issue #1104): each complete
/// example lints with no finding, and one that shows a rule (` lints `) has the findings the
/// guide prints after it.
#[test]
fn every_complete_example_lints_as_the_guide_says() {
    let blocks = guide_blocks();
    let bless = std::env::var_os("GUIDE_BLESS").is_some();
    let mut rewrites: Vec<(String, usize, usize, String)> = Vec::new();
    let mut wrong = Vec::new();
    for (n, b) in blocks.iter().enumerate() {
        if !chosen(&b.file) || !b.is("nsm") || b.has("fails") || b.value("module").is_some() {
            continue;
        }
        let at = b.at();
        let physical = blocks
            .get(n + 1)
            .filter(|next| next.file == b.file && next.is("nsm-physical") && next.value("module").is_none());
        let folder = Folder::new(
            &b.text,
            &blocks,
            b.value("catalogs").unwrap_or(""),
            physical.map(|p| p.text.as_str()),
        );
        let Ok((sources, module)) = folder.sources() else {
            continue;
        };
        let options = netsmith_pipeline::std_lib::options();
        let project = netsmith_lint::Project {
            sources: &sources,
            options: &options,
            files: vec![module],
            whole: false,
            // The listed exception (the module's header): an example is no whole design.
            off: if b.has("lints") {
                Default::default()
            } else {
                [netsmith_lint::Rule::UnusedDefinition].into()
            },
        };
        let found = match netsmith_lint::lint(&project) {
            Ok(found) => found,
            // A block that does not check is the other test's to judge.
            Err(_) => continue,
        };
        let lines = found
            .iter()
            .map(|l| l.render())
            .collect::<Vec<_>>()
            .join("\n");
        if b.has("lints") {
            let next = text_after(&blocks, n + 1 + usize::from(physical.is_some()), b);
            if lines.is_empty() {
                wrong.push(format!("{at}: this block should have a finding of the linter and has none"));
            } else if bless {
                rewrites.push((next.file.clone(), next.body.0, next.body.1, lines));
            } else if !same(&next.text, &lines) {
                wrong.push(format!("{at}: the findings differ.\n--- guide\n{}\n--- tool\n{lines}", next.text));
            }
        } else if !lines.is_empty() {
            wrong.push(format!("{at}: the linter finds (mark the block `lints` if it shows them):\n{lines}"));
        }
    }
    if bless {
        write_back(&rewrites);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// The guide's examples are in the layout `netsmith project fmt` writes (issue #1103): each
/// complete example that parses is formatted, an ` ```nsm ` block by the language's formatter
/// and an ` ```nsm-physical ` one by the physical file's. `GUIDE_BLESS=1` formats them in place;
/// the messages of a ` fails ` block then move with it, and a second run with `GUIDE_BLESS=1`
/// writes them again.
#[test]
fn every_complete_example_is_formatted() {
    let bless = std::env::var_os("GUIDE_BLESS").is_some();
    let mut rewrites: Vec<(String, usize, usize, String)> = Vec::new();
    let mut wrong = Vec::new();
    for b in guide_blocks() {
        if !chosen(&b.file) {
            continue;
        }
        let text = format!("{}\n", b.text);
        let formatted = if b.is("nsm") {
            match netsmith_syntax::format::format(&text) {
                Ok(formatted) => formatted,
                // A block that shows a mistake of syntax is not the formatter's.
                Err(netsmith_syntax::format::FormatError::Parse(_)) => continue,
                Err(e) => {
                    wrong.push(format!("{}: {e}", b.at()));
                    continue;
                }
            }
        } else if b.is("nsm-physical") {
            match netsmith_lang::format(&text) {
                Ok(formatted) => formatted,
                Err(netsmith_lang::FormatError::Parse(_)) => continue,
                Err(e) => {
                    wrong.push(format!("{}: {e}", b.at()));
                    continue;
                }
            }
        } else {
            continue;
        };
        if formatted == text {
            continue;
        }
        if bless {
            rewrites.push((b.file.clone(), b.body.0, b.body.1, formatted));
        } else {
            wrong.push(format!(
                "{}: not formatted (`GUIDE_BLESS=1` formats it).\n--- guide\n{text}--- formatted\n{formatted}",
                b.at()
            ));
        }
    }
    if bless {
        write_back(&rewrites);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// `docs/LANGUAGE.md` links every page of the spec (`docs/spec/NN-*.md`) and then every chapter
/// of the guide, each once, in the order of the file names.
#[test]
fn the_index_links_every_chapter_in_order() {
    let index = fs::read_to_string(root().join("docs/LANGUAGE.md")).expect("docs/LANGUAGE.md exists");
    let linked = |folder: &str| -> Vec<String> {
        index
            .lines()
            .filter_map(|l| l.split(&format!("]({folder}/")).nth(1))
            .filter_map(|rest| rest.strip_suffix(')'))
            .map(str::to_string)
            .collect()
    };
    let files: Vec<String> = chapters()
        .iter()
        .map(|(path, _)| path.trim_start_matches("docs/language/").to_string())
        .collect();
    assert_eq!(
        linked("language"),
        files,
        "docs/LANGUAGE.md must link each file of docs/language/ once, in the order of the file names"
    );
    let pages: Vec<String> = netsmith_testkit::spec_pages()
        .iter()
        .map(|(path, _)| path.trim_start_matches("docs/spec/").to_string())
        .collect();
    assert_eq!(
        linked("spec"),
        pages,
        "docs/LANGUAGE.md must link each page of docs/spec/ once, in the order of the file names"
    );
    let first = |folder: &str| index.find(&format!("]({folder}/")).unwrap();
    assert!(first("spec") < first("language"), "the spec's pages come first");
}

fn anchors(markdown: &str) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut inside = false;
    let mut out = Vec::new();
    for line in markdown.lines() {
        if line.starts_with("```") {
            inside = !inside;
        } else if !inside
            && line.starts_with('#')
            && let Some(heading) = line.trim_start_matches('#').strip_prefix(' ')
        {
            let slug: String = heading
                .trim()
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
                .map(|c| if c == ' ' { '-' } else { c })
                .collect();
            let n = seen.entry(slug.clone()).or_insert(0);
            out.push(if *n == 0 { slug } else { format!("{slug}-{n}") });
            *n += 1;
        }
    }
    out
}

/// A link of the guide that goes to a file or a heading lands: the guide is a file for each
/// chapter, so a link to a heading of another chapter names that chapter's file
/// (`04-members.md#heading`), and a bare `#heading` must be in the file it is written in.
#[test]
fn every_link_of_the_guide_lands() {
    let mut pages = chapters();
    pages.push((
        "docs/LANGUAGE.md".to_string(),
        fs::read_to_string(root().join("docs/LANGUAGE.md")).expect("docs/LANGUAGE.md exists"),
    ));
    for (file, text) in &pages {
        let dir = Path::new(file).parent().unwrap();
        let mut inside = false;
        for (n, line) in text.lines().enumerate() {
            if line.starts_with("```") {
                inside = !inside;
                continue;
            }
            if inside {
                continue;
            }
            for target in line.split("](").skip(1).filter_map(|r| r.split(')').next()) {
                if target.contains("://") || target.starts_with("mailto:") {
                    continue;
                }
                let at = format!("{file}:{}", n + 1);
                let (path, anchor) = match target.split_once('#') {
                    Some((path, anchor)) => (path, Some(anchor)),
                    None => (target, None),
                };
                let (to, to_text) = if path.is_empty() {
                    (file.clone(), text.clone())
                } else {
                    let to = dir.join(path);
                    let read = fs::read_to_string(root().join(&to))
                        .unwrap_or_else(|e| panic!("{at}: the link ({target}) goes nowhere: {e}"));
                    (to.display().to_string(), read)
                };
                if let Some(anchor) = anchor {
                    assert!(
                        anchors(&to_text).iter().any(|a| a == anchor),
                        "{at}: {to} has no heading #{anchor} (a heading of another chapter is linked as `NN-topic.md#heading`)"
                    );
                }
            }
        }
    }
}

/// The standard library definitions, as `std::parts::passive::Resistor`.
fn std_definitions() -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "nsm") {
                out.push(path);
            }
        }
    }
    let std_dir = root().join(netsmith_pipeline::std_lib::STD_DIR);
    let mut files = Vec::new();
    walk(&std_dir, &mut files);
    let mut names = Vec::new();
    for file in files {
        let module = file
            .strip_prefix(&std_dir)
            .unwrap()
            .with_extension("")
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("::");
        for line in fs::read_to_string(&file).unwrap().lines() {
            for kind in [
                "part ",
                "interface ",
                "module ",
                "board ",
                "system ",
                "enum ",
                "generic ",
            ] {
                if let Some(rest) = line.strip_prefix(kind) {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    names.push(format!("std::{module}::{name}"));
                }
            }
        }
    }
    names.sort();
    names
}

#[test]
fn the_catalogue_lists_every_standard_library_definition_and_nothing_else() {
    let guide = guide();
    let real = std_definitions();
    assert!(real.len() >= 10, "found only {real:?}");
    for path in &real {
        assert!(
            guide.contains(&format!("`{path}`")),
            "docs/language/ does not list `{path}` in the catalogue"
        );
    }
    // Every `std::a::b::Name` the guide puts in backticks is a real definition.
    for span in guide.split('`').skip(1).step_by(2) {
        let upper = span
            .rsplit("::")
            .next()
            .and_then(|s| s.chars().next())
            .is_some_and(|c| c.is_uppercase());
        if span.starts_with("std::") && span.matches("::").count() >= 2 && upper {
            assert!(
                real.iter().any(|r| r == span),
                "docs/language/ mentions `{span}`, which is not in std"
            );
        }
    }
}

// ---- skills ----------------------------------------------------------------------

fn skill_dirs() -> Vec<PathBuf> {
    let dir = root().join(".agents/skills");
    let mut dirs: Vec<PathBuf> = fs::read_dir(&dir)
        .expect(".agents/skills exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

#[test]
fn each_skill_is_a_well_formed_agent_skill() {
    let dirs = skill_dirs();
    assert!(dirs.len() >= 10, "found only {dirs:?}");
    for dir in dirs {
        let dir_name = dir.file_name().unwrap().to_string_lossy().to_string();
        let text = fs::read_to_string(dir.join("SKILL.md"))
            .unwrap_or_else(|e| panic!("{dir_name}/SKILL.md: {e}"));
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("---"), "{dir_name}: frontmatter first");
        let front: Vec<&str> = lines.by_ref().take_while(|l| *l != "---").collect();
        let field = |key: &str| {
            front
                .iter()
                .find_map(|l| l.strip_prefix(key).and_then(|v| v.strip_prefix(": ")))
                .unwrap_or_else(|| panic!("{dir_name}: no `{key}` in the frontmatter"))
        };
        assert_eq!(field("name"), dir_name, "the name must match its directory");
        assert!(
            dir_name.starts_with("netsmith-"),
            "{dir_name}: a skill is netsmith-* (for a project) or netsmith-dev-* (for netsmith)"
        );
        assert!(
            dir_name.len() <= 64
                && dir_name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{dir_name}: not a valid skill name"
        );
        let description = field("description");
        assert!(
            (20..=1024).contains(&description.len()),
            "{dir_name}: the description is {} characters",
            description.len()
        );
        assert!(
            description.contains("Use when") || description.contains("use when"),
            "{dir_name}: the description must say when to use the skill"
        );
    }
}

#[test]
fn claude_code_finds_the_skills_through_a_relative_symlink() {
    let link = root().join(".claude/skills");
    let target = fs::read_link(&link).expect(".claude/skills is a symlink");
    assert_eq!(target, Path::new("../.agents/skills"));
    assert!(link.join("netsmith-dev-verify/SKILL.md").exists());
}
