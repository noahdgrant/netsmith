//! The built-ins (page 12): the built-in members of each kind of definition, the built-in
//! enums (`AssemblyMode`, `PinKind`, `PartKind`) and `Process`, the signatures of the
//! built-in functions and questions, and the table of DC elements.
//!
//! WP3 fills this file. The stubs have their final signatures and do nothing.

use crate::check::Cx;
use crate::ir::{DcElement, DefKind};

/// A built-in member (page 12, 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BuiltinMember {
    pub name: &'static str,
}

/// Puts the built-in enums and `Process` into the program, and their ids into
/// `Program::builtins`.
pub(crate) fn install(_cx: &mut Cx) {}

/// The built-in members every definition of `kind` has.
#[allow(dead_code)] // WP3 fills it and calls it from members.rs
pub(crate) fn members(_kind: DefKind) -> &'static [BuiltinMember] {
    &[]
}

/// The built-in functions, aggregates and questions (pages 04, 10, 11 and 14), by name.
const FUNCTIONS: &[&str] = &[
    // page 11
    "min",
    "max",
    "nominal",
    "abs",
    "sqrt",
    "ln",
    "exp",
    // page 04
    "given",
    // page 10: the aggregates, then the questions
    "count",
    "sum",
    "any",
    "all",
    "connected",
    "voltage",
    "parts_on",
    "ends",
    "chain_start",
    "upstream",
    "board",
    "used",
    // page 14
    "up_at",
    "time_at",
];

/// Whether `name` is a built-in function or question (pages 10 and 11).
pub(crate) fn is_function(name: &str) -> bool {
    FUNCTIONS.contains(&name)
}

/// The DC element of a name, and its operands: each name, and whether it is optional (open
/// question 3; 14 2).
#[allow(dead_code)] // WP3 fills it; WP8 (dc.rs) calls it
pub(crate) fn dc_element(_name: &str) -> Option<(DcElement, &'static [(&'static str, bool)])> {
    None
}
