//! Types (page 02 and 12; 04 4.5.2; 05 4.2.2): `ast::Type` to [`Ty`]: value types, unit
//! expressions, `Pin` with its kind and facts, enums, `{Enum}`, groups with their count,
//! curves, offer types.
//!
//! - A type name is a built-in first (`units::named_type`, `Bool`, `Text`, the built-in
//!   enums, `Process`), then a type parameter of the definition, then a name the file defines
//!   or imports (`imports::resolve_name`, which reports a name that is neither, once per
//!   place).
//! - A type is lowered in two steps for a member: [`lower_member_type`] needs no member
//!   table, and leaves a group's member count and an offer type unresolved (a placeholder
//!   place of [`Ty::Error`]); [`resolve_places`] fills them, and a pin's `from`, once every
//!   table is built.
//! - `own` and `optional` are read here and placed by `members.rs`.

use netsmith_syntax::ast::{self, ExprKind, PinFact};

use crate::body::Lower;
use crate::check::Cx;
use crate::consts;
use crate::diag::Diagnostic;
use crate::display;
use crate::ids::{DefId, ParamId};
use crate::imports::{self, Named};
use crate::ir::{Base, Count, Dim, PinFacts, PinKind, Place, QTy, Ty};
use crate::paths;
use crate::source::{At, FileId};
use crate::units;

/// A group's count that is not a whole number of at least 1 (02 4.6).
pub const GROUP_COUNT: &str = "02-group-count";
/// Type arguments that do not match the parameters (no table row: awaiting the owner's
/// wording).
pub const TYPE_ARGUMENTS: &str = "06-type-arguments";
/// A function's name where a type goes (no table row: awaiting the owner's wording).
pub const NOT_A_TYPE: &str = "13-not-a-type";
/// `{X}` where `X` is not an enum (no table row: awaiting the owner's wording).
pub const SET_NOT_ENUM: &str = "03-set-not-enum";
/// An absolute limit that is not a voltage (07 2; no table row: awaiting the owner's
/// wording).
pub const LIMIT_VOLTAGE: &str = "07-limit-voltage";
/// An absolute limit with no `from` (07 2: every limit names one; awaiting the owner's
/// wording).
pub const LIMIT_FROM: &str = "07-limit-from";
/// A `from` that names what is not a pin (07 2; awaiting the owner's wording).
pub const FROM_NOT_PIN: &str = "07-from-not-pin";
/// A curve over what is not a quantity (no table row: awaiting the owner's wording).
pub const CURVE_AXIS: &str = "11-curve-axis";

/// A member's type with what is written beside it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MemberType {
    pub ty: Ty,
    pub own: Option<At>,
    pub optional: Option<At>,
    /// The facts of a `Pin` type, or of a group of pins.
    pub pin: Option<PinFacts>,
    /// The offer an offer type names (`.u.gpio`), once [`resolve_places`] has resolved it.
    pub takes: Option<Place>,
}

/// The type `ty` written in `file`, inside the definition `def` (whose parameters it may
/// name); `Ty::Error` (with its error reported) when it does not resolve. `own` and
/// `optional` are not read; a group whose count is a member, and an offer type, need a
/// member table and are [`resolve_places`]'s.
pub(crate) fn lower_type(cx: &mut Cx, file: FileId, def: Option<DefId>, ty: &ast::Type) -> Ty {
    lower_member_type(cx, file, def, ty).ty
}

/// A member's type: [`lower_type`], with `own`, `optional` and a pin's facts.
pub(crate) fn lower_member_type(
    cx: &mut Cx,
    file: FileId,
    def: Option<DefId>,
    ty: &ast::Type,
) -> MemberType {
    let mut pin = None;
    let t = kind(cx, file, def, ty, &mut pin);
    MemberType {
        ty: t,
        own: ty.own.map(|s| At::new(file, s)),
        optional: ty.optional.map(|s| At::new(file, s)),
        pin,
        takes: None,
    }
}

fn kind(
    cx: &mut Cx,
    file: FileId,
    def: Option<DefId>,
    ty: &ast::Type,
    pin: &mut Option<PinFacts>,
) -> Ty {
    let at = At::new(file, ty.span);
    match &ty.kind {
        ast::TypeKind::Named { name, args } => named(cx, file, def, name, args),
        ast::TypeKind::Unit(u) => match units::unit_expr(u) {
            Ok(q) => Ty::Quantity(q),
            Err(r) => {
                cx.report(Diagnostic::error(r.rule, At::new(file, u.span), r.message));
                Ty::Error
            }
        },
        ast::TypeKind::Pin { kind, facts } => {
            *pin = Some(pin_facts(cx, file, kind.map(|(k, _)| k), facts));
            Ty::Pin
        }
        ast::TypeKind::Set(name) => {
            let e = match builtin_enum(cx, &name.name) {
                Some(Ty::Enum(e)) => Some(e),
                _ => match imports::resolve_name(cx, file, name) {
                    Some(Named::Enum(e)) => Some(e),
                    Some(_) => {
                        cx.report(Diagnostic::error(
                            SET_NOT_ENUM,
                            at,
                            format!(
                                "`{{{0}}}` is a set of variants, and `{0}` is not an enum",
                                name.name
                            ),
                        ));
                        None
                    }
                    None => None,
                },
            };
            e.map_or(Ty::Error, Ty::EnumSet)
        }
        ast::TypeKind::Group { count, elem } => {
            let elem = kind(cx, file, def, elem, pin);
            match group_count(cx, file, count) {
                Some(count) => Ty::Group {
                    elem: Box::new(elem),
                    count,
                },
                None => Ty::Error,
            }
        }
        ast::TypeKind::Curve { y, x } => {
            let y = kind(cx, file, def, y, &mut None);
            let x_ty = kind(cx, file, def, x, &mut None);
            match x_ty {
                Ty::Quantity(q) => Ty::Curve {
                    y: Box::new(y),
                    x: q,
                },
                Ty::Error => Ty::Error,
                _ => {
                    let shown = cx.sources.snippet(At::new(file, x.span)).trim().to_string();
                    cx.report(Diagnostic::error(
                        CURVE_AXIS,
                        At::new(file, x.span),
                        format!(
                            "a curve is over a quantity, as in `Voltage over Temperature`; `{shown}` is not one"
                        ),
                    ));
                    Ty::Error
                }
            }
        }
        // `resolve_places` reads the offer's member.
        ast::TypeKind::Offer(_) | ast::TypeKind::Error => Ty::Error,
    }
}

/// A built-in enum's type, by name.
fn builtin_enum(cx: &Cx, name: &str) -> Option<Ty> {
    let b = &cx.program.builtins;
    let id = match name {
        "AssemblyMode" => b.assembly_mode,
        "PinKind" => b.pin_kind,
        "PartKind" => b.part_kind,
        _ => return None,
    };
    id.map(Ty::Enum)
}

fn named(
    cx: &mut Cx,
    file: FileId,
    def: Option<DefId>,
    name: &ast::Ident,
    args: &[ast::Type],
) -> Ty {
    let at = At::new(file, name.span);
    if name.name.is_empty() {
        return Ty::Error;
    }
    let builtin = if let Some(q) = units::named_type(&name.name) {
        Some(Ty::Quantity(q))
    } else {
        match name.name.as_str() {
            "Bool" => Some(Ty::Bool),
            "Text" => Some(Ty::Text),
            "Process" => cx.program.builtins.process.map(|def| Ty::Inst {
                def,
                args: Vec::new(),
            }),
            n => builtin_enum(cx, n),
        }
    };
    let param = def.and_then(|d| {
        cx.program
            .def(d)
            .params
            .iter()
            .position(|p| p.name == name.name)
    });
    let found = match (builtin, param) {
        (Some(t), _) => t,
        (None, Some(p)) => Ty::Param(ParamId::new(p)),
        (None, None) => match imports::resolve_name(cx, file, name) {
            Some(Named::Def(d)) => {
                let lowered: Vec<Ty> = args.iter().map(|a| lower_type(cx, file, def, a)).collect();
                let params: Vec<String> = cx
                    .program
                    .def(d)
                    .params
                    .iter()
                    .map(|p| p.name.clone())
                    .collect();
                if lowered.len() != params.len() {
                    report_arity(cx, at, &name.name, &params, lowered.len());
                    let mut padded = lowered;
                    padded.resize(params.len(), Ty::Error);
                    return Ty::Inst {
                        def: d,
                        args: padded,
                    };
                }
                return Ty::Inst {
                    def: d,
                    args: lowered,
                };
            }
            Some(Named::Enum(e)) => Ty::Enum(e),
            Some(Named::Fn(_)) => {
                cx.report(Diagnostic::error(
                    NOT_A_TYPE,
                    at,
                    format!("`{}` is a function, not a type", name.name),
                ));
                return Ty::Error;
            }
            None => return Ty::Error,
        },
    };
    if !args.is_empty() {
        report_arity(cx, at, &name.name, &[], args.len());
    }
    found
}

fn report_arity(cx: &mut Cx, at: At, name: &str, params: &[String], given: usize) {
    let message = if params.is_empty() {
        format!("`{name}` takes no type arguments")
    } else {
        let s = if params.len() == 1 { "" } else { "s" };
        format!(
            "`{name}` takes {} type argument{s} ({}), and this gives {given}",
            params.len(),
            params.join(", ")
        )
    };
    cx.report(Diagnostic::error(TYPE_ARGUMENTS, at, message));
}

/// A group's count: a whole number, a range of them, or a member (resolved later).
fn group_count(cx: &mut Cx, file: FileId, count: &ast::Expr) -> Option<Count> {
    let at = At::new(file, count.span);
    let bad = |cx: &mut Cx| {
        cx.report(Diagnostic::error(
            GROUP_COUNT,
            at,
            "a group's count is a whole number of at least 1",
        ));
        None
    };
    let mut inner = count;
    while let ExprKind::Paren(e) = &inner.kind {
        inner = e;
    }
    if let ExprKind::Path(_) = &inner.kind {
        return Some(Count::Member(Box::new(unresolved(at))));
    }
    let c = match consts::eval(count) {
        Ok(Some(c)) => c,
        Ok(None) => return bad(cx),
        Err(e) => {
            cx.report(Diagnostic::error(e.rule, At::new(file, e.span), e.message));
            return None;
        }
    };
    let Some((r, q)) = c.as_quantity() else {
        return bad(cx);
    };
    let whole = |x: Option<f64>| match x {
        Some(x) if x >= 1.0 && x.fract() == 0.0 && x <= f64::from(u32::MAX) => Some(x as u32),
        _ => None,
    };
    if !q.is_number() {
        return bad(cx);
    }
    let Some(lo) = whole(r.lo) else {
        return bad(cx);
    };
    if r.lo == r.hi {
        return Some(Count::Fixed(lo));
    }
    match r.hi {
        None => Some(Count::Range { lo, hi: None }),
        Some(_) => match whole(r.hi) {
            Some(hi) => Some(Count::Range { lo, hi: Some(hi) }),
            None => bad(cx),
        },
    }
}

/// A place not yet resolved.
fn unresolved(at: At) -> Place {
    Place {
        base: Base::Block,
        steps: Vec::new(),
        ty: Ty::Error,
        at,
    }
}

/// The facts of a pin row or a `Pin` type, but `from`, which [`resolve_places`] fills. A
/// limit that is not a constant is left out (`pins.rs` and `provides.rs` judge limits). A
/// limit is a voltage, and names the pin it is against with `from` (07 2).
pub(crate) fn pin_facts(
    cx: &mut Cx,
    file: FileId,
    kind: Option<PinKind>,
    facts: &[PinFact],
) -> PinFacts {
    let mut out = PinFacts {
        kind,
        may_float: false,
        must_join: false,
        abs_min: None,
        abs_max: None,
        from: None,
    };
    let has_from = facts.iter().any(|f| matches!(f, PinFact::From(_)));
    let limit = |cx: &mut Cx, e: &ast::Expr, word: &str| {
        let at = At::new(file, e.span);
        if !has_from {
            cx.report(Diagnostic::error(
                LIMIT_FROM,
                at,
                format!(
                    "an absolute limit is against a pin: write `from .pin` after `{word} {}`",
                    cx.sources.snippet(at).trim()
                ),
            ));
        }
        match consts::eval(e) {
            Ok(Some(c)) => match c.as_quantity() {
                Some((r, q)) if q == QTy::of(Dim::VOLT) => Some(r),
                _ => {
                    let what = match &c.ty {
                        Ty::Quantity(q) => display::ty_words(*q),
                        t => display::with_article(&display::ty(&cx.program, t)),
                    };
                    cx.report(Diagnostic::error(
                        LIMIT_VOLTAGE,
                        at,
                        format!(
                            "an absolute limit is a voltage, and `{}` is {what}",
                            cx.sources.snippet(at).trim()
                        ),
                    ));
                    None
                }
            },
            Ok(None) => None,
            Err(err) => {
                cx.report(Diagnostic::error(
                    err.rule,
                    At::new(file, err.span),
                    err.message,
                ));
                None
            }
        }
    };
    for f in facts {
        match f {
            PinFact::MayFloat(_) => out.may_float = true,
            PinFact::MustJoin(_) => out.must_join = true,
            PinFact::AbsMin(e) => out.abs_min = limit(cx, e, "abs_min"),
            PinFact::AbsMax(e) => out.abs_max = limit(cx, e, "abs_max"),
            PinFact::From(_) => {}
        }
    }
    out
}

/// The pin a pin's absolute limits are against (`from .vin.neg`), from the block of `lw`:
/// `None`, said, when it names what is not a pin.
pub(crate) fn pin_from(lw: &mut Lower<'_>, facts: &[PinFact]) -> Option<Place> {
    let path = facts.iter().find_map(|f| match f {
        PinFact::From(p) => Some(p),
        _ => None,
    })?;
    let place = paths::lower_path(lw, path)?;
    match &place.ty {
        Ty::Pin | Ty::PartPin(_) => Some(place),
        Ty::Error => None,
        t => {
            let what = crate::expr::words(lw, t);
            let written = lw.cx.sources.snippet(place.at).trim().to_string();
            lw.cx.report(Diagnostic::error(
                FROM_NOT_PIN,
                place.at,
                format!("`from` names the pin a limit is against, and `{written}` is {what}"),
            ));
            None
        }
    }
}

/// Fills what [`lower_member_type`] left: a group's count member (which must be a `Number`),
/// an offer type (the type of the offered member it names, and the offer in `takes`) and a
/// pin's `from`. A count or an
/// offer that does not resolve makes the type [`Ty::Error`].
pub(crate) fn resolve_places(lw: &mut Lower<'_>, ast_ty: &ast::Type, mt: &mut MemberType) {
    if let Some(facts) = pin_facts_of(ast_ty)
        && let Some(pin) = &mut mt.pin
    {
        pin.from = pin_from(lw, facts);
    }
    if let ast::TypeKind::Offer(path) = &ast_ty.kind {
        // It takes one instance (07b 2): one element of a group offer (`.dbg: .u.serial`).
        mt.takes = paths::lower_path(lw, path);
        mt.ty = match mt.takes.as_ref().map(|p| &p.ty) {
            Some(Ty::Group { elem, .. }) => (**elem).clone(),
            Some(t) => t.clone(),
            None => Ty::Error,
        };
        return;
    }
    mt.ty = resolve_ty(lw, ast_ty, std::mem::replace(&mut mt.ty, Ty::Error));
}

fn pin_facts_of(t: &ast::Type) -> Option<&[PinFact]> {
    match &t.kind {
        ast::TypeKind::Pin { facts, .. } => Some(facts),
        ast::TypeKind::Group { elem, .. } => pin_facts_of(elem),
        _ => None,
    }
}

fn resolve_ty(lw: &mut Lower<'_>, ast_ty: &ast::Type, ty: Ty) -> Ty {
    match (&ast_ty.kind, ty) {
        (ast::TypeKind::Offer(path), _) => match paths::lower_path(lw, path) {
            Some(place) => place.ty,
            None => Ty::Error,
        },
        (ast::TypeKind::Group { count, elem }, Ty::Group { elem: e, count: c }) => {
            let e = resolve_ty(lw, elem, *e);
            let c = match c {
                Count::Member(_) => {
                    let mut inner = &**count;
                    while let ExprKind::Paren(x) = &inner.kind {
                        inner = x;
                    }
                    let ExprKind::Path(path) = &inner.kind else {
                        return Ty::Error;
                    };
                    let Some(place) = paths::lower_path(lw, path) else {
                        return Ty::Error;
                    };
                    match &place.ty {
                        Ty::Quantity(q) if q.is_number() => Count::Member(Box::new(place)),
                        Ty::Error => return Ty::Error,
                        _ => {
                            lw.cx.report(Diagnostic::error(
                                GROUP_COUNT,
                                lw.at(count.span),
                                "a group's count is a whole number of at least 1",
                            ));
                            return Ty::Error;
                        }
                    }
                }
                c => c,
            };
            Ty::Group {
                elem: Box::new(e),
                count: c,
            }
        }
        (_, t) => t,
    }
}
