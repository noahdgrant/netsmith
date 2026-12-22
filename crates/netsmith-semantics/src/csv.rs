//! An RFC 4180 reader: quoted cells hold commas (a curve, a source).
//!
//! WP14 fills this file. The stubs have their final signatures and do nothing.

/// A line of a CSV file: its cells, and the 1-based line it starts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub line: usize,
    pub cells: Vec<String>,
}

/// The records of `text`, the header first; the error names the line of a quote left open.
#[allow(dead_code)] // WP14 fills it; catalog.rs and rows.rs call it
pub(crate) fn records(_text: &str) -> Result<Vec<Record>, (usize, String)> {
    Ok(Vec::new())
}
