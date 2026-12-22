//! The circuit questions (page 10; 14 4.2): `connected`, `voltage`, `parts_on`, `ends`,
//! `chain_start`, `upstream`, `board`, `used`, `up_at` and `time_at`.
//!
//! The checker types a question's arguments and gives its answer a type; elaboration, the
//! DC analysis and the judge answer it.
//!
//! | Question | Takes | Gives |
//! |---|---|---|
//! | `connected(.a, .b)` | two pins | `Bool` |
//! | `voltage(.a, .b)` | two pins | `Voltage` |
//! | `parts_on(.a, T)` | a pin, a type | a set of `T` |
//! | `ends(.x)` | an interface | a set of `.x`'s type |
//! | `chain_start(T)` | a type | `optional T` |
//! | `upstream(T)` | a type | a set of `T` |
//! | `board(T)` | a type | `optional T` |
//! | `used(.o)` | an offer | `Bool` |
//! | `up_at(.p)` | a pin | `Time` |
//! | `time_at(.p, v)` | a pin, a `Voltage` | `Time` |
//!
//! `chain_start` and `upstream` are an error in a part with no DC statement (10 4.3.6). In a
//! generic they are not; every part that provides it then needs one (open question 11),
//! reported at the part. An aggregate written as a call (`count(.output_cap)`) is
//! `aggregates.rs`'s.

use netsmith_syntax::ast::{self, DefinitionKind, ExprKind, Ident};

use crate::aggregates;
use crate::body::Lower;
use crate::diag::Diagnostic;
use crate::expr;
use crate::ids::DefId;
use crate::imports::{self, Named};
use crate::ir::{Dim, Origin, QArg, QTy, Question, Step, TExpr, TExprKind, Ty};
use crate::joins::{self, Shape};
use crate::paths;
use crate::source::At;
use crate::units;

/// `voltage(.a)`: a voltage with one pin.
pub const VOLTAGE_ONE: &str = "10-voltage-one";
/// `parts_on(.a, .r1)`: a question's type that is not a type.
pub const QUESTION_TYPE: &str = "10-question-type";
/// `ends(.r1)`: `ends` of what is not an interface.
pub const ENDS: &str = "10-ends";
/// `chain_start(Rail)` in a part with no DC statement.
pub const CHAIN_START: &str = "10-chain-start";
/// `up_at(.io)`: `up_at` or `time_at` of what is not a pin.
pub const UP_AT: &str = "14-up-at";

// The rules below have no table row: their messages await the owner's review.

/// A question given the wrong number of arguments.
pub const ARGUMENTS: &str = "10-arguments";
/// `connected`, `voltage` or `parts_on` of what is not a pin.
pub const PIN: &str = "10-pin";
/// `used(.x)` of what is not an offer.
pub const USED: &str = "10-used";
/// `time_at(.p, 1A)`: a level that is not a `Voltage`.
pub const LEVEL: &str = "14-level";

fn report(lw: &mut Lower<'_>, rule: &'static str, at: At, message: impl Into<String>) {
    lw.cx.report(Diagnostic::error(rule, at, message));
}

fn question(name: &str) -> Option<Question> {
    Some(match name {
        "connected" => Question::Connected,
        "voltage" => Question::Voltage,
        "parts_on" => Question::PartsOn,
        "ends" => Question::Ends,
        "chain_start" => Question::ChainStart,
        "upstream" => Question::Upstream,
        "board" => Question::Board,
        "used" => Question::Used,
        "up_at" => Question::UpAt,
        "time_at" => Question::TimeAt,
        _ => return None,
    })
}

/// How a question is written, for a message about its arguments.
fn signature(q: Question) -> &'static str {
    match q {
        Question::Connected => "connected(.a, .b)",
        Question::Voltage => "voltage(.a, .b)",
        Question::PartsOn => "parts_on(.a, T)",
        Question::Ends => "ends(.x)",
        Question::ChainStart => "chain_start(T)",
        Question::Upstream => "upstream(T)",
        Question::Board => "board(T)",
        Question::Used => "used(.o)",
        Question::UpAt => "up_at(.p)",
        Question::TimeAt => "time_at(.p, v)",
    }
}

fn arity(q: Question) -> usize {
    match q {
        Question::Connected | Question::Voltage | Question::PartsOn | Question::TimeAt => 2,
        _ => 1,
    }
}

/// A call of a question by name, typed; `None` when `name` is not a question.
pub(crate) fn lower_question(
    lw: &mut Lower<'_>,
    name: &ast::Ident,
    args: &[ast::Expr],
    at: At,
) -> Option<TExpr> {
    let Some(q) = question(&name.name) else {
        return aggregates::count_call(lw, name, args, at);
    };
    if args.len() != arity(q) {
        for a in args {
            expr::lower_expr(lw, a);
        }
        let (rule, message) = if q == Question::Voltage && args.len() == 1 {
            (
                VOLTAGE_ONE,
                "give the pin the voltage is measured against: voltage(.a, .b)".to_string(),
            )
        } else {
            let n = arity(q);
            let s = if n == 1 { "" } else { "s" };
            (
                ARGUMENTS,
                format!(
                    "{} takes {n} argument{s}, and this gives {}: {}",
                    name.name,
                    args.len(),
                    signature(q)
                ),
            )
        };
        report(lw, rule, at, message);
        return Some(TExpr::error(at));
    }
    Some(typed(lw, q, &name.name, args, at).unwrap_or_else(|| TExpr::error(at)))
}

fn typed(lw: &mut Lower<'_>, q: Question, name: &str, args: &[ast::Expr], at: At) -> Option<TExpr> {
    let voltage = Ty::Quantity(QTy::of(Dim::VOLT));
    let time = Ty::Quantity(QTy::of(Dim::SECOND));
    let (qargs, ty) = match q {
        Question::Connected | Question::Voltage => {
            let a = pin(lw, name, PIN, &args[0]);
            let b = pin(lw, name, PIN, &args[1]);
            let ty = if q == Question::Connected {
                Ty::Bool
            } else {
                voltage
            };
            (vec![QArg::Expr(a?), QArg::Expr(b?)], ty)
        }
        Question::PartsOn => {
            let a = pin(lw, name, PIN, &args[0]);
            let t = type_arg(lw, name, &args[1]);
            let (a, t) = (a?, t?);
            (
                vec![QArg::Expr(a), QArg::Type(t.clone())],
                Ty::Set(Box::new(t)),
            )
        }
        Question::Ends => {
            let x = ends_arg(lw, &args[0])?;
            let elem = match &x.ty {
                Ty::Optional(t) => (**t).clone(),
                t => t.clone(),
            };
            (vec![QArg::Expr(x)], Ty::Set(Box::new(elem)))
        }
        Question::ChainStart | Question::Upstream => {
            let t = type_arg(lw, name, &args[0]);
            in_a_chain(lw, name, at);
            let t = t?;
            let ty = if q == Question::ChainStart {
                Ty::Optional(Box::new(t.clone()))
            } else {
                Ty::Set(Box::new(t.clone()))
            };
            (vec![QArg::Type(t)], ty)
        }
        Question::Board => {
            let t = type_arg(lw, name, &args[0])?;
            (vec![QArg::Type(t.clone())], Ty::Optional(Box::new(t)))
        }
        Question::Used => (vec![QArg::Expr(offer(lw, &args[0])?)], Ty::Bool),
        Question::UpAt => (vec![QArg::Expr(pin(lw, name, UP_AT, &args[0])?)], time),
        Question::TimeAt => {
            let p = pin(lw, name, UP_AT, &args[0]);
            let v = level(lw, &args[1]);
            (vec![QArg::Expr(p?), QArg::Expr(v?)], time)
        }
    };
    Some(TExpr {
        kind: TExprKind::Question(q, qargs),
        ty,
        at,
    })
}

fn strip(e: &ast::Expr) -> &ast::Expr {
    match &e.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => e,
    }
}

// ---------------------------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------------------------

fn is_pin(ty: &Ty) -> bool {
    matches!(ty, Ty::Pin | Ty::PartPin(_))
}

/// A pin argument: `.a`. Anything else is reported under `rule`, with a pin inside it to
/// write instead when it has one: `` `.io` is a module: write `.io.vout.pos` ``.
fn pin(lw: &mut Lower<'_>, q: &str, rule: &'static str, e: &ast::Expr) -> Option<TExpr> {
    let t = expr::lower_expr(lw, e);
    if is_pin(&t.ty) {
        return Some(t);
    }
    if t.ty == Ty::Error {
        return None;
    }
    let written = expr::snippet(lw, t.at);
    let what = what_is(lw, &t.ty);
    let hint = paths::members_of(&lw.cx.program, lw.def, &t.ty)
        .and_then(|m| first_pin(lw, m.def, 0))
        .map(|p| format!(": write `{written}{p}`"))
        .unwrap_or_default();
    report(
        lw,
        rule,
        t.at,
        format!("{q} asks about a pin's net; `{written}` is {what}{hint}"),
    );
    None
}

/// What a value is, in a message: `a part`, `an interface`, `a group`, `a Voltage`.
fn what_is(lw: &Lower<'_>, ty: &Ty) -> String {
    let program = &lw.cx.program;
    let def = match ty {
        Ty::Inst { def, .. } => Some(*def),
        Ty::Param(_) => paths::members_of(program, lw.def, ty).map(|m| m.def),
        Ty::Optional(inner) => return what_is(lw, inner),
        Ty::Group { .. } => return "a group".to_string(),
        Ty::Set(_) => return "a set".to_string(),
        _ => None,
    };
    match def {
        Some(d) => {
            let word = program.def(d).kind.word();
            let article = if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            format!("{article} {word}")
        }
        None => expr::words(lw, ty),
    }
}

/// The first pin inside a definition, depth first in the order its members are declared:
/// `.vout.pos`. Built-in, `own` and `support` members are not ports, and are skipped.
fn first_pin(lw: &Lower<'_>, def: DefId, depth: usize) -> Option<String> {
    if depth > 3 {
        return None;
    }
    let program = &lw.cx.program;
    for m in &program.def(def).members {
        if m.origin == Origin::BuiltIn || m.own || m.support {
            continue;
        }
        if is_pin(&m.ty) {
            return Some(format!(".{}", m.name));
        }
        if let Ty::Inst { def: inner, .. } = &m.ty
            && let Some(rest) = first_pin(lw, *inner, depth + 1)
        {
            return Some(format!(".{}{rest}", m.name));
        }
    }
    None
}

/// The type a question looks for: `Capacitor`, a type parameter, `Rail`.
fn type_arg(lw: &mut Lower<'_>, q: &str, e: &ast::Expr) -> Option<Ty> {
    let e = strip(e);
    let at = lw.at(e.span);
    let ExprKind::TypeName(name) = &e.kind else {
        let written = expr::snippet(lw, at);
        let what = if matches!(e.kind, ExprKind::Path(_)) {
            "a member"
        } else {
            "a value"
        };
        report(
            lw,
            QUESTION_TYPE,
            at,
            format!("{q} looks for a type; `{written}` is {what}"),
        );
        return None;
    };
    let found = definition_named(lw, name)?;
    match found {
        Ok(ty) => Some(ty),
        Err(()) => {
            report(
                lw,
                QUESTION_TYPE,
                at,
                format!(
                    "{q} looks for the type of a part, a module or an interface; `{}` is a value type",
                    name.name
                ),
            );
            None
        }
    }
}

/// A type name as a definition's type: `Ok` for a definition or a type parameter, `Err` for
/// a value type or an enum, `None` (its error reported) for a name that names nothing.
fn definition_named(lw: &mut Lower<'_>, name: &Ident) -> Option<Result<Ty, ()>> {
    let program = &lw.cx.program;
    if units::named_type(&name.name).is_some()
        || name.name == "Pin"
        || imports::is_builtin_type(&name.name) && name.name != "Process"
    {
        return Some(Err(()));
    }
    if name.name == "Process" {
        return program.builtins.process.map(|def| {
            Ok(Ty::Inst {
                def,
                args: Vec::new(),
            })
        });
    }
    if let Some(p) = lw.def.and_then(|d| {
        program
            .def(d)
            .params
            .iter()
            .position(|p| p.name == name.name)
    }) {
        return Some(Ok(Ty::Param(crate::ids::ParamId::new(p))));
    }
    match imports::resolve_name(lw.cx, lw.file, name)? {
        Named::Def(def) => Some(Ok(Ty::Inst {
            def,
            args: Vec::new(),
        })),
        Named::Enum(_) | Named::Fn(_) => Some(Err(())),
    }
}

/// `ends`' argument: an interface.
fn ends_arg(lw: &mut Lower<'_>, e: &ast::Expr) -> Option<TExpr> {
    let t = expr::lower_expr(lw, e);
    match joins::shape(&lw.cx.program, lw.def, &t.ty) {
        Shape::Interface(_) => Some(t),
        Shape::Error => None,
        _ => {
            let written = expr::snippet(lw, t.at);
            let what = what_is(lw, &t.ty);
            report(
                lw,
                ENDS,
                t.at,
                format!("ends asks what is joined to an interface; `{written}` is {what}"),
            );
            None
        }
    }
}

/// `used`' argument: an offered member (07b 2), or a name bound to one (`used(o)` over a set
/// of offers).
fn offer(lw: &mut Lower<'_>, e: &ast::Expr) -> Option<TExpr> {
    let t = expr::lower_expr(lw, e);
    if t.ty == Ty::Error && !aggregates::is_binder(&t) {
        return None;
    }
    let offered = match &t.kind {
        TExprKind::Place(p) => match p.steps.last() {
            Some(Step::Member(d, m)) => {
                matches!(lw.cx.program.member(*d, *m).origin, Origin::Offer(_))
            }
            None => aggregates::is_binder(&t),
            _ => false,
        },
        _ => false,
    };
    if offered {
        return Some(t);
    }
    let written = expr::snippet(lw, t.at);
    report(
        lw,
        USED,
        t.at,
        format!("used asks whether an offer is used; `{written}` is not an offer"),
    );
    None
}

/// `time_at`'s level: a `Voltage`.
fn level(lw: &mut Lower<'_>, e: &ast::Expr) -> Option<TExpr> {
    let t = expr::lower_expr(lw, e);
    match &t.ty {
        Ty::Quantity(q) if *q == QTy::of(Dim::VOLT) => Some(t),
        Ty::Error => None,
        ty => {
            let (written, w) = (expr::snippet(lw, t.at), expr::words(lw, ty));
            report(
                lw,
                LEVEL,
                t.at,
                format!("time_at reads when a pin reaches a voltage; {written} is {w}"),
            );
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Chains
// ---------------------------------------------------------------------------------------------

/// `chain_start` and `upstream` ask about the chain this part is in: a part with no DC
/// statement is in none (10 4.3.6). In a generic, each part that provides it needs one (open
/// question 11), reported once at the part.
fn in_a_chain(lw: &mut Lower<'_>, q: &str, at: At) {
    let Some(def) = lw.def else {
        return;
    };
    let program = &lw.cx.program;
    let d = program.def(def);
    match d.kind {
        DefinitionKind::Part if d.dc_terminals.is_none() => {
            let message = format!("`{}` has no DC statement, so it is in no chain", d.name);
            report(lw, CHAIN_START, at, message);
        }
        DefinitionKind::Generic if d.dc_terminals.is_none() => {
            let generic = d.name.clone();
            let parts: Vec<(At, String)> = program
                .defs
                .iter()
                .filter(|p| {
                    p.module.is_some()
                        && p.kind == DefinitionKind::Part
                        && p.provides.contains(&def)
                        && p.dc_terminals.is_none()
                })
                .map(|p| (p.at, p.name.clone()))
                .collect();
            for (part_at, part) in parts {
                let reported = lw
                    .cx
                    .diags
                    .iter()
                    .any(|x| x.rule == CHAIN_START && x.at == part_at);
                if reported {
                    continue;
                }
                let message = format!(
                    "`{part}` has no DC statement, so it is in no chain; the rules of {generic}, which it provides, ask {q}"
                );
                report(lw, CHAIN_START, part_at, message);
            }
        }
        _ => {}
    }
}
