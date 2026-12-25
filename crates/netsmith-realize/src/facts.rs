//! The part facts (P3 3.1): each part's `.height`, `.standoff` and `.pin_protrusion` as the
//! design's `heights`, `standoffs` and `protrusions`, which the height limits, the case-fit
//! check, the placer and the 3D view read.
//!
//! - **A fact not given is not listed** (P3 3.1.2): a part with no `.height` has no entry in
//!   `heights`, so a check that needs one names it (`height_unchecked`, `case_unchecked`),
//!   never takes it as zero. A `.standoff` of `0mm`, the built-in default, is not listed
//!   either: the design file leaves it out, as the old road does.
//! - **A range** is read at its worst case for the checks: a height and a protrusion at the
//!   most, a standoff at the least (the gap under the body is the smallest). The spec states
//!   one length; the reading is logged for the owner's review
//!   (`docs/research/checker-open-questions.md`, 2026-12-25).
//! - **Where it comes from.** A height that the picked row gives alone (no statement narrows
//!   it) is listed in [`crate::Realized::row_heights`], so a report can say the figure is a
//!   catalog row's. A protrusion's `source` is the line of the statement that narrows it,
//!   when one does.
//!
//! A length is in metres in the solve and in millimetres in the design.

use netsmith_core::{Features, PartHeight, PartStandoff, PinProtrusion};
use netsmith_elaborate::model::{InstId, Slotted};
use netsmith_resolve::Settled;

use crate::Cx;
use crate::model::PartTable;

/// Fills the part facts of `features`, in the table's order, and returns the paths whose
/// height is the picked row's alone.
pub(crate) fn facts(cx: &Cx<'_>, table: &PartTable, features: &mut Features) -> Vec<String> {
    let program = cx.program();
    let mut row_heights = Vec::new();
    for row in &table.rows {
        let inst = row.part.inst;
        if let Some((_, hi)) = length(cx, inst, "height") {
            features.heights.push(PartHeight {
                path: row.path.clone(),
                height: hi,
            });
            if cx.resolved.from_row_alone(program, inst, "height") {
                row_heights.push(row.path.clone());
            }
        }
        if let Some((lo, _)) = length(cx, inst, "standoff")
            && lo > 0.0
        {
            features.standoffs.push(PartStandoff {
                path: row.path.clone(),
                standoff: lo,
            });
        }
        if let Some((_, hi)) = length(cx, inst, "pin_protrusion") {
            features.protrusions.push(PinProtrusion {
                path: row.path.clone(),
                length: hi,
                source: stated_at(cx, inst, "pin_protrusion").unwrap_or_default(),
            });
        }
    }
    row_heights
}

/// The built-in length `name` of `inst` in millimetres, its least and its most, when it is
/// given: a range with both ends finite.
fn length(cx: &Cx<'_>, inst: InstId, name: &str) -> Option<(f64, f64)> {
    let Some(Settled::Num(b)) = cx.resolved.settled_builtin(cx.program(), inst, name) else {
        return None;
    };
    let (lo, hi) = (b.outer.lo, b.outer.hi);
    (lo.is_finite() && hi.is_finite()).then_some((lo * 1000.0, hi * 1000.0))
}

/// The line of the project's source that narrows the built-in `name` of `inst`
/// (`main.nsm:12`), when a statement does.
fn stated_at(cx: &Cx<'_>, inst: InstId, name: &str) -> Option<String> {
    let program = cx.program();
    let board = cx.board();
    let i = board.inst(inst);
    let m = program
        .def(i.def)
        .members
        .iter()
        .position(|m| m.name == name)?;
    let Slotted::Value(slot) = i.members.get(m)? else {
        return None;
    };
    let class = board.class(board.slot(*slot).class);
    let rel = class.narrowings.first()?;
    let at = board.relations[rel.index()].written.at;
    if at.file == netsmith_semantics::source::FileId::BUILTIN {
        return None;
    }
    let sources = cx.sources();
    Some(format!(
        "{}:{}",
        sources.name(at.file),
        sources.line_col(at).0
    ))
}
