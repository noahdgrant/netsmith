//! Typed expressions to [`IExpr`] (design 1.1 step 5): places resolved (`places::resolve`),
//! user functions inlined (11 4.5.2), aggregates expanded over the sets the tree resolves
//! (10 4.2), questions answered (`questions::answer`), and the guard of a statement in arms
//! the flow left to the solver (11 4.1.4).
//!
//! This file belongs to EP4 (wave C). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ids::DefId;
use netsmith_semantics::ir::{Arm, TExpr};

use crate::elab::{Cx, Oracle};
use crate::model::{IExpr, InstId};
use crate::places::Env;

/// `e`, a typed expression of the definition `def` written at `env`, with every place
/// resolved.
#[allow(dead_code)] // EP4 calls it
pub(crate) fn expr(
    _cx: &mut Cx<'_>,
    _oracle: &dyn Oracle,
    _env: &Env,
    _def: DefId,
    _e: &TExpr,
) -> IExpr {
    IExpr::Pending(Vec::new())
}

/// The guard of a statement inside `arms`: the conjunction of the conditions of the arms
/// whose branch is not `Taken`, or `None` when every one is.
#[allow(dead_code)] // EP4 calls it
pub(crate) fn guard(
    _cx: &mut Cx<'_>,
    _oracle: &dyn Oracle,
    _arms: &[(InstId, Arm)],
) -> Option<IExpr> {
    None
}
