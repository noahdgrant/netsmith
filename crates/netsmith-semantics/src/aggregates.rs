//! Sets, aggregates and `for` (page 10, 4.1 and 4.2).
//!
//! - A set (`{.uart0, .twim0}`) holds one type, or types that all provide one generic, which
//!   is then its type. `Part`, which every part provides without saying so, does not count:
//!   `{.r1, .c1}` is the spec's set of two types. A set of offers is a set whatever their
//!   types, for `used` (07b 4.3.2); its element type is unknown here ([`Ty::Error`]).
//! - An aggregate `NAME(x in S where COND: EXPR)` runs over a group, a set or a question's
//!   answer, and binds `x` to its element type. `sum`, `min` and `max` take a quantity and give
//!   its type; `count`, `any` and `all` take a `Bool`, and `count` gives a `Number`. `count(S)`
//!   alone, a call, is [`count_call`].
//! - `for x in S { }` holds relations and checks, and `if` and `match` around them (open
//!   question 8); a `for` inside it is allowed too. A declaration, a join or a chain is an
//!   error (10 4.2.6), and so is any other statement.
//! - A name already bound by an enclosing `for` or aggregate is an error (10 4.2.2).

use netsmith_syntax::ast::{self, Ident, StmtKind};

use crate::body::{self, Lower};
use crate::diag::{self, Diagnostic};
use crate::expr;
use crate::ids::BinderId;
use crate::ir::{AggKind, Base, Binder, Origin, QTy, Step, Stmt, TExpr, TExprKind, Ty};
use crate::kinds;
use crate::scope::Bare;
use crate::source::At;

/// `{.r1, .c1}`: a set of two types.
pub const SET_TYPES: &str = "10-set-types";
/// `sum(c in .r1: c.resistance)`: an aggregate or a `for` over what is not a set.
pub const NOT_A_SET: &str = "10-not-a-set";
/// `any(c in .caps: c.capacitance)`: `any`, `all` or `count` of what is not a `Bool`.
pub const NOT_A_BOOL: &str = "10-not-a-bool";
/// A name bound twice: by an enclosing `for` or aggregate.
pub const BOUND_TWICE: &str = "10-bound-twice";
/// `for c in .caps { c.a ~ .gnd }`: a declaration, a join or a chain in a `for`.
pub const FOR_BODY: &str = "10-for-body";

// The rules below have no table row: their messages await the owner's review.

/// `avg(c in .caps: ...)`: a name that is not an aggregate (open question 22).
pub const UNKNOWN_AGGREGATE: &str = "10-unknown-aggregate";
/// `sum(c in .caps: c.fitted)`: `sum`, `min` or `max` of what is not a quantity.
pub const NOT_A_QUANTITY: &str = "10-not-a-quantity";
/// `where c.capacitance`: a filter that is not a `Bool`.
pub const FILTER: &str = "10-filter";
/// `sum(.caps)`: an aggregate other than `count` written with no bound name.
pub const AGGREGATE_FORM: &str = "10-aggregate-form";

fn report(lw: &mut Lower<'_>, rule: &'static str, at: At, message: impl Into<String>) {
    lw.cx.report(Diagnostic::error(rule, at, message));
}

fn mk(kind: TExprKind, ty: Ty, at: At) -> TExpr {
    TExpr { kind, ty, at }
}

// ---------------------------------------------------------------------------------------------
// Sets
// ---------------------------------------------------------------------------------------------

/// `{.uart0, .twim0}`, typed: a set holds one type.
pub(crate) fn lower_set(lw: &mut Lower<'_>, elems: &[ast::Expr], at: At) -> TExpr {
    let items: Vec<TExpr> = elems.iter().map(|e| expr::lower_expr(lw, e)).collect();
    let typed: Vec<&TExpr> = items.iter().filter(|t| t.ty != Ty::Error).collect();
    let elem = match set_type(lw, &typed) {
        Ok(ty) => ty,
        Err((a, b)) => {
            let (sa, sb) = (expr::snippet(lw, a.at), expr::snippet(lw, b.at));
            let (wa, wb) = (expr::words(lw, &a.ty), expr::words(lw, &b.ty));
            report(
                lw,
                SET_TYPES,
                at,
                format!("a set holds one type: `{sa}` is {wa} and `{sb}` {wb}"),
            );
            return TExpr::error(at);
        }
    };
    mk(TExprKind::Set(items), Ty::Set(Box::new(elem)), at)
}

/// The one type of a set's members, or the first two that have none.
fn set_type<'t>(lw: &Lower<'_>, items: &[&'t TExpr]) -> Result<Ty, (&'t TExpr, &'t TExpr)> {
    let Some((first, rest)) = items.split_first() else {
        return Ok(Ty::Error);
    };
    let mut ty = first.ty.clone();
    let mut odd = None;
    for item in rest {
        match expr::unify(&ty, &item.ty) {
            Some(t) => ty = t,
            None => {
                odd = Some(*item);
                break;
            }
        }
    }
    let Some(odd) = odd else {
        return Ok(ty);
    };
    if let Some(g) = common_generic(lw, items) {
        return Ok(Ty::Inst {
            def: g,
            args: Vec::new(),
        });
    }
    if items.iter().all(|t| is_offer(lw, t)) {
        return Ok(Ty::Error);
    }
    Err((first, odd))
}

/// The first generic every member's type is or provides, other than `Part`.
fn common_generic(lw: &Lower<'_>, items: &[&TExpr]) -> Option<crate::ids::DefId> {
    let program = &lw.cx.program;
    let part = program.builtins.part;
    let heads: Vec<_> = items.iter().map(|t| kinds::head(&t.ty)).collect();
    let first = (*heads.first()?)?;
    let candidates = std::iter::once(first).chain(program.def(first).provides.iter().copied());
    candidates
        .filter(|&g| Some(g) != part && program.def(g).kind == ast::DefinitionKind::Generic)
        .find(|&g| {
            heads
                .iter()
                .all(|h| h.is_some_and(|d| d == g || program.def(d).provides.contains(&g)))
        })
}

/// Whether a value is an offered member (07b 2): `.uart0`.
fn is_offer(lw: &Lower<'_>, t: &TExpr) -> bool {
    let TExprKind::Place(place) = &t.kind else {
        return false;
    };
    match place.steps.last() {
        Some(Step::Member(d, m)) => {
            matches!(lw.cx.program.member(*d, *m).origin, Origin::Offer(_))
        }
        _ => false,
    }
}

/// The element type of a set, a group or a question's answer; `None` for anything else.
pub(crate) fn element(ty: &Ty) -> Option<Ty> {
    match ty {
        Ty::Set(e) | Ty::Group { elem: e, .. } => Some((**e).clone()),
        Ty::Error => Some(Ty::Error),
        _ => None,
    }
}

/// The element type of `set`, or its error reported: `what` runs over it ("an aggregate").
fn element_of(lw: &mut Lower<'_>, set: &TExpr, what: &str) -> Option<Ty> {
    if let Some(e) = element(&set.ty) {
        return Some(e);
    }
    let written = expr::snippet(lw, set.at);
    let inner = match &set.ty {
        Ty::Optional(t) => (**t).clone(),
        t => t.clone(),
    };
    let name = crate::joins::ty_name(lw, &inner);
    report(
        lw,
        NOT_A_SET,
        set.at,
        format!(
            "`{written}` is one {name}, not a set; {what} runs over a group, a set or a question's answer"
        ),
    );
    None
}

// ---------------------------------------------------------------------------------------------
// Binders
// ---------------------------------------------------------------------------------------------

/// Binds `name` to `ty` in the current block, once its name is checked: a name an enclosing
/// `for` or aggregate already binds is reported. Every binder is pushed, so the body still
/// types; [`unbind`] pops it.
fn bind(lw: &mut Lower<'_>, name: &Ident, ty: Ty) -> BinderId {
    let at = lw.at(name.span);
    if let Some(Bare::Binder(id, _)) = lw.scope.lookup(&name.name, |_| false) {
        bound_twice(lw, name, id, at);
    }
    let id = match lw.def {
        Some(def) => {
            let binders = &mut lw.cx.program.defs[def.index()].binders;
            binders.push(Binder {
                name: name.name.clone(),
                ty: ty.clone(),
                at,
            });
            BinderId::new(binders.len() - 1)
        }
        // A function's body: `functions.rs` (WP9) holds its binders, after its parameters, and
        // `Lower` does not say which function it is yet.
        None => BinderId::new(0),
    };
    lw.scope.push_binder(name.name.clone(), id, ty);
    id
}

fn unbind(lw: &mut Lower<'_>) {
    lw.scope.pop_binder();
}

fn bound_twice(lw: &mut Lower<'_>, name: &Ident, id: BinderId, at: At) {
    let first = lw
        .def
        .and_then(|d| lw.cx.program.def(d).binders.get(id.index()))
        .map(|b| b.at);
    let by = match first {
        Some(first) => {
            let line = diag::line_of(&lw.cx.sources, first);
            let text = &lw.cx.sources.text(first.file)[..first.span.start];
            let what = if text.trim_end().ends_with("for") {
                "the `for`"
            } else {
                "the aggregate"
            };
            format!(" by {what} on line {line}")
        }
        None => String::new(),
    };
    report(
        lw,
        BOUND_TWICE,
        at,
        format!("`{}` is already bound{by}", name.name),
    );
}

// ---------------------------------------------------------------------------------------------
// Aggregates
// ---------------------------------------------------------------------------------------------

fn kind_of(name: &str) -> Option<AggKind> {
    Some(match name {
        "count" => AggKind::Count,
        "sum" => AggKind::Sum,
        "min" => AggKind::Min,
        "max" => AggKind::Max,
        "any" => AggKind::Any,
        "all" => AggKind::All,
        _ => return None,
    })
}

/// `sum(c in .bulk where c.fitted: c.capacitance)`, typed.
pub(crate) fn lower_aggregate(lw: &mut Lower<'_>, agg: &ast::Aggregate, at: At) -> TExpr {
    let kind = kind_of(&agg.name.name);
    if kind.is_none() {
        report(
            lw,
            UNKNOWN_AGGREGATE,
            lw.at(agg.name.span),
            format!(
                "`{}` is not an aggregate; an aggregate is count, sum, min, max, any or all",
                agg.name.name
            ),
        );
    }
    let set = expr::lower_expr(lw, &agg.set);
    let elem = element_of(lw, &set, "an aggregate");
    let binder = bind(lw, &agg.binder, elem.clone().unwrap_or(Ty::Error));
    let filter = agg.filter.as_ref().map(|f| expr::lower_expr(lw, f));
    let body = expr::lower_expr(lw, &agg.body);
    unbind(lw);
    let (Some(kind), Some(_)) = (kind, elem) else {
        return TExpr::error(at);
    };
    if let Some(f) = &filter
        && !matches!(f.ty, Ty::Bool | Ty::Error)
    {
        let (written, w) = (expr::snippet(lw, f.at), expr::words(lw, &f.ty));
        report(
            lw,
            FILTER,
            f.at,
            format!("where keeps the members a condition holds for; {written} is {w}"),
        );
        return TExpr::error(at);
    }
    let name = &agg.name.name;
    let ty = match (kind, &body.ty) {
        (_, Ty::Error) => return TExpr::error(at),
        (AggKind::Count, Ty::Bool) => Ty::Quantity(QTy::NUMBER),
        (AggKind::Any | AggKind::All, Ty::Bool) => Ty::Bool,
        (AggKind::Sum | AggKind::Min | AggKind::Max, Ty::Quantity(q)) => Ty::Quantity(*q),
        (AggKind::Count | AggKind::Any | AggKind::All, t) => {
            let (written, w) = (expr::snippet(lw, body.at), expr::words(lw, t));
            report(
                lw,
                NOT_A_BOOL,
                body.at,
                format!("{name} asks a question of each member; {written} is {w}"),
            );
            return TExpr::error(at);
        }
        (AggKind::Sum | AggKind::Min | AggKind::Max, t) => {
            let (written, w) = (expr::snippet(lw, body.at), expr::words(lw, t));
            report(
                lw,
                NOT_A_QUANTITY,
                body.at,
                format!("{name} takes a quantity of each member; {written} is {w}"),
            );
            return TExpr::error(at);
        }
    };
    mk(
        TExprKind::Aggregate {
            kind,
            binder,
            set: Box::new(set),
            filter: filter.map(Box::new),
            body: Box::new(body),
        },
        ty,
        at,
    )
}

/// An aggregate written as a call: `count(.output_cap)` counts a set. Any other aggregate
/// needs its bound name. `None` when `name` is not an aggregate.
pub(crate) fn count_call(
    lw: &mut Lower<'_>,
    name: &Ident,
    args: &[ast::Expr],
    at: At,
) -> Option<TExpr> {
    let kind = kind_of(&name.name).filter(|k| !matches!(k, AggKind::Min | AggKind::Max))?;
    if kind != AggKind::Count || args.len() != 1 {
        for a in args {
            expr::lower_expr(lw, a);
        }
        let n = &name.name;
        let form = if kind == AggKind::Count {
            "count(S), or count(x in S: COND)".to_string()
        } else if kind == AggKind::Sum {
            format!("{n}(x in S: EXPR)")
        } else {
            format!("{n}(x in S: COND)")
        };
        report(lw, AGGREGATE_FORM, at, format!("{n} is written {form}"));
        return Some(TExpr::error(at));
    }
    let set = expr::lower_expr(lw, &args[0]);
    let Some(elem) = element_of(lw, &set, "an aggregate") else {
        return Some(TExpr::error(at));
    };
    // `count(S)` is `count(x in S: true)`, with a binder no source names.
    let binder = match lw.def {
        Some(def) => {
            let binders = &mut lw.cx.program.defs[def.index()].binders;
            binders.push(Binder {
                name: String::new(),
                ty: elem,
                at: set.at,
            });
            BinderId::new(binders.len() - 1)
        }
        None => BinderId::new(0),
    };
    let body = mk(
        TExprKind::Const(crate::ir::Value::Bool(true)),
        Ty::Bool,
        set.at,
    );
    Some(mk(
        TExprKind::Aggregate {
            kind: AggKind::Count,
            binder,
            set: Box::new(set),
            filter: None,
            body: Box::new(body),
        },
        Ty::Quantity(QTy::NUMBER),
        at,
    ))
}

// ---------------------------------------------------------------------------------------------
// `for`
// ---------------------------------------------------------------------------------------------

/// `for e in S { }`: a `Stmt::For`.
pub(crate) fn lower_for(lw: &mut Lower<'_>, stmt: &ast::ForStmt, out: &mut Vec<Stmt>) {
    let set = expr::lower_expr(lw, &stmt.set);
    let elem = element_of(lw, &set, "a for");
    let binder = bind(lw, &stmt.binder, elem.unwrap_or(Ty::Error));
    kinds::each_stmt(&stmt.body, &mut |s| refuse(lw, s));
    let mut inner = Vec::new();
    for s in &stmt.body.stmts {
        if allowed(&s.kind) {
            body::lower_stmt(lw, s, &mut inner);
        }
    }
    unbind(lw);
    out.push(Stmt::For {
        binder,
        set,
        body: inner,
    });
}

/// What a `for` holds: relations and checks, `if` and `match` around them (open question 8),
/// and another `for`. A lone expression is a fragment's, typed for its errors.
fn allowed(kind: &StmtKind) -> bool {
    matches!(
        kind,
        StmtKind::Relation(_)
            | StmtKind::Check(_)
            | StmtKind::If(_)
            | StmtKind::Match(_)
            | StmtKind::For(_)
            | StmtKind::Expr(_)
            | StmtKind::Error
    )
}

fn refuse(lw: &mut Lower<'_>, s: &ast::Stmt) {
    if allowed(&s.kind) {
        return;
    }
    let message = match &s.kind {
        StmtKind::Decl(_) | StmtKind::Join(_) | StmtKind::Chain(_) => {
            "a for states rules for each member; join a group with a chain instead (page 05)"
        }
        // No table row: awaiting the owner's review.
        _ => "a for holds relations and checks only; write this outside it",
    };
    let at = lw.at(s.span);
    report(lw, FOR_BODY, at, message);
}

/// Whether `e`, written as a question's argument, is a bare binder: `used(o)`.
pub(crate) fn is_binder(e: &TExpr) -> bool {
    matches!(&e.kind, TExprKind::Place(p) if matches!(p.base, Base::Binder(_)) && p.steps.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_or_a_group_has_an_element() {
        assert_eq!(element(&Ty::Set(Box::new(Ty::Bool))), Some(Ty::Bool));
        assert_eq!(
            element(&Ty::Group {
                elem: Box::new(Ty::Pin),
                count: crate::ir::Count::Fixed(2)
            }),
            Some(Ty::Pin)
        );
        assert_eq!(element(&Ty::Bool), None);
    }

    #[test]
    fn only_the_six_names_are_aggregates() {
        assert_eq!(kind_of("sum"), Some(AggKind::Sum));
        assert_eq!(kind_of("avg"), None);
    }
}
