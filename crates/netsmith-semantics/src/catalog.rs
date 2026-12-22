//! Catalogs (page 08, 4.1–4.2 and 4.5; 13 4.6): which part reads each family, the CSV
//! header line against the order header, `source` and the supplier columns, one part per
//! catalog, a file of no catalog, two project files for one family. Rows are `rows.rs`.
//!
//! WP14 fills this file. The stubs have their final signatures and do nothing.

use crate::check::{Asts, Cx};

/// Fills `Program::catalogs` from the order tables, and checks every catalog file's header.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}
