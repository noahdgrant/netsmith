//! What a system may reach (page 06, 4.6.4 and 4.7): a board's ports, the interfaces the
//! board declares itself, and its connectors' `Mating` (`Program::builtins.mating`).
//!
//! The join paths are resolved here from the trees (`paths::resolve_quiet`), so this pass
//! does not wait on the join's own lowering, which reports a path that names nothing.

use netsmith_syntax::ast::{self, ExprKind, PathSegment, StmtKind};

use crate::body::Lower;
use crate::check::{Asts, Cx};
use crate::diag::Diagnostic;
use crate::ids::DefId;
use crate::ir::{DefKind, Origin, Place, Step, Ty};
use crate::kinds::{each_stmt, head};
use crate::paths;
use crate::scope::Scope;

/// A system joining inside a board.
pub const SYSTEM_REACH: &str = "06-system-reach";

/// Checks every join of every system.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for i in 0..cx.program.defs.len() {
        let def = DefId::new(i);
        if cx.program.def(def).kind != DefKind::System {
            continue;
        }
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        let Some(d) = asts.definition(item) else {
            continue;
        };
        let mut sides = Vec::new();
        each_stmt(&d.body, &mut |s| {
            if let StmtKind::Join(j) = &s.kind {
                for e in [&j.left, &j.right] {
                    if let ExprKind::Path(p) = &e.kind {
                        sides.push(p);
                    }
                }
            }
        });
        let mut lw = Lower {
            asts,
            cx: &mut *cx,
            def: Some(def),
            file: asts.file_of(item),
            scope: Scope::new(Some(def)),
            misses: None,
        };
        for path in sides {
            if !path.dotted {
                continue;
            }
            let Some(place) = paths::resolve_quiet(&mut lw, path) else {
                continue;
            };
            if let Some(k) = inside(&lw, &place) {
                let written = written(&lw, path, k);
                let at = lw.at(path.span);
                lw.cx.report(Diagnostic::error(
                    SYSTEM_REACH,
                    at,
                    format!(
                        "a system joins a board's ports and its connectors' mating; `{written}` is inside the board"
                    ),
                ));
            }
        }
    }
}

/// The step of `place` that is inside a board and is not a port or a mating: `None` when the
/// place is a board, a port, or a connector's mating (or what is inside one of them).
fn inside(lw: &Lower<'_>, place: &Place) -> Option<usize> {
    let program = &lw.cx.program;
    let mating = program.builtins.mating;
    let is_mating = |ty: &Ty| mating.is_some() && head(ty) == mating;
    let mut steps = place.steps.iter().enumerate();
    // The board.
    let (_, Step::Member(sys, m)) = steps.next()? else {
        return None;
    };
    let board = head(&program.member(*sys, *m).ty)?;
    if program.def(board).kind != DefKind::Board {
        return None;
    }
    let mut first: Option<(usize, DefId, crate::ids::MemberId)> = None;
    let mut rest = Vec::new();
    for (k, step) in steps {
        let Step::Member(d, id) = step else {
            continue;
        };
        if first.is_none() {
            first = Some((k, *d, *id));
        } else {
            rest.push((*d, *id));
        }
    }
    let (k, d, id) = first?;
    let member = program.member(d, id);
    if is_mating(&member.ty) {
        return None;
    }
    let port = d == board
        && matches!(
            member.origin,
            Origin::Declared(_) | Origin::Inherited { .. }
        )
        && head(&member.ty).is_some_and(|h| program.def(h).kind == DefKind::Interface);
    if port {
        return None;
    }
    if rest
        .iter()
        .any(|&(d, id)| is_mating(&program.member(d, id).ty))
    {
        return None;
    }
    Some(k)
}

/// The path through segment `k`, as written: `.a.stage`, `.boards[1].x`.
fn written(lw: &Lower<'_>, path: &ast::Path, k: usize) -> String {
    let mut s = String::new();
    for seg in path.segments.iter().take(k + 1) {
        match seg {
            PathSegment::Member(id) => {
                s.push('.');
                if id.quoted {
                    s.push_str(&format!("'{}'", id.name));
                } else {
                    s.push_str(&id.name);
                }
            }
            PathSegment::Index(e) => {
                s.push('[');
                s.push_str(lw.cx.sources.snippet(lw.at(e.span)).trim());
                s.push(']');
            }
        }
    }
    s
}
