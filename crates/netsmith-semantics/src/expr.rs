//! Expressions (pages 01, 03, 11): the typing of every expression, conditional expressions
//! and curves. Calls `questions.rs`, `aggregates.rs` and `functions.rs` for what they type.
//!
//! - A constant (`consts::eval`) folds to its value: `3.3V +/- 5%` is a `Const` range. Its
//!   errors (a low end above the high end, a divisor that includes zero) are `consts.rs`'s.
//! - Anything else is typed node by node: the arithmetic of `units.rs`, comparisons, `and`,
//!   `or`, `not`, `else`, ranges with members at their ends, the built-in functions of page
//!   11, `given`, variants (`enums.rs`), curve literals and curve reads, `if` and `match`.
//! - A node that does not type reports once and is [`Ty::Error`], which silences every
//!   message that would follow from it. So does a user function's call while its package's
//!   stub gives nothing.
//! - `expected`, the type the expression is wanted as, only makes a message better: a bare
//!   `Red` where a `Color` is wanted says to write `Color::Red`.

use netsmith_syntax::ast::{self, BinaryOp, ExprKind, Ident, UnaryOp};

use crate::body::Lower;
use crate::builtins;
use crate::consts;
use crate::diag::Diagnostic;
use crate::display;
use crate::enums;
use crate::ids::{EnumId, VariantId};
use crate::imports::Named;
use crate::ir::{
    Base, CurveKind, MathFn, Place, Program, QTy, Step, Stmt, TExpr, TExprKind, Ty, Value,
};
use crate::paths;
use crate::relations;
use crate::source::At;
use crate::units;
use crate::{aggregates, functions, questions, text};

/// `if .c then 1V else 1A`
pub const IF_BRANCHES: &str = "11-if-branches";
/// `match .d { Dielectric::C0G => 0% }`
pub const MATCH_COVER: &str = "11-match-cover";
/// `.max_voltage(.bias)`, with `.max_voltage: Voltage over Temperature`.
pub const CURVE_READ: &str = "11-curve-read";
/// `steps { 85degC: 4.2V, 70degC: 5.5V }`
pub const CURVE_RISE: &str = "11-curve-rise";
/// `.x +/- 1%`
pub const TOLERANCE_MEMBER: &str = "01-tolerance-member";

// The rules below have no table row: their messages await the owner's review.

/// The condition of an `if` that is not a `Bool`.
pub const IF_CONDITION: &str = "11-if-condition";
/// A `match` on what is not a variant.
pub const MATCH_SCRUTINEE: &str = "11-match-scrutinee";
/// An arm that names no variant, or a variant of another enum.
pub const MATCH_PATTERN: &str = "11-match-pattern";
/// A variant covered by two arms.
pub const MATCH_TWICE: &str = "11-match-twice";
/// The arms of a `match` of two types.
pub const MATCH_ARMS: &str = "11-match-arms";
/// A value called with `( )` that is not a curve.
pub const NOT_A_CURVE: &str = "11-not-a-curve";
/// A curve literal with points or values of two types, or none.
pub const CURVE_POINTS: &str = "11-curve-points";
/// A built-in function given the wrong number or type of arguments.
pub const ARGUMENTS: &str = "11-arguments";
/// An operator given what it does not take: `-` of a `Bool`, `and` of a quantity.
pub const OPERAND: &str = "11-operand";
/// `==`, `in` or an order of two types that are not quantities.
pub const COMPARE: &str = "11-compare";
/// A call of a name that no module defines as a function.
pub const UNKNOWN_FUNCTION: &str = "11-unknown-function";
/// A type name where a value belongs.
pub const TYPE_AS_VALUE: &str = "11-type-as-value";
/// `a else b` of two types.
pub const ELSE_TYPES: &str = "04-else-types";
/// `given(x)` of what is not a member.
pub const GIVEN_MEMBER: &str = "04-given-member";

/// The typed expression; `TExpr::error` (with its error reported) when it does not type.
pub(crate) fn lower_expr(lw: &mut Lower<'_>, expr: &ast::Expr) -> TExpr {
    lower_expr_for(lw, expr, None)
}

/// [`lower_expr`] of an expression wanted as `expected` (the type of a relation's left side,
/// of the other side of `==`), which only makes a message more helpful.
pub(crate) fn lower_expr_for(lw: &mut Lower<'_>, expr: &ast::Expr, expected: Option<&Ty>) -> TExpr {
    let at = lw.at(expr.span);
    match consts::eval(expr) {
        Err(err) => {
            lw.cx
                .report(Diagnostic::error(err.rule, lw.at(err.span), err.message));
            return TExpr::error(at);
        }
        Ok(Some(c)) => {
            if let ExprKind::Curve { points, .. } = &strip(expr).kind
                && !rise(lw, points)
            {
                return TExpr::error(at);
            }
            return mk(TExprKind::Const(c.value), c.ty, at);
        }
        Ok(None) => {}
    }
    structural(lw, expr, expected, at)
}

/// An expression alone, as a statement: only a fragment holds one (`parts_on(.a, Capacitor)`).
/// It is typed, for its errors, and states nothing.
pub(crate) fn lower_expr_stmt(lw: &mut Lower<'_>, expr: &ast::Expr, _out: &mut Vec<Stmt>) {
    lower_expr(lw, expr);
}

fn mk(kind: TExprKind, ty: Ty, at: At) -> TExpr {
    TExpr { kind, ty, at }
}

fn strip(e: &ast::Expr) -> &ast::Expr {
    match &e.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => e,
    }
}

fn report(lw: &mut Lower<'_>, rule: &'static str, at: At, message: impl Into<String>) {
    lw.cx.report(Diagnostic::error(rule, at, message));
}

/// The source text at `at`, trimmed: what a message quotes.
pub(crate) fn snippet(lw: &Lower<'_>, at: At) -> String {
    lw.cx.sources.snippet(at).trim().to_string()
}

/// A type in a sentence, with its article: `a Voltage`, `an AssemblyMode`, `a Voltage over
/// Temperature`, `a pin`.
pub(crate) fn words(lw: &Lower<'_>, ty: &Ty) -> String {
    match ty {
        Ty::Quantity(q) => display::ty_words(*q),
        Ty::Pin | Ty::PartPin(_) => "a pin".to_string(),
        t => {
            let program = &lw.cx.program;
            let name = match lw.def {
                Some(d) => display::ty_in(program, d, t),
                None => display::ty(program, t),
            };
            display::with_article(&name)
        }
    }
}

/// Whether two quantity types are one: one dimension and, for temperatures, one kind.
pub(crate) fn same_q(a: QTy, b: QTy) -> bool {
    units::compare(a, b).is_ok()
}

/// The one type of two values that must have one (the branches of an `if`, the arms of a
/// `match`, the sides of `else`): `None` when they have two. [`Ty::Error`] gives way.
pub(crate) fn unify(a: &Ty, b: &Ty) -> Option<Ty> {
    match (a, b) {
        (Ty::Error, t) | (t, Ty::Error) => Some(t.clone()),
        (Ty::Quantity(x), Ty::Quantity(y)) => same_q(*x, *y).then_some(Ty::Quantity(*x)),
        (Ty::Enum(e), Ty::EnumSet(f)) | (Ty::EnumSet(e), Ty::Enum(f)) if e == f => {
            Some(Ty::EnumSet(*e))
        }
        _ => (a == b).then(|| a.clone()),
    }
}

fn structural(lw: &mut Lower<'_>, e: &ast::Expr, expected: Option<&Ty>, at: At) -> TExpr {
    match &e.kind {
        ExprKind::Quantity(_) | ExprKind::Bool(_) | ExprKind::Error => TExpr::error(at),
        ExprKind::Text(t) => {
            let template = text::lower_template(lw, t);
            mk(TExprKind::Template(template), Ty::Text, at)
        }
        ExprKind::Path(p) => match paths::lower_path(lw, p) {
            Some(place) => {
                let ty = place.ty.clone();
                mk(TExprKind::Place(place), ty, at)
            }
            None => TExpr::error(at),
        },
        ExprKind::TypeName(name) => {
            type_as_value(lw, name, expected);
            TExpr::error(at)
        }
        ExprKind::Variant { enum_name, variant } => {
            let Some(en) = enums::resolve(lw.cx, lw.file, enum_name) else {
                return TExpr::error(at);
            };
            match enums::variant(lw.cx, lw.file, en, variant) {
                Some(v) => mk(TExprKind::Const(Value::Variant(en, v)), Ty::Enum(en), at),
                None => TExpr::error(at),
            }
        }
        ExprKind::VariantSet {
            enum_name,
            variants,
        } => {
            let Some(en) = enums::resolve(lw.cx, lw.file, enum_name) else {
                return TExpr::error(at);
            };
            let mut set = std::collections::BTreeSet::new();
            let mut ok = true;
            for v in variants {
                match enums::variant(lw.cx, lw.file, en, v) {
                    Some(v) => {
                        set.insert(v);
                    }
                    None => ok = false,
                }
            }
            if !ok {
                return TExpr::error(at);
            }
            mk(
                TExprKind::Const(Value::Variants(en, set)),
                Ty::EnumSet(en),
                at,
            )
        }
        ExprKind::Set(items) => aggregates::lower_set(lw, items, at),
        ExprKind::Curve { kind, points } => curve(lw, *kind, points, at),
        ExprKind::Unary { op, operand } => unary(lw, *op, operand, at),
        ExprKind::Binary {
            op, left, right, ..
        } => binary(lw, *op, left, right, expected, at),
        ExprKind::Range { low, high } => range(lw, low.as_deref(), high.as_deref(), at),
        ExprKind::Tolerance { value, tolerance } => {
            let v = lower_expr(lw, value);
            let t = lower_expr(lw, tolerance);
            if !matches!(v.ty, Ty::Error) && !matches!(t.ty, Ty::Error) {
                report(
                    lw,
                    TOLERANCE_MEMBER,
                    at,
                    "a tolerance needs numbers; to bound a member, write a relation",
                );
            }
            TExpr::error(at)
        }
        ExprKind::Call { name, args } => call(lw, name, args, at),
        ExprKind::Aggregate(a) => aggregates::lower_aggregate(lw, a, at),
        ExprKind::Apply { callee, args } => apply(lw, callee, args, at),
        ExprKind::Field { base, name } => {
            let base = lower_expr(lw, base);
            if matches!(base.ty, Ty::Error) {
                return TExpr::error(at);
            }
            let ty = base.ty.clone();
            match paths::member_step(lw, &ty, name, true) {
                Some((step, ty)) => value_place(base, vec![step], ty, at),
                None => TExpr::error(at),
            }
        }
        ExprKind::Index { base, index } => {
            let base_at = lw.at(base.span);
            let base = lower_expr(lw, base);
            let index = lower_expr(lw, index);
            match base.ty.clone() {
                Ty::Group { elem, .. } => value_place(base, vec![Step::Index(index)], *elem, at),
                Ty::Error => TExpr::error(at),
                _ => {
                    let written = snippet(lw, base_at);
                    report(
                        lw,
                        paths::NOT_A_GROUP,
                        base_at,
                        format!(
                            "`{written}` is not a group; only a group's members are named with `[ ]`"
                        ),
                    );
                    TExpr::error(at)
                }
            }
        }
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => if_expr(lw, cond, then, otherwise, expected, at),
        ExprKind::Match { scrutinee, arms } => match_expr(lw, scrutinee, arms, expected, at),
        ExprKind::Paren(inner) => {
            let mut t = lower_expr_for(lw, inner, expected);
            t.at = at;
            t
        }
    }
}

/// A member of a value that is not a path: `board(Environment).temperature`.
fn value_place(base: TExpr, steps: Vec<Step>, ty: Ty, at: At) -> TExpr {
    let place = Place {
        base: Base::Value(Box::new(base)),
        steps,
        ty: ty.clone(),
        at,
    };
    mk(TExprKind::Place(place), ty, at)
}

/// A type's name where a value is: a bare variant (`Red`), or a type.
fn type_as_value(lw: &mut Lower<'_>, name: &Ident, expected: Option<&Ty>) {
    let at = lw.at(name.span);
    let program = &lw.cx.program;
    let wanted = match expected {
        Some(Ty::Enum(e) | Ty::EnumSet(e)) => Some(*e),
        _ => None,
    };
    let en = wanted
        .filter(|&e| program.enum_(e).variant_named(&name.name).is_some())
        .or_else(|| {
            (0..program.enums.len())
                .map(EnumId::new)
                .find(|&e| program.enum_(e).variant_named(&name.name).is_some())
        });
    if let Some(e) = en {
        let enum_name = program.enum_(e).name.clone();
        report(
            lw,
            enums::BARE_VARIANT,
            at,
            format!(
                "`{0}` is not a member here; a variant of {enum_name} is written `{enum_name}::{0}`",
                name.name
            ),
        );
        return;
    }
    // A name that is no type at all is not "a type": say it is unknown, or not imported.
    let param = lw.def.is_some_and(|d| {
        lw.cx
            .program
            .def(d)
            .params
            .iter()
            .any(|p| p.name == name.name)
    });
    if !param
        && !crate::imports::is_builtin_type(&name.name)
        && crate::imports::resolve_name(lw.cx, lw.file, name).is_none()
    {
        return;
    }
    report(
        lw,
        TYPE_AS_VALUE,
        at,
        format!("`{}` is a type, not a value", name.name),
    );
}

// ---------------------------------------------------------------------------------------------
// Operators
// ---------------------------------------------------------------------------------------------

fn unary(lw: &mut Lower<'_>, op: UnaryOp, operand: &ast::Expr, at: At) -> TExpr {
    let a = lower_expr(lw, operand);
    match op {
        UnaryOp::Neg => {
            let ty = match &a.ty {
                Ty::Quantity(q) => match units::neg(*q) {
                    Ok(q) => Ty::Quantity(q),
                    Err(r) => {
                        report(lw, r.rule, at, r.message);
                        return TExpr::error(at);
                    }
                },
                Ty::Error => Ty::Error,
                t => {
                    let w = words(lw, t);
                    report(
                        lw,
                        OPERAND,
                        at,
                        format!("`-` takes a quantity, and this is {w}"),
                    );
                    return TExpr::error(at);
                }
            };
            mk(TExprKind::Neg(Box::new(a)), ty, at)
        }
        UnaryOp::Not => {
            if !matches!(a.ty, Ty::Bool | Ty::Error) {
                let w = words(lw, &a.ty);
                report(
                    lw,
                    OPERAND,
                    at,
                    format!("`not` takes a Bool, and this is {w}"),
                );
                return TExpr::error(at);
            }
            mk(TExprKind::Not(Box::new(a)), Ty::Bool, at)
        }
    }
}

fn binary(
    lw: &mut Lower<'_>,
    op: BinaryOp,
    left: &ast::Expr,
    right: &ast::Expr,
    expected: Option<&Ty>,
    at: At,
) -> TExpr {
    let a = match op {
        BinaryOp::Else => lower_expr_for(lw, left, expected),
        _ => lower_expr(lw, left),
    };
    let hint = match op {
        BinaryOp::Else => expected.cloned().or_else(|| Some(a.ty.clone())),
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::In => Some(a.ty.clone()),
        _ => None,
    };
    let b = lower_expr_for(lw, right, hint.as_ref());
    let ty = match op {
        BinaryOp::And | BinaryOp::Or => {
            for side in [&a, &b] {
                if !matches!(side.ty, Ty::Bool | Ty::Error) {
                    let w = words(lw, &side.ty);
                    report(
                        lw,
                        OPERAND,
                        side.at,
                        format!(
                            "`{}` takes a Bool on each side, and this is {w}",
                            op.spelling()
                        ),
                    );
                    return TExpr::error(at);
                }
            }
            Ty::Bool
        }
        BinaryOp::Else => match unify(&a.ty, &b.ty) {
            Some(t) => t,
            // A message's `{.qualification else "not stated"}`: a reading as text.
            None if a.ty == Ty::Text || b.ty == Ty::Text => Ty::Text,
            None => {
                let (wa, wb) = (words(lw, &a.ty), words(lw, &b.ty));
                report(
                    lw,
                    ELSE_TYPES,
                    at,
                    format!("the two sides of `else` have one type: {wa} and {wb}"),
                );
                return TExpr::error(at);
            }
        },
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => match (&a.ty, &b.ty) {
            (Ty::Quantity(x), Ty::Quantity(y)) => match op {
                BinaryOp::Mul => Ty::Quantity(units::mul(*x, *y)),
                BinaryOp::Div => Ty::Quantity(units::div(*x, *y)),
                _ => match units::add(*x, *y, op == BinaryOp::Sub) {
                    Ok(q) => Ty::Quantity(q),
                    Err(r) => {
                        report(lw, r.rule, at, r.message);
                        return TExpr::error(at);
                    }
                },
            },
            (Ty::Error, _) | (_, Ty::Error) => Ty::Error,
            (x, y) => {
                let side = if matches!(x, Ty::Quantity(_)) { y } else { x };
                let w = words(lw, side);
                report(
                    lw,
                    OPERAND,
                    at,
                    format!("`{}` takes quantities, and this is {w}", op.spelling()),
                );
                return TExpr::error(at);
            }
        },
        BinaryOp::Eq | BinaryOp::Ne => {
            if !equal(lw, &a, &b, at) {
                return TExpr::error(at);
            }
            Ty::Bool
        }
        BinaryOp::Le | BinaryOp::Ge | BinaryOp::Lt | BinaryOp::Gt => {
            if !ordered(lw, &a.ty, &b.ty, at) {
                return TExpr::error(at);
            }
            Ty::Bool
        }
        BinaryOp::In => {
            if !within(lw, &a.ty, &b.ty, at) {
                return TExpr::error(at);
            }
            Ty::Bool
        }
    };
    let kind = match op {
        BinaryOp::Else => TExprKind::Else(Box::new(a), Box::new(b)),
        _ => TExprKind::Bin(op, Box::new(a), Box::new(b)),
    };
    mk(kind, ty, at)
}

/// Whether `a == b` may be asked: two values of one type (one quantity, one enum; 04 4.2.4),
/// or a line's `.pin` and a pin of its part, compared like a variant (10 4.4.2).
fn equal(lw: &mut Lower<'_>, a: &TExpr, b: &TExpr, at: At) -> bool {
    let (ta, tb) = (&a.ty, &b.ty);
    match (ta, tb) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::PartPin(p), Ty::PartPin(q)) if p == q => true,
        (Ty::PartPin(_), Ty::Pin) | (Ty::Pin, Ty::PartPin(_)) => true,
        (x, y) if !x.holds_values() || !y.holds_values() => {
            let side = if x.holds_values() { b } else { a };
            let (written, holds) = (snippet(lw, side.at), words(lw, &side.ty));
            report(
                lw,
                relations::NOT_A_VALUE,
                side.at,
                format!("`{written}` is {holds}, not a value; `==` compares values"),
            );
            false
        }
        (Ty::Quantity(x), Ty::Quantity(y)) => match units::compare(*x, *y) {
            Ok(()) => true,
            Err(r) => {
                report(lw, r.rule, at, r.message);
                false
            }
        },
        _ if unify(ta, tb).is_some() => true,
        _ => {
            let (wa, wb) = (words(lw, ta), words(lw, tb));
            report(lw, COMPARE, at, format!("cannot compare {wa} and {wb}"));
            false
        }
    }
}

/// Whether `a <= b` may be asked: quantities only; variants have no order (03 rule 3).
fn ordered(lw: &mut Lower<'_>, a: &Ty, b: &Ty, at: At) -> bool {
    match (a, b) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::Enum(_) | Ty::EnumSet(_), _) | (_, Ty::Enum(_) | Ty::EnumSet(_)) => {
            report(
                lw,
                enums::VARIANT_ORDER,
                at,
                "variants have no order; compare them with == or in",
            );
            false
        }
        (Ty::Quantity(x), Ty::Quantity(y)) => match units::compare(*x, *y) {
            Ok(()) => true,
            Err(r) => {
                report(lw, r.rule, at, r.message);
                false
            }
        },
        (x, y) => {
            let side = if matches!(x, Ty::Quantity(_)) { y } else { x };
            let w = words(lw, side);
            report(
                lw,
                COMPARE,
                at,
                format!("only quantities have an order, and this is {w}"),
            );
            false
        }
    }
}

/// Whether `a in b` may be asked: a quantity in a range, a variant in a set of variants, an
/// element in a set.
fn within(lw: &mut Lower<'_>, a: &Ty, b: &Ty, at: At) -> bool {
    let ok = match (a, b) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::Quantity(x), Ty::Quantity(y)) => match units::compare(*x, *y) {
            Ok(()) => true,
            Err(r) => {
                report(lw, r.rule, at, r.message);
                return false;
            }
        },
        (Ty::Enum(e), Ty::EnumSet(f) | Ty::Enum(f)) => e == f,
        // A line's `.pin` in a set of pins, like a variant in a set (10 4.4.2).
        (Ty::PartPin(_), Ty::Set(elem)) if elem.is_pin() => true,
        (x, Ty::Set(elem)) => unify(x, elem).is_some(),
        _ => false,
    };
    if !ok {
        let (wa, wb) = (words(lw, a), words(lw, b));
        report(
            lw,
            COMPARE,
            at,
            format!("`in` tests a value against a range or a set of its type: {wa} in {wb}"),
        );
    }
    ok
}

fn range(lw: &mut Lower<'_>, low: Option<&ast::Expr>, high: Option<&ast::Expr>, at: At) -> TExpr {
    let lo = low.map(|e| lower_expr(lw, e));
    let hi = high.map(|e| lower_expr(lw, e));
    let mut q: Option<QTy> = None;
    let mut error = false;
    for end in lo.iter().chain(hi.iter()) {
        match &end.ty {
            Ty::Quantity(x) => match q {
                Some(y) if !same_q(*x, y) => {
                    report(
                        lw,
                        consts::RULE_RANGE_ENDS,
                        at,
                        format!(
                            "the ends of a range have one type: {} and {}",
                            display::ty_words(y),
                            display::ty_words(*x)
                        ),
                    );
                    return TExpr::error(at);
                }
                Some(_) => {}
                None => q = Some(*x),
            },
            Ty::Error => error = true,
            t => {
                let w = words(lw, t);
                report(
                    lw,
                    consts::RULE_RANGE_ENDS,
                    end.at,
                    format!("the ends of a range are quantities, and this is {w}"),
                );
                return TExpr::error(at);
            }
        }
    }
    let ty = match q {
        Some(q) if !error => Ty::Quantity(q),
        _ => Ty::Error,
    };
    mk(TExprKind::Range(lo.map(Box::new), hi.map(Box::new)), ty, at)
}

// ---------------------------------------------------------------------------------------------
// Calls
// ---------------------------------------------------------------------------------------------

fn call(lw: &mut Lower<'_>, name: &Ident, args: &[ast::Expr], at: At) -> TExpr {
    let f = match name.name.as_str() {
        "min" => Some(MathFn::Min),
        "max" => Some(MathFn::Max),
        "nominal" => Some(MathFn::Nominal),
        "abs" => Some(MathFn::Abs),
        "sqrt" => Some(MathFn::Sqrt),
        "ln" => Some(MathFn::Ln),
        "exp" => Some(MathFn::Exp),
        _ => None,
    };
    if let Some(f) = f {
        return math(lw, f, &name.name, args, at);
    }
    if name.name == "given" {
        return given(lw, args, at);
    }
    if builtins::is_function(&name.name) {
        // A question, or an aggregate written as a call (`count(.output_cap)`): page 10's.
        return questions::lower_question(lw, name, args, at).unwrap_or_else(|| TExpr::error(at));
    }
    if let Some(t) = functions::lower_call(lw, name, args, at) {
        return t;
    }
    let is_fn = lw
        .cx
        .items
        .defining(&name.name)
        .any(|(_, n)| matches!(n, Named::Fn(_)));
    if !is_fn {
        report(
            lw,
            UNKNOWN_FUNCTION,
            lw.at(name.span),
            format!("there is no function `{}`", name.name),
        );
    }
    TExpr::error(at)
}

/// `min`, `max`, `nominal`, `abs`, `sqrt`, `ln`, `exp` (11 4.2).
fn math(lw: &mut Lower<'_>, f: MathFn, name: &str, args: &[ast::Expr], at: At) -> TExpr {
    if args.len() != 1 {
        for a in args {
            lower_expr(lw, a);
        }
        report(
            lw,
            ARGUMENTS,
            at,
            format!("`{name}` takes one value, and this has {}", args.len()),
        );
        return TExpr::error(at);
    }
    let arg = lower_expr(lw, &args[0]);
    let q = match &arg.ty {
        Ty::Quantity(q) => *q,
        Ty::Error => return TExpr::error(at),
        t => {
            let w = words(lw, t);
            report(
                lw,
                ARGUMENTS,
                arg.at,
                format!("`{name}` takes a quantity, and this is {w}"),
            );
            return TExpr::error(at);
        }
    };
    let ty = match f {
        MathFn::Sqrt => match units::sqrt(q) {
            Some(q) => q,
            None => {
                let r = units::sqrt_refusal(q);
                report(lw, r.rule, at, r.message);
                return TExpr::error(at);
            }
        },
        MathFn::Ln | MathFn::Exp => match units::ln_exp(name, q) {
            Ok(q) => q,
            Err(r) => {
                report(lw, r.rule, at, r.message);
                return TExpr::error(at);
            }
        },
        _ => q,
    };
    mk(TExprKind::Math(f, vec![arg]), Ty::Quantity(ty), at)
}

/// `given(.x)` (page 04): whether `.x` has a value. Whether `.x` is `optional` is
/// `optional.rs`'s to judge. `given(board(T))` asks whether the board has a `T` (page 10
/// gives `board(T)` the type `optional T`): std's note on a board with no environment.
fn given(lw: &mut Lower<'_>, args: &[ast::Expr], at: At) -> TExpr {
    if let [arg] = args {
        match &strip(arg).kind {
            ExprKind::Path(p) => {
                return match paths::lower_path(lw, p) {
                    Some(place) => mk(TExprKind::Given(place), Ty::Bool, at),
                    None => TExpr::error(at),
                };
            }
            ExprKind::Call { name, .. } if name.name == crate::ir::Question::Board.name() => {
                let base = lower_expr(lw, arg);
                if matches!(base.ty, Ty::Error) {
                    return TExpr::error(at);
                }
                let place = Place {
                    base: Base::Value(Box::new(base.clone())),
                    steps: Vec::new(),
                    ty: base.ty,
                    at: base.at,
                };
                return mk(TExprKind::Given(place), Ty::Bool, at);
            }
            _ => {}
        }
    }
    report(lw, GIVEN_MEMBER, at, "`given` takes one member: given(.x)");
    TExpr::error(at)
}

/// `.max_voltage(t)`: a curve read at a value of its axis (11 4.4.4).
fn apply(lw: &mut Lower<'_>, callee: &ast::Expr, args: &[ast::Expr], at: At) -> TExpr {
    let c = lower_expr(lw, callee);
    let (y, x) = match &c.ty {
        Ty::Curve { y, x } => ((**y).clone(), *x),
        Ty::Error => {
            for a in args {
                lower_expr(lw, a);
            }
            return TExpr::error(at);
        }
        t => {
            let (written, w) = (snippet(lw, c.at), words(lw, t));
            report(
                lw,
                NOT_A_CURVE,
                at,
                format!("`{written}` is {w}, not a curve; only a curve is read with ( )"),
            );
            return TExpr::error(at);
        }
    };
    let [arg] = args else {
        for a in args {
            lower_expr(lw, a);
        }
        report(
            lw,
            ARGUMENTS,
            at,
            format!("a curve is read at one value, and this has {}", args.len()),
        );
        return TExpr::error(at);
    };
    let arg = lower_expr_for(lw, arg, Some(&Ty::Quantity(x)));
    let ok = match &arg.ty {
        Ty::Quantity(q) => same_q(*q, x),
        Ty::Error => true,
        _ => false,
    };
    if !ok {
        let (written, curve, got) = (snippet(lw, c.at), words(lw, &c.ty), words(lw, &arg.ty));
        report(
            lw,
            CURVE_READ,
            arg.at,
            format!(
                "`{written}` is {curve}; it is read at {}, not {got}",
                display::ty_words(x)
            ),
        );
        return TExpr::error(at);
    }
    mk(TExprKind::CurveRead(Box::new(c), Box::new(arg)), y, at)
}

// ---------------------------------------------------------------------------------------------
// Conditionals
// ---------------------------------------------------------------------------------------------

fn if_expr(
    lw: &mut Lower<'_>,
    cond: &ast::Expr,
    then: &ast::Expr,
    otherwise: &ast::Expr,
    expected: Option<&Ty>,
    at: At,
) -> TExpr {
    let c = lower_expr(lw, cond);
    if !matches!(c.ty, Ty::Bool | Ty::Error) {
        let w = words(lw, &c.ty);
        report(
            lw,
            IF_CONDITION,
            c.at,
            format!("the condition of an if is a Bool, and this is {w}"),
        );
    }
    let a = lower_expr_for(lw, then, expected);
    let hint = expected.cloned().unwrap_or_else(|| a.ty.clone());
    let b = lower_expr_for(lw, otherwise, Some(&hint));
    let Some(ty) = unify(&a.ty, &b.ty) else {
        let (wa, wb) = (words(lw, &a.ty), words(lw, &b.ty));
        report(
            lw,
            IF_BRANCHES,
            at,
            format!("the branches of an if have one type: {wa} and {wb}"),
        );
        return TExpr::error(at);
    };
    mk(TExprKind::If(Box::new(c), Box::new(a), Box::new(b)), ty, at)
}

fn match_expr(
    lw: &mut Lower<'_>,
    scrutinee: &ast::Expr,
    arms: &[ast::MatchArm],
    expected: Option<&Ty>,
    at: At,
) -> TExpr {
    let s = lower_expr(lw, scrutinee);
    let en = match &s.ty {
        Ty::Enum(e) => Some(*e),
        Ty::Error => None,
        t => {
            let w = words(lw, t);
            report(
                lw,
                MATCH_SCRUTINEE,
                s.at,
                format!("a match chooses by a variant, and this is {w}"),
            );
            None
        }
    };
    let mut out = Vec::new();
    let mut ty: Option<Ty> = expected.cloned();
    let mut first: Option<Ty> = None;
    let mut patterns_ok = en.is_some();
    let mut arms_ok = true;
    for arm in arms {
        let vars = match en {
            Some(e) => pattern_variants(lw, e, &arm.pattern),
            None => None,
        };
        if vars.is_none() {
            patterns_ok = false;
        }
        let v = lower_expr_for(lw, &arm.value, ty.as_ref());
        match &first {
            None => {
                first = Some(v.ty.clone());
                if ty.is_none() {
                    ty = Some(v.ty.clone());
                }
            }
            Some(f) => match unify(f, &v.ty) {
                Some(u) => first = Some(u),
                None if arms_ok => {
                    arms_ok = false;
                    let (wa, wb) = (words(lw, f), words(lw, &v.ty));
                    report(
                        lw,
                        MATCH_ARMS,
                        v.at,
                        format!("the arms of a match have one type: {wa} and {wb}"),
                    );
                }
                None => {}
            },
        }
        out.push((vars.unwrap_or_default(), v));
    }
    if let (Some(e), true) = (en, patterns_ok) {
        let covered: Vec<Vec<VariantId>> = out.iter().map(|(v, _)| v.clone()).collect();
        let ats: Vec<At> = arms.iter().map(|a| lw.at(a.pattern.span)).collect();
        if !covered_once(lw, e, &covered, &ats) {
            return TExpr::error(at);
        }
        let missing = uncovered(&lw.cx.program, e, &covered);
        if !missing.is_empty() {
            let names = variant_names(&lw.cx.program, e, &missing);
            report(
                lw,
                MATCH_COVER,
                at,
                format!("the match does not cover {}", names.join(", ")),
            );
            return TExpr::error(at);
        }
    }
    if !arms_ok {
        return TExpr::error(at);
    }
    let ty = first.unwrap_or(Ty::Error);
    mk(TExprKind::Match(Box::new(s), out), ty, at)
}

/// `Dielectric::C0G`, `Dielectric::X5R` as messages name variants.
pub(crate) fn variant_names(program: &Program, e: EnumId, vars: &[VariantId]) -> Vec<String> {
    let en = program.enum_(e);
    vars.iter()
        .map(|v| format!("{}::{}", en.name, en.variants[v.index()].name))
        .collect()
}

/// The variants of `e` that no arm covers, in the enum's order.
pub(crate) fn uncovered(program: &Program, e: EnumId, arms: &[Vec<VariantId>]) -> Vec<VariantId> {
    (0..program.enum_(e).variants.len())
        .map(VariantId::new)
        .filter(|v| !arms.iter().any(|a| a.contains(v)))
        .collect()
}

/// Whether no variant is covered by two arms; reports the first that is, at its second arm.
pub(crate) fn covered_once(
    lw: &mut Lower<'_>,
    e: EnumId,
    arms: &[Vec<VariantId>],
    at: &[At],
) -> bool {
    let mut seen: Vec<VariantId> = Vec::new();
    for (i, arm) in arms.iter().enumerate() {
        for v in arm {
            if seen.contains(v) {
                let name = variant_names(&lw.cx.program, e, &[*v]).remove(0);
                let at = at.get(i).copied().unwrap_or_else(At::builtin);
                report(
                    lw,
                    MATCH_TWICE,
                    at,
                    format!("`{name}` is covered twice; a match covers each variant once"),
                );
                return false;
            }
            seen.push(*v);
        }
    }
    true
}

/// The variants an arm's pattern names (`Enum::V` or `Enum::{A, B}`), of the enum `e` the
/// match is on; `None` (with its error reported) when it names none of them. For the
/// expression `match` here and the statement `match` of `conditions.rs`.
pub(crate) fn pattern_variants(
    lw: &mut Lower<'_>,
    e: EnumId,
    pattern: &ast::Expr,
) -> Option<Vec<VariantId>> {
    let pat = strip(pattern);
    let at = lw.at(pat.span);
    let (enum_name, names): (&Ident, Vec<&Ident>) = match &pat.kind {
        ExprKind::Variant { enum_name, variant } => (enum_name, vec![variant]),
        ExprKind::VariantSet {
            enum_name,
            variants,
        } => (enum_name, variants.iter().collect()),
        ExprKind::TypeName(name) => {
            type_as_value(lw, name, Some(&Ty::Enum(e)));
            return None;
        }
        _ => {
            let en = lw.cx.program.enum_(e).name.clone();
            report(
                lw,
                MATCH_PATTERN,
                at,
                format!("an arm names a variant of {en}, as `{en}::V` or `{en}::{{A, B}}`"),
            );
            return None;
        }
    };
    let f = enums::resolve(lw.cx, lw.file, enum_name)?;
    if f != e {
        let (on, of) = (
            lw.cx.program.enum_(e).name.clone(),
            lw.cx.program.enum_(f).name.clone(),
        );
        let written = snippet(lw, at);
        report(
            lw,
            enums::WRONG_ENUM,
            at,
            format!(
                "the match is on {}, but `{written}` is {}",
                display::with_article(&on),
                display::with_article(&of)
            ),
        );
        return None;
    }
    let mut out = Vec::new();
    for n in names {
        out.push(enums::variant(lw.cx, lw.file, e, n)?);
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------
// Curves
// ---------------------------------------------------------------------------------------------

/// `steps { 70degC: 5.5V, 85degC: 4.2V }` whose points are not all constants (11 4.4.5).
fn curve(lw: &mut Lower<'_>, kind: CurveKind, points: &[ast::CurvePoint], at: At) -> TExpr {
    if points.is_empty() {
        report(lw, CURVE_POINTS, at, "a curve has at least one point");
        return TExpr::error(at);
    }
    let mut out = Vec::new();
    let mut x_ty: Option<QTy> = None;
    let mut y_ty: Option<Ty> = None;
    let mut ok = true;
    for p in points {
        let x = lower_expr(lw, &p.x);
        let y = lower_expr(lw, &p.y);
        match &x.ty {
            Ty::Quantity(q) => match x_ty {
                Some(a) if !same_q(a, *q) && ok => {
                    ok = false;
                    report(
                        lw,
                        CURVE_POINTS,
                        x.at,
                        format!(
                            "the points of a curve are at one type: {} and {}",
                            display::ty_words(a),
                            display::ty_words(*q)
                        ),
                    );
                }
                Some(_) => {}
                None => x_ty = Some(*q),
            },
            Ty::Error => ok = false,
            t => {
                if ok {
                    let w = words(lw, t);
                    report(
                        lw,
                        CURVE_POINTS,
                        x.at,
                        format!("a curve's points are at quantities, and this is {w}"),
                    );
                }
                ok = false;
            }
        }
        match &y_ty {
            None => y_ty = Some(y.ty.clone()),
            Some(a) => match unify(a, &y.ty) {
                Some(u) => y_ty = Some(u),
                None => {
                    if ok {
                        let (wa, wb) = (words(lw, a), words(lw, &y.ty));
                        report(
                            lw,
                            CURVE_POINTS,
                            y.at,
                            format!("the values of a curve have one type: {wa} and {wb}"),
                        );
                    }
                    ok = false;
                }
            },
        }
        out.push((x, y));
    }
    if !ok || !rise(lw, points) {
        return TExpr::error(at);
    }
    let ty = match (y_ty, x_ty) {
        (Some(Ty::Error), _) | (None, _) | (_, None) => Ty::Error,
        (Some(y), Some(x)) => Ty::Curve { y: Box::new(y), x },
    };
    mk(TExprKind::Curve(kind, out), ty, at)
}

/// Whether the constant points of a curve rise (11 4.4.2); reports the first that does not.
fn rise(lw: &mut Lower<'_>, points: &[ast::CurvePoint]) -> bool {
    let mut last: Option<(f64, &ast::Expr)> = None;
    for p in points {
        let Ok(Some(c)) = consts::eval(&p.x) else {
            last = None;
            continue;
        };
        let Some((r, _)) = c.as_quantity() else {
            last = None;
            continue;
        };
        let (Some(lo), Some(hi)) = (r.lo, r.hi) else {
            last = None;
            continue;
        };
        if let Some((prev, prev_e)) = last
            && lo <= prev
        {
            let (now, before) = (
                snippet(lw, lw.at(p.x.span)),
                snippet(lw, lw.at(prev_e.span)),
            );
            report(
                lw,
                CURVE_RISE,
                lw.at(p.x.span),
                format!("the points of a curve rise: {now} comes before {before}"),
            );
            return false;
        }
        last = Some((hi, &p.x));
    }
    true
}
