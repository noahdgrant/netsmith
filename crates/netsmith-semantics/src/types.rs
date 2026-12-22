//! Types (page 02 and 12; 04 4.5.2; 05 4.2.2): `ast::Type` to [`Ty`]: value types, unit
//! expressions, `Pin` with its kind and facts, enums, `{Enum}`, groups with their count,
//! curves, offer types; where `own` and `optional` may be written.
//!
//! WP3 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::check::Cx;
use crate::ids::DefId;
use crate::ir::Ty;
use crate::source::FileId;

/// The type `ty` written in `file`, inside the definition `def` (whose parameters it may
/// name); `Ty::Error` (with its error reported) when it does not resolve.
#[allow(dead_code)] // WP3 fills it and calls it from members.rs; WP4 and WP9 call it
pub(crate) fn lower_type(_cx: &mut Cx, _file: FileId, _def: Option<DefId>, _ty: &ast::Type) -> Ty {
    Ty::Error
}
