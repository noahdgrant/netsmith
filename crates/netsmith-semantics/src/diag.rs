//! Diagnostics: an error, a warning or a note, at a place, with the spec's message.
//!
//! - `rule` is a stable code such as `"02-not-a-member"`. Each area file defines its own
//!   constants; a syntax error's is [`SYNTAX`].
//! - A message is the third column of the spec's rules table, word for word. A message that
//!   names a line gets it from [`line_of`].

use crate::source::{At, Sources};

/// The rule code of every syntax error, passed through from the parser.
pub const SYNTAX: &str = "syntax";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub fn word(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub at: At,
    pub message: String,
    /// Other places the message is about, each with a few words.
    pub related: Vec<(At, String)>,
    pub rule: &'static str,
}

impl Diagnostic {
    pub fn error(rule: &'static str, at: At, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            severity: Severity::Error,
            at,
            message: message.into(),
            related: Vec::new(),
            rule,
        }
    }

    pub fn with_related(mut self, at: At, note: impl Into<String>) -> Diagnostic {
        self.related.push((at, note.into()));
        self
    }
}

/// Whether the parser already reported an error inside `at`: a statement it reported is not
/// reported again by the checker, which sees only what the parser kept of it.
pub(crate) fn syntax_within(diags: &[Diagnostic], at: At) -> bool {
    diags.iter().any(|d| {
        d.rule == SYNTAX
            && d.at.file == at.file
            && d.at.span.start >= at.span.start
            && d.at.span.end <= at.span.end
    })
}

/// The 1-based line of `at`, for a message that names it.
pub fn line_of(sources: &Sources, at: At) -> usize {
    sources.line_col(at).0
}

/// Sorts by file, then by offset; diagnostics at one place keep their order.
pub fn sort(diags: &mut [Diagnostic]) {
    diags.sort_by_key(|d| (d.at.file, d.at.span.start));
}

/// `file:line:col: error: message [rule]`, one per line, with the related places indented.
pub fn render(sources: &Sources, diags: &[Diagnostic]) -> String {
    let mut out = String::new();
    for d in diags {
        let (line, col) = sources.line_col(d.at);
        out.push_str(&format!(
            "{}:{line}:{col}: {}: {} [{}]\n",
            sources.name(d.at.file),
            d.severity.word(),
            d.message,
            d.rule
        ));
        for (at, note) in &d.related {
            let (line, col) = sources.line_col(*at);
            out.push_str(&format!(
                "    {}:{line}:{col}: {note}\n",
                sources.name(at.file)
            ));
        }
    }
    out
}
