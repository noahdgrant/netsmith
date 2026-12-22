//! Blocks, the statement dispatch, declarations (page 02) and relations (page 04).
//!
//! The dispatch reads the first token of a statement:
//!
//! | Begins with | Statement | Parsed by |
//! |---|---|---|
//! | `.name :` | a declaration | [`Parser::decl`] |
//! | `check` | a check | `statements.rs`: [`Parser::check_stmt`] |
//! | `accept` | an acceptance | `statements.rs`: [`Parser::accept_stmt`] |
//! | `if` | an `if` | `statements.rs`: [`Parser::if_stmt`] |
//! | `match` | a `match` | `statements.rs`: [`Parser::match_stmt`] |
//! | `for` | a `for` | `statements.rs`: [`Parser::for_stmt`] |
//! | `case` | a case | `statements.rs`: [`Parser::case_stmt`] |
//! | `unused` | `unused` | `statements.rs`: [`Parser::unused_stmt`] |
//! | `pins` | a pin table | `tables.rs`: [`Parser::pins_stmt`] |
//! | `order` | order codes | `tables.rs`: [`Parser::order_stmt`] |
//! | `offer` | an offer | `tables.rs`: [`Parser::offer_stmt`] |
//! | `dc` | the DC statement | `tables.rs`: [`Parser::dc_stmt`] |
//! | `support` | the support section | `tables.rs`: [`Parser::support_stmt`] |
//! | anything else | an expression, then `&=` `==` `<=` `>=` `?=` (a relation), `~` (a join) or `~>` (a chain) | [`Parser::relation_rest`], `statements.rs`: [`Parser::join_rest`], [`Parser::chain_rest`] |

use super::{Parser, Prec};
use crate::ast::{Block, Decl, Doc, Expr, ExprKind, Relation, RelationOp, Stmt, StmtKind};
use crate::token::TokenKind;

/// The words that begin a statement of their own at the start of a statement. They are
/// reserved there: a bound name (`for e in ...`, `sum(c in ...)`) may not be one of them.
#[allow(dead_code)] // for the binders of `for` and aggregates (statements.rs)
pub(crate) const STATEMENT_WORDS: &[&str] = &[
    "check", "accept", "if", "match", "for", "case", "unused", "pins", "order", "offer", "dc",
    "support",
];

impl Parser<'_> {
    /// `{ statements }`. The statements are separated by newlines or `;`.
    pub(crate) fn block(&mut self) -> Block {
        let Some(open) = self.expect(&TokenKind::LBrace, "`{`") else {
            return self.empty_block();
        };
        let mut stmts = Vec::new();
        loop {
            self.skip_separators();
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if self.at(&TokenKind::Eof) {
                self.error(open, "this `{` is not closed");
                break;
            }
            let doc = self.docs();
            if self.at(&TokenKind::RBrace) || self.at(&TokenKind::Eof) || self.at_separator() {
                continue;
            }
            let before = self.diags.len();
            stmts.push(self.statement(doc));
            self.end_of_statement_after(before);
        }
        Block {
            stmts,
            span: self.span_from(open),
        }
    }

    /// One statement, with the doc comment before it. The cursor ends at the statement's end
    /// (the caller checks that it ends there).
    pub(crate) fn statement(&mut self, doc: Option<Doc>) -> Stmt {
        let start = self.here();
        let kind = match self.kind() {
            TokenKind::Dot
                if matches!(self.nth_kind(1), TokenKind::Ident(_) | TokenKind::Quoted(_))
                    && *self.nth_kind(2) == TokenKind::Colon =>
            {
                StmtKind::Decl(self.decl())
            }
            TokenKind::Ident(word) => match word.as_str() {
                "check" => self.check_stmt(),
                "accept" => self.accept_stmt(),
                "if" => self.if_stmt(),
                "match" => self.match_stmt(),
                "for" => self.for_stmt(),
                "case" => self.case_stmt(),
                "unused" => self.unused_stmt(),
                "pins" => self.pins_stmt(),
                "order" => self.order_stmt(),
                "offer" => self.offer_stmt(),
                "dc" => self.dc_stmt(),
                "support" => self.support_stmt(),
                _ => self.expr_stmt(),
            },
            _ => self.expr_stmt(),
        };
        Stmt {
            doc,
            kind,
            span: self.span_from(start),
        }
    }

    /// `.name: Type`, with an optional block. The cursor is at the dot.
    pub(crate) fn decl(&mut self) -> Decl {
        let start = self.bump().span;
        let name = self.member_name().unwrap_or_else(|| {
            self.expected("a member's name after `.`");
            crate::ast::Ident {
                name: String::new(),
                span: self.here(),
                quoted: false,
            }
        });
        self.expect(&TokenKind::Colon, "`:` and the member's type");
        let saved = self.decl_name.replace(name.name.clone());
        let ty = self.ty();
        self.decl_name = saved;
        if matches!(ty.kind, crate::ast::TypeKind::Error) {
            self.skip_statement();
        }
        let block = if self.at(&TokenKind::LBrace) {
            Some(self.block())
        } else {
            None
        };
        Decl {
            name,
            ty,
            block,
            span: self.span_from(start),
        }
    }

    /// A statement that begins with an expression: a relation, a join or a chain. In a
    /// fragment, an expression alone.
    pub(crate) fn expr_stmt(&mut self) -> StmtKind {
        let saved = self.save();
        let left = self.expr_at(Prec::Range);
        match self.kind() {
            TokenKind::AmpEq
            | TokenKind::EqEq
            | TokenKind::LtEq
            | TokenKind::GtEq
            | TokenKind::QuestionEq => return self.relation_rest(left),
            TokenKind::Tilde => return self.join_rest(left),
            TokenKind::TildeArrow => return self.chain_rest(left),
            TokenKind::Eq => {
                let lhs = left.span.text(self.src).to_string();
                self.error_here(format!(
                    "there is no '='; to say what {lhs} may be write '&=', to say what it is write '=='"
                ));
                self.skip_statement();
                return StmtKind::Error;
            }
            _ => {}
        }
        if self.fragment {
            // An expression alone: read it again, whole (`not .a and .b`, `.x in S`).
            self.restore(saved);
            let before = self.diags.len();
            let whole = self.expr();
            let failed = self.diags.len() > before || matches!(whole.kind, ExprKind::Error);
            if self.at_stmt_end() && !failed {
                return StmtKind::Expr(whole);
            }
            if !failed && !self.at(&TokenKind::Error) {
                let found = self.kind().describe();
                self.error_here(format!(
                    "expected the end of the statement (a new line or `;`), found {found}"
                ));
            }
            self.skip_statement();
            return StmtKind::Error;
        }
        match self.kind() {
            TokenKind::Lt | TokenKind::Gt | TokenKind::NotEq => {
                let op = self.kind().describe();
                self.error_here(format!(
                    "{op} compares inside an expression; a statement is a relation (&=, ==, <=, >=, ?=) or a join (~, ~>)"
                ));
            }
            _ => {
                let failed = self.diags.len() > saved.2 || matches!(left.kind, ExprKind::Error);
                if !failed && !self.at(&TokenKind::Error) {
                    let found = self.kind().describe();
                    self.error_here(format!(
                        "expected a relation (&=, ==, <=, >=, ?=) or a join (~, ~>) after this expression, found {found}"
                    ));
                }
            }
        }
        self.skip_statement();
        StmtKind::Error
    }

    /// The rest of a relation, at its operator: `&= v`, `== e`, `<= e`, `>= e`, `?= v`.
    pub(crate) fn relation_rest(&mut self, left: Expr) -> StmtKind {
        let op = match self.kind() {
            TokenKind::AmpEq => RelationOp::Narrow,
            TokenKind::EqEq => RelationOp::Equate,
            TokenKind::LtEq => RelationOp::AtMost,
            TokenKind::GtEq => RelationOp::AtLeast,
            TokenKind::QuestionEq => RelationOp::Default,
            _ => {
                self.expected("a relation (&=, ==, <=, >=, ?=)");
                self.skip_statement();
                return StmtKind::Error;
            }
        };
        let op_span = self.bump().span;
        let right = self.expr();
        let span = left.span.to(right.span);
        StmtKind::Relation(Relation {
            left,
            op,
            op_span,
            right,
            span,
        })
    }

    /// Reports "not parsed yet: `what`" and skips the statement. For the statement kinds
    /// whose parse functions are not written yet.
    pub(crate) fn not_parsed_yet(&mut self, what: &str) -> StmtKind {
        self.error_here(format!("not parsed yet: {what}"));
        self.skip_statement();
        StmtKind::Error
    }
}
