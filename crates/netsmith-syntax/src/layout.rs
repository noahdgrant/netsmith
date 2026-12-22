//! Which newlines end a statement (pages 01 and 02).
//!
//! - A statement ends at a newline or a `;`.
//! - Inside `( )` (and `[ ]`) a newline is a space. Inside `{ }` a newline separates
//!   statements; the parsers of lists in braces (sets, curves, `match` arms) skip it.
//! - A line that begins with `else`, `then`, `from` or a binary operator other than `-`
//!   continues the statement above it. A line that begins with `-` starts a new statement.
//!
//! The binary operators are page 11's (`*` `/` `+` `..` `+/-` `==` `!=` `<=` `>=` `<` `>` `in`
//! `and` `or`) and the operators of a statement (`&=` `?=` `~` `~>`, and `=`, which is an error
//! that reads better with its line). See [`continues`].
//!
//! The pass also collapses runs of newlines into one and drops a doc comment's line break
//! inside parentheses, where a doc comment documents nothing.

use crate::token::{Token, TokenKind};

/// Whether a line that begins with `kind` continues the statement above it.
pub fn continues(kind: &TokenKind) -> bool {
    match kind {
        TokenKind::Ident(word) => matches!(
            word.as_str(),
            "else" | "then" | "from" | "in" | "and" | "or"
        ),
        TokenKind::Star
        | TokenKind::Slash
        | TokenKind::Plus
        | TokenKind::DotDot
        | TokenKind::PlusMinus
        | TokenKind::EqEq
        | TokenKind::NotEq
        | TokenKind::LtEq
        | TokenKind::GtEq
        | TokenKind::Lt
        | TokenKind::Gt
        | TokenKind::AmpEq
        | TokenKind::QuestionEq
        | TokenKind::Eq
        | TokenKind::Tilde
        | TokenKind::TildeArrow => true,
        _ => false,
    }
}

/// Drops the newlines that do not end a statement.
pub fn layout(tokens: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut stack: Vec<TokenKind> = Vec::new();
    for mut token in tokens {
        let in_parens = matches!(stack.last(), Some(TokenKind::LParen | TokenKind::LBracket));
        match &token.kind {
            TokenKind::Newline => {
                if in_parens
                    || matches!(
                        out.last(),
                        None | Some(Token {
                            kind: TokenKind::Newline,
                            ..
                        })
                    )
                {
                    continue;
                }
                out.push(token);
                continue;
            }
            TokenKind::Doc(_) if in_parens => continue,
            kind if continues(kind) => {
                if matches!(
                    out.last(),
                    Some(Token {
                        kind: TokenKind::Newline,
                        ..
                    })
                ) {
                    out.pop();
                    token.space_before = true;
                }
            }
            _ => {}
        }
        match &token.kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                stack.push(token.kind.clone());
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                // A stray closer pops nothing it does not match: the parser reports it.
                let open = match token.kind {
                    TokenKind::RParen => TokenKind::LParen,
                    TokenKind::RBracket => TokenKind::LBracket,
                    _ => TokenKind::LBrace,
                };
                if let Some(pos) = stack.iter().rposition(|k| *k == open) {
                    stack.truncate(pos);
                }
            }
            _ => {}
        }
        out.push(token);
    }
    out
}
