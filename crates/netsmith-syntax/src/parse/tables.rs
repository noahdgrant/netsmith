//! A part's tables: pin tables (pages 07 and 07b), order codes (pages 07 and 08), offers
//! (page 07b), the DC statement (pages 07 and 14) and the support section (page 06).
//!
//! The statement dispatch (`stmt.rs`) calls these with the cursor at their word (`pins`,
//! `order`, ...), not taken; it needs no change when they are written. Each returns the
//! statement's [`StmtKind`] (`StmtKind::Error` when it did not parse) and leaves the cursor at
//! the statement's end: a newline, `;`, the block's `}`, or the end.
//!
//! What the core offers:
//!
//! - `self.cell()`, one cell of a row, where cells are separated by spaces (`3.3V +/- 2%`,
//!   `..250mV`, `1uA..5uA`, `"SOT-23-5"`, `false`); `self.peek().space_before` tells whether a
//!   space comes before the current token;
//! - `self.pin_fact()`, one of `may_float`, `must_join`, `abs_min V`, `abs_max V`,
//!   `from .pin`, if it is next (a `Pin` type reads them too);
//! - `self.path()`, a path; it does not continue across a space before a `.`;
//! - `self.text()`, a text literal; `self.block()`, a block of statements; `self.ty()`, a type
//!   (it stops at `on`); `self.expr()`;
//! - `self.ident()`, `self.eat_word(w)`, `self.at_word(w)`, `self.expect(kind, what)`,
//!   `self.skip_statement()`, `self.skip_to(closer)`, `self.skip_newlines()`.

use super::Parser;
use crate::ast::StmtKind;

impl Parser<'_> {
    /// `pins "PKG" "PKG2" { .path kind "NAME" "pad" ... words }`. At `pins`.
    pub(crate) fn pins_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("pins")
    }

    /// `order (.mpn, ...) { rows }` or `order (.mpn, ...) from "name"`. At `order`.
    pub(crate) fn order_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("order")
    }

    /// `offer .name: Type { ... } on Pool`, or with a block of `.line on .pin, ...`. At
    /// `offer`.
    pub(crate) fn offer_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("offer")
    }

    /// `dc element(operand: .member, ...)`. At `dc`.
    pub(crate) fn dc_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("dc")
    }

    /// `support { ... }`. At `support`.
    pub(crate) fn support_stmt(&mut self) -> StmtKind {
        self.not_parsed_yet("support")
    }
}
