//! Pins left open and pins that must stay open (05 4.6; 07 4.1.5; 12 2.2; design 3.2):
//! a part or contract pin whose effective kind must be joined, and that is not joined, not
//! `may_float` and not `unused`; and a `no_connect` pin that is joined.
//!
//! Rules: rows 4, 5 and 6 of design 1.2.
//!
//! This file belongs to EP2 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Reports every pin left open that must be joined, and every joined `no_connect` pin, once
/// per board.
pub(crate) fn check(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _oracle: &dyn Oracle) {}
