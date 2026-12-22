//! The parser: a cursor over the tokens, error recovery, and the entry points.
//!
//! The parse functions are split by subject, each an `impl Parser` block of its own file:
//!
//! - `items.rs`: imports, definitions, enums, functions;
//! - `stmt.rs`: blocks, the statement dispatch, declarations and relations;
//! - `types.rs`: a member's type;
//! - `expr.rs`: expressions;
//! - `statements.rs`: joins, chains, the map join, `check`, `accept`, `if`, `match`, `for`,
//!   `case`, `unused`;
//! - `tables.rs`: pin tables, `order`, `offer`, `dc`, `support`.
//!
//! An error is reported where it is found, and the parser goes on from the end of the
//! statement (or, at the top of a file, from the next line that begins a definition), so a
//! file's every error is reported in one run.

mod expr;
mod items;
mod statements;
mod stmt;
mod tables;
mod types;

pub(crate) use expr::Prec;

use crate::ast::{Doc, File, Fragment, FragmentEntry, Ident};
use crate::layout::layout;
use crate::lexer::lex;
use crate::span::{Diagnostic, LineIndex, Span};
use crate::token::{Token, TokenKind};

/// Parses a whole source file.
pub fn parse_file(src: &str) -> (File, Vec<Diagnostic>) {
    let (mut p, comments) = Parser::new(src, false);
    let doc = p.file_doc();
    let mut items = Vec::new();
    loop {
        p.skip_separators();
        if p.at(&TokenKind::Eof) {
            break;
        }
        let doc = p.docs();
        if p.at(&TokenKind::Eof) {
            break;
        }
        if p.at_separator() || p.at(&TokenKind::RBrace) {
            if p.at(&TokenKind::RBrace) {
                p.error_here("this `}` closes nothing");
                p.bump();
            }
            continue;
        }
        let item = p.item(doc);
        if !matches!(item.kind, crate::ast::ItemKind::Error) {
            p.end_of_item();
        }
        items.push(item);
    }
    let file = File {
        doc,
        items,
        comments,
        span: Span::new(0, src.len()),
    };
    (file, p.finish())
}

/// Parses a piece of source that is not a whole file: definitions, imports and statements in
/// any order, as a spec example often is. A statement may also be an expression alone.
pub fn parse_fragment(src: &str) -> (Fragment, Vec<Diagnostic>) {
    let (mut p, comments) = Parser::new(src, true);
    let doc = p.file_doc();
    let mut entries = Vec::new();
    loop {
        p.skip_separators();
        if p.at(&TokenKind::Eof) {
            break;
        }
        let doc = p.docs();
        if p.at(&TokenKind::Eof) {
            break;
        }
        if p.at_separator() {
            continue;
        }
        if p.at(&TokenKind::RBrace) {
            p.error_here("this `}` closes nothing");
            p.bump();
            continue;
        }
        if p.at_item_start() {
            let item = p.item(doc);
            if !matches!(item.kind, crate::ast::ItemKind::Error) {
                p.end_of_item();
            }
            entries.push(FragmentEntry::Item(item));
        } else {
            let before = p.diags.len();
            entries.push(FragmentEntry::Stmt(p.statement(doc)));
            p.end_of_statement_after(before);
        }
    }
    let fragment = Fragment {
        doc,
        entries,
        comments,
        span: Span::new(0, src.len()),
    };
    (fragment, p.finish())
}

/// Parses one expression and nothing after it: a catalog cell (`10kohm +/- 1%`,
/// `linear { 0V: 1, 6.3V: 0.5 }`). Text after the expression is an error.
pub fn parse_expr(src: &str) -> (crate::ast::Expr, Vec<Diagnostic>) {
    let (mut p, _) = Parser::new(src, true);
    p.skip_separators();
    let expr = p.expr();
    p.skip_separators();
    if !p.at(&TokenKind::Eof) {
        p.expected("the end of the value");
    }
    (expr, p.finish())
}

/// The words that begin an item at the top of a file, when a name follows them.
pub(crate) const ITEM_WORDS: &[&str] = &[
    "part",
    "interface",
    "generic",
    "module",
    "board",
    "system",
    "enum",
    "fn",
    "import",
];

/// `MaxVoltage` and `maxVoltage` as `max_voltage`, `VinMAX` as `vin_max`.
fn snake_case(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower)
            {
                out.push('_');
            }
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

pub(crate) struct Parser<'s> {
    pub(crate) src: &'s str,
    tokens: Vec<Token>,
    pos: usize,
    /// The end of the last token taken.
    last_end: usize,
    pub(crate) diags: Vec<Diagnostic>,
    /// Parsing a fragment: an expression alone is a statement.
    pub(crate) fragment: bool,
    lines: LineIndex,
    /// The name of the declaration whose type is being parsed, for messages.
    pub(crate) decl_name: Option<String>,
}

impl<'s> Parser<'s> {
    fn new(src: &'s str, fragment: bool) -> (Self, Vec<crate::comments::Comment>) {
        let mut diags = Vec::new();
        let lexed = lex(src, &mut diags);
        let tokens = layout(lexed.tokens);
        let parser = Parser {
            src,
            tokens,
            pos: 0,
            last_end: 0,
            diags,
            fragment,
            lines: LineIndex::new(src),
            decl_name: None,
        };
        (parser, lexed.comments)
    }

    /// The diagnostics, in the order of the source.
    fn finish(mut self) -> Vec<Diagnostic> {
        self.diags.sort_by_key(|d| (d.span.start, d.span.end));
        self.diags
    }

    // -----------------------------------------------------------------------------------------
    // The cursor
    // -----------------------------------------------------------------------------------------

    /// The current token. Past the end it is the `Eof`.
    pub(crate) fn peek(&self) -> &Token {
        let last = self.tokens.len() - 1;
        &self.tokens[self.pos.min(last)]
    }

    pub(crate) fn kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    /// The token `n` places ahead (0 is the current one).
    pub(crate) fn nth(&self, n: usize) -> &Token {
        let last = self.tokens.len() - 1;
        &self.tokens[(self.pos + n).min(last)]
    }

    pub(crate) fn nth_kind(&self, n: usize) -> &TokenKind {
        &self.nth(n).kind
    }

    /// Whether the current token is `kind` (for tokens with no data: punctuation).
    pub(crate) fn at(&self, kind: &TokenKind) -> bool {
        self.kind() == kind
    }

    /// Whether the current token is the identifier `word`.
    pub(crate) fn at_word(&self, word: &str) -> bool {
        self.kind().is_word(word)
    }

    /// Takes the current token. At the end it stays at the `Eof`.
    pub(crate) fn bump(&mut self) -> Token {
        let token = self.peek().clone();
        if token.kind != TokenKind::Eof {
            self.pos += 1;
            self.last_end = token.span.end;
        }
        token
    }

    /// Takes the current token if it is `kind`.
    pub(crate) fn eat(&mut self, kind: &TokenKind) -> Option<Span> {
        if self.at(kind) {
            Some(self.bump().span)
        } else {
            None
        }
    }

    /// Takes the current token if it is the identifier `word`.
    pub(crate) fn eat_word(&mut self, word: &str) -> Option<Span> {
        if self.at_word(word) {
            Some(self.bump().span)
        } else {
            None
        }
    }

    /// Takes `kind`, or reports "expected `what`".
    pub(crate) fn expect(&mut self, kind: &TokenKind, what: &str) -> Option<Span> {
        if let Some(span) = self.eat(kind) {
            return Some(span);
        }
        self.expected(what);
        None
    }

    /// Reports "expected `what`, found ..." at the current token, unless the lexer already
    /// reported it.
    pub(crate) fn expected(&mut self, what: &str) {
        if self.at(&TokenKind::Error) {
            return;
        }
        let found = self.kind().describe();
        self.error_here(format!("expected {what}, found {found}"));
    }

    /// The span of the current token.
    pub(crate) fn here(&self) -> Span {
        self.peek().span
    }

    /// The end of the last token taken.
    #[allow(dead_code)] // for the parse functions of statements.rs and tables.rs
    pub(crate) fn last_end(&self) -> usize {
        self.last_end
    }

    /// The span from `start` to the end of the last token taken.
    pub(crate) fn span_from(&self, start: Span) -> Span {
        Span::new(start.start, self.last_end.max(start.start))
    }

    pub(crate) fn error(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic::new(span, message));
    }

    pub(crate) fn error_here(&mut self, message: impl Into<String>) {
        let span = self.here();
        self.error(span, message);
    }

    /// The 1-based line of a byte offset.
    pub(crate) fn line_of(&self, offset: usize) -> usize {
        self.lines.line(offset)
    }

    /// A declared member's name must be `lower_snake_case` (page 02: the naming style is a
    /// language rule, not a lint). A quoted name is exempt: it is quoted to be written as it is.
    pub(crate) fn check_member_name(&mut self, name: &Ident) {
        if name.quoted || !name.name.chars().any(|c| c.is_ascii_uppercase()) {
            return;
        }
        let snake = snake_case(&name.name);
        self.error(
            name.span,
            format!("a member name is lower_snake_case: `.{snake}`"),
        );
    }

    /// An identifier as an [`Ident`], taken.
    pub(crate) fn ident(&mut self) -> Option<Ident> {
        if let TokenKind::Ident(name) = self.kind() {
            let name = name.clone();
            let span = self.bump().span;
            Some(Ident {
                name,
                span,
                quoted: false,
            })
        } else {
            None
        }
    }

    /// An identifier, or "expected `what`".
    pub(crate) fn expect_ident(&mut self, what: &str) -> Option<Ident> {
        let id = self.ident();
        if id.is_none() {
            self.expected(what);
        }
        id
    }

    /// A member's name after a dot: an identifier (any word, `.in` too) or a quoted name.
    pub(crate) fn member_name(&mut self) -> Option<Ident> {
        match self.kind() {
            TokenKind::Ident(name) | TokenKind::Quoted(name) => {
                let quoted = matches!(self.kind(), TokenKind::Quoted(_));
                let name = name.clone();
                let span = self.bump().span;
                Some(Ident { name, span, quoted })
            }
            _ => None,
        }
    }

    /// The place of the cursor, to come back to with [`Parser::restore`].
    pub(crate) fn save(&self) -> (usize, usize, usize) {
        (self.pos, self.last_end, self.diags.len())
    }

    /// Comes back to a place [`Parser::save`] gave, dropping the errors reported since.
    pub(crate) fn restore(&mut self, (pos, last_end, diags): (usize, usize, usize)) {
        self.pos = pos;
        self.last_end = last_end;
        self.diags.truncate(diags);
    }

    /// Runs `f` over another list of tokens (an interpolation's), then comes back.
    pub(crate) fn with_tokens<R>(
        &mut self,
        tokens: Vec<Token>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let tokens = if tokens.is_empty() {
            vec![Token {
                kind: TokenKind::Eof,
                span: Span::at(self.last_end),
                space_before: false,
            }]
        } else {
            tokens
        };
        let saved_tokens = std::mem::replace(&mut self.tokens, tokens);
        let saved_pos = std::mem::replace(&mut self.pos, 0);
        let saved_last = self.last_end;
        let result = f(self);
        self.tokens = saved_tokens;
        self.pos = saved_pos;
        self.last_end = saved_last;
        result
    }

    // -----------------------------------------------------------------------------------------
    // Separators and recovery
    // -----------------------------------------------------------------------------------------

    /// A newline or `;`.
    pub(crate) fn at_separator(&self) -> bool {
        matches!(self.kind(), TokenKind::Newline | TokenKind::Semi)
    }

    /// Whether the current token ends a statement: a newline, `;`, the `}` of the block, or
    /// the end of the file.
    pub(crate) fn at_stmt_end(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::Newline | TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
        )
    }

    pub(crate) fn skip_newlines(&mut self) {
        while self.at(&TokenKind::Newline) {
            self.bump();
        }
    }

    /// Skips newlines and `;`.
    pub(crate) fn skip_separators(&mut self) {
        while self.at_separator() {
            self.bump();
        }
    }

    /// Skips to the end of the statement: the next newline or `;` outside brackets, or the `}`
    /// that closes the block (not taken). Brackets are skipped whole, so a statement with a
    /// block (`if c { ... } else { ... }`) is skipped to its end.
    pub(crate) fn skip_statement(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.kind() {
                TokenKind::Eof => return,
                TokenKind::Newline | TokenKind::Semi | TokenKind::RBrace if depth == 0 => return,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Skips to `closer` outside brackets and takes it. Stops, without taking it, at a `}`
    /// that closes an outer block, and at the end.
    pub(crate) fn skip_to(&mut self, closer: &TokenKind) {
        let mut depth = 0usize;
        loop {
            let kind = self.kind();
            if *kind == TokenKind::Eof {
                return;
            }
            if depth == 0 && kind == closer {
                self.bump();
                return;
            }
            match kind {
                TokenKind::RBrace if depth == 0 => return,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// After a statement: the statement must end here, or the rest of it is an error.
    pub(crate) fn end_of_statement(&mut self) {
        if self.at_stmt_end() {
            return;
        }
        if !self.at(&TokenKind::Error) {
            let found = self.kind().describe();
            self.error_here(format!(
                "expected the end of the statement (a new line or `;`), found {found}"
            ));
        }
        self.skip_statement();
    }

    /// After a statement whose parse began when `before` errors were reported: as
    /// [`Parser::end_of_statement`], but a statement that already reported an error is skipped
    /// to its end with no second error.
    pub(crate) fn end_of_statement_after(&mut self, before: usize) {
        if self.diags.len() > before {
            self.skip_statement();
        } else {
            self.end_of_statement();
        }
    }

    /// Whether the current token begins an item: an item word followed by a name.
    pub(crate) fn at_item_start(&self) -> bool {
        matches!(self.kind(), TokenKind::Ident(w) if ITEM_WORDS.contains(&w.as_str()))
            && matches!(self.nth_kind(1), TokenKind::Ident(_))
    }

    /// After an item at the top of a file: it must end its line.
    fn end_of_item(&mut self) {
        if matches!(
            self.kind(),
            TokenKind::Newline | TokenKind::Semi | TokenKind::Eof
        ) {
            return;
        }
        if !self.at(&TokenKind::Error) {
            let found = self.kind().describe();
            self.error_here(format!(
                "expected a new line after the definition, found {found}"
            ));
        }
        self.recover_item();
    }

    /// Skips to the next line that begins an item (outside brackets), or the end.
    pub(crate) fn recover_item(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.kind() {
                TokenKind::Eof => return,
                TokenKind::Newline if depth == 0 => {
                    self.bump();
                    if self.at_item_start() || matches!(self.kind(), TokenKind::Doc(_)) {
                        return;
                    }
                    continue;
                }
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.bump();
        }
    }

    // -----------------------------------------------------------------------------------------
    // Doc comments
    // -----------------------------------------------------------------------------------------

    /// The file's doc comment: the `//!` lines at its start.
    fn file_doc(&mut self) -> Option<Doc> {
        self.skip_newlines();
        let mut lines = Vec::new();
        let mut span: Option<Span> = None;
        while let TokenKind::FileDoc(text) = self.kind() {
            lines.push(text.clone());
            let s = self.bump().span;
            span = Some(span.map_or(s, |sp| sp.to(s)));
            self.skip_newlines();
        }
        span.map(|span| Doc {
            text: lines.join("\n"),
            span,
        })
    }

    /// The doc comment before an item, a statement or a variant: consecutive `///` lines. A
    /// doc comment that a blank line, a `}` or the end of the file follows documents nothing,
    /// and is an error.
    pub(crate) fn docs(&mut self) -> Option<Doc> {
        let mut lines: Vec<String> = Vec::new();
        let mut span: Option<Span> = None;
        loop {
            match self.kind().clone() {
                TokenKind::Doc(text) => {
                    let token_span = self.here();
                    if let Some(prev) = span
                        && self.line_of(token_span.start) > self.line_of(prev.end) + 1
                    {
                        self.error(
                            prev,
                            "a doc comment goes on the line before what it documents",
                        );
                        lines.clear();
                        span = None;
                    }
                    lines.push(text);
                    span = Some(span.map_or(token_span, |s| s.to(token_span)));
                    self.bump();
                    self.skip_newlines();
                }
                TokenKind::FileDoc(_) => {
                    self.error_here(
                        "a file's doc comment (`//!`) comes first in the file, before anything else",
                    );
                    self.bump();
                    self.skip_newlines();
                }
                _ => break,
            }
        }
        let span = span?;
        let next = self.here();
        let documents_nothing = matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof)
            || self.line_of(next.start) > self.line_of(span.end) + 1;
        if documents_nothing {
            self.error(
                span,
                "a doc comment goes on the line before what it documents",
            );
            return None;
        }
        Some(Doc {
            text: lines.join("\n"),
            span,
        })
    }
}
