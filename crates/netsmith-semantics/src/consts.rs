//! Constants (page 01): literals to values, constant folding, open ends and tolerances.
//!
//! WP2 fills this file. The stubs have their final signatures and answer nothing.

use netsmith_syntax::Span;
use netsmith_syntax::ast::Expr;

use crate::ir::Value;

/// A range of a quantity in SI base units (kelvin for a temperature). `None` is an open end;
/// a single value is a range whose ends are equal.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConstRange {
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

/// Why a constant expression has no value, at the place it is about, in the spec's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstError {
    pub span: Span,
    pub message: String,
}

/// The value of a constant expression: `Ok(None)` when it is not a constant (it reads a
/// member, for instance), and the error when it is one that the spec refuses.
pub fn eval_const(_expr: &Expr) -> Result<Option<Value>, ConstError> {
    Ok(None)
}
