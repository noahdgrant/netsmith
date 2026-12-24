//! What the last run that placed a board knew of its parts (P4 4.3.2, question 19 (c)): one file
//! for each board of a source, `.netsmith/parts/<stem>.<board>.toml` in the project's folder,
//! holding each part's footprint and the net of each of its pins, by the part's path
//! ([`netsmith_pcb::PartsRecord`]).
//!
//! The layout file keys an entry by the part's path and holds no net, so a part that was renamed
//! is known again only by what an earlier build knew of the old path: the same footprint, each
//! pin on the same net. `fab` and the editor write this file when they place a board whose layout
//! file has entries; a build reads it to say a rename it is certain of, and a tool that writes the
//! layout file reads it to carry the entry ([`crate::layout::tidy`]). It is a cache, never
//! committed (`.netsmith` ignores itself), and it changes no board: a clean checkout, which has
//! none, places the same board.
//!
//! A path the layout file still has an entry for, and the source no longer has, is kept from the
//! file as it was, so that the old part is still known after the build that renamed it.

use std::path::{Path, PathBuf};

use netsmith_core::Design;
use netsmith_pcb::{Layout, PartsRecord};

/// The folder of the records, in the project's folder.
pub const DIR: &str = ".netsmith/parts";

/// The record of `board` for the layout file at `layout` (`<stem>.pcb.toml`).
pub fn file(layout: &Path, board: &str) -> PathBuf {
    let kept = crate::kept_routes::KeptRoutes::beside_layout(layout);
    let board = board.replace(['/', '\\'], "-");
    kept.root
        .join(DIR)
        .join(format!("{}.{board}.toml", kept.stem))
}

/// The record of `board` beside the layout file at `layout`; empty when there is none or it
/// cannot be read (a cache that is not there changes nothing).
pub fn read(layout: &Path, board: &str) -> PartsRecord {
    std::fs::read_to_string(file(layout, board))
        .ok()
        .and_then(|text| toml::from_str::<Record>(&text).ok())
        .map(|r| r.parts)
        .unwrap_or_default()
}

/// The record's text: one table of parts, by path.
#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    #[serde(default)]
    parts: PartsRecord,
}

/// The facts of the parts of `design`, with each part's footprint as `mapping` gives it.
pub fn facts(design: &Design, mapping: &netsmith_kicad::Mapping) -> PartsRecord {
    netsmith_pcb::part_facts(design, |p| {
        (!p.is_artwork())
            .then(|| {
                mapping
                    .map_part(&p.path, &p.kind, p.package.as_deref())
                    .ok()
            })
            .flatten()
            .map(|m| m.footprint)
    })
}

/// Write the record of `design`'s board beside the layout file at `file`, whose layout as read
/// is `layout`: the parts of `design`, and from the record as it was each path that `layout` has
/// an entry for and `design` has no part at. Nothing is written when `layout` has no entry for
/// the board (no entry can go stale), or when the record already says it.
pub fn write(
    file: &Path,
    layout: &Layout,
    design: &Design,
    mapping: &netsmith_kicad::Mapping,
) -> Result<(), String> {
    let Some(table) = layout
        .boards
        .get(&design.name)
        .filter(|t| !t.parts.is_empty())
    else {
        return Ok(());
    };
    let mut parts = facts(design, mapping);
    let before = read(file, &design.name);
    for (path, was) in before.iter() {
        if table.parts.contains_key(path) && !design.parts.iter().any(|p| &p.path == path) {
            parts.entry(path.clone()).or_insert_with(|| was.clone());
        }
    }
    if parts == before {
        return Ok(());
    }
    let at = self::file(file, &design.name);
    let text = toml::to_string(&Record { parts }).map_err(|e| format!("{}: {e}", at.display()))?;
    let folder = at.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    // The cache ignores itself, whatever the project's `.gitignore` says.
    let ignore = crate::kept_routes::KeptRoutes::beside_layout(file)
        .root
        .join(".netsmith/.gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "# netsmith's cache: never committed\n*\n")
            .map_err(|e| format!("{}: {e}", ignore.display()))?;
    }
    crate::routes::write_atomic(&at, &text).map_err(|e| format!("{}: {e}", at.display()))
}
