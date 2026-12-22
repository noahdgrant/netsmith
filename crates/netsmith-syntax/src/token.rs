//! Tokens: what the lexer makes of the text, and the parser reads.

use crate::span::Span;
use crate::units::UnitSpelling;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// Whether whitespace (or a comment, or a newline the layout dropped) comes right before
    /// the token. Spacing carries no meaning in an expression (page 01), but a table row
    /// (`.a passive "A" "1"`, `..250mV 1uA..5uA`) and an `except { .gnd .vdd }` list are
    /// separated by spaces, and their parsers read this.
    pub space_before: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// A name: `Rail`, `voltage`, `check`. Every word of the language is an identifier to the
    /// lexer; the parser reads words in context (see the crate's doc comment).
    Ident(String),
    /// A name in single quotes, `'1'`, for a pin a datasheet numbers.
    Quoted(String),
    /// A number with its unit, if it has one: `100nF`, `3.3V`, `5%`, `4`.
    Number(NumberToken),
    /// A text literal, with its `{expr}` parts lexed into tokens.
    Text(Vec<TextPiece>),
    /// `/// ...`: the doc comment of what follows; the text after the slashes.
    Doc(String),
    /// `//! ...`: the file's doc comment.
    FileDoc(String),
    /// The end of a statement. The layout pass (`crate::layout`) drops the newlines that do
    /// not end one.
    Newline,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    /// `.`
    Dot,
    /// `..`
    DotDot,
    Comma,
    Semi,
    Colon,
    /// `::`
    ColonColon,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    /// `+/-`
    PlusMinus,
    /// `&=`
    AmpEq,
    /// `?=`
    QuestionEq,
    /// `==`
    EqEq,
    /// `!=`
    NotEq,
    /// `<=`
    LtEq,
    /// `>=`
    GtEq,
    Lt,
    Gt,
    /// `=`, which only `fn` uses; elsewhere it is an error with page 04's message.
    Eq,
    /// `=>`
    FatArrow,
    /// `~`
    Tilde,
    /// `~>`
    TildeArrow,
    /// Text the lexer refused, already reported.
    Error,
    Eof,
}

/// A number as written: its digits and its unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberToken {
    /// The digits, with the decimal point if there is one: `"3.3"`.
    pub digits: String,
    pub unit: Option<UnitSpelling>,
}

/// A piece of a text literal.
#[derive(Debug, Clone, PartialEq)]
pub enum TextPiece {
    /// Characters, with the escapes and `{{`/`}}` already replaced.
    Str { value: String, span: Span },
    /// `{expr}`: the tokens of the expression, ending in `Eof`. `span` covers the braces.
    Interp { tokens: Vec<Token>, span: Span },
}

impl TokenKind {
    /// Whether this is the identifier `word`.
    pub fn is_word(&self, word: &str) -> bool {
        matches!(self, TokenKind::Ident(s) if s == word)
    }

    /// A short description, for "expected ..., found ..." messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Ident(s) => format!("`{s}`"),
            TokenKind::Quoted(s) => format!("`'{s}'`"),
            TokenKind::Number(n) => format!(
                "`{}{}`",
                n.digits,
                n.unit.map(|u| u.spelling()).unwrap_or_default()
            ),
            TokenKind::Text(_) => "text".into(),
            TokenKind::Doc(_) => "a doc comment".into(),
            TokenKind::FileDoc(_) => "a file doc comment".into(),
            TokenKind::Newline => "the end of the line".into(),
            TokenKind::Eof => "the end of the file".into(),
            TokenKind::Error => "an error".into(),
            other => format!("`{}`", other.punct()),
        }
    }

    fn punct(&self) -> &'static str {
        match self {
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBracket => "[",
            TokenKind::RBracket => "]",
            TokenKind::LBrace => "{",
            TokenKind::RBrace => "}",
            TokenKind::Dot => ".",
            TokenKind::DotDot => "..",
            TokenKind::Comma => ",",
            TokenKind::Semi => ";",
            TokenKind::Colon => ":",
            TokenKind::ColonColon => "::",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Caret => "^",
            TokenKind::PlusMinus => "+/-",
            TokenKind::AmpEq => "&=",
            TokenKind::QuestionEq => "?=",
            TokenKind::EqEq => "==",
            TokenKind::NotEq => "!=",
            TokenKind::LtEq => "<=",
            TokenKind::GtEq => ">=",
            TokenKind::Lt => "<",
            TokenKind::Gt => ">",
            TokenKind::Eq => "=",
            TokenKind::FatArrow => "=>",
            TokenKind::Tilde => "~",
            TokenKind::TildeArrow => "~>",
            _ => "?",
        }
    }
}
