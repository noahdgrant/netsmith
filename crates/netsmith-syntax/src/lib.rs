//! The parser of the reset language (`docs/spec`): source text to a syntax tree, with every
//! syntax error of a file.
//!
//! - [`parse_file`] reads a whole file; [`parse_fragment`] reads a piece of source that is not
//!   one (definitions and statements in any order), as a spec example often is;
//!   [`parse_expr`] reads one expression, a catalog cell.
//! - Every node of the tree ([`ast`]) has a byte [`Span`]. An error is a [`Diagnostic`]: a
//!   span and a message, in the spec's wording where its tables give one.
//! - The lexer ([`lexer`]) reads the text, and the layout pass ([`layout`]) decides which
//!   newlines end a statement (pages 01 and 02).
//! - [`print`] writes a tree as an S-expression, for tests; [`format()`] writes a source in
//!   the one layout of the language, and [`fingerprint`] says whether two sources say the same
//!   apart from their comments.
//!
//! # Words
//!
//! The language reserves as few words as it can. To the lexer every word is an identifier,
//! and the parser reads a word as a keyword only where its place says so:
//!
//! - **After a dot, every word is a member's name:** `.in`, `.from`, `.check` and `.x` are
//!   members (page 07's `dc load_switch(input: .in, ...)`).
//! - **At the top of a file,** `part`, `interface`, `generic`, `module`, `board`, `system`,
//!   `enum`, `fn` and `import` begin an item when a name follows them.
//! - **At the start of a statement,** `check`, `accept`, `if`, `match`, `for`, `case`,
//!   `unused`, `pins`, `order`, `offer`, `dc` and `support` begin their statement. A statement
//!   that begins with a bare name begins with a bound name (`for e in ...`), which therefore
//!   may not be one of these words.
//! - **In an expression,** `and`, `or`, `not`, `in`, `else`, `if`, `then`, `match`, `true` and
//!   `false` are operators and literals. `steps` and `linear` begin a curve only before `{`.
//!   A bare name may not be `else`, `then`, `and`, `or`, `in`, `where`, `from`, `on`, `over`,
//!   `own`, `optional`, `except` or `source`: these words end an operand (so `1.8V..` before
//!   one has an open high end).
//! - **In a type,** `x` (a group), `over` (a curve), `own`, `optional`, `Pin`, the pin kinds
//!   (`power`, `input`, ...) and the pin facts (`may_float`, `must_join`, `abs_min`,
//!   `abs_max`, `from`) are read where a type allows them.
//! - **Elsewhere** a word is a keyword only in its construct: `provides` after a
//!   definition's name, `where` in an aggregate, `error`, `warning` and `note` after a check's
//!   `else`, `except` after a map join, `in` and `on` in pin rows and offers, `source` and a
//!   supplier in an order row.
//!
//! A name that begins with an upper-case letter is a type (or an enum, before `::`); one
//! that begins with a lower-case letter is a member, a bound name or a function. The naming
//! rule itself (page 02) is the checker's.

pub mod ast;
pub mod comments;
pub mod format;
pub mod layout;
pub mod lexer;
mod parse;
pub mod print;
pub mod span;
pub mod token;
pub mod units;

pub use comments::{Comment, CommentKind, LintOff, lint_offs};
pub use format::{FormatError, fingerprint, format, format_fragment};
pub use parse::{parse_expr, parse_file, parse_fragment};
pub use span::{Diagnostic, LineIndex, Span};

/// The tokens of `src` after the layout pass, and the lexer's errors: what the parser reads.
pub fn tokens(src: &str) -> (Vec<token::Token>, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let lexed = lexer::lex(src, &mut diags);
    (layout::layout(lexed.tokens), diags)
}
