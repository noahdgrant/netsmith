//! Nets (page 05, 4.5 and 4.6.3): a net named with `&=` only in a board, and `unused`.
//!
//! - A net is named by narrowing a pin's `.net` (4.5.1). Only a board does (4.5.2): a part, an
//!   interface, a generic, a module or a system that narrowed one would give every instance
//!   the same net. A default (`?=`) may be written anywhere.
//! - Two names on one net, and the name of a net nobody names, are elaboration's (4.5.3–4).
//! - `unused .x` lowers its paths, at any depth (4.6.3); whether a pin is joined is
//!   elaboration's.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::diag::Diagnostic;
use crate::ir::{DefKind, Program, RelOp, Step, Stmt, TExprKind};
use crate::paths;

/// A net named outside a board (05 4.5.2).
pub const NET_OUTSIDE_BOARD: &str = "05-net-outside-board";

/// `unused .x`: a `Stmt::Unused`.
pub(crate) fn lower_unused(lw: &mut Lower<'_>, stmt: &ast::Unused, out: &mut Vec<Stmt>) {
    let places: Vec<_> = stmt
        .paths
        .iter()
        .filter_map(|p| paths::lower_path(lw, p))
        .collect();
    if !places.is_empty() {
        out.push(Stmt::Unused(places));
    }
}

/// Checks that only a board names a net.
pub(crate) fn run(cx: &mut Cx) {
    let mut diags = Vec::new();
    for def in &cx.program.defs {
        if def.module.is_none() || def.kind == DefKind::Board {
            continue;
        }
        let word = def.kind.word();
        let mut walk = |stmts: &[Stmt]| named(&cx.program, word, stmts, &mut diags);
        walk(&def.body);
        if let Some(support) = &def.support {
            walk(support);
        }
    }
    for d in diags {
        cx.report(d);
    }
}

fn named(program: &Program, word: &str, stmts: &[Stmt], diags: &mut Vec<Diagnostic>) {
    for s in stmts {
        match s {
            Stmt::Relation(r) if r.op == RelOp::Narrow => {
                if let TExprKind::Place(p) = &r.left.kind
                    && let Some(Step::Member(d, m)) = p.steps.last()
                    && Some(*d) == program.builtins.pin
                    && program.member(*d, *m).name == "net"
                {
                    diags.push(Diagnostic::error(
                        NET_OUTSIDE_BOARD,
                        r.at,
                        format!(
                            "only a board names a net: name it where the board uses this {word}"
                        ),
                    ));
                }
            }
            Stmt::Decl { block, .. } => named(program, word, block, diags),
            Stmt::If {
                then, otherwise, ..
            } => {
                named(program, word, then, diags);
                named(program, word, otherwise, diags);
            }
            Stmt::Match { arms, .. } => {
                for (_, body) in arms {
                    named(program, word, body, diags);
                }
            }
            Stmt::For { body, .. } => named(program, word, body, diags),
            _ => {}
        }
    }
}
