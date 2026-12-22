//! What a run records about the choices it reached. This file belongs to EP0, then EP6
//! (wave D); the types of a choice are `crate::choices`.

use crate::choices::ChoiceKey;

/// The keys a run read from its `Choices`, and those it reached that `Choices` left open: what
/// the cache keys a finished run by (EP6).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChoicesRead {
    pub read: Vec<ChoiceKey>,
    pub open: Vec<ChoiceKey>,
}
