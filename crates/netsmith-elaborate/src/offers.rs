//! Offers and lines (07b 4.1–4.3; design 3.5): whether each offer is used, each line's
//! candidate pins less those joined directly, and its constant `.pin` narrowing.
//!
//! Rules: row 7 of design 1.2.
//!
//! This file belongs to EP5 (wave D). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Fills `cx.board.offers` and the lines' candidates and narrowings, and reports two lines
/// left on one pin.
pub(crate) fn build(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _oracle: &dyn Oracle) {}
