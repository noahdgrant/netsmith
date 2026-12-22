//! Expressions (pages 01, 03, 04, 10 and 11).
//!
//! Page 11's operators, from the loosest:
//!
//! ```text
//! fallback  := or ("else" or)*
//! or        := and ("or" and)*
//! and       := not ("and" not)*
//! not       := "not" not | compare
//! compare   := range (("==" | "!=" | "<=" | ">=" | "<" | ">" | "in") range)*
//! range     := [".." [sum]] | sum ((".." [sum]) | ("+/-" sum))*
//! sum       := product (("+" | "-") product)*
//! product   := unary (("*" | "/") unary)*
//! unary     := "-" unary | postfix
//! postfix   := primary ("(" args ")" | "[" expr "]" | "." name)*
//! ```
//!
//! - A range's end may be left out: `..5mm`, `0.15mm..`. The high end is missing when what
//!   follows `..` cannot begin an operand ([`Parser::starts_operand`]).
//! - `if c then a else b` is a primary whose condition and `then` branch stop at `else`
//!   (they are parsed to `or`) and whose `else` branch takes the rest; a fallback in the
//!   condition or the `then` branch is written in parentheses, as std does. An `else` branch
//!   whose top is a comparison (`else b <= x`) is an error: a reader may take the comparison
//!   for the whole `if`, so it is written in parentheses, on one side or the other.
//! - A minus written before a number literal belongs to it (page 01, 4.4): `-40degC` is one
//!   [`Quantity`] with `negative`.
//! - A `.` with a space before it does not continue a path: `.gnd .vdd` is two paths (the
//!   `except` list of page 05). An index `[i]` continues a path with or without a space.

use super::Parser;
use super::stmt::STATEMENT_WORDS;
use crate::ast::{
    Aggregate, BinaryOp, CurveKind, CurvePoint, Expr, ExprKind, Ident, MatchArm, Path, PathSegment,
    Quantity, Text, TextPart, UnaryOp,
};
use crate::span::Span;
use crate::token::{TextPiece, TokenKind};

/// A level of page 11's table, from the loosest: the least an expression parsed by
/// [`Parser::expr_at`] takes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[allow(dead_code)] // every level is named for the parse functions of statements.rs and tables.rs
pub(crate) enum Prec {
    /// `else`: a whole expression.
    Fallback,
    /// `or`, and tighter: stops at `else`. A check's condition is parsed to here.
    Or,
    And,
    Not,
    /// Comparisons and `in`.
    Compare,
    /// `..` and `+/-`, and tighter: stops at a comparison. A relation's left side is parsed to
    /// here.
    Range,
    Sum,
    Product,
    Unary,
}

/// Words that never begin an operand, so a range before them has an open high end.
const NOT_OPERANDS: &[&str] = &[
    "else", "then", "and", "or", "in", "where", "from", "on", "over", "own", "optional", "except",
    "source",
];

impl Parser<'_> {
    /// A whole expression.
    pub(crate) fn expr(&mut self) -> Expr {
        self.expr_at(Prec::Fallback)
    }

    /// An expression of at least the level `prec`: `expr_at(Prec::Or)` stops at `else`,
    /// `expr_at(Prec::Range)` at a comparison.
    pub(crate) fn expr_at(&mut self, prec: Prec) -> Expr {
        match prec {
            Prec::Fallback => self.fallback(),
            Prec::Or => self.or(),
            Prec::And => self.and(),
            Prec::Not => self.not(),
            Prec::Compare => self.compare(),
            Prec::Range => self.range(),
            Prec::Sum => self.sum(),
            Prec::Product => self.product(),
            Prec::Unary => self.unary(),
        }
    }

    pub(crate) fn error_expr(&self) -> Expr {
        Expr {
            kind: ExprKind::Error,
            span: Span::at(self.here().start),
        }
    }

    fn binary(left: Expr, op: BinaryOp, op_span: Span, right: Expr) -> Expr {
        let span = left.span.to(right.span);
        Expr {
            kind: ExprKind::Binary {
                op,
                op_span,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
        }
    }

    fn fallback(&mut self) -> Expr {
        let mut left = self.or();
        while let Some(op_span) = self.eat_word("else") {
            let right = self.or();
            left = Self::binary(left, BinaryOp::Else, op_span, right);
        }
        left
    }

    fn or(&mut self) -> Expr {
        let mut left = self.and();
        while let Some(op_span) = self.eat_word("or") {
            let right = self.and();
            left = Self::binary(left, BinaryOp::Or, op_span, right);
        }
        left
    }

    fn and(&mut self) -> Expr {
        let mut left = self.not();
        while let Some(op_span) = self.eat_word("and") {
            let right = self.not();
            left = Self::binary(left, BinaryOp::And, op_span, right);
        }
        left
    }

    fn not(&mut self) -> Expr {
        if let Some(start) = self.eat_word("not") {
            let operand = self.not();
            let span = start.to(operand.span);
            return Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Not,
                    operand: Box::new(operand),
                },
                span,
            };
        }
        self.compare()
    }

    fn compare(&mut self) -> Expr {
        let mut left = self.range();
        loop {
            let op = match self.kind() {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::NotEq => BinaryOp::Ne,
                TokenKind::LtEq => BinaryOp::Le,
                TokenKind::GtEq => BinaryOp::Ge,
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::Ident(w) if w == "in" => BinaryOp::In,
                _ => break,
            };
            let op_span = self.bump().span;
            let right = self.range();
            left = Self::binary(left, op, op_span, right);
        }
        left
    }

    fn range(&mut self) -> Expr {
        let mut left = if let Some(start) = self.eat(&TokenKind::DotDot) {
            let high = self.starts_operand().then(|| self.sum());
            let span = high.as_ref().map_or(start, |h| start.to(h.span));
            Expr {
                kind: ExprKind::Range {
                    low: None,
                    high: high.map(Box::new),
                },
                span,
            }
        } else {
            self.sum()
        };
        loop {
            if let Some(op) = self.eat(&TokenKind::DotDot) {
                let high = self.starts_operand().then(|| self.sum());
                let span = left.span.to(high.as_ref().map_or(op, |h| h.span));
                left = Expr {
                    kind: ExprKind::Range {
                        low: Some(Box::new(left)),
                        high: high.map(Box::new),
                    },
                    span,
                };
            } else if self.eat(&TokenKind::PlusMinus).is_some() {
                let tolerance = self.sum();
                let span = left.span.to(tolerance.span);
                left = Expr {
                    kind: ExprKind::Tolerance {
                        value: Box::new(left),
                        tolerance: Box::new(tolerance),
                    },
                    span,
                };
            } else {
                break;
            }
        }
        left
    }

    fn sum(&mut self) -> Expr {
        let mut left = self.product();
        loop {
            let op = match self.kind() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            let op_span = self.bump().span;
            let right = self.product();
            left = Self::binary(left, op, op_span, right);
        }
        left
    }

    fn product(&mut self) -> Expr {
        let mut left = self.unary();
        loop {
            let op = match self.kind() {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                _ => break,
            };
            let op_span = self.bump().span;
            let right = self.unary();
            left = Self::binary(left, op, op_span, right);
        }
        left
    }

    fn unary(&mut self) -> Expr {
        if let Some(start) = self.eat(&TokenKind::Minus) {
            let operand = self.unary();
            let span = start.to(operand.span);
            if let ExprKind::Quantity(q) = &operand.kind
                && !q.negative
            {
                let mut q = q.clone();
                q.negative = true;
                return Expr {
                    kind: ExprKind::Quantity(q),
                    span,
                };
            }
            return Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(operand),
                },
                span,
            };
        }
        let primary = self.primary();
        self.postfix(primary)
    }

    /// Calls, indexes and members after a primary.
    fn postfix(&mut self, mut expr: Expr) -> Expr {
        loop {
            match self.kind() {
                TokenKind::LParen => {
                    let args = self.args();
                    let span = self.span_from(expr.span);
                    expr = Expr {
                        kind: ExprKind::Apply {
                            callee: Box::new(expr),
                            args,
                        },
                        span,
                    };
                }
                TokenKind::LBracket => {
                    self.bump();
                    let index = self.expr();
                    if self.expect(&TokenKind::RBracket, "`]`").is_none() {
                        self.skip_to(&TokenKind::RBracket);
                    }
                    let span = self.span_from(expr.span);
                    expr = match expr.kind {
                        ExprKind::Path(mut path) => {
                            path.segments.push(PathSegment::Index(index));
                            path.span = span;
                            Expr {
                                kind: ExprKind::Path(path),
                                span,
                            }
                        }
                        kind => Expr {
                            kind: ExprKind::Index {
                                base: Box::new(Expr {
                                    kind,
                                    span: expr.span,
                                }),
                                index: Box::new(index),
                            },
                            span,
                        },
                    };
                }
                TokenKind::Dot
                    if !self.peek().space_before
                        && matches!(
                            self.nth_kind(1),
                            TokenKind::Ident(_) | TokenKind::Quoted(_)
                        ) =>
                {
                    self.bump();
                    let name = self.member_name().expect("checked above");
                    let span = self.span_from(expr.span);
                    expr = match expr.kind {
                        ExprKind::Path(mut path) => {
                            path.segments.push(PathSegment::Member(name));
                            path.span = span;
                            Expr {
                                kind: ExprKind::Path(path),
                                span,
                            }
                        }
                        kind => Expr {
                            kind: ExprKind::Field {
                                base: Box::new(Expr {
                                    kind,
                                    span: expr.span,
                                }),
                                name,
                            },
                            span,
                        },
                    };
                }
                _ => return expr,
            }
        }
    }

    /// `(a, b, ...)`, at the `(`.
    fn args(&mut self) -> Vec<Expr> {
        self.bump();
        let mut args = Vec::new();
        loop {
            if self.eat(&TokenKind::RParen).is_some() {
                break;
            }
            args.push(self.expr());
            if self.eat(&TokenKind::Comma).is_none() {
                if self.expect(&TokenKind::RParen, "`,` or `)`").is_none() {
                    self.skip_to(&TokenKind::RParen);
                }
                break;
            }
        }
        args
    }

    /// Whether the current token can begin an operand.
    pub(crate) fn starts_operand(&self) -> bool {
        match self.kind() {
            TokenKind::Number(_)
            | TokenKind::Text(_)
            | TokenKind::Dot
            | TokenKind::LParen
            | TokenKind::LBrace
            | TokenKind::Minus => true,
            TokenKind::Ident(w) if w == "x" => {
                // `1.. x Capacitor`: the group's `x`, not a bound name `x`.
                !matches!(self.nth_kind(1), TokenKind::Ident(n) if n.starts_with(|c: char| c.is_ascii_uppercase()))
                    && !matches!(self.nth_kind(1), TokenKind::LBrace)
            }
            TokenKind::Ident(w) => !NOT_OPERANDS.contains(&w.as_str()),
            _ => false,
        }
    }

    fn primary(&mut self) -> Expr {
        let start = self.here();
        match self.kind().clone() {
            TokenKind::Number(n) => {
                self.bump();
                Expr {
                    kind: ExprKind::Quantity(Quantity {
                        negative: false,
                        digits: n.digits,
                        unit: n.unit,
                    }),
                    span: start,
                }
            }
            TokenKind::Text(pieces) => {
                self.bump();
                let text = self.text_from(pieces, start);
                Expr {
                    kind: ExprKind::Text(text),
                    span: start,
                }
            }
            TokenKind::Dot => match self.path() {
                Some(path) => {
                    let span = path.span;
                    Expr {
                        kind: ExprKind::Path(path),
                        span,
                    }
                }
                None => {
                    self.expected("a member's name after `.`");
                    self.error_expr()
                }
            },
            TokenKind::LParen => {
                self.bump();
                let inner = self.expr();
                if self.expect(&TokenKind::RParen, "`)`").is_none() {
                    self.skip_to(&TokenKind::RParen);
                }
                Expr {
                    kind: ExprKind::Paren(Box::new(inner)),
                    span: self.span_from(start),
                }
            }
            TokenKind::LBrace => {
                self.bump();
                let items = self.brace_list(|p| p.expr());
                Expr {
                    kind: ExprKind::Set(items),
                    span: self.span_from(start),
                }
            }
            TokenKind::Ident(word) => self.word(word, start),
            TokenKind::Error => {
                self.bump();
                Expr {
                    kind: ExprKind::Error,
                    span: start,
                }
            }
            _ => {
                self.expected("an expression");
                self.error_expr()
            }
        }
    }

    /// A primary that begins with a word.
    fn word(&mut self, word: String, start: Span) -> Expr {
        match word.as_str() {
            "true" | "false" => {
                self.bump();
                return Expr {
                    kind: ExprKind::Bool(word == "true"),
                    span: start,
                };
            }
            "if" => return self.if_expr(),
            "match" => return self.match_expr(),
            "not" => return self.not(),
            "steps" | "linear" if *self.nth_kind(1) == TokenKind::LBrace => {
                self.bump();
                self.bump();
                let kind = if word == "steps" {
                    CurveKind::Steps
                } else {
                    CurveKind::Linear
                };
                let points = self.brace_list(|p| {
                    let x = p.expr();
                    if p.expect(&TokenKind::Colon, "`:` and the value at the point")
                        .is_none()
                    {
                        return CurvePoint {
                            span: x.span,
                            y: p.error_expr(),
                            x,
                        };
                    }
                    let y = p.expr();
                    let span = x.span.to(y.span);
                    CurvePoint { x, y, span }
                });
                return Expr {
                    kind: ExprKind::Curve { kind, points },
                    span: self.span_from(start),
                };
            }
            w if NOT_OPERANDS.contains(&w) => {
                self.expected("an expression");
                return self.error_expr();
            }
            _ => {}
        }
        let name = self.ident().expect("at an identifier");
        // `Bool::true` and `True` are second spellings of `true` (page 03).
        let bool_word = |w: &TokenKind| matches!(w, TokenKind::Ident(v) if matches!(v.as_str(), "true" | "false" | "True" | "False"));
        if (name.name == "Bool" && self.at(&TokenKind::ColonColon) && bool_word(self.nth_kind(1)))
            || matches!(name.name.as_str(), "True" | "False")
        {
            if name.name == "Bool" {
                self.bump();
            }
            let word = if name.name == "Bool" {
                self.ident().expect("checked above").name
            } else {
                name.name.clone()
            };
            let span = self.span_from(start);
            self.error(span, "write true or false");
            return Expr {
                kind: ExprKind::Bool(word.eq_ignore_ascii_case("true")),
                span,
            };
        }
        if name.name.starts_with(|c: char| c.is_ascii_uppercase()) {
            if self.eat(&TokenKind::ColonColon).is_some() {
                if self.eat(&TokenKind::LBrace).is_some() {
                    let variants = self.brace_list(|p| {
                        p.expect_ident("a variant").unwrap_or_else(|| Ident {
                            name: String::new(),
                            span: p.here(),
                            quoted: false,
                        })
                    });
                    return Expr {
                        kind: ExprKind::VariantSet {
                            enum_name: name,
                            variants,
                        },
                        span: self.span_from(start),
                    };
                }
                let Some(variant) = self.expect_ident("a variant after `::`") else {
                    return self.error_expr();
                };
                return Expr {
                    kind: ExprKind::Variant {
                        enum_name: name,
                        variant,
                    },
                    span: self.span_from(start),
                };
            }
            return Expr {
                kind: ExprKind::TypeName(name),
                span: start,
            };
        }
        if self.at(&TokenKind::LParen) {
            return self.call(name, start);
        }
        let path = self.path_from(false, name, start);
        let span = path.span;
        Expr {
            kind: ExprKind::Path(path),
            span,
        }
    }

    /// `name(args)`, or an aggregate `name(x in S [where C]: e)`.
    fn call(&mut self, name: Ident, start: Span) -> Expr {
        self.bump();
        if self.eat(&TokenKind::RParen).is_some() {
            return Expr {
                kind: ExprKind::Call {
                    name,
                    args: Vec::new(),
                },
                span: self.span_from(start),
            };
        }
        // A binder named like a statement word (`sum(check in .caps: ...)`) is an error, as a
        // `for`'s is; it is read as a name, so `if` and `match` do not begin an expression.
        let statement_word = match (self.kind(), self.nth_kind(1)) {
            (TokenKind::Ident(w), next)
                if STATEMENT_WORDS.contains(&w.as_str()) && next.is_word("in") =>
            {
                let binder = self.ident().expect("at an identifier");
                self.error(
                    binder.span,
                    format!(
                        "`{}` begins a statement, so it cannot be a bound name; choose another name",
                        binder.name
                    ),
                );
                Some(binder)
            }
            _ => None,
        };
        let (first, bound) = match statement_word {
            Some(binder) => {
                self.bump();
                let set = self.range();
                let span = binder.span.to(set.span);
                (
                    Expr {
                        kind: ExprKind::Error,
                        span,
                    },
                    Some((binder, set)),
                )
            }
            None => {
                let first = self.expr();
                let bound = Self::binding(&first);
                (first, bound)
            }
        };
        if self.at(&TokenKind::Colon) || self.at_word("where") {
            if let Some((binder, set)) = bound {
                let filter = self.eat_word("where").map(|_| self.expr());
                let body = if self
                    .expect(&TokenKind::Colon, "`:` and the expression")
                    .is_some()
                {
                    self.expr()
                } else {
                    self.error_expr()
                };
                if self.expect(&TokenKind::RParen, "`)`").is_none() {
                    self.skip_to(&TokenKind::RParen);
                }
                return Expr {
                    kind: ExprKind::Aggregate(Box::new(Aggregate {
                        name,
                        binder,
                        set,
                        filter,
                        body,
                    })),
                    span: self.span_from(start),
                };
            }
            self.error(
                first.span,
                "an aggregate binds a name to each member of a set: `sum(c in .bulk: c.capacitance)`",
            );
            self.skip_to(&TokenKind::RParen);
            return self.error_expr();
        }
        let mut args = vec![first];
        loop {
            if self.eat(&TokenKind::RParen).is_some() {
                break;
            }
            if self.eat(&TokenKind::Comma).is_none() {
                if self.expect(&TokenKind::RParen, "`,` or `)`").is_none() {
                    self.skip_to(&TokenKind::RParen);
                }
                break;
            }
            if self.eat(&TokenKind::RParen).is_some() {
                break;
            }
            args.push(self.expr());
        }
        Expr {
            kind: ExprKind::Call { name, args },
            span: self.span_from(start),
        }
    }

    /// `x in S` as an aggregate's binding: the bound name and the set.
    fn binding(expr: &Expr) -> Option<(Ident, Expr)> {
        let ExprKind::Binary {
            op: BinaryOp::In,
            left,
            right,
            ..
        } = &expr.kind
        else {
            return None;
        };
        let ExprKind::Path(path) = &left.kind else {
            return None;
        };
        match path.segments.as_slice() {
            [PathSegment::Member(id)] if !path.dotted => Some((id.clone(), (**right).clone())),
            _ => None,
        }
    }

    /// `if c then a else b`
    fn if_expr(&mut self) -> Expr {
        let start = self.bump().span;
        let cond = self.expr_at(Prec::Or);
        if self.at(&TokenKind::LBrace) {
            self.error_here(
                "an if with braces holds statements; an if that gives a value is written `if c then a else b`",
            );
            return self.error_expr();
        }
        if self
            .expect(&TokenKind::Ident("then".into()), "`then`")
            .is_none()
        {
            return self.error_expr();
        }
        let then = self.expr_at(Prec::Or);
        let otherwise = if self.eat_word("else").is_some() {
            let otherwise = self.expr();
            if let ExprKind::Binary { op, op_span, .. } = &otherwise.kind
                && matches!(
                    op,
                    BinaryOp::Eq
                        | BinaryOp::Ne
                        | BinaryOp::Le
                        | BinaryOp::Ge
                        | BinaryOp::Lt
                        | BinaryOp::Gt
                        | BinaryOp::In
                )
            {
                // `else` takes the rest, so `if c then a else b <= x` compares only `b`: a
                // reader may take it for the whole `if`, so it is written in parentheses.
                let op = op_span.text(self.src).to_string();
                self.error(
                    *op_span,
                    format!(
                        "this `{op}` compares only the else branch: write `(if c then a else b) {op} x`, or `else (b {op} x)`"
                    ),
                );
            }
            otherwise
        } else {
            self.error(
                self.span_from(start),
                "an if gives a value in both cases: add else",
            );
            self.error_expr()
        };
        Expr {
            kind: ExprKind::If {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
            span: self.span_from(start),
        }
    }

    /// `match x { V => e; Enum::{A, B} => e }`, one arm per line or separated by `;`.
    fn match_expr(&mut self) -> Expr {
        let start = self.bump().span;
        let scrutinee = self.expr();
        if !self.at(&TokenKind::LBrace) {
            self.expected("`{` and the arms of the match");
            return self.error_expr();
        }
        self.bump();
        let arms = self.arm_list(|p| {
            let pattern = p.expr_at(Prec::Or);
            if p.expect(&TokenKind::FatArrow, "`=>`").is_none() {
                return MatchArm {
                    span: pattern.span,
                    value: p.error_expr(),
                    pattern,
                };
            }
            let value = p.expr();
            let span = pattern.span.to(value.span);
            MatchArm {
                pattern,
                value,
                span,
            }
        });
        Expr {
            kind: ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span: self.span_from(start),
        }
    }

    /// The arms of a match, after the `{`, to the `}`: one per line or separated by `;`, as
    /// a block's statements are, never by a comma (page 11). A comma is reported and passed
    /// over.
    pub(crate) fn arm_list<T>(&mut self, mut arm: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let mut arms = Vec::new();
        loop {
            while matches!(
                self.kind(),
                TokenKind::Newline | TokenKind::Semi | TokenKind::Comma
            ) {
                if self.at(&TokenKind::Comma) {
                    let comma = self.bump().span;
                    self.error(comma, "arms are separated by a new line or `;`, not `,`");
                } else {
                    self.bump();
                }
            }
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if self.at(&TokenKind::Eof) {
                self.expected("`}`");
                break;
            }
            arms.push(arm(self));
            if !matches!(
                self.kind(),
                TokenKind::Newline
                    | TokenKind::Semi
                    | TokenKind::Comma
                    | TokenKind::RBrace
                    | TokenKind::Eof
            ) {
                self.expected("a new line, `;` or `}` after the arm");
                self.skip_to(&TokenKind::RBrace);
                break;
            }
        }
        arms
    }

    /// The items of a list in braces, after the `{`, separated by commas (a trailing comma is
    /// allowed) and newlines, to the `}`.
    pub(crate) fn brace_list<T>(&mut self, mut item: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let mut items = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if self.at(&TokenKind::Eof) {
                self.expected("`}`");
                break;
            }
            items.push(item(self));
            let had_newline = self.at(&TokenKind::Newline);
            self.skip_newlines();
            if self.eat(&TokenKind::Comma).is_some() {
                continue;
            }
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if had_newline {
                continue;
            }
            self.expected("`,` or `}`");
            self.skip_to(&TokenKind::RBrace);
            break;
        }
        items
    }

    /// A path that begins with a dot, `.a.b[0].c`, or with a bare name, `c.x`. `None` (and
    /// nothing taken) when the current token begins neither.
    pub(crate) fn path(&mut self) -> Option<Path> {
        let start = self.here();
        match self.kind() {
            TokenKind::Dot => {
                if !matches!(self.nth_kind(1), TokenKind::Ident(_) | TokenKind::Quoted(_)) {
                    return None;
                }
                self.bump();
                let first = self.member_name().expect("checked above");
                Some(self.path_from(true, first, start))
            }
            TokenKind::Ident(w)
                if !w.starts_with(|c: char| c.is_ascii_uppercase())
                    && !NOT_OPERANDS.contains(&w.as_str()) =>
            {
                let first = self.ident().expect("at an identifier");
                Some(self.path_from(false, first, start))
            }
            _ => None,
        }
    }

    /// The rest of a path after its first member.
    fn path_from(&mut self, dotted: bool, first: Ident, start: Span) -> Path {
        let mut segments = vec![PathSegment::Member(first)];
        loop {
            match self.kind() {
                TokenKind::Dot
                    if !self.peek().space_before
                        && matches!(
                            self.nth_kind(1),
                            TokenKind::Ident(_) | TokenKind::Quoted(_)
                        ) =>
                {
                    self.bump();
                    segments.push(PathSegment::Member(
                        self.member_name().expect("checked above"),
                    ));
                }
                TokenKind::LBracket => {
                    self.bump();
                    let index = self.expr();
                    if self.expect(&TokenKind::RBracket, "`]`").is_none() {
                        self.skip_to(&TokenKind::RBracket);
                    }
                    segments.push(PathSegment::Index(index));
                }
                _ => break,
            }
        }
        Path {
            dotted,
            segments,
            span: self.span_from(start),
        }
    }

    /// A text literal from its token's pieces, with each `{expr}` parsed.
    pub(crate) fn text_from(&mut self, pieces: Vec<TextPiece>, span: Span) -> Text {
        let mut parts = Vec::new();
        for piece in pieces {
            match piece {
                TextPiece::Str { value, span } => parts.push(TextPart::Str { value, span }),
                TextPiece::Interp { tokens, span } => {
                    let expr = self.with_tokens(tokens, |p| {
                        if p.at(&TokenKind::Eof) {
                            p.error(span, "empty braces in text: write `{{` and `}}` for braces");
                            return p.error_expr();
                        }
                        let e = p.expr();
                        if !p.at(&TokenKind::Eof) {
                            p.expected("`}` to close the expression in the text");
                        }
                        e
                    });
                    parts.push(TextPart::Interp(expr));
                }
            }
        }
        Text { parts, span }
    }

    #[allow(dead_code)] // for the parse functions of statements.rs and tables.rs
    /// A text literal, taken; `None` (and nothing taken) when the current token is not one.
    pub(crate) fn text(&mut self) -> Option<Text> {
        let TokenKind::Text(pieces) = self.kind().clone() else {
            return None;
        };
        let span = self.bump().span;
        Some(self.text_from(pieces, span))
    }

    /// A cell of a table row: a value as page 01 writes it, where the row's cells are
    /// separated by spaces. A cell is a unary expression (`3.3V`, `-40degC`, `"SOT-23-5"`,
    /// `false`, `Dielectric::X7R`, `linear { ... }`, `(e)`), with an optional range or
    /// tolerance: `1uA..5uA`, `..250mV`, `1.8V..`, `3.3V +/- 2%`. A `..` in a cell is written
    /// with no space before it, and its high end with no space after it, so
    /// `3.3V +/- 2% ..250mV` is two cells.
    pub(crate) fn cell(&mut self) -> Expr {
        let start = self.here();
        let mut value = if self.at(&TokenKind::DotDot) {
            self.bump();
            let high = (!self.peek().space_before && self.starts_operand()).then(|| self.unary());
            Expr {
                kind: ExprKind::Range {
                    low: None,
                    high: high.map(Box::new),
                },
                span: self.span_from(start),
            }
        } else {
            let value = self.unary();
            if self.at(&TokenKind::DotDot) && !self.peek().space_before {
                self.bump();
                let high =
                    (!self.peek().space_before && self.starts_operand()).then(|| self.unary());
                Expr {
                    kind: ExprKind::Range {
                        low: Some(Box::new(value)),
                        high: high.map(Box::new),
                    },
                    span: self.span_from(start),
                }
            } else {
                value
            }
        };
        if self.eat(&TokenKind::PlusMinus).is_some() {
            let tolerance = self.unary();
            value = Expr {
                kind: ExprKind::Tolerance {
                    value: Box::new(value),
                    tolerance: Box::new(tolerance),
                },
                span: self.span_from(start),
            };
        }
        value
    }
}
