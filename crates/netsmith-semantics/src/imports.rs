//! Imports (page 13, 4.2–4.3) and the names of types.
//!
//! WP1 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast::Ident;

use crate::check::{Asts, Cx};
use crate::ids::{DefId, EnumId, FnId};
use crate::source::FileId;

/// Every file's imported names, for the passes after them.
#[derive(Debug, Default)]
pub(crate) struct Imports {}

/// What a bare name in a file stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // WP1 builds it in resolve_name
pub(crate) enum Named {
    Def(DefId),
    Enum(EnumId),
    Fn(FnId),
}

/// Resolves every import, and every type name in a definition's head into its `Def`: the
/// names of `provides` (plus `Part` for a part, from `lang::run`'s item) and the bounds of
/// its parameters.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}

/// What `name` stands for in `file`: a name it defines or imports. `None` (with its error
/// reported, once) when it is neither; a built-in is not looked up here.
#[allow(dead_code)] // WP1 fills it; WP3 calls it from types.rs
pub(crate) fn resolve_name(_cx: &mut Cx, _file: FileId, _name: &Ident) -> Option<Named> {
    None
}
