//! Catalogs (page 08; WP14): which part reads each family, and a catalog's typed rows.

use crate::ids::DefId;
use crate::ir::{Place, Supplier, Value};
use crate::source::{At, FileId};

/// `order (...) from "resistor"`: the part that reads the family, its header, its files.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogDecl {
    pub family: String,
    pub part: DefId,
    /// The header's members, in order: the files' columns before `source`.
    pub columns: Vec<Place>,
    /// Std's file first, then the project's.
    pub files: Vec<FileId>,
    /// The order table.
    pub at: At,
}

/// A row of a catalog file, typed by its part's header (`rows::load_rows`).
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogRow {
    pub file: FileId,
    /// The 1-based line of the row in its file.
    pub line: usize,
    /// A value per column; `None` for an empty cell of an optional member.
    pub cells: Vec<Option<Value>>,
    pub source: String,
    pub suppliers: Vec<Supplier>,
}
