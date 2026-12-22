//! Comments (page 13, 4.5): plain `//`, doc `///` and file doc `//!`. Every comment of a file
//! is kept in `File::comments`, in order; doc comments are also attached to what they document.

use crate::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentKind {
    /// `// ...`
    Line,
    /// `/// ...`, first on its line.
    Doc,
    /// `//! ...`, first on its line.
    FileDoc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    /// The text after the slashes (and `!`), with one leading space dropped.
    pub text: String,
    /// The whole comment, slashes included.
    pub span: Span,
    /// The 1-based line it is on.
    pub line: usize,
}

/// `// lint: off rule`: a linter rule turned off for its line (page 13, 4.5.4). It is a comment
/// for the linter, not part of the language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintOff {
    /// The 1-based line the rules are off on.
    pub line: usize,
    /// The rules named, in order. Several may be named, separated by spaces or commas.
    pub rules: Vec<String>,
    pub span: Span,
}

/// Every `// lint: off ...` among `comments`.
pub fn lint_offs(comments: &[Comment]) -> Vec<LintOff> {
    comments
        .iter()
        .filter(|c| c.kind == CommentKind::Line)
        .filter_map(|c| {
            let rest = c.text.trim().strip_prefix("lint:")?.trim_start();
            let rest = rest.strip_prefix("off")?;
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let rules: Vec<String> = rest
                .split(|ch: char| ch.is_whitespace() || ch == ',')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            Some(LintOff {
                line: c.line,
                rules,
                span: c.span,
            })
        })
        .collect()
}
