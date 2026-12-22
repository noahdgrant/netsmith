//! Checks and acceptances (page 09).
//!
//! - A check's condition is a `Bool` (an optional `Bool` too: a check that reads an optional
//!   member is not evaluated while it is not given, 09 4.1.2). Its message is a template
//!   (`text.rs`). It goes in `Def::checks`, placed as `Stmt::Check(i)`.
//! - Check names are unique among the checks of a definition, wherever they are written.
//! - `accept PATH.NAME` is a statement of a board or a module. `PATH` is one of its instances,
//!   and `NAME` a check of its type or of a generic the type provides (a check of a generic
//!   holds for every provider, 09 4.4.2). Through a generic-typed member it reaches only the
//!   generic's checks (open question 21). Only a warning or a note may be accepted.

use std::collections::BTreeMap;

use netsmith_syntax::Span;
use netsmith_syntax::ast::{self, PathSegment};

use crate::body::Lower;
use crate::check::Cx;
use crate::diag::{self, Diagnostic, Severity};
use crate::display;
use crate::expr;
use crate::ids::DefId;
use crate::ir::walk;
use crate::ir::{Accept, CheckDecl, Def, DefKind, Program, Stmt, Ty};
use crate::paths;
use crate::suggest::did_you_mean;
use crate::text;

/// A check's condition that is not a `Bool`.
pub const CONDITION: &str = "09-condition";
/// Two checks with one name in a definition.
pub const DUPLICATE: &str = "09-duplicate-name";
/// Accepting a check the instance does not have.
pub const NO_SUCH_CHECK: &str = "09-no-such-check";
/// Accepting an error.
pub const ACCEPT_ERROR: &str = "09-accept-error";
/// `accept` outside a board or a module (no table row: awaiting the owner's wording).
pub const ACCEPT_PLACE: &str = "09-accept-place";
/// `accept` of what is not a check of an instance (no table row: awaiting the owner's
/// wording).
pub const ACCEPT_TARGET: &str = "09-accept-target";

/// `check [name:] COND else SEVERITY "MESSAGE"`: a check in `Def::checks`, placed as
/// `Stmt::Check(i)`.
pub(crate) fn lower_check(lw: &mut Lower<'_>, stmt: &ast::Check, out: &mut Vec<Stmt>) {
    let cond = expr::lower_expr_for(lw, &stmt.cond, Some(&Ty::Bool));
    if !is_bool(&cond.ty) {
        let message = format!(
            "a check's condition is true or false; {} is {}",
            expr::snippet(lw, cond.at),
            expr::words(lw, &cond.ty)
        );
        lw.cx.report(Diagnostic::error(CONDITION, cond.at, message));
    }
    let message = text::lower_template(lw, &stmt.message);
    // Every statement is in a definition's body: an enum variant's block is read by
    // `enums.rs`, which refuses a check there, and a function's body is an expression.
    debug_assert!(lw.def.is_some(), "a check outside a definition");
    let Some(def) = lw.def else {
        return;
    };
    let decl = CheckDecl {
        name: stmt.name.as_ref().map(|n| n.name.clone()),
        name_at: stmt.name.as_ref().map(|n| lw.at(n.span)),
        severity: severity(stmt.severity),
        cond,
        message,
        at: lw.at(stmt.span),
    };
    let checks = &mut lw.cx.program.defs[def.index()].checks;
    out.push(Stmt::Check(checks.len()));
    checks.push(decl);
}

fn is_bool(ty: &Ty) -> bool {
    match ty {
        Ty::Bool | Ty::Error => true,
        Ty::Optional(inner) => is_bool(inner),
        _ => false,
    }
}

fn severity(s: ast::Severity) -> Severity {
    match s {
        ast::Severity::Error => Severity::Error,
        ast::Severity::Warning => Severity::Warning,
        ast::Severity::Note => Severity::Note,
    }
}

/// `accept PATH.NAME "REASON"`: a `Stmt::Accept`.
pub(crate) fn lower_accept(lw: &mut Lower<'_>, stmt: &ast::Accept, out: &mut Vec<Stmt>) {
    let at = lw.at(stmt.span);
    debug_assert!(lw.def.is_some(), "an accept outside a definition");
    if let Some(def) = lw.def {
        let kind = lw.cx.program.def(def).kind;
        if !matches!(kind, DefKind::Board | DefKind::Module) {
            let message = format!(
                "accept is a statement of a board or a module, and this is {}; accept the finding where the {} is used",
                display::kind_words(kind),
                kind.word()
            );
            lw.cx.report(Diagnostic::error(ACCEPT_PLACE, at, message));
            return;
        }
    }
    let path = &stmt.path;
    let (Some(PathSegment::Member(name)), true) = (path.segments.last(), path.segments.len() > 1)
    else {
        let message = "accept names an instance, then one of its checks: `accept .reg.no_dcr_limit \"reason\"`";
        lw.cx
            .report(Diagnostic::error(ACCEPT_TARGET, lw.at(path.span), message));
        return;
    };
    // The instance: the path without its last name (and the dot before it).
    let end = name.span.start.saturating_sub(1).max(path.span.start);
    let instance = ast::Path {
        dotted: path.dotted,
        segments: path.segments[..path.segments.len() - 1].to_vec(),
        span: Span::new(path.span.start, end),
    };
    let Some(target) = paths::lower_path(lw, &instance) else {
        return;
    };
    let reason = stmt
        .reason
        .plain()
        .unwrap_or_else(|| expr::snippet(lw, lw.at(stmt.reason.span)));
    out.push(Stmt::Accept(Accept {
        target,
        check: name.name.clone(),
        check_at: lw.at(name.span),
        reason,
        at,
    }));
}

/// Checks that check names are unique, and that every acceptance names a check that may be
/// accepted.
pub(crate) fn run(cx: &mut Cx) {
    for index in 0..cx.program.defs.len() {
        if cx.program.defs[index].module.is_none() {
            continue;
        }
        unique(cx, DefId::new(index));
        for a in collect_accepts(&cx.program.defs[index]) {
            accept(cx, DefId::new(index), &a);
        }
    }
}

/// Two checks of one name on an instance: two in the definition, or one of its own and one
/// of a generic it provides, whose checks its instances have too (`accept .p.margin` would
/// name two).
fn unique(cx: &mut Cx, def: DefId) {
    let program = &cx.program;
    let d = program.def(def);
    // Each name, with the line of its check and the generic it is from.
    let mut seen: BTreeMap<&str, (usize, Option<&str>)> = BTreeMap::new();
    let mut found = Vec::new();
    // The generic each name came from first, to tell two generics apart.
    let mut first: BTreeMap<&str, DefId> = BTreeMap::new();
    for g in provided(program, def).into_iter().skip(1) {
        let generic = program.def(g);
        for c in &generic.checks {
            let (Some(name), Some(name_at)) = (&c.name, c.name_at) else {
                continue;
            };
            let line = diag::line_of(&cx.sources, name_at);
            match first.get(name.as_str()) {
                None => {
                    first.insert(name, g);
                    seen.insert(name, (line, Some(generic.name.as_str())));
                }
                // Two generics this definition provides, each with a check of one name (the
                // owner, 2026-12-22). One that provides the other reports it itself.
                Some(&other)
                    if other != g
                        && !provided(program, other).contains(&g)
                        && !provided(program, g).contains(&other) =>
                {
                    let (was, _) = seen[name.as_str()];
                    found.push(Diagnostic::error(
                        DUPLICATE,
                        d.at,
                        format!(
                            "the {} has two checks named `{name}`, from {} (line {was}) and from {} (line {line}); an instance has one check of a name",
                            d.kind.word(),
                            program.def(other).name,
                            generic.name
                        ),
                    ));
                }
                Some(_) => {}
            }
        }
    }
    for c in &d.checks {
        let (Some(name), Some(name_at)) = (&c.name, c.name_at) else {
            continue;
        };
        match seen.get(name.as_str()) {
            Some(&(line, from)) => {
                let from = from.map(|g| format!(", from {g}")).unwrap_or_default();
                found.push(Diagnostic::error(
                    DUPLICATE,
                    name_at,
                    format!(
                        "the {} already has a check named `{name}`{from} (line {line})",
                        d.kind.word()
                    ),
                ));
            }
            None => {
                seen.insert(name, (diag::line_of(&cx.sources, name_at), None));
            }
        }
    }
    for f in found {
        cx.report(f);
    }
}

/// Every `accept` of a definition, wherever it is written.
fn collect_accepts(d: &Def) -> Vec<Accept> {
    let mut out = Vec::new();
    walk::def(
        d,
        &mut walk::EachStmt(|s: &Stmt| {
            if let Stmt::Accept(a) = s {
                out.push(a.clone());
            }
        }),
    );
    out
}

/// The definition whose checks an instance of `ty` has.
fn instance_def(program: &Program, def: DefId, ty: &Ty) -> Option<DefId> {
    match ty {
        Ty::Inst { def, .. } => Some(*def),
        Ty::Group { elem, .. } | Ty::Optional(elem) => instance_def(program, def, elem),
        Ty::Param(p) => program.def(def).params.get(p.index())?.bound,
        _ => None,
    }
}

/// `def`, then every generic it provides, at any depth.
fn provided(program: &Program, def: DefId) -> Vec<DefId> {
    let mut seen = vec![def];
    let mut next = 0;
    while next < seen.len() {
        for &g in &program.def(seen[next]).provides {
            if !seen.contains(&g) {
                seen.push(g);
            }
        }
        next += 1;
    }
    seen
}

/// The checks an instance of `def` has: its own, then those of every generic it provides.
fn checks_of(program: &Program, def: DefId) -> Vec<&CheckDecl> {
    provided(program, def)
        .iter()
        .flat_map(|d| program.def(*d).checks.iter())
        .collect()
}

fn accept(cx: &mut Cx, def: DefId, a: &Accept) {
    if matches!(a.target.ty, Ty::Error) {
        return;
    }
    let program = &cx.program;
    let written = cx.sources.snippet(a.target.at).trim().to_string();
    let Some(of) = instance_def(program, def, &a.target.ty) else {
        let shown = display::ty_in(program, def, &a.target.ty);
        let message = format!("`{written}` is a {shown}, which has no checks to accept");
        cx.report(Diagnostic::error(ACCEPT_TARGET, a.target.at, message));
        return;
    };
    let checks = checks_of(program, of);
    if let Some(c) = checks.iter().find(|c| c.name.as_deref() == Some(&a.check)) {
        if c.severity == Severity::Error {
            let message = format!(
                "`{}` is an error, which cannot be accepted; change the design",
                a.check
            );
            cx.report(Diagnostic::error(ACCEPT_ERROR, a.check_at, message));
        }
        return;
    }
    let names: Vec<&str> = checks.iter().filter_map(|c| c.name.as_deref()).collect();
    let near = did_you_mean(&a.check, names.iter().copied()).or_else(|| {
        names
            .iter()
            .copied()
            .find(|n| n.starts_with(a.check.as_str()))
    });
    let has = match near {
        Some(n) => format!("it has `{n}`"),
        None if names.is_empty() => "it has no named check".to_string(),
        None => format!(
            "it has {}",
            names
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let shown = display::ty_in(program, def, &a.target.ty);
    let message = format!(
        "`{written}` ({shown}) has no check named `{}`; {has}",
        a.check
    );
    cx.report(Diagnostic::error(NO_SUCH_CHECK, a.check_at, message));
}
