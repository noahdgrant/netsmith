//! The features read from values alone (design 1.3, `Features`): `not_fitted`, the parts whose
//! `.fitted` is settled `false`, and `hand_fitted`, those whose `.assembly` is `Hand` or
//! `None`. This file belongs to W3; until it lands it is a stub.

use netsmith_core::Features;

use crate::Cx;
use crate::model::PartTable;

/// Fills the plain features of `features`.
pub(crate) fn plain(_cx: &mut Cx<'_>, _table: &PartTable, _features: &mut Features) {}
