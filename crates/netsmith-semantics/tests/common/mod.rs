//! Helpers of the tests: source sets from folders, the proof, the spec's rules tables, and
//! checking a fragment.

use std::path::{Path, PathBuf};

use netsmith_semantics::{CatalogOrigin, Checked, Options, SourceSet, check, check_fragment};

pub fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn spec_dir() -> PathBuf {
    manifest_dir().join("../../docs/spec")
}

/// Every `.nsm` file under `dir` as a module whose path starts with `prefix`
/// (`SourceSet::from_dir`).
pub fn from_dir(dir: &Path, prefix: &str) -> SourceSet {
    SourceSet::from_dir(dir, prefix).unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()))
}

/// Every `.csv` file of `dir` as a catalog of the family of its name
/// (`SourceSet::add_catalogs`).
pub fn add_catalogs(set: &mut SourceSet, dir: &Path, origin: CatalogOrigin) {
    set.add_catalogs(dir, origin)
        .unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()));
}

/// The proof (`docs/spec/proof/*.nsm`) as the dependency `proof`, with the fixture catalogs
/// (a header and one sourced row each for `capacitor`, `resistor` and `inductor`).
pub fn proof() -> SourceSet {
    let mut set = from_dir(&spec_dir().join("proof"), "proof");
    add_catalogs(
        &mut set,
        &manifest_dir().join("tests/fixtures/proof/catalogs"),
        CatalogOrigin::Std,
    );
    set
}

/// The options of a check against the proof: `Part` is `proof::env::Part`.
pub fn proof_options() -> Options {
    Options {
        lang: netsmith_semantics::LangItems::proof(),
    }
}

/// Checks the proof.
pub fn check_proof() -> Checked {
    check(&proof(), &proof_options())
}

/// Checks a fragment with nothing beside it.
pub fn fragment(src: &str) -> Checked {
    check_fragment(src, &SourceSet::default(), &Options::default())
}

/// The messages of a check, in order.
pub fn messages(checked: &Checked) -> Vec<String> {
    checked
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect()
}

/// A row of a spec page's `### Errors` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    /// The page's file name, `01-values.md`.
    pub page: String,
    /// The 1-based line of the row.
    pub line: usize,
    /// The third column's message: its first code span without the backticks, or the whole
    /// cell when it has none.
    pub message: String,
}

/// Every row of every `### Errors` table of `docs/spec/*.md`, in the order of the pages.
pub fn table_rows() -> Vec<TableRow> {
    let mut pages: Vec<PathBuf> = std::fs::read_dir(spec_dir())
        .expect("docs/spec exists")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    pages.sort();
    let mut rows = Vec::new();
    for page in pages {
        let name = page
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let text = std::fs::read_to_string(&page).expect("a page reads");
        let mut in_errors = false;
        for (i, line) in text.lines().enumerate() {
            if line.starts_with('#') {
                in_errors = line.starts_with("###") && line.contains("Errors");
                continue;
            }
            if !in_errors || !line.starts_with('|') || line.starts_with("|---") {
                continue;
            }
            let Some(cell) = cells(line).get(3).map(|c| c.trim().to_string()) else {
                continue;
            };
            if cell == "Message" {
                continue;
            }
            rows.push(TableRow {
                page: name.clone(),
                line: i + 1,
                message: message_of(&cell),
            });
        }
    }
    rows
}

/// The cells of a table line, split at `|` outside backticks: a cell's code may hold a `|`.
fn cells(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut ticks = false;
    for c in line.chars() {
        match c {
            '`' => {
                ticks = !ticks;
                cell.push(c);
            }
            '|' if !ticks => cells.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    cells
}

/// A cell's message: "`` a `b` c ``" is "a `b` c", and "`write 'ohm'` (or ...)" is
/// "write 'ohm'".
fn message_of(cell: &str) -> String {
    if let Some(rest) = cell.strip_prefix("``")
        && let Some(end) = rest.find("``")
    {
        return rest[..end].trim().to_string();
    }
    if let Some(rest) = cell.strip_prefix('`')
        && let Some(end) = rest.find('`')
    {
        return rest[..end].to_string();
    }
    cell.to_string()
}
