//! Catalog rows (page 08, 4.1), typed by their part's order header. The solve calls
//! [`load_rows`], and a CI test runs it over std's catalogs (open question 17).
//!
//! WP14 fills this file. The stubs have their final signatures and load nothing.

use crate::Checked;
use crate::diag::Diagnostic;
use crate::ir::CatalogRow;

/// Every row of the family's files, and the errors of the rows that do not load.
pub fn load_rows(_checked: &Checked, _family: &str) -> (Vec<CatalogRow>, Vec<Diagnostic>) {
    (Vec::new(), Vec::new())
}
