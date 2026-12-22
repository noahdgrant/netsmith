//! Message and label templates (page 09; 12 4.1.5): `{expr}`, `{self}` and the text between.
//!
//! - A `{expr}` part is typed as any expression: what it prints is a value of any type
//!   (09 4.5.1). `{self}` is the instance the check or the label is of.
//! - A name in braces that is not a member is reported in the words of 09 and 12
//!   (`` `.volatge` is not a member; did you mean `.voltage`? ``), with the path as written,
//!   in place of the path rule's own message.

use netsmith_syntax::ast::{self, ExprKind, PathSegment, TextPart};

use crate::body::Lower;
use crate::expr;
use crate::ir::{Template, TemplatePiece};
use crate::paths;

/// A name in a message's or a label's braces that is not a member.
pub const NOT_A_MEMBER: &str = "09-brace-not-a-member";

/// The typed template of a text.
pub(crate) fn lower_template(lw: &mut Lower<'_>, text: &ast::Text) -> Template {
    let mut pieces = Vec::new();
    for part in &text.parts {
        match part {
            TextPart::Str { value, .. } => pieces.push(TemplatePiece::Text(value.clone())),
            TextPart::Interp(e) if is_self(e) => pieces.push(TemplatePiece::SelfRef),
            TextPart::Interp(e) => {
                let first = lw.cx.diags.len();
                let typed = expr::lower_expr(lw, e);
                reword(lw, first);
                pieces.push(TemplatePiece::Expr(typed));
            }
        }
    }
    Template { pieces }
}

/// `{self}`.
fn is_self(e: &ast::Expr) -> bool {
    match &e.kind {
        ExprKind::Path(p) => {
            !p.dotted
                && matches!(p.segments.as_slice(), [PathSegment::Member(id)] if id.name == "self" && !id.quoted)
        }
        _ => false,
    }
}

/// Rewords every "not a member" the braces gave since `first`: the path as written, and the
/// nearest member's path. The path rule's message ends in "; did you mean `.name`?" when it
/// has a near name, which is where the name is read from.
fn reword(lw: &mut Lower<'_>, first: usize) {
    for i in first..lw.cx.diags.len() {
        if lw.cx.diags[i].rule != paths::NOT_A_MEMBER {
            continue;
        }
        let at = lw.cx.diags[i].at;
        let src = lw.cx.sources.text(at.file);
        let start = path_start(src.as_bytes(), at.span.start);
        let written = &src[start..at.span.end];
        let before = &src[start..at.span.start];
        let near = lw.cx.diags[i]
            .message
            .split_once("; did you mean `.")
            .and_then(|(_, rest)| rest.strip_suffix("`?"))
            .map(|n| format!("; did you mean `{before}{n}`?"))
            .unwrap_or_default();
        let d = &mut lw.cx.diags[i];
        d.message = format!("`{written}` is not a member{near}");
        d.rule = NOT_A_MEMBER;
    }
}

/// Where the path holding the name at `end` starts: back over names, dots and `[...]`.
fn path_start(src: &[u8], end: usize) -> usize {
    let mut i = end;
    let mut depth = 0usize;
    while i > 0 {
        let c = src[i - 1];
        match c {
            b']' => depth += 1,
            b'[' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            b'.' | b'_' | b'\'' => {}
            _ if c.is_ascii_alphanumeric() => {}
            _ => break,
        }
        i -= 1;
    }
    i
}
