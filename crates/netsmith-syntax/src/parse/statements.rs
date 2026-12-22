//! Joins, chains and the map join (page 05), `check` and `accept` (page 09), `if` and `match`
//! as statements (page 11), `for` (page 10), `case` (page 14) and `unused` (page 05).
//!
//! The statement dispatch (`stmt.rs`) calls these; it needs no change when they are written.
//!
//! - The keyword functions are called with the cursor at their word (`check`, `if`, ...), not
//!   taken.
//! - [`Parser::join_rest`] and [`Parser::chain_rest`] are called with the first operand
//!   already parsed (to `Prec::Range`) and the cursor at the `~` or `~>`, not taken.
//!
//! Each returns the statement's [`StmtKind`] (`StmtKind::Error` when it did not parse) and
//! leaves the cursor at the statement's end: a newline, `;`, the block's `}`, or the end.
//!
//! What the core offers:
//!
//! - `self.expr()`, a whole expression, and `self.expr_at(Prec::Or)`, which stops at `else`
//!   (a check's condition), `self.expr_at(Prec::Range)`, which stops at a comparison;
//! - `self.path()`, a path; it does not continue across a space before a `.`, so
//!   `except { .gnd .vdd }` is two paths;
//! - `self.text()`, a text literal; `self.block()`, a block of statements;
//! - `self.ty()`, a type (for an inline group `2 x Capacitor { ... }` in a chain);
//! - `self.ident()`, `self.eat_word(w)`, `self.at_word(w)`, `self.expect(kind, what)`,
//!   `self.skip_statement()`, `self.skip_to(closer)`, `self.brace_list(f)`;
//! - `self.relation_rest(left)`, for a statement that begins `if c then a else b <= ...`.

use super::Parser;
use crate::ast::{Expr, StmtKind};

impl Parser<'_> {
    /// `.a ~ .b`, `.a ~ .b { .x ~ .y } except { .p .q }`. At the `~`.
    pub(crate) fn join_rest(&mut self, left: Expr) -> StmtKind {
        let _ = left;
        self.not_parsed_yet("a join")
    }

    /// `.a ~> .x ~> .b`, with inline groups `2 x Capacitor { ... }`. At the first `~>`.
    pub(crate) fn chain_rest(&mut self, first: Expr) -> StmtKind {
        let _ = first;
        self.not_parsed_yet("a chain")
    }

    /// `check [name:] COND else error|warning|note "MESSAGE"`. At `check`.
    pub(crate) fn check_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("check")
    }

    /// `accept PATH.NAME "REASON"`. At `accept`.
    pub(crate) fn accept_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("accept")
    }

    /// `if c { } else if d { } else { }`. At `if`.
    pub(crate) fn if_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("if")
    }

    /// `match x { V => { }, Enum::{A, B} => { } }`. At `match`.
    pub(crate) fn match_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("match")
    }

    /// `for x in S { }`. At `for`.
    pub(crate) fn for_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("for")
    }

    /// `case NAME { }`. At `case`.
    pub(crate) fn case_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("case")
    }

    /// `unused .x`. At `unused`.
    pub(crate) fn unused_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("unused")
    }
}
