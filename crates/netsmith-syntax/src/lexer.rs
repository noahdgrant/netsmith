//! The lexer: text to tokens, before the layout pass decides which newlines end a statement.
//!
//! Outside text literals and comments the source is ASCII (page 01). A number takes the unit
//! written right after it (`100nF`); the spelling is checked here and converted later.

use crate::comments::{Comment, CommentKind};
use crate::span::{Diagnostic, LineIndex, Span};
use crate::token::{NumberToken, TextPiece, Token, TokenKind};
use crate::units::{Suffix, UnitSpelling, is_unit_spelling, read_suffix};

/// What the lexer makes of a source.
pub struct Lexed {
    /// The tokens, with a `Newline` for every line break, ending in `Eof`.
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
}

/// Lexes `src`, adding its errors to `diags`.
pub fn lex(src: &str, diags: &mut Vec<Diagnostic>) -> Lexed {
    let mut lexer = Lexer {
        src,
        pos: 0,
        lines: LineIndex::new(src),
        line_has_token: false,
        comments: Vec::new(),
        diags,
    };
    let mut tokens = Vec::new();
    loop {
        let token = lexer.token(false);
        let eof = token.kind == TokenKind::Eof;
        tokens.push(token);
        if eof {
            break;
        }
    }
    let tokens = join_spaced_units(src, tokens, lexer.diags);
    Lexed {
        tokens,
        comments: lexer.comments,
    }
}

struct Lexer<'a, 'd> {
    src: &'a str,
    pos: usize,
    lines: LineIndex,
    /// Whether a token is already on the current line (so a `///` here is a plain comment).
    line_has_token: bool,
    comments: Vec<Comment>,
    diags: &'d mut Vec<Diagnostic>,
}

impl Lexer<'_, '_> {
    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(n)
    }

    fn rest(&self) -> &str {
        &self.src[self.pos..]
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic::new(span, message));
    }

    /// The next token. Inside an interpolation (`in_text`), comments are not read and a
    /// newline is returned as `Newline` for the caller to refuse.
    fn token(&mut self, in_text: bool) -> Token {
        let mut space = self.pos == 0 || !self.line_has_token;
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => {
                    self.bump();
                    space = true;
                }
                Some('/') if !in_text && self.rest().starts_with("//") => {
                    if let Some(token) = self.comment() {
                        return token;
                    }
                    space = true;
                }
                _ => break,
            }
        }
        let start = self.pos;
        let Some(c) = self.peek() else {
            return Token {
                kind: TokenKind::Eof,
                span: Span::at(start),
                space_before: space,
            };
        };
        let kind = self.token_kind(c, start, in_text);
        self.line_has_token = kind != TokenKind::Newline;
        Token {
            kind,
            span: Span::new(start, self.pos),
            space_before: space,
        }
    }

    /// Reads a comment at `//`. A doc comment first on its line is also a token.
    fn comment(&mut self) -> Option<Token> {
        let start = self.pos;
        let end = self
            .rest()
            .find('\n')
            .map_or(self.src.len(), |i| self.pos + i);
        let raw = &self.src[start..end];
        let first_on_line = !self.line_has_token;
        let (kind, body) = if let Some(body) = raw.strip_prefix("//!") {
            (CommentKind::FileDoc, body)
        } else if let Some(body) = raw.strip_prefix("///")
            && !body.starts_with('/')
        {
            (CommentKind::Doc, body)
        } else {
            (CommentKind::Line, &raw[2..])
        };
        let kind = if first_on_line {
            kind
        } else {
            CommentKind::Line
        };
        let body = if kind == CommentKind::Line {
            &raw[2..]
        } else {
            body
        };
        let text = body
            .strip_prefix(' ')
            .unwrap_or(body)
            .trim_end_matches('\r');
        let span = Span::new(start, end);
        self.comments.push(Comment {
            kind,
            text: text.to_string(),
            span,
            line: self.lines.line(start),
        });
        self.pos = end;
        let token_kind = match kind {
            CommentKind::Line => return None,
            CommentKind::Doc => TokenKind::Doc(text.to_string()),
            CommentKind::FileDoc => TokenKind::FileDoc(text.to_string()),
        };
        self.line_has_token = true;
        Some(Token {
            kind: token_kind,
            span,
            space_before: true,
        })
    }

    fn token_kind(&mut self, c: char, start: usize, in_text: bool) -> TokenKind {
        if c == '\n' {
            self.bump();
            return TokenKind::Newline;
        }
        if c.is_ascii_digit() {
            return self.number(start);
        }
        if c.is_ascii_alphabetic() || c == '_' {
            while matches!(self.peek(), Some(ch) if ch.is_ascii_alphanumeric() || ch == '_') {
                self.bump();
            }
            return TokenKind::Ident(self.src[start..self.pos].to_string());
        }
        if c == '"' {
            self.bump();
            self.line_has_token = true;
            return self.text(start, false);
        }
        if in_text && c == '\\' && self.peek_at(1) == Some('"') {
            // Inside `{ }` a text is written with plain quotes (page 09):
            // `{.qualification else "not stated"}`. Read `\"..\"` as that text, so
            // one error is all it gives.
            self.bump();
            self.bump();
            self.error(
                Span::new(start, self.pos),
                "inside `{ }` a text is written with plain quotes: `\"not stated\"`, not `\\\"not stated\\\"`",
            );
            return self.text(start, true);
        }
        if c == '\'' {
            return self.quoted(start);
        }
        self.bump();
        let two = |lexer: &mut Self, next: char, yes: TokenKind, no: TokenKind| {
            if lexer.peek() == Some(next) {
                lexer.bump();
                yes
            } else {
                no
            }
        };
        match c {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            ',' => TokenKind::Comma,
            ';' => TokenKind::Semi,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '^' => TokenKind::Caret,
            '-' => TokenKind::Minus,
            '.' => two(self, '.', TokenKind::DotDot, TokenKind::Dot),
            ':' => two(self, ':', TokenKind::ColonColon, TokenKind::Colon),
            '+' => {
                if self.rest().starts_with("/-") {
                    self.bump();
                    self.bump();
                    TokenKind::PlusMinus
                } else {
                    TokenKind::Plus
                }
            }
            '~' => two(self, '>', TokenKind::TildeArrow, TokenKind::Tilde),
            '<' => two(self, '=', TokenKind::LtEq, TokenKind::Lt),
            '>' => two(self, '=', TokenKind::GtEq, TokenKind::Gt),
            '=' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::EqEq
                }
                Some('>') => {
                    self.bump();
                    TokenKind::FatArrow
                }
                _ => TokenKind::Eq,
            },
            '&' if self.peek() == Some('=') => {
                self.bump();
                TokenKind::AmpEq
            }
            '?' if self.peek() == Some('=') => {
                self.bump();
                TokenKind::QuestionEq
            }
            '!' if self.peek() == Some('=') => {
                self.bump();
                TokenKind::NotEq
            }
            '&' => {
                self.error(
                    Span::new(start, self.pos),
                    "there is no `&`: write `and`, or `&=` for a narrowing",
                );
                TokenKind::Error
            }
            '!' => {
                self.error(Span::new(start, self.pos), "there is no `!`: write `not`");
                TokenKind::Error
            }
            '#' => {
                // An attribute, `#[kind(capacitor)]`: report it once and skip it.
                if self.peek() == Some('[') {
                    let mut depth = 0usize;
                    while let Some(ch) = self.peek() {
                        if ch == '\n' {
                            break;
                        }
                        self.bump();
                        if ch == '[' {
                            depth += 1;
                        } else if ch == ']' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                    }
                }
                let message = attribute_message(&self.src[start..self.pos]);
                self.error(Span::new(start, self.pos), message);
                TokenKind::Error
            }
            '±' => {
                self.error(Span::new(start, self.pos), "write '+/-'");
                TokenKind::PlusMinus
            }
            'Ω' => {
                self.error(Span::new(start, self.pos), "write 'ohm'");
                TokenKind::Error
            }
            'µ' | 'μ' => {
                self.error(Span::new(start, self.pos), "write 'u'");
                TokenKind::Error
            }
            '°' => {
                self.error(Span::new(start, self.pos), "write 'degC'");
                TokenKind::Error
            }
            c if !c.is_ascii() => {
                self.error(
                    Span::new(start, self.pos),
                    format!("`{c}` is not ASCII: outside text and comments, write ASCII only"),
                );
                TokenKind::Error
            }
            c => {
                self.error(
                    Span::new(start, self.pos),
                    format!("`{c}` has no meaning here"),
                );
                TokenKind::Error
            }
        }
    }

    /// A number and the unit right after it.
    fn number(&mut self, start: usize) -> TokenKind {
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.bump();
        }
        if self.peek() == Some('.') && matches!(self.peek_at(1), Some(c) if c.is_ascii_digit()) {
            self.bump();
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.bump();
            }
        }
        let digits = self.src[start..self.pos].to_string();
        let suffix_start = self.pos;
        let mut suffix = String::new();
        let mut replaced: Vec<(Span, &'static str)> = Vec::new();
        loop {
            let at = self.pos;
            match self.peek() {
                Some(c) if c.is_ascii_alphanumeric() || c == '_' => {
                    self.bump();
                    suffix.push(c);
                }
                Some('Ω') => {
                    self.bump();
                    suffix.push_str("ohm");
                    replaced.push((Span::new(at, self.pos), "write 'ohm'"));
                }
                Some('µ' | 'μ') => {
                    self.bump();
                    suffix.push('u');
                    replaced.push((Span::new(at, self.pos), "write 'u'"));
                }
                Some('°') if self.peek_at(1) == Some('C') => {
                    self.bump();
                    self.bump();
                    suffix.push_str("degC");
                    replaced.push((Span::new(at, self.pos), "write 'degC'"));
                }
                _ => break,
            }
        }
        if self.peek() == Some('%') {
            self.bump();
            suffix.push('%');
        }
        for (span, message) in replaced {
            self.error(span, message);
        }
        let suffix_span = Span::new(suffix_start, self.pos);
        let number_span = Span::new(start, self.pos);
        let unit = if suffix.is_empty() {
            None
        } else {
            self.unit(&digits, &suffix, suffix_span, number_span)
        };
        TokenKind::Number(NumberToken { digits, unit })
    }

    fn unit(
        &mut self,
        digits: &str,
        suffix: &str,
        suffix_span: Span,
        number_span: Span,
    ) -> Option<UnitSpelling> {
        let mut chars = suffix.chars();
        let first = chars.next();
        let second = chars.next();
        if matches!(first, Some('e' | 'E')) && matches!(second, Some(c) if c.is_ascii_digit()) {
            self.error(
                number_span,
                "there is no exponent form: write a prefix with the unit (5e3 is 5k)",
            );
            return None;
        }
        if digits == "0" && matches!(first, Some('x' | 'X')) && second.is_some() {
            self.error(
                number_span,
                "there is no hex form: write the number in decimal",
            );
            return None;
        }
        match read_suffix(suffix) {
            Suffix::Unit(unit) => Some(unit),
            Suffix::NoPrefixAllowed(unit) => {
                self.error(suffix_span, format!("{} takes no prefix", unit.spelling()));
                Some(UnitSpelling { prefix: None, unit })
            }
            Suffix::PrefixOnly(prefix) => {
                self.error(
                    number_span,
                    format!(
                        "`{digits}{}` has no unit: write the unit after the prefix, as in {digits}{}ohm",
                        prefix.spelling(),
                        prefix.spelling()
                    ),
                );
                None
            }
            Suffix::Unknown => {
                self.error(suffix_span, format!("unknown unit '{suffix}'"));
                None
            }
        }
    }

    /// A text literal, after its opening quote (`"`, or `\"` inside an interpolation).
    fn text(&mut self, start: usize, escaped_quote: bool) -> TokenKind {
        let body_start = self.pos;
        let mut pieces = Vec::new();
        let mut buf = String::new();
        let mut buf_start = self.pos;
        let flush = |pieces: &mut Vec<TextPiece>, buf: &mut String, from: usize, to: usize| {
            if !buf.is_empty() {
                pieces.push(TextPiece::Str {
                    value: std::mem::take(buf),
                    span: Span::new(from, to),
                });
            }
        };
        let mut end;
        loop {
            let at = self.pos;
            end = at;
            let Some(c) = self.peek() else {
                self.error(
                    Span::new(start, self.pos),
                    "this text is not closed: a text value ends with `\"` on its line",
                );
                break;
            };
            if escaped_quote && self.rest().starts_with("\\\"") {
                self.bump();
                self.bump();
                break;
            }
            if c == '"' && !escaped_quote {
                self.bump();
                break;
            }
            if c == '\n' {
                self.error(
                    Span::new(start, self.pos),
                    "this text is not closed: a text value ends with `\"` on its line",
                );
                break;
            }
            match c {
                '\\' => {
                    self.bump();
                    match self.peek() {
                        Some('"') => buf.push('"'),
                        Some('\\') => buf.push('\\'),
                        Some('n') => buf.push('\n'),
                        Some('t') => buf.push('\t'),
                        other => {
                            let shown = other.map(String::from).unwrap_or_default();
                            let end = self.pos + other.map_or(0, char::len_utf8);
                            self.error(
                                Span::new(at, end),
                                format!(
                                    "unknown escape `\\{shown}`: the escapes are \\\", \\\\, \\n and \\t"
                                ),
                            );
                        }
                    }
                    if let Some(ch) = self.peek()
                        && ch != '\n'
                    {
                        self.bump();
                    }
                }
                '{' if self.peek_at(1) == Some('{') => {
                    self.bump();
                    self.bump();
                    buf.push('{');
                }
                '}' if self.peek_at(1) == Some('}') => {
                    self.bump();
                    self.bump();
                    buf.push('}');
                }
                '{' => {
                    let column = self.src[body_start..at].chars().count() + 1;
                    self.bump();
                    match self.interpolation() {
                        Some(tokens) => {
                            flush(&mut pieces, &mut buf, buf_start, at);
                            pieces.push(TextPiece::Interp {
                                tokens,
                                span: Span::new(at, self.pos),
                            });
                            buf_start = self.pos;
                        }
                        None => {
                            // No `}` on the line: the brace is reported, and the rest is read
                            // as characters, so the text ends at its own quote.
                            self.error(
                                Span::new(at, at + 1),
                                format!(
                                    "the message opens {{ at column {column} and does not close it"
                                ),
                            );
                        }
                    }
                }
                '}' => {
                    self.bump();
                    self.error(Span::new(at, self.pos), "a `}` in text is written `}}`");
                }
                _ => {
                    self.bump();
                    buf.push(c);
                }
            }
        }
        flush(&mut pieces, &mut buf, buf_start, end);
        TokenKind::Text(pieces)
    }

    /// The tokens of `{expr}` in a text, after the `{`; takes the closing `}`. `None`, with
    /// nothing taken and nothing reported, when no `}` closes it on its line.
    fn interpolation(&mut self) -> Option<Vec<Token>> {
        let start = self.pos;
        let diags = self.diags.len();
        let line_had_token = self.line_has_token;
        let mut tokens = Vec::new();
        let mut depth = 0usize;
        loop {
            let token = self.token(true);
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace if depth == 0 => {
                    tokens.push(Token {
                        kind: TokenKind::Eof,
                        span: token.span,
                        space_before: token.space_before,
                    });
                    return Some(tokens);
                }
                TokenKind::RBrace => depth -= 1,
                TokenKind::Newline | TokenKind::Eof => {
                    self.pos = start;
                    self.diags.truncate(diags);
                    self.line_has_token = line_had_token;
                    return None;
                }
                _ => {}
            }
            tokens.push(token);
        }
    }

    /// A name in single quotes: `'1'`.
    fn quoted(&mut self, start: usize) -> TokenKind {
        self.bump();
        let body = self.pos;
        while let Some(c) = self.peek() {
            if c == '\'' || c == '\n' {
                break;
            }
            self.bump();
        }
        let name = self.src[body..self.pos].to_string();
        if self.peek() == Some('\'') {
            self.bump();
        } else {
            self.error(
                Span::new(start, self.pos),
                "this quoted name is not closed: it ends with `'` on its line",
            );
        }
        if name.is_empty() {
            self.error(Span::new(start, self.pos), "a quoted name is not empty");
        } else if !name.is_ascii() {
            self.error(
                Span::new(start, self.pos),
                "a quoted name is ASCII: outside text and comments, write ASCII only",
            );
        }
        TokenKind::Quoted(name)
    }
}

/// `3.3 V`: a number with no unit, then a space and a unit on the same line, is an error with
/// page 01's message; the two are read as one number, so the parser goes on as if it had been
/// written `3.3V`.
fn join_spaced_units(src: &str, tokens: Vec<Token>, diags: &mut Vec<Diagnostic>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    for token in tokens {
        if let TokenKind::Ident(word) = &token.kind
            && token.space_before
            && is_unit_spelling(word)
            && let Some(prev) = out.last_mut()
            && let TokenKind::Number(number) = &mut prev.kind
            && number.unit.is_none()
            && let Suffix::Unit(unit) = read_suffix(word)
        {
            let span = prev.span.to(token.span);
            diags.push(Diagnostic::new(
                span,
                format!(
                    "write the unit right after the number: {}{}",
                    span_text(src, prev.span),
                    word
                ),
            ));
            number.unit = Some(unit);
            prev.span = span;
            continue;
        }
        out.push(token);
    }
    out
}

fn span_text(src: &str, span: Span) -> &str {
    span.text(src)
}

/// The message for an attribute, `#[...]`. A part's kind, `#[kind(capacitor)]`, is page 12's
/// built-in member, and the message writes it out; another attribute gets the same advice.
fn attribute_message(attribute: &str) -> String {
    let kind = attribute
        .strip_prefix("#[kind(")
        .and_then(|rest| rest.strip_suffix(")]"))
        .map(str::trim)
        .filter(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    match kind {
        Some(kind) => {
            let variant: String = kind
                .split('_')
                .filter(|w| !w.is_empty())
                .map(|w| {
                    let mut chars = w.chars();
                    let first = chars.next().expect("not empty").to_ascii_uppercase();
                    std::iter::once(first).chain(chars).collect::<String>()
                })
                .collect();
            format!("the language has no attributes: write .kind ?= PartKind::{variant}")
        }
        None => "the language has no attributes: what the tools read is a built-in member, such as `.kind ?= PartKind::Capacitor`".into(),
    }
}
