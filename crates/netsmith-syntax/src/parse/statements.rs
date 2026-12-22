//! Joins, chains and the map join (page 05), `check` and `accept` (page 09), `if` and `match`
//! as statements (page 11), `for` (page 10), `case` (page 14) and `unused` (page 05).
//!
//! The statement dispatch (`stmt.rs`) calls these.
//!
//! - The keyword functions are called with the cursor at their word (`check`, `if`, ...), not
//!   taken.
//! - [`Parser::join_rest`] and [`Parser::chain_rest`] are called with the first operand
//!   already parsed (to `Prec::Range`) and the cursor at the `~` or `~>`, not taken.
//!
//! Each returns the statement's [`StmtKind`] (`StmtKind::Error` when it did not parse) and
//! leaves the cursor at the statement's end (a newline, `;`, the block's `}`, or the end), or,
//! after an error it reported, inside the statement for the caller to skip. An error inside
//! braces of the statement's own (a map, an `except` list, a match's arms) is recovered from
//! at their `}`, so the caller never takes it for the block's.
//!
//! A statement that begins with `if` or `match` but gives a value (`if c then a else b`, a
//! `match` whose arms are expressions) is an expression statement: [`Parser::if_stmt`] and
//! [`Parser::match_stmt`] hand it to the expression parser and [`Parser::relation_rest`].
//!
//! The grammar, as this file reads it:
//!
//! ```text
//! join     := operand "~" operand [map] ["except" "{" path* "}"]
//! map      := "{" (path "~" path) separated by newlines or ";" "}"
//! chain    := operand ("~>" link)+
//! link     := operand | count "x" type [block]          an inline group
//! check    := "check" [name ":"] cond "else" ("error" | "warning" | "note") text
//! accept   := "accept" path text
//! if       := "if" cond block ["else" (if | block)]
//! match    := "match" expr "{" (pattern "=>" block) separated by newlines or "," "}"
//! for      := "for" name "in" expr block
//! case     := "case" name block
//! unused   := "unused" path+
//! ```

use super::stmt::STATEMENT_WORDS;
use super::{Parser, Prec};
use crate::ast::{
    Accept, Case, Chain, ChainLink, Check, ElseBranch, Except, Expr, ForStmt, IfStmt, Join,
    JoinMap, MapPair, MatchStmt, MatchStmtArm, Path, Severity, StmtKind, Type, TypeKind, Unused,
};
use crate::token::TokenKind;

impl Parser<'_> {
    /// `.a ~ .b`, `.a ~ .b { .x ~ .y } except { .p .q }`. At the `~`.
    pub(crate) fn join_rest(&mut self, left: Expr) -> StmtKind {
        self.bump();
        let right = self.expr_at(Prec::Range);
        let map = if self.at(&TokenKind::LBrace) {
            match self.join_map() {
                Some(map) => Some(map),
                None => return StmtKind::Error,
            }
        } else {
            None
        };
        let except = if self.at_word("except") {
            match self.except_list() {
                Some(except) => Some(except),
                None => return StmtKind::Error,
            }
        } else {
            None
        };
        match self.kind() {
            TokenKind::Tilde => {
                self.error_here("a join has two sides; join a third member in a join of its own");
                return StmtKind::Error;
            }
            TokenKind::TildeArrow => {
                self.error_here(
                    "a join (`~`) and a chain (`~>`) are two statements; write each on its own line",
                );
                return StmtKind::Error;
            }
            _ => {}
        }
        let span = self.span_from(left.span);
        StmtKind::Join(Join {
            left,
            right,
            map,
            except,
            span,
        })
    }

    /// `{ .gpio4 ~ .io4; .gpio5 ~ .io5 }`: one pair per line or separated by `;`. At the `{`.
    /// `None` after an error, with the cursor past the map's `}`.
    fn join_map(&mut self) -> Option<JoinMap> {
        let open = self.bump().span;
        let mut pairs = Vec::new();
        loop {
            self.skip_separators();
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if self.at(&TokenKind::Eof) {
                self.error(open, "this `{` is not closed");
                return None;
            }
            let start = self.here();
            let Some(left) = self.path() else {
                self.expected("a member of the left side and its partner (`.gpio4 ~ .io4`)");
                self.skip_to(&TokenKind::RBrace);
                return None;
            };
            if self
                .expect(&TokenKind::Tilde, "`~` and the member it is paired with")
                .is_none()
            {
                self.skip_to(&TokenKind::RBrace);
                return None;
            }
            let Some(right) = self.path() else {
                self.expected("the member it is paired with (`.gpio4 ~ .io4`)");
                self.skip_to(&TokenKind::RBrace);
                return None;
            };
            pairs.push(MapPair {
                left,
                right,
                span: self.span_from(start),
            });
            if self.at(&TokenKind::Eof) {
                self.error(open, "this `{` is not closed");
                return None;
            }
            if !self.at_separator() && !self.at(&TokenKind::RBrace) {
                self.expected("a new line, `;` or `}` after the pair");
                self.skip_to(&TokenKind::RBrace);
                return None;
            }
        }
        Some(JoinMap {
            pairs,
            span: self.span_from(open),
        })
    }

    /// `except { .gnd .vdd }`: members separated by spaces. At `except`. `None` after an
    /// error, with the cursor past the list's `}` (or at the end of the statement).
    fn except_list(&mut self) -> Option<Except> {
        let start = self.bump().span;
        let open = self.expect(
            &TokenKind::LBrace,
            "`{` and the members left out (`except { .gnd .vdd }`)",
        )?;
        let mut members = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            match self.kind() {
                TokenKind::Eof => {
                    self.error(open, "this `{` is not closed");
                    return None;
                }
                TokenKind::Comma | TokenKind::Semi => {
                    self.error_here(
                        "the members of `except` are separated by spaces: `except { .gnd .vdd }`",
                    );
                    self.skip_to(&TokenKind::RBrace);
                    return None;
                }
                _ => {}
            }
            let Some(path) = self.path() else {
                self.expected("a member to leave out, or `}`");
                self.skip_to(&TokenKind::RBrace);
                return None;
            };
            members.push(path);
        }
        Some(Except {
            members,
            span: self.span_from(start),
        })
    }

    /// `.a ~> .x ~> .b`, with inline groups `2 x Capacitor { ... }`. At the first `~>`.
    pub(crate) fn chain_rest(&mut self, first: Expr) -> StmtKind {
        let start = first.span;
        let mut links = vec![ChainLink::Expr(first)];
        while self.eat(&TokenKind::TildeArrow).is_some() {
            let Some(link) = self.chain_link() else {
                return StmtKind::Error;
            };
            links.push(link);
        }
        match self.kind() {
            TokenKind::Tilde => {
                self.error_here(
                    "a chain (`~>`) and a join (`~`) are two statements; write each on its own line",
                );
                return StmtKind::Error;
            }
            TokenKind::LBrace => {
                self.error_here(
                    "only a group written in the chain takes a block here: `.v.pos ~> 2 x Capacitor { ... } ~> .v.neg`",
                );
                return StmtKind::Error;
            }
            _ => {}
        }
        StmtKind::Chain(Chain {
            links,
            span: self.span_from(start),
        })
    }

    /// One link of a chain after its `~>`: an operand, or an inline group `n x T { ... }`.
    /// `None` when the operand (or the group's count) did not parse.
    fn chain_link(&mut self) -> Option<ChainLink> {
        let before = self.diags.len();
        let count = self.expr_at(Prec::Range);
        if self.diags.len() > before {
            return None;
        }
        if !self.at_word("x") {
            return Some(ChainLink::Expr(count));
        }
        let start = count.span;
        self.bump();
        let elem = self.ty();
        let ty = Type {
            kind: TypeKind::Group {
                count: Box::new(count),
                elem: Box::new(elem),
            },
            own: None,
            optional: None,
            span: self.span_from(start),
        };
        let block = if self.at(&TokenKind::LBrace) {
            Some(self.block())
        } else {
            None
        };
        Some(ChainLink::Inline {
            ty,
            block,
            span: self.span_from(start),
        })
    }

    /// `check [name:] COND else error|warning|note "MESSAGE"`. At `check`.
    pub(crate) fn check_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let name = if matches!(self.kind(), TokenKind::Ident(_))
            && *self.nth_kind(1) == TokenKind::Colon
        {
            let name = self.ident();
            self.bump();
            name
        } else {
            None
        };
        let before = self.diags.len();
        let cond = self.expr_at(Prec::Or);
        if self.diags.len() > before {
            return StmtKind::Error;
        }
        if self.eat_word("else").is_none() {
            self.expected("`else` and what a failure is (`else error \"...\"`)");
            return StmtKind::Error;
        }
        let severity = match self.kind() {
            TokenKind::Ident(w) if w == "error" => Some(Severity::Error),
            TokenKind::Ident(w) if w == "warning" => Some(Severity::Warning),
            TokenKind::Ident(w) if w == "note" => Some(Severity::Note),
            _ => None,
        };
        let Some(severity) = severity else {
            if !self.at(&TokenKind::Error) {
                self.error_here("write error, warning or note before the message");
            }
            return StmtKind::Error;
        };
        let severity_span = self.bump().span;
        let Some(message) = self.text() else {
            self.expected("the check's message, as text");
            return StmtKind::Error;
        };
        StmtKind::Check(Check {
            name,
            cond,
            severity,
            severity_span,
            message,
            span: self.span_from(start),
        })
    }

    /// `accept PATH.NAME "REASON"`. At `accept`.
    pub(crate) fn accept_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let Some(path) = self.path() else {
            self.expected("the path to the check (`accept .reg.no_dcr_limit \"...\"`)");
            return StmtKind::Error;
        };
        let Some(reason) = self.text() else {
            if !self.at(&TokenKind::Error) {
                self.error_here("give the reason for accepting it as text");
            }
            return StmtKind::Error;
        };
        StmtKind::Accept(Accept {
            path,
            reason,
            span: self.span_from(start),
        })
    }

    /// `if c { } else if d { } else { }`, or an expression statement that begins with an `if`
    /// that gives a value (`if c then a else b`). At `if`.
    pub(crate) fn if_stmt(&mut self) -> StmtKind {
        let saved = self.save();
        self.bump();
        let _ = self.expr_at(Prec::Or);
        let gives_value = self.at_word("then");
        self.restore(saved);
        if gives_value {
            return self.expr_stmt();
        }
        match self.if_chain() {
            Some(stmt) => StmtKind::If(stmt),
            None => StmtKind::Error,
        }
    }

    /// An `if` that holds statements, with its `else if`s and `else`. At `if`.
    fn if_chain(&mut self) -> Option<IfStmt> {
        let start = self.bump().span;
        let cond = if self.at(&TokenKind::LBrace) {
            self.error_here("expected the if's condition before its `{`");
            self.error_expr()
        } else {
            let before = self.diags.len();
            let cond = self.expr_at(Prec::Or);
            if self.diags.len() > before {
                return None;
            }
            cond
        };
        if !self.at(&TokenKind::LBrace) {
            self.expected("`{` and the statements of the if, or `then` and its value");
            return None;
        }
        let then_block = self.block();
        let else_branch = if self.eat_word("else").is_some() {
            if self.at_word("if") {
                Some(ElseBranch::If(Box::new(self.if_chain()?)))
            } else if self.at(&TokenKind::LBrace) {
                Some(ElseBranch::Block(self.block()))
            } else {
                self.expected("`{` or `if` after `else`");
                return None;
            }
        } else {
            None
        };
        Some(IfStmt {
            cond,
            then_block,
            else_branch,
            span: self.span_from(start),
        })
    }

    /// `match x { V => { }, Enum::{A, B} => { } }`, or an expression statement that begins
    /// with a `match` whose arms give values. At `match`.
    pub(crate) fn match_stmt(&mut self) -> StmtKind {
        let saved = self.save();
        if !self.match_holds_statements() {
            self.restore(saved);
            return self.expr_stmt();
        }
        self.restore(saved);
        let start = self.bump().span;
        let before = self.diags.len();
        let scrutinee = self.expr();
        if self.diags.len() > before {
            return StmtKind::Error;
        }
        if self
            .expect(&TokenKind::LBrace, "`{` and the arms of the match")
            .is_none()
        {
            return StmtKind::Error;
        }
        let arms = self.brace_list(|p| p.match_stmt_arm());
        // A match of blocks that a relation follows was a value after all (`{ }` is a set).
        if matches!(
            self.kind(),
            TokenKind::AmpEq
                | TokenKind::EqEq
                | TokenKind::LtEq
                | TokenKind::GtEq
                | TokenKind::QuestionEq
                | TokenKind::Tilde
                | TokenKind::TildeArrow
        ) {
            self.restore(saved);
            return self.expr_stmt();
        }
        StmtKind::Match(MatchStmt {
            scrutinee,
            arms,
            span: self.span_from(start),
        })
    }

    /// Whether the `match` at the cursor holds statements: its first arm's body is a block,
    /// or it has no arms. Moves the cursor; the caller restores it.
    fn match_holds_statements(&mut self) -> bool {
        self.bump();
        let _ = self.expr();
        if self.eat(&TokenKind::LBrace).is_none() {
            return true;
        }
        self.skip_newlines();
        if self.at(&TokenKind::RBrace) {
            return true;
        }
        let _ = self.expr_at(Prec::Or);
        if self.eat(&TokenKind::FatArrow).is_none() {
            return true;
        }
        self.at(&TokenKind::LBrace)
    }

    /// `Enum::V => { ... }`: an arm of a match that holds statements.
    fn match_stmt_arm(&mut self) -> MatchStmtArm {
        let before = self.diags.len();
        let pattern = self.expr_at(Prec::Or);
        if self.diags.len() > before {
            self.skip_statement();
            return MatchStmtArm {
                span: pattern.span,
                block: self.empty_block(),
                pattern,
            };
        }
        if self.expect(&TokenKind::FatArrow, "`=>`").is_none() {
            self.skip_statement();
            return MatchStmtArm {
                span: pattern.span,
                block: self.empty_block(),
                pattern,
            };
        }
        if !self.at(&TokenKind::LBrace) {
            self.error_here(
                "an arm of a match that holds statements is a block: `V => { ... }`, or `V => {}` for nothing",
            );
            self.skip_statement();
            return MatchStmtArm {
                span: pattern.span,
                block: self.empty_block(),
                pattern,
            };
        }
        let block = self.block();
        let span = pattern.span.to(block.span);
        MatchStmtArm {
            pattern,
            block,
            span,
        }
    }

    /// `for x in S { }`. At `for`.
    pub(crate) fn for_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let Some(binder) = self.ident() else {
            self.expected("a name for each member (`for e in ends(.bus) { ... }`)");
            return StmtKind::Error;
        };
        if STATEMENT_WORDS.contains(&binder.name.as_str()) {
            self.error(
                binder.span,
                format!(
                    "`{}` begins a statement, so it cannot be a bound name; choose another name",
                    binder.name
                ),
            );
        }
        if self.eat_word("in").is_none() {
            self.expected("`in` and the set (`for e in ends(.bus) { ... }`)");
            return StmtKind::Error;
        }
        let before = self.diags.len();
        let set = self.expr();
        if self.diags.len() > before && !self.at(&TokenKind::LBrace) {
            return StmtKind::Error;
        }
        if !self.at(&TokenKind::LBrace) {
            self.expected("`{` and the rules for each member");
            return StmtKind::Error;
        }
        let body = self.block();
        StmtKind::For(ForStmt {
            binder,
            set,
            body,
            span: self.span_from(start),
        })
    }

    /// `case NAME { }`. At `case`.
    pub(crate) fn case_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let Some(name) = self.ident() else {
            self.expected("the case's name (`case backup { ... }`)");
            return StmtKind::Error;
        };
        if !self.at(&TokenKind::LBrace) {
            self.expected("`{` and the narrowings of the case");
            return StmtKind::Error;
        }
        let body = self.block();
        StmtKind::Case(Case {
            name,
            body,
            span: self.span_from(start),
        })
    }

    /// `unused .x`, or several paths separated by spaces. At `unused`.
    pub(crate) fn unused_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let mut paths: Vec<Path> = Vec::new();
        loop {
            if self.at_stmt_end() && !paths.is_empty() {
                break;
            }
            let Some(path) = self.path() else {
                if paths.is_empty() {
                    self.expected("the path of what stays unused (`unused .u.en`)");
                } else {
                    self.expected("another path, or the end of the statement");
                }
                return StmtKind::Error;
            };
            paths.push(path);
        }
        StmtKind::Unused(Unused {
            paths,
            span: self.span_from(start),
        })
    }
}
