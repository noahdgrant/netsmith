//! Paths (page 02): an `ast::Path` to a [`Place`]; the group and index rules; reaching past
//! a parameter's bound (06 4.5.4).
//!
//! - A dotted path starts at the innermost frame of the scope (`scope.rs`); a bare one at a
//!   binder or at a member of an enclosing frame.
//! - Each member step looks the name up in the members of the type reached so far
//!   ([`member_step`]): a definition's (its type arguments put for its parameters), a type
//!   parameter's bound's (and no others, 06 4.5.4), a pin's built-in members, an enum's
//!   fields. The type of every step is written from the definition being lowered.
//! - A group is stepped into only by an index (02 4.8); a constant index must be below the
//!   count, or below the least count the solver may choose (02 4.6).
//! - A path that does not resolve gives `None`, with one error at the first step that fails.
//!   A step through [`Ty::Error`] fails with no message, since its cause is reported.

use netsmith_syntax::ast::{self, Ident, PathSegment};

use crate::body::Lower;
use crate::consts;
use crate::diag::Diagnostic;
use crate::display;
use crate::expr;
use crate::ids::DefId;
use crate::ir::{Base, Count, Place, Program, QTy, Step, TExpr, TExprKind, Ty, Value};
use crate::offers;
use crate::scope::Bare;
use crate::source::At;
use crate::suggest::did_you_mean;

/// A name that is not a member of the type it is looked up in.
pub const NOT_A_MEMBER: &str = "02-not-a-member";
/// A bare name that no enclosing block has.
pub const BARE_NAME: &str = "02-bare-name";
/// A constant index at or past a fixed count.
pub const INDEX_PAST_END: &str = "02-index-past-end";
/// A constant index at or past the least count the solver may choose.
pub const INDEX_SOLVER: &str = "02-index-solver";
/// A member step from a whole group.
pub const WHOLE_GROUP: &str = "02-whole-group";
/// An index on what is not a group (no table row: awaiting the owner's wording).
pub const NOT_A_GROUP: &str = "02-not-a-group";
/// An index that is not a whole number of at least 0 (no table row: awaiting the owner's
/// wording).
pub const INDEX_WHOLE: &str = "02-index-whole";
/// A module reaching past its parameter's bound (06 4.5.4).
pub const PAST_BOUND: &str = "06-past-bound";

/// The place a path names, from the block it is written in; `None` (with its error reported)
/// when it names nothing. A dotted path in a function is `None` with no error: `functions.rs`
/// says a function reads no member.
pub(crate) fn lower_path(lw: &mut Lower<'_>, path: &ast::Path) -> Option<Place> {
    walk(lw, path, true)
}

/// [`lower_path`] that reports nothing, for a place read a second time (the raw DC terminals:
/// the DC statement's own lowering reports its operands' errors).
pub(crate) fn resolve_quiet(lw: &mut Lower<'_>, path: &ast::Path) -> Option<Place> {
    walk(lw, path, false)
}

fn walk(lw: &mut Lower<'_>, path: &ast::Path, report: bool) -> Option<Place> {
    let at = lw.at(path.span);
    let segs = &path.segments;
    let PathSegment::Member(first) = segs.first()? else {
        return None;
    };
    let mut steps = Vec::new();
    let (base, mut ty, start) = if path.dotted {
        if lw.scope.in_function() {
            return None;
        }
        (Base::Block, lw.scope.self_ty()?.clone(), 0)
    } else {
        let program = &lw.cx.program;
        let def = lw.def;
        match lw.scope.lookup(&first.name, |t| {
            find_member(program, def, t, &first.name).is_some()
        }) {
            Some(Bare::Binder(id, ty)) => (Base::Binder(id), ty, 1),
            Some(Bare::Outer(n, frame)) => {
                let (step, ty) = find_member(program, def, &frame, &first.name)?;
                steps.push(step);
                (Base::Outer(n), ty, 1)
            }
            None => {
                if report {
                    let message = if lw.scope.in_function() {
                        format!("`{}` is not a parameter of this function", first.name)
                    } else {
                        format!(
                            "`{0}` is not defined in any enclosing block; write `.{0}` for a member of this block",
                            first.name
                        )
                    };
                    lw.cx
                        .report(Diagnostic::error(BARE_NAME, lw.at(first.span), message));
                }
                return None;
            }
        }
    };
    for (i, seg) in segs.iter().enumerate().skip(start) {
        let written = written(lw, path, i);
        match seg {
            PathSegment::Member(name) => {
                if let Ty::Group { count, .. } = &ty {
                    if report {
                        let message = whole_group(&written, count);
                        lw.cx
                            .report(Diagnostic::error(WHOLE_GROUP, lw.at(path.span), message));
                    }
                    return None;
                }
                let (step, next) = member_step(lw, &ty, name, report)?;
                ty = next;
                // `.pin` of a line of an offer is a pin of the part that offers it (12 2.2).
                if let Step::Member(d, _) = &step
                    && Some(*d) == lw.cx.program.builtins.pin
                    && name.name == "pin"
                    && let Some(part) = offers::line_part(&lw.cx.program, &steps)
                {
                    ty = Ty::PartPin(part);
                }
                steps.push(step);
            }
            PathSegment::Index(e) => {
                let (elem, count) = match &ty {
                    Ty::Group { elem, count } => ((**elem).clone(), count.clone()),
                    Ty::Error => return None,
                    _ => {
                        if report {
                            lw.cx.report(Diagnostic::error(
                                NOT_A_GROUP,
                                lw.at(e.span),
                                format!(
                                    "`{written}` is not a group; only a group's members are named with `[ ]`"
                                ),
                            ));
                        }
                        return None;
                    }
                };
                let index = index(lw, e, &written, &count, report)?;
                steps.push(Step::Index(index));
                ty = elem;
            }
        }
    }
    Some(Place {
        base,
        steps,
        ty,
        at,
    })
}

/// The path up to (not including) segment `i`, as a message names it: `.decoupling`,
/// `supply.pos`, `.c[2]`.
fn written(lw: &Lower<'_>, path: &ast::Path, i: usize) -> String {
    let mut s = String::new();
    for (j, seg) in path.segments[..i].iter().enumerate() {
        match seg {
            PathSegment::Member(id) => {
                if j > 0 || path.dotted {
                    s.push('.');
                }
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

/// "name one of `[0]` to `[3]`", or "name `[0]`" for a group of one.
fn names_up_to(n: u32) -> String {
    if n <= 1 {
        "name `[0]`".to_string()
    } else {
        format!("name one of `[0]` to `[{}]`", n - 1)
    }
}

fn whole_group(written: &str, count: &Count) -> String {
    let tail = "not one member: state it in the group's block, or";
    match count {
        Count::Fixed(n) => format!("`{written}` is a group of {n}, {tail} {}", names_up_to(*n)),
        Count::Range { lo, hi } => {
            let hi = hi.map_or(String::new(), |h| h.to_string());
            format!(
                "`{written}` is a group of {lo}..{hi}, {tail} {}",
                names_up_to(*lo)
            )
        }
        Count::Member(_) => format!("`{written}` is a group, {tail} name one by its index"),
    }
}

/// A group's index: a constant checked against the count, or an expression `expr.rs` types.
fn index(
    lw: &mut Lower<'_>,
    e: &ast::Expr,
    written: &str,
    count: &Count,
    report: bool,
) -> Option<TExpr> {
    let at = lw.at(e.span);
    let c = match consts::eval(e) {
        Ok(c) => c,
        Err(err) => {
            if report {
                lw.cx
                    .report(Diagnostic::error(err.rule, lw.at(err.span), err.message));
            }
            return None;
        }
    };
    let Some(c) = c else {
        if !report {
            return Some(TExpr::error(at));
        }
        return Some(expr::lower_expr(lw, e));
    };
    let whole = c.as_quantity().and_then(|(r, q)| match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if q.is_number() && lo == hi && lo >= 0.0 && lo.fract() == 0.0 => {
            Some(lo)
        }
        _ => None,
    });
    let Some(n) = whole else {
        if report {
            lw.cx.report(Diagnostic::error(
                INDEX_WHOLE,
                at,
                format!(
                    "an index is a whole number from 0, and this is {}",
                    expr::snippet(lw, at)
                ),
            ));
        }
        return None;
    };
    let n = n as u32;
    match count {
        Count::Fixed(c) if n >= *c => {
            if report {
                lw.cx.report(Diagnostic::error(
                    INDEX_PAST_END,
                    at,
                    format!("`{written}` is a group of {c}, `[0]` to `[{}]`", c - 1),
                ));
            }
            return None;
        }
        Count::Range { lo, .. } if n >= *lo => {
            if report {
                let members = if *lo == 1 { "member" } else { "members" };
                let names = if *lo == 1 {
                    "name `[0]`".to_string()
                } else {
                    format!("name `[0]` to `[{}]`", lo - 1)
                };
                lw.cx.report(Diagnostic::error(
                    INDEX_SOLVER,
                    at,
                    format!(
                        "`{written}` may have only {lo} {members}; {names}, or narrow its count to {}..",
                        n + 1
                    ),
                ));
            }
            return None;
        }
        _ => {}
    }
    Some(TExpr {
        kind: TExprKind::Const(Value::Range(consts::ConstRange::single(f64::from(n)))),
        ty: Ty::Quantity(QTy::NUMBER),
        at,
    })
}

/// Where the members of a type are: a definition, and the type arguments its parameters stand
/// for (empty: they stand for themselves). A type parameter's are its bound's.
pub(crate) struct Members {
    pub def: DefId,
    pub args: Vec<Ty>,
}

/// The members of `ty`, a type written in `ctx` (whose parameters a [`Ty::Param`] names):
/// `None` for a value, or a type that has none.
pub(crate) fn members_of(program: &Program, ctx: Option<DefId>, ty: &Ty) -> Option<Members> {
    match ty {
        Ty::Inst { def, args } => Some(Members {
            def: *def,
            args: args.clone(),
        }),
        Ty::Param(p) => {
            let bound = program.def(ctx?).params.get(p.index())?.bound?;
            Some(Members {
                def: bound,
                args: Vec::new(),
            })
        }
        Ty::Pin | Ty::PartPin(_) => Some(Members {
            def: program.builtins.pin?,
            args: Vec::new(),
        }),
        Ty::Optional(inner) => members_of(program, ctx, inner),
        _ => None,
    }
}

/// The step to the member or field `name` of `ty`, and its type, with no message.
pub(crate) fn find_member(
    program: &Program,
    ctx: Option<DefId>,
    ty: &Ty,
    name: &str,
) -> Option<(Step, Ty)> {
    if let Ty::Enum(e) = ty {
        let f = program
            .enum_(*e)
            .fields
            .iter()
            .position(|f| f.name == name)?;
        return Some((Step::Field(*e, f), program.enum_(*e).fields[f].ty.clone()));
    }
    let m = members_of(program, ctx, ty)?;
    let d = program.def(m.def);
    let id = d.member_named(name)?;
    Some((Step::Member(m.def, id), subst(&d.member(id).ty, &m.args)))
}

/// The step to the member `name` of `ty`, and its type; `None` (with its error reported when
/// `report`) when `ty` has no such member. For a value of a path that is not a place (a
/// question's answer, `board(Environment).temperature`) as well as for a path.
pub(crate) fn member_step(
    lw: &mut Lower<'_>,
    ty: &Ty,
    name: &Ident,
    report: bool,
) -> Option<(Step, Ty)> {
    if let Some(found) = find_member(&lw.cx.program, lw.def, ty, &name.name) {
        return Some(found);
    }
    if !report || matches!(ty, Ty::Error) {
        return None;
    }
    let program = &lw.cx.program;
    if let Ty::Param(p) = ty {
        let def = lw.def?;
        let param = &program.def(def).params[p.index()];
        let bound = param.bound?;
        let message = format!(
            "`{}` is not in {}, the bound of {}; a module reaches only its bound's members",
            name.name,
            program.def(bound).name,
            param.name
        );
        lw.cx
            .report(Diagnostic::error(PAST_BOUND, lw.at(name.span), message));
        return None;
    }
    let candidates: Vec<String> = match ty {
        Ty::Enum(e) => program
            .enum_(*e)
            .fields
            .iter()
            .map(|f| f.name.clone())
            .collect(),
        _ => members_of(program, lw.def, ty)
            .map(|m| {
                program
                    .def(m.def)
                    .members
                    .iter()
                    .map(|m| m.name.clone())
                    .collect()
            })
            .unwrap_or_default(),
    };
    let near = did_you_mean(&name.name, candidates.iter().map(String::as_str));
    let at = lw.at(name.span);
    if let Some(misses) = &mut lw.misses {
        misses.push(NotAMember {
            at,
            near: near.map(str::to_string),
        });
        return None;
    }
    let near = near
        .map(|n| format!("; did you mean `.{n}`?"))
        .unwrap_or_default();
    let shown = match lw.def {
        Some(d) => display::ty_in(program, d, ty),
        None => display::ty(program, ty),
    };
    let message = format!("`{}` is not a member of this {shown}{near}", name.name);
    lw.cx.report(Diagnostic::error(NOT_A_MEMBER, at, message));
    None
}

/// A name that is not a member of the type it is looked up in, while [`Lower::misses`]
/// collects them: where the name is, and the nearest member's name.
#[derive(Debug, Clone)]
pub(crate) struct NotAMember {
    pub at: At,
    pub near: Option<String>,
}

/// `ty` with `args[i]` put for each type parameter `i`. With no arguments the parameters stand
/// for themselves (a definition's own self).
pub(crate) fn subst(ty: &Ty, args: &[Ty]) -> Ty {
    if args.is_empty() {
        return ty.clone();
    }
    match ty {
        Ty::Param(p) => args.get(p.index()).cloned().unwrap_or(Ty::Error),
        Ty::Inst { def, args: inner } => Ty::Inst {
            def: *def,
            args: inner.iter().map(|a| subst(a, args)).collect(),
        },
        Ty::Group { elem, count } => Ty::Group {
            elem: Box::new(subst(elem, args)),
            count: count.clone(),
        },
        Ty::Set(e) => Ty::Set(Box::new(subst(e, args))),
        Ty::Curve { y, x } => Ty::Curve {
            y: Box::new(subst(y, args)),
            x: *x,
        },
        Ty::Optional(e) => Ty::Optional(Box::new(subst(e, args))),
        t => t.clone(),
    }
}
