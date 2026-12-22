//! Rendering (09 4.5; 12 4.1.5): `{expr}` as its range with units, or `(not known)`; `{self}`
//! as `Board.path`; and every part's `.label` over its picked row.
//!
//! This file belongs to P9 (wave D). The stub is its entry point, with its final signature.

use std::collections::BTreeMap;

use netsmith_elaborate::model::{Board, InstId};

use crate::Cx;
use crate::model::Graph;
use crate::search::dfs::Found;

/// Each part's `.label`, rendered over what the search found.
pub(crate) fn labels(
    _cx: &mut Cx<'_>,
    _board: &Board,
    _graph: &Graph,
    _found: &Found,
) -> BTreeMap<InstId, String> {
    BTreeMap::new()
}
