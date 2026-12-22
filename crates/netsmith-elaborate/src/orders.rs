//! Orders (07 4.3; 08): one per part instance or group, with its column slots, where its rows
//! are, and the pins that exist only in some packages (07 4.1.3).
//!
//! This file belongs to EP4 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle};

/// Fills `cx.board.orders`.
pub(crate) fn build(_cx: &mut Cx<'_>, _oracle: &dyn Oracle) {}
