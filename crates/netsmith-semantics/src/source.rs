//! The files a check reads ([`SourceSet`]), and the files its diagnostics point into
//! ([`Sources`], [`At`]).

use std::collections::BTreeMap;
use std::fmt;

use netsmith_syntax::{LineIndex, Span};

/// A module's path: `std::parts::passive`, `proof::env`, `src::power` (page 13, 4.1.1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ModulePath(pub Vec<String>);

impl ModulePath {
    /// `"proof::env"` to its segments.
    pub fn parse(path: &str) -> ModulePath {
        ModulePath(path.split("::").map(str::to_string).collect())
    }

    pub fn segments(&self) -> &[String] {
        &self.0
    }
}

impl fmt::Display for ModulePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("::"))
    }
}

/// A file's text, with the name a diagnostic shows for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The display name: a path, as the user would write it.
    pub name: String,
    pub text: String,
}

/// Where a catalog file comes from (page 08, 4.2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogOrigin {
    /// Shipped with netsmith.
    Std,
    /// The project's `catalogs/` folder.
    Project,
}

/// A catalog's CSV file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogFile {
    /// The family: the file's name without `.csv` (`resistor`).
    pub family: String,
    /// The display name, `catalogs/resistor.csv`.
    pub name: String,
    pub text: String,
    pub origin: CatalogOrigin,
}

/// Every file a check reads. `check` does no disk IO; a caller (or a test helper) builds the
/// set from a folder.
#[derive(Debug, Clone, Default)]
pub struct SourceSet {
    /// `std::…`, `proof::…`, `src::…`, `<dep>::…`
    pub modules: BTreeMap<ModulePath, SourceFile>,
    pub catalogs: Vec<CatalogFile>,
    /// `netsmith.toml`
    pub manifest: Option<SourceFile>,
}

/// A file of [`Sources`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

impl FileId {
    /// The empty file that built-in definitions and members point at.
    pub const BUILTIN: FileId = FileId(0);

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A place in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct At {
    pub file: FileId,
    pub span: Span,
}

impl At {
    pub fn new(file: FileId, span: Span) -> At {
        At { file, span }
    }

    /// The place of a built-in.
    pub fn builtin() -> At {
        At::new(FileId::BUILTIN, Span::default())
    }
}

#[derive(Debug, Clone)]
struct Entry {
    name: String,
    text: String,
    lines: LineIndex,
}

/// The files a check's diagnostics point into: every module, catalog file and the manifest,
/// and [`FileId::BUILTIN`] first.
#[derive(Debug, Clone)]
pub struct Sources {
    files: Vec<Entry>,
}

impl Default for Sources {
    fn default() -> Self {
        Self::new()
    }
}

impl Sources {
    pub fn new() -> Sources {
        let mut sources = Sources { files: Vec::new() };
        sources.add("<built-in>", "");
        sources
    }

    pub fn add(&mut self, name: &str, text: &str) -> FileId {
        let id = FileId(self.files.len() as u32);
        self.files.push(Entry {
            name: name.to_string(),
            text: text.to_string(),
            lines: LineIndex::new(text),
        });
        id
    }

    pub fn name(&self, file: FileId) -> &str {
        &self.files[file.index()].name
    }

    pub fn text(&self, file: FileId) -> &str {
        &self.files[file.index()].text
    }

    /// The text `at` covers.
    pub fn snippet(&self, at: At) -> &str {
        at.span.text(self.text(at.file))
    }

    /// The 1-based line and column of the start of `at`.
    pub fn line_col(&self, at: At) -> (usize, usize) {
        let e = &self.files[at.file.index()];
        e.lines.line_col(&e.text, at.span.start)
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}
