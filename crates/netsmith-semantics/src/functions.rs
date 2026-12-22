//! User functions (page 11, 4.5): signatures, bodies, purity, recursion, and their calls.
//!
//! - Every signature is lowered before any body, so a body may call a function declared after
//!   it. A function's parameters are its binders `0..n`; the names its aggregates bind follow
//!   (`Lower::add_binder`, with the function in `Scope::of_function`).
//! - A function is pure (4.5.2): a dotted path, which reads a member of the block that calls
//!   it, and a question about the circuit are refused in its body.
//! - No function calls itself, directly or through others (4.5.4): one error for each set of
//!   functions that call one another, at the first of them.
//! - Argument and result types are checked at the declaration and at each call (4.5.5).
//!
//! Beyond the table (awaiting the owner's review): the messages for a question in a function
//! (`a function asks no question about the circuit; pass voltage(a, b) as one`), a result of
//! the wrong type (`` `tau` gives a Time, and its formula is a Resistance ``), a call with the
//! wrong number of values (`` `tau` takes 2 values, and this has 1 ``) or a value of the wrong
//! type (`` `tau` takes a Capacitance for `c`, and this is a Voltage ``), a parameter named
//! twice (`` `a` is already a parameter of `f` ``), and the related note of a recursion
//! through others (`` and `g` calls `f` ``).

use std::collections::BTreeSet;

use netsmith_syntax::ast::{self, ExprKind, ItemKind, PathSegment, TextPart};

use crate::body::Lower;
use crate::check::{Asts, Cx};
use crate::diag::Diagnostic;
use crate::expr::{self, same_q, words};
use crate::ids::FnId;
use crate::imports::{self, Named};
use crate::ir::{Binder, TExpr, TExprKind, Ty};
use crate::provides::provides;
use crate::scope::Scope;
use crate::source::At;
use crate::{conditions, types};

/// A function's body reads a member of the block that calls it.
pub const READS_MEMBER: &str = "11-function-member";
/// A function's body asks a question about the circuit.
pub const ASKS_QUESTION: &str = "11-function-question";
/// A function calls itself, directly or through others.
pub const RECURSION: &str = "11-function-recursion";
/// A function's formula is not of its result's type.
pub const RESULT: &str = "11-function-result";
/// A call of a user function with the wrong number or types of values.
pub const ARGUMENTS: &str = "11-function-arguments";
/// Two parameters of one function with one name.
pub const PARAMETER_TWICE: &str = "11-parameter-twice";

/// The questions of pages 10 and 14, which a function may not ask (the aggregates it may).
const QUESTIONS: &[&str] = &[
    "connected",
    "voltage",
    "parts_on",
    "ends",
    "chain_start",
    "upstream",
    "board",
    "used",
    "up_at",
    "time_at",
];

/// Lowers every function's signature and body into `Program::fns`, and checks that none
/// reads a member or calls itself.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    let items: Vec<(FnId, &ast::FnDef)> = (0..cx.program.fns.len())
        .filter_map(|i| {
            let f = FnId::new(i);
            match &asts.item(cx.fn_item(f)?).kind {
                ItemKind::Fn(d) => Some((f, d)),
                _ => None,
            }
        })
        .collect();
    for &(f, d) in &items {
        signature(asts, cx, f, d);
    }
    for &(f, d) in &items {
        body(asts, cx, f, d);
    }
    recursion(cx);
}

/// The parameters' types, as binders, and the result's type.
fn signature(asts: &Asts, cx: &mut Cx, f: FnId, d: &ast::FnDef) {
    let Some(item) = cx.fn_item(f) else {
        return;
    };
    let file = asts.file_of(item);
    let mut binders: Vec<Binder> = Vec::new();
    for p in &d.params {
        let ty = types::lower_type(cx, file, None, &p.ty);
        let at = At::new(file, p.name.span);
        if binders.iter().any(|b| b.name == p.name.name) {
            cx.report(Diagnostic::error(
                PARAMETER_TWICE,
                at,
                format!(
                    "`{}` is already a parameter of `{}`",
                    p.name.name, d.name.name
                ),
            ));
        }
        binders.push(Binder {
            name: p.name.name.clone(),
            ty,
            at,
        });
    }
    let ret = types::lower_type(cx, file, None, &d.ret);
    let function = &mut cx.program.fns[f.index()];
    function.binders = binders;
    function.ret = ret;
}

/// The body, typed against the result, with the parameters bound.
fn body(asts: &Asts, cx: &mut Cx, f: FnId, d: &ast::FnDef) {
    let Some(item) = cx.fn_item(f) else {
        return;
    };
    let file = asts.file_of(item);
    let mut lw = Lower {
        asts,
        cx: &mut *cx,
        def: None,
        file,
        scope: Scope::of_function(f),
    };
    impure(&mut lw, &d.body);
    let params: Vec<(String, Ty)> = lw
        .cx
        .program
        .function(f)
        .binders
        .iter()
        .map(|b| (b.name.clone(), b.ty.clone()))
        .collect();
    for (i, (name, ty)) in params.into_iter().enumerate() {
        lw.scope.push_binder(name, crate::ids::BinderId::new(i), ty);
    }
    let ret = lw.cx.program.function(f).ret.clone();
    let texpr = expr::lower_expr_for(&mut lw, &d.body, Some(&ret));
    if !fits(&lw, &texpr.ty, &ret) {
        let message = format!(
            "`{}` gives {}, and its formula is {}",
            d.name.name,
            words(&lw, &ret),
            words(&lw, &texpr.ty)
        );
        lw.cx.report(Diagnostic::error(RESULT, texpr.at, message));
    }
    lw.cx.program.fns[f.index()].body = Some(texpr);
}

/// Reports every dotted path and every question in a function's body (4.5.2).
fn impure(lw: &mut Lower<'_>, e: &ast::Expr) {
    match &e.kind {
        ExprKind::Path(p) => {
            if p.dotted {
                let at = lw.at(p.span);
                let written = expr::snippet(lw, at);
                lw.cx.report(Diagnostic::error(
                    READS_MEMBER,
                    at,
                    format!("a function reads only its arguments; pass {written} as one"),
                ));
            }
            for s in &p.segments {
                if let PathSegment::Index(x) = s {
                    impure(lw, x);
                }
            }
        }
        ExprKind::Call { name, args } => {
            if QUESTIONS.contains(&name.name.as_str()) {
                let at = lw.at(e.span);
                let written = expr::snippet(lw, at);
                lw.cx.report(Diagnostic::error(
                    ASKS_QUESTION,
                    at,
                    format!("a function asks no question about the circuit; pass {written} as one"),
                ));
                return;
            }
            args.iter().for_each(|x| impure(lw, x));
        }
        ExprKind::Text(t) => {
            for part in &t.parts {
                if let TextPart::Interp(x) = part {
                    impure(lw, x);
                }
            }
        }
        ExprKind::Set(xs) => xs.iter().for_each(|x| impure(lw, x)),
        ExprKind::Curve { points, .. } => {
            for p in points {
                impure(lw, &p.x);
                impure(lw, &p.y);
            }
        }
        ExprKind::Unary { operand, .. } => impure(lw, operand),
        ExprKind::Binary { left, right, .. } => {
            impure(lw, left);
            impure(lw, right);
        }
        ExprKind::Range { low, high } => {
            low.iter().for_each(|x| impure(lw, x));
            high.iter().for_each(|x| impure(lw, x));
        }
        ExprKind::Tolerance { value, tolerance } => {
            impure(lw, value);
            impure(lw, tolerance);
        }
        ExprKind::Aggregate(a) => {
            impure(lw, &a.set);
            if let Some(x) = &a.filter {
                impure(lw, x);
            }
            impure(lw, &a.body);
        }
        ExprKind::Apply { callee, args } => {
            impure(lw, callee);
            args.iter().for_each(|x| impure(lw, x));
        }
        ExprKind::Field { base, .. } => impure(lw, base),
        ExprKind::Index { base, index } => {
            impure(lw, base);
            impure(lw, index);
        }
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => {
            impure(lw, cond);
            impure(lw, then);
            impure(lw, otherwise);
        }
        ExprKind::Match { scrutinee, arms } => {
            impure(lw, scrutinee);
            for arm in arms {
                impure(lw, &arm.value);
            }
        }
        ExprKind::Paren(x) => impure(lw, x),
        ExprKind::Quantity(_)
        | ExprKind::Bool(_)
        | ExprKind::TypeName(_)
        | ExprKind::Variant { .. }
        | ExprKind::VariantSet { .. }
        | ExprKind::Error => {}
    }
}

/// Whether a value of type `arg` may be given where `param` is wanted: one type, a part or a
/// module where a generic or an interface it provides is wanted, a variant where its enum is,
/// a group or a set of such values where a group or a set is. [`Ty::Error`] fits anything.
fn fits(lw: &Lower<'_>, arg: &Ty, param: &Ty) -> bool {
    let program = &lw.cx.program;
    match (arg, param) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::Optional(a), p) => fits(lw, a, p),
        (a, Ty::Optional(p)) => fits(lw, a, p),
        (Ty::Quantity(a), Ty::Quantity(p)) => same_q(*a, *p),
        (Ty::Inst { def: a, .. }, Ty::Inst { def: p, .. }) => a == p || provides(program, *a, *p),
        (Ty::Enum(a) | Ty::EnumSet(a), Ty::Enum(p) | Ty::EnumSet(p)) => a == p,
        (Ty::Pin | Ty::PartPin(_), Ty::Pin) => true,
        (Ty::Group { elem: a, .. } | Ty::Set(a), Ty::Group { elem: p, .. } | Ty::Set(p)) => {
            fits(lw, a, p)
        }
        (Ty::Curve { y: ay, x: ax }, Ty::Curve { y: py, x: px }) => {
            same_q(*ax, *px) && fits(lw, ay, py)
        }
        (a, p) => a == p,
    }
}

/// A call of a user function by name, typed against its signature; `None` when `name` is not
/// a user function in scope.
pub(crate) fn lower_call(
    lw: &mut Lower<'_>,
    name: &ast::Ident,
    args: &[ast::Expr],
    at: At,
) -> Option<TExpr> {
    let found = find(lw, name)?;
    let Some(f) = found else {
        // Not imported, or its import failed: reported by `resolve_name`.
        for a in args {
            expr::lower_expr(lw, a);
        }
        return Some(TExpr::error(at));
    };
    let (params, ret): (Vec<Binder>, Ty) = {
        let n = match &lw.asts.item(lw.cx.fn_item(f)?).kind {
            ItemKind::Fn(d) => d.params.len(),
            _ => 0,
        };
        let function = lw.cx.program.function(f);
        let n = n.min(function.binders.len());
        (function.binders[..n].to_vec(), function.ret.clone())
    };
    let mut typed = Vec::with_capacity(args.len());
    let mut ok = true;
    for (i, a) in args.iter().enumerate() {
        let want = params.get(i).map(|p| &p.ty);
        let t = expr::lower_expr_for(lw, a, want);
        if let Some(p) = params.get(i)
            && !fits(lw, &t.ty, &p.ty)
        {
            let message = format!(
                "`{}` takes {} for `{}`, and this is {}",
                name.name,
                words(lw, &p.ty),
                p.name,
                words(lw, &t.ty)
            );
            lw.cx.report(Diagnostic::error(ARGUMENTS, t.at, message));
            ok = false;
        }
        typed.push(t);
    }
    if args.len() != params.len() {
        let n = params.len();
        let message = format!(
            "`{}` takes {n} value{}, and this has {}",
            name.name,
            if n == 1 { "" } else { "s" },
            args.len()
        );
        lw.cx.report(Diagnostic::error(ARGUMENTS, at, message));
        ok = false;
    }
    if !ok {
        return Some(TExpr::error(at));
    }
    Some(TExpr {
        kind: TExprKind::Call(f, typed),
        ty: ret,
        at,
    })
}

/// The user function `name` names in this file: `Some(Some(f))`; `Some(None)` when a module
/// defines a function of the name that this file has not imported (reported); `None` when no
/// module does.
fn find(lw: &mut Lower<'_>, name: &ast::Ident) -> Option<Option<FnId>> {
    let cx = &*lw.cx;
    let module = cx.items.module_of_file(lw.file)?;
    if let Some((named, _)) = cx.items.defined(module, &name.name) {
        return match named {
            Named::Fn(f) => Some(Some(f)),
            _ => None,
        };
    }
    if !cx
        .items
        .defining(&name.name)
        .any(|(_, n)| matches!(n, Named::Fn(_)))
    {
        return None;
    }
    match imports::resolve_name(lw.cx, lw.file, name) {
        Some(Named::Fn(f)) => Some(Some(f)),
        _ => Some(None),
    }
}

/// Reports each set of functions that call one another (or one that calls itself), once, at
/// the call in its first function.
fn recursion(cx: &mut Cx) {
    let n = cx.program.fns.len();
    // The calls of each function: the callee and where.
    let calls: Vec<Vec<(FnId, At)>> = cx
        .program
        .fns
        .iter()
        .map(|f| {
            let mut out = Vec::new();
            if let Some(b) = &f.body {
                calls_in(b, &mut out);
            }
            out
        })
        .collect();
    let reach: Vec<BTreeSet<usize>> = (0..n)
        .map(|i| {
            let mut seen = BTreeSet::new();
            let mut stack: Vec<usize> = calls[i].iter().map(|(g, _)| g.index()).collect();
            while let Some(g) = stack.pop() {
                if seen.insert(g) {
                    stack.extend(calls[g].iter().map(|(h, _)| h.index()));
                }
            }
            seen
        })
        .collect();
    let mut done = vec![false; n];
    for i in 0..n {
        if done[i] || !reach[i].contains(&i) {
            continue;
        }
        let cycle: Vec<usize> = (0..n)
            .filter(|&j| reach[i].contains(&j) && reach[j].contains(&i))
            .collect();
        for &j in &cycle {
            done[j] = true;
        }
        let Some(&(_, at)) = calls[i].iter().find(|(g, _)| cycle.contains(&g.index())) else {
            continue;
        };
        let name = cx.program.fns[i].name.clone();
        let mut d = Diagnostic::error(
            RECURSION,
            at,
            format!("`{name}` calls itself; a function is a formula, not a loop"),
        );
        for &j in cycle.iter().filter(|&&j| j != i) {
            if let Some(&(g, at)) = calls[j].iter().find(|(g, _)| cycle.contains(&g.index())) {
                let (caller, callee) = (&cx.program.fns[j].name, &cx.program.fns[g.index()].name);
                d = d.with_related(at, format!("and `{caller}` calls `{callee}`"));
            }
        }
        cx.report(d);
    }
}

/// Every call of a user function in `e`.
fn calls_in(e: &TExpr, out: &mut Vec<(FnId, At)>) {
    if let TExprKind::Call(f, _) = &e.kind {
        out.push((*f, e.at));
    }
    for c in conditions::children(e) {
        calls_in(c, out);
    }
}
