//! The features read from values alone (design 1.3, `Features`): `not_fitted`, the parts whose
//! `.fitted` is settled `false`, and `hand_fitted`, those whose `.assembly` is `Hand` or
//! `None`. This file belongs to W3.
//!
//! A value that is not settled to one (`Settled::Either`) says neither: the part is fitted and
//! the board house assembles it, as the built-in defaults say (12 2.1). A tune range has no
//! source in the reset language, so `NotFitted::tune` is `None`.

use netsmith_core::{Assembly, Features, NotFitted};
use netsmith_resolve::Settled;

use crate::Cx;
use crate::model::PartTable;

/// Fills the plain features of `features`: both lists in the table's order, which is the
/// natural order of the parts' paths.
pub(crate) fn plain(cx: &mut Cx<'_>, table: &PartTable, features: &mut Features) {
    let program = cx.program();
    for row in &table.rows {
        let inst = row.part.inst;
        let fitted = cx.resolved.settled_builtin(program, inst, "fitted");
        if fitted.as_ref().and_then(Settled::bool) == Some(false) {
            features.not_fitted.push(NotFitted {
                refdes: row.refdes.clone(),
                tune: None,
            });
        }
        if matches!(
            assembly(cx, inst),
            Some(Assembly::Hand) | Some(Assembly::None)
        ) {
            features.hand_fitted.push(row.path.clone());
        }
    }
}

/// Who assembles the part `inst`, when its `.assembly` is settled to one variant.
fn assembly(cx: &Cx<'_>, inst: netsmith_elaborate::model::InstId) -> Option<Assembly> {
    let program = cx.program();
    let (e, v) = cx
        .resolved
        .settled_builtin(program, inst, "assembly")?
        .variant()?;
    Assembly::from_variant(&program.enum_(e).variants[v.index()].name)
}
