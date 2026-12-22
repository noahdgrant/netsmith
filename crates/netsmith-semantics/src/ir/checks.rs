//! Checks and acceptances (page 09; WP10) and cases (page 14, 4.1; WP13).

use crate::diag::Severity;
use crate::ir::{Place, Stmt, TExpr};
use crate::source::At;

/// `check [name:] COND else SEVERITY "MESSAGE"`
#[derive(Debug, Clone, PartialEq)]
pub struct CheckDecl {
    pub name: Option<String>,
    /// Where the name is written.
    pub name_at: Option<At>,
    pub severity: Severity,
    pub cond: TExpr,
    pub message: Template,
    pub at: At,
}

/// A message or label with its `{expr}` parts typed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Template {
    pub pieces: Vec<TemplatePiece>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TemplatePiece {
    Text(String),
    Expr(TExpr),
    /// `{self}`: the instance the check is of.
    SelfRef,
}

/// `accept .reg.no_dcr_limit "reason"`
#[derive(Debug, Clone, PartialEq)]
pub struct Accept {
    /// The instance whose check is accepted.
    pub target: Place,
    /// The check's name.
    pub check: String,
    /// Where the check's name is written.
    pub check_at: At,
    pub reason: String,
    pub at: At,
}

/// `case backup { .usb.on &= false }`
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub name: String,
    pub body: Vec<Stmt>,
    pub at: At,
}
