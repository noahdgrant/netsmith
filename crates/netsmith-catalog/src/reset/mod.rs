//! The catalog tools on the reset road (`docs/research/switch-plan.md` 2.7): `catalog refresh`,
//! `catalog age` and `catalog add` over catalog files of page 08's format, which `--reset`
//! chooses until the switch makes it the default.
//!
//! - **The format** (08 2, 4.5): the first line names the order header's members without their
//!   dot, then `source`, then the supplier columns the file uses (`lcsc`, `lcsc_class`,
//!   `digikey`, `mouser`). A row's supplier codes are its own cells: there is no offers file,
//!   and no `name`, `label`, `price`, `stock`, `date`, `checked`, `notes` or `height` column. A
//!   file with a member column after `source` is the old format's (`data/jlcpcb/catalog/`), and
//!   the reset road refuses it with what to read instead ([`RowFile::read`]).
//! - **A refresh** ([`refresh`]) checks each row's `lcsc` code against LCSC's record, as the old
//!   road checks an offer: the manufacturer's number against `mpn`, the package against
//!   `package`. It writes nothing: the row has no `checked` cell, and price and stock are in no
//!   file of the source (08 4.5.3). LCSC's answers stay in the refresh's cache.
//! - **The age of a price** ([`age`]) is the supply provider's alone: a row has no `date`.
//! - **A row added** ([`add`], [`add_from`]) carries its supplier codes inline and is checked
//!   against its family's part before it is written ([`RowCheck`]): what the record cannot give
//!   is listed to fill, and anything else wrong refuses the row.
//!
//! Nothing here reads the old checker, solver or design stage: a row is checked by
//! `netsmith-semantics`, the reset road's checker.

mod add;
mod refresh;

pub use add::{RowCheck, add, add_from};
pub use refresh::{NOTICE, age, refresh, render_summary};

use std::fs;

use crate::refresh::Target;
use crate::refresh::csvfile::CsvFile;

/// std's catalogs in the netsmith repository on the reset road (`std/README.md`); at the
/// switch they become `std/catalogs`.
pub const STD_DIR: &str = "std/catalogs";

/// std's catalogs, embedded by `build.rs`: each file of [`STD_DIR`] by its family (`resistor`)
/// and its text.
pub const STD_CATALOGS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/std_catalogs.rs"));

/// The suppliers a row may give a code of, in the order a row's offer is chosen (08 4.5.1, the
/// columns `netsmith-semantics` reads).
pub const SUPPLIERS: [&str; 3] = ["lcsc", "digikey", "mouser"];

/// The class column of the supplier that sorts its parts (08 4.5.1).
pub const LCSC_CLASS: &str = "lcsc_class";

/// Whether `column` is one of the supplier columns that follow `source`.
pub fn is_supplier_column(column: &str) -> bool {
    SUPPLIERS.contains(&column) || column == LCSC_CLASS
}

/// A catalog file of page 08's format, read for a refresh, an age or an added row.
pub struct RowFile {
    pub target: Target,
    pub(crate) file: CsvFile,
    pub header: Vec<String>,
}

/// One row as the tools read it: the cells they need, by column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The family: the file's name without `.csv`.
    pub family: String,
    /// The file as messages name it, and the row's 1-based line.
    pub file: String,
    pub line: usize,
    pub mpn: Option<String>,
    pub manufacturer: Option<String>,
    pub package: Option<String>,
    /// Each supplier's code the row gives, in the order of [`SUPPLIERS`].
    pub offers: Vec<(&'static str, String)>,
}

impl Row {
    /// The row's code at `supplier`.
    pub fn offer(&self, supplier: &str) -> Option<&str> {
        self.offers
            .iter()
            .find(|(s, _)| *s == supplier)
            .map(|(_, sku)| sku.as_str())
    }
}

impl RowFile {
    /// Reads `target`, refusing a file that is not of page 08's format.
    pub fn read(target: &Target) -> Result<RowFile, String> {
        let text = fs::read_to_string(&target.path)
            .map_err(|e| format!("{}: {e}", target.path.display()))?;
        RowFile::parse(target.clone(), text)
    }

    /// `text` as the file `target`.
    pub fn parse(target: Target, text: String) -> Result<RowFile, String> {
        let file = CsvFile::parse(&target.shown, text)?;
        if file.is_empty() {
            return Err(format!(
                "{}: the file is empty; the first line names the columns",
                target.shown
            ));
        }
        let header = file.header();
        check_format(&target.shown, &header)?;
        Ok(RowFile {
            target,
            file,
            header,
        })
    }

    /// The column called `name`.
    pub fn column(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|h| h == name)
    }

    /// The text as read.
    pub fn text(&self) -> &str {
        self.file.text()
    }

    /// Every row, in the order of the file. A row with more cells than the header is refused
    /// (the checker's `08-row-cells`); a row with fewer leaves the others empty.
    pub fn rows(&self) -> Result<Vec<Row>, String> {
        let cell = |record: usize, name: &str| {
            self.column(name)
                .filter(|&c| c < self.file.width(record))
                .map(|c| self.file.value(record, c).trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let mut rows = Vec::new();
        for record in 1..self.file.len() {
            if self.file.width(record) > self.header.len() {
                return Err(format!(
                    "{}:{}: the row has {} cells but the header has {}",
                    self.target.shown,
                    self.file.line(record),
                    self.file.width(record),
                    self.header.len()
                ));
            }
            rows.push(Row {
                family: self.target.catalog.clone(),
                file: self.target.shown.clone(),
                line: self.file.line(record),
                mpn: cell(record, "mpn"),
                manufacturer: cell(record, "manufacturer"),
                package: cell(record, "package"),
                offers: SUPPLIERS
                    .iter()
                    .filter_map(|s| cell(record, s).map(|sku| (*s, sku)))
                    .collect(),
            });
        }
        Ok(rows)
    }
}

/// Refuses a header that is not page 08's: one with no `source`, or with a column after it that
/// is not a supplier's (the old format ends `source,notes`). The checker holds the rest of the
/// header to the part's order header.
pub fn check_format(shown: &str, header: &[String]) -> Result<(), String> {
    let Some(source) = header.iter().position(|h| h == "source") else {
        return Err(format!(
            "{shown}: the header has no `source` column; a catalog of page 08 names the order header's members, then `source`, then its supplier columns"
        ));
    };
    if let Some(after) = header[source + 1..].iter().find(|h| !is_supplier_column(h)) {
        return Err(format!(
            "{shown}: `{after}` follows `source`, where page 08 puts only the supplier columns ({}, {LCSC_CLASS}): this is a catalog of the old language (`data/jlcpcb/catalog/`), which the reset road does not read; its catalogs are `{STD_DIR}/`",
            SUPPLIERS.join(", ")
        ));
    }
    Ok(())
}

/// The rows of every file of `targets`, in order.
pub fn rows_of(targets: &[Target]) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for target in targets {
        rows.extend(RowFile::read(target)?.rows()?);
    }
    Ok(rows)
}
