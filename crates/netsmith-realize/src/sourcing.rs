//! Where each part comes from (design 1.3, `Sourcing`): its manufacturer and part number, from
//! its pick or its settled `.mpn` and `.manufacturer`, the picked row's suppliers, and its
//! `.assembly` and `.fitted`. This file belongs to W1; until it lands it is a stub.

use crate::model::PartTable;
use crate::{Cx, Sourcing};

/// One [`Sourcing`] per row of `table`, in its order.
pub(crate) fn sourcing(_cx: &mut Cx<'_>, _table: &PartTable) -> Vec<Sourcing> {
    Vec::new()
}
