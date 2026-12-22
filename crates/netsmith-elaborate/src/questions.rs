//! The circuit questions (10 4.3; 14 4.2, the nodes only; design 3.5): `connected`,
//! `parts_on`, `ends`, `chain_start`, `upstream`, `board` and `used` over the tree and the
//! nets, and `voltage`, `up_at` and `time_at` as nodes for the engines.
//!
//! This file belongs to EP5 (wave D). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ir::{QArg, Question};

use crate::elab::{Cx, Oracle};
use crate::model::Answer;
use crate::places::Env;

/// What `question(args)`, written at `env`, answers on `cx.board`. An answer that needs the
/// inside of an open generic is `Pending`.
#[allow(dead_code)] // EP4 and EP5 call it
pub(crate) fn answer(
    _cx: &mut Cx<'_>,
    _oracle: &dyn Oracle,
    _env: &Env,
    _question: Question,
    _args: &[QArg],
) -> Answer {
    Answer::Pending(Vec::new())
}
