//! Turning syntax into checked expressions, and applying constraints.
//!
//! A constraint whose right-hand side is a constant narrows its field right away. That
//! is order independent, because intersecting is. Anything that mentions another field
//! is recorded as a [`Relation`] for the solver instead of being evaluated here, so the
//! meaning of a block never depends on the order of its statements.
//!
//! A default (`?=`) waits until every statement of the board has been read. It then becomes
//! the same narrowing as `&=` for each field that no `&=` statement states, and is dropped
//! for the rest (ADR 0051).

use std::collections::HashSet;

use netsmith_lang::Span;
use netsmith_lang::ast::{self, BinOp, CmpOp, DefKind, Expr};
use netsmith_quantity::{Dimension, Quantity, is_offset_unit, parse_unit};

use crate::checker::{Checker, Res, Ty};
use crate::diag::SourceId;
use crate::model::{
    Domain, EnumId, FieldId, FieldKind, InstId, InstKind, Member, RExpr, RangeEnd, Relation,
};

/// The example every message about steps over temperature shows (issue #1257).
const STEPS_EXAMPLE: &str = "`.max_voltage &= 5.5V to 70degC, 4.2V to 85degC`";

/// The example every message about an input level in rows by the supply shows (issue #1305).
const SUPPLY_EXAMPLE: &str = "`.vih &= 0.65 * .vcc.voltage at 1.1V..1.95V, 2.0V at 3.0V..3.6V`";

/// A voltage for a message, in the unit a datasheet prints.
fn show_volts(v: f64) -> String {
    Quantity::literal(v, Some("V")).map_or_else(|_| format!("{v} V"), |l| l.quantity.to_string())
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum VTy {
    Q(Dimension),
    Text,
    /// A variant of an enum (ADR 0054).
    Enum(EnumId),
}

pub(crate) struct Typed {
    pub e: RExpr,
    pub ty: VTy,
}

/// A `?=` statement that has been checked and waits to be resolved.
pub(crate) struct PendingDefault {
    pub(crate) field: FieldId,
    pub(crate) value: Typed,
    pub(crate) source: SourceId,
    pub(crate) span: Span,
    /// Whether a module wrote it (`Relation::own`): a default is applied after the definition is
    /// left, so it is recorded where it is written. Only a module's is `own`; the default of a
    /// part or a generic has always been the design's, and stays so.
    pub(crate) own: bool,
    /// Written in the definition of an interface, so every port of that kind offers it: it
    /// gives way to a statement on a value that a join holds equal to the field (ADR 0148).
    pub(crate) from_interface: bool,
}

/// A member of an interface: the definition of the port it is on, and its name.
type InterfaceMember = ((usize, usize), String);

/// What decides whether a net default applies, by class of pins joined with `~`.
#[derive(Default)]
pub(crate) struct NetClasses {
    stated: std::collections::HashSet<usize>,
    terminal: std::collections::HashSet<usize>,
    joined: std::collections::HashSet<usize>,
}

impl Checker<'_> {
    /// What a value of this type is called in a message.
    pub(crate) fn describe(&self, ty: VTy) -> String {
        match ty {
            VTy::Q(d) => d.to_string(),
            VTy::Text => "text".to_string(),
            VTy::Enum(e) => format!("a variant of `{}`", self.model.enum_info(e).name),
        }
    }

    /// What a field holds, for a message.
    pub(crate) fn describe_kind(&self, kind: FieldKind) -> String {
        match kind {
            FieldKind::Quantity(d) => d.to_string(),
            FieldKind::Text => "text".to_string(),
            FieldKind::Enum(e) => format!("a variant of `{}`", self.model.enum_info(e).name),
        }
    }

    /// `AssemblyMode::Hand`: the type of the enum and the variant, if the enum has it.
    fn lower_variant(
        &mut self,
        ty: &ast::TypePath,
        variant: &ast::Ident,
        span: Span,
    ) -> Option<Typed> {
        let (m, i) = match self.resolve_type(ty) {
            Ty::Enum(m, i) => (m, i),
            Ty::Poison | Ty::Bad => return None,
            Ty::Def(m, i) | Ty::Param { arg: (m, i), .. } => {
                let kind = self.module_def_kind(m, i);
                self.error(
                    span,
                    format!(
                        "`{}` is a {kind}, not an enum, so `{}::{}` is not a value",
                        ty.segments.last()?.name,
                        ty.segments.last()?.name,
                        variant.name
                    ),
                );
                return None;
            }
            Ty::Builtin(_) => {
                self.error(
                    span,
                    format!(
                        "`{}` is not an enum, so `{}::{}` is not a value",
                        ty.segments.last()?.name,
                        ty.segments.last()?.name,
                        variant.name
                    ),
                );
                return None;
            }
        };
        let id = self.enum_id(m, i);
        let info = self.model.enum_info(id).clone();
        // One way to write a yes or a no: `true` and `false` alone (issue #1273).
        if self.prelude_def("Bool") == Some((m, i)) {
            self.error(
                span,
                format!(
                    "`Bool::{0}` is written `{0}`: `true` and `false` need no `Bool::`",
                    variant.name
                ),
            );
            return None;
        }
        if !info.variants.contains(&variant.name) {
            let listed: Vec<String> = info
                .variants
                .iter()
                .map(|v| format!("`{}::{v}`", info.name))
                .collect();
            let hint = closest(&variant.name, &info.variants)
                .map(|v| format!("; did you mean `{}::{v}`?", info.name))
                .unwrap_or_default();
            self.error(
                variant.span,
                format!(
                    "`{}` has no variant `{}`; its variants are {}{hint}",
                    info.name,
                    variant.name,
                    list_of(&listed)
                ),
            );
            return None;
        }
        Some(Typed {
            e: RExpr::Text(variant.name.clone()),
            ty: VTy::Enum(id),
        })
    }

    /// A text that a field of an enum may not hold, said with the variant it was meant to be.
    fn text_for_enum(&self, e: EnumId, text: &str) -> String {
        let info = self.model.enum_info(e);
        let listed: Vec<String> = info
            .variants
            .iter()
            .map(|v| format!("`{}::{v}`", info.name))
            .collect();
        let found = info
            .variants
            .iter()
            .find(|v| v.eq_ignore_ascii_case(text))
            .or_else(|| {
                closest(text, &info.variants).and_then(|c| info.variants.iter().find(|v| *v == &c))
            });
        match found {
            Some(v) => format!(
                "a variant of `{}` is not written as text: write `{}::{v}` (the variants are {})",
                info.name,
                info.name,
                list_of(&listed)
            ),
            None => format!(
                "a variant of `{}` is not written as text, and \"{text}\" is none of them: the variants are {}",
                info.name,
                list_of(&listed)
            ),
        }
    }

    /// The right side of a statement whose other side is `beside`: a bare name (`USART1_TX`)
    /// is a function when `beside` is the `function` of a pin (ADR 0118); a function is a name
    /// of the part's pin table, which no import brings in. Anything else is lowered as it
    /// always is.
    pub(crate) fn lower_beside(&mut self, beside: &Typed, e: &Expr) -> Option<Typed> {
        let function = matches!(beside.e, RExpr::Field(f) if self.model.is_pin_function(f));
        if function {
            if let Some(name) = bare_name(e) {
                return Some(Typed {
                    e: RExpr::Text(name.name.clone()),
                    ty: VTy::Text,
                });
            }
            if let Expr::Str(text, span) = e {
                let RExpr::Field(f) = beside.e else {
                    unreachable!("a function is a field")
                };
                let pin = self.model.path_of(self.model.field(f).owner);
                let written = if is_plain_name(text) {
                    format!("write `{text}`, without quotes")
                } else {
                    "write the name as its `fn` list has it, without quotes".to_string()
                };
                self.error(
                    *span,
                    format!(
                        "the function of `{pin}` is a name from the pin table of its part, not text: {written}"
                    ),
                );
                // The pin is still read as having that function, so the refusal is the one
                // message about the line.
                return Some(Typed {
                    e: RExpr::Text(text.clone()),
                    ty: VTy::Text,
                });
            }
        }
        // A bare name beside a field of an enum that is not in scope: say how the variant is
        // written, by its enum or by importing it (ADR 0118).
        if let VTy::Enum(id) = beside.ty
            && let Some(name) = bare_name(e)
            && self.imported_variant(&name.name).is_none()
            && !self.outer_member(&name.name)
            && let Some((m, i)) = self.enum_def(id)
        {
            let info = self.model.enum_info(id).clone();
            let variant = closest(&name.name, &info.variants);
            let message = match variant {
                Some(v) => format!(
                    "`{}` is not defined here; a variant of `{}` is written {}",
                    name.name,
                    info.name,
                    self.variant_spellings(m, i, &v)
                ),
                None => {
                    let listed: Vec<String> =
                        info.variants.iter().map(|v| format!("`{v}`")).collect();
                    format!(
                        "`{}` is not defined here, and `{}` has no such variant: its variants are {}",
                        name.name,
                        info.name,
                        list_of(&listed)
                    )
                }
            };
            self.error(name.span, message);
            return None;
        }
        self.lower(e)
    }

    /// Whether a bare name is a member of an enclosing block.
    fn outer_member(&self, name: &str) -> bool {
        let outer = self.scope.len().saturating_sub(1);
        self.scope[..outer]
            .iter()
            .any(|&s| self.model.member(s, name).is_some())
    }

    /// The definition of an enum the model has an id for.
    fn enum_def(&self, id: EnumId) -> Option<(usize, usize)> {
        self.enum_ids
            .iter()
            .find(|(_, e)| **e == id)
            .map(|(&def, _)| def)
    }

    fn module_def_kind(&self, module: usize, index: usize) -> &'static str {
        crate::providers::kind_word(&self.module_defs(module)[index])
    }

    /// A field as a value of its own kind.
    fn typed_field(&self, f: FieldId) -> Typed {
        let ty = match self.model.field(f).kind {
            FieldKind::Quantity(d) => VTy::Q(d),
            FieldKind::Text => VTy::Text,
            FieldKind::Enum(e) => VTy::Enum(e),
        };
        Typed {
            e: RExpr::Field(f),
            ty,
        }
    }

    pub fn lower(&mut self, e: &Expr) -> Option<Typed> {
        match e {
            // Steps stand only as the whole value of a narrowing (`narrow_statement`).
            Expr::SupplySteps { span, .. } => {
                self.error(
                    *span,
                    format!(
                        "rows by the supply are an input level, stated with `&=` on its own: {SUPPLY_EXAMPLE}"
                    ),
                );
                None
            }
            Expr::Steps { span, .. } => {
                self.error(
                    *span,
                    format!(
                        "steps over temperature are a part's maximum voltage, stated with `&=` on its own: {STEPS_EXAMPLE}"
                    ),
                );
                None
            }
            Expr::Number(n, span) => match Quantity::literal(n.value, n.unit.as_deref()) {
                Ok(lit) => Some(Typed {
                    ty: VTy::Q(lit.quantity.dim()),
                    e: RExpr::Const(lit.quantity),
                }),
                Err(err) => {
                    self.error(*span, err.to_string());
                    None
                }
            },
            Expr::Str(s, _) => Some(Typed {
                e: RExpr::Text(s.clone()),
                ty: VTy::Text,
            }),
            Expr::Variant { ty, variant, span } => self.lower_variant(ty, variant, *span),
            // A variant imported by name (`import std::parts::passive::Color::Red`, ADR 0118).
            Expr::Path(_)
                if let Some(name) = bare_name(e)
                    && let Some((m, i, variant)) = self.imported_variant(&name.name) =>
            {
                let id = self.enum_id(m, i);
                Some(Typed {
                    e: RExpr::Text(variant),
                    ty: VTy::Enum(id),
                })
            }
            Expr::Path(p) => match self.resolve_path(p) {
                Res::Field(f) => Some(self.typed_field(f)),
                Res::Inst(i) => {
                    let word = self.model.instance(i).kind.word();
                    self.error(
                        p.span,
                        format!("expected a value, but `{}` is a {word}", p.to_source()),
                    );
                    None
                }
                Res::Poison | Res::Bad => None,
            },
            Expr::Paren(inner, _) => self.lower(inner),
            Expr::Call { name, args, span } => self.lower_call(name, args, *span),
            // A sign written on a literal in an offset unit is the literal's: `-40degC` is
            // 233.15 K, not minus 313.15 K.
            Expr::Neg(inner, span) if matches!(&**inner, Expr::Number(n, _) if n.unit.as_deref().is_some_and(is_offset_unit)) =>
            {
                let Expr::Number(n, _) = &**inner else {
                    unreachable!("the guard matched a number")
                };
                match Quantity::literal(-n.value, n.unit.as_deref()) {
                    Ok(lit) => Some(Typed {
                        ty: VTy::Q(lit.quantity.dim()),
                        e: RExpr::Const(lit.quantity),
                    }),
                    Err(err) => {
                        self.error(*span, err.to_string());
                        None
                    }
                }
            }
            Expr::Neg(inner, span) => {
                let t = self.lower(inner)?;
                let VTy::Q(_) = t.ty else {
                    self.error(*span, "cannot negate text");
                    return None;
                };
                let e = match t.e {
                    RExpr::Const(q) => RExpr::Const(q.neg()),
                    other => RExpr::Neg(Box::new(other)),
                };
                Some(Typed { e, ty: t.ty })
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let l = self.lower(lhs);
                let r = self.lower(rhs);
                self.binary(*op, l?, r?, *span)
            }
            Expr::Range { lo, hi, span } => {
                let l = lo.as_ref().map(|e| self.lower(e));
                let h = hi.as_ref().map(|e| self.lower(e));
                // Each end that is written lowers; an end that does not lower is reported.
                let l = match l {
                    Some(l) => Some(l?),
                    None => None,
                };
                let h = match h {
                    Some(h) => Some(h?),
                    None => None,
                };
                if let (
                    Some(Typed {
                        e: RExpr::Const(a), ..
                    }),
                    Some(Typed {
                        e: RExpr::Const(b), ..
                    }),
                ) = (&l, &h)
                {
                    return match Quantity::range(a, b) {
                        Ok(q) => Some(Typed {
                            ty: VTy::Q(q.dim()),
                            e: RExpr::Const(q),
                        }),
                        Err(err) => {
                            self.error(*span, err.to_string());
                            None
                        }
                    };
                }
                // A range of a number with an open end (`1.6mm..`, `..5mm`) is a constant too.
                if let (
                    Some(Typed {
                        e: RExpr::Const(a), ..
                    }),
                    None,
                )
                | (
                    None,
                    Some(Typed {
                        e: RExpr::Const(a), ..
                    }),
                ) = (&l, &h)
                {
                    let made = if l.is_some() {
                        Quantity::at_least(a)
                    } else {
                        Quantity::at_most(a)
                    };
                    return match made {
                        Ok(q) => Some(Typed {
                            ty: VTy::Q(q.dim()),
                            e: RExpr::Const(q),
                        }),
                        Err(err) => {
                            self.error(*span, err.to_string());
                            None
                        }
                    };
                }
                // An end that is a value (a member, an expression over members) is
                // read when the solver knows it (ADR 0066). The ends are numbers of
                // one dimension, and an end text is not one.
                let mut dim = None;
                for end in [&l, &h].into_iter().flatten() {
                    let VTy::Q(d) = end.ty else {
                        self.error(*span, "the ends of a range are numbers, not text");
                        return None;
                    };
                    if let Some(first) = dim.filter(|first| *first != d) {
                        self.error(*span, format!("cannot form a range from {first} and {d}"));
                        return None;
                    }
                    dim = Some(d);
                }
                Some(Typed {
                    ty: VTy::Q(dim.expect("a range has an end")),
                    e: RExpr::Range(l.map(|t| Box::new(t.e)), h.map(|t| Box::new(t.e))),
                })
            }
            Expr::Tolerance { center, tol, span } => {
                let c = self.lower(center);
                let t = self.lower(tol);
                let (c, t) = (c?, t?);
                if matches!(&**tol, Expr::Number(n, _) if n.unit.as_deref().is_some_and(is_offset_unit))
                {
                    self.error(
                        *span,
                        "a tolerance is a difference of temperatures: write it in kelvin (`20degC +/- 5K`), not in degC",
                    );
                    return None;
                }
                let relative = matches!(
                    &**tol,
                    Expr::Number(n, _)
                        if n.unit.as_deref().and_then(|u| parse_unit(u).ok()).is_some_and(|u| u.relative)
                );
                match (&c.e, &t.e) {
                    (RExpr::Const(a), RExpr::Const(b)) => match Quantity::tolerance(a, b, relative)
                    {
                        Ok(q) => Some(Typed {
                            ty: VTy::Q(q.dim()),
                            e: RExpr::Const(q),
                        }),
                        Err(err) => {
                            self.error(*span, err.to_string());
                            None
                        }
                    },
                    _ => {
                        self.error(
                            *span,
                            "a tolerance needs a fixed value and a fixed tolerance",
                        );
                        None
                    }
                }
            }
        }
    }

    /// `min(.f)` and `max(.f)` (ADR 0098), the least and the greatest value of the range of the
    /// field `.f`, and `nominal(.f)`, its centre, each as one value of the field's own kind.
    /// They are the only functions.
    fn lower_call(&mut self, name: &ast::Ident, args: &[Expr], span: Span) -> Option<Typed> {
        let word = name.name.as_str();
        let end = match word {
            "min" => RangeEnd::Min,
            "max" => RangeEnd::Max,
            "nominal" => RangeEnd::Nominal,
            _ => {
                self.error(
                    name.span,
                    format!(
                        "`{word}` is not a function; the functions are `min(.field)` and `max(.field)`, the least and the greatest value of a field's range, and `nominal(.field)`, its centre"
                    ),
                );
                return None;
            }
        };
        let [arg] = args else {
            let count = match args.len() {
                0 => "no argument".to_string(),
                n => format!("{n} arguments"),
            };
            let message = match end {
                RangeEnd::Nominal => format!(
                    "`{word}` takes one field, such as `{word}(.resistance)`, but this has {count}: it reads the value one field is stated at, the centre of its range"
                ),
                _ => format!(
                    "`{word}` takes one field, such as `{word}(.bias)`, but this has {count}: it reads the {} value of one field's range, and is not the {} of several values",
                    if end == RangeEnd::Min {
                        "least"
                    } else {
                        "greatest"
                    },
                    if end == RangeEnd::Min {
                        "smaller"
                    } else {
                        "larger"
                    },
                ),
            };
            self.error(span, message);
            return None;
        };
        if !matches!(arg, Expr::Path(_)) {
            let what = if end == RangeEnd::Nominal {
                "the centre of a field's range"
            } else {
                "one end of a field's range"
            };
            self.error(
                arg.span(),
                format!(
                    "the argument of `{word}` is a field, such as `{word}(.bias)`, not `{}`: it reads {what}",
                    arg.to_source()
                ),
            );
            return None;
        }
        if !self.range_ends {
            let what = if end == RangeEnd::Nominal {
                "the centre of a range"
            } else {
                "one end of a range"
            };
            self.error(
                span,
                format!(
                    "`{}` can only be used in a `<=` or `>=` statement: it reads {what}, and nothing is worked out from it",
                    Expr::Call { name: name.clone(), args: args.to_vec(), span }.to_source()
                ),
            );
            return None;
        }
        let t = self.lower(arg)?;
        let (RExpr::Field(f), VTy::Q(dim)) = (&t.e, t.ty) else {
            let what = self.describe(t.ty);
            self.error(
                arg.span(),
                format!(
                    "`{word}` reads the {} of a number's range, but `{}` is {what}",
                    if end == RangeEnd::Nominal {
                        "centre"
                    } else {
                        "end"
                    },
                    arg.to_source()
                ),
            );
            return None;
        };
        Some(Typed {
            e: RExpr::End(end, *f),
            ty: VTy::Q(dim),
        })
    }

    fn binary(&mut self, op: BinOp, l: Typed, r: Typed, span: Span) -> Option<Typed> {
        let (VTy::Q(ld), VTy::Q(rd)) = (l.ty, r.ty) else {
            self.error(span, "arithmetic needs numbers, not text");
            return None;
        };
        let dim = match op {
            BinOp::Add | BinOp::Sub => {
                if ld != rd {
                    let verb = if op == BinOp::Add { "add" } else { "subtract" };
                    self.error(span, format!("cannot {verb} {ld} and {rd}"));
                    return None;
                }
                ld
            }
            BinOp::Mul => ld * rd,
            BinOp::Div => ld / rd,
        };
        let e = match (l.e, r.e) {
            (RExpr::Const(a), RExpr::Const(b)) => {
                let result = match op {
                    BinOp::Add => a.add(&b),
                    BinOp::Sub => a.sub(&b),
                    BinOp::Mul => a.mul(&b),
                    BinOp::Div => a.div(&b),
                };
                match result {
                    Ok(q) => RExpr::Const(q),
                    Err(err) => {
                        self.error(span, err.to_string());
                        return None;
                    }
                }
            }
            (a, b) => {
                if let (BinOp::Div, RExpr::Const(d)) = (op, &b)
                    && d.lo() <= 0.0
                    && d.hi() >= 0.0
                {
                    self.error(span, "the divisor's range includes zero");
                    return None;
                }
                RExpr::Bin(op, Box::new(a), Box::new(b))
            }
        };
        Some(Typed { e, ty: VTy::Q(dim) })
    }

    pub fn constraint(&mut self, c: &ast::Constraint) {
        let field = match c.op {
            CmpOp::Narrow | CmpOp::Default => self.narrow_statement(c),
            _ => self.relation_statement(c),
        };
        // `at 2mA` changes nothing of what the statement means; it is checked and recorded
        // beside it (ADR 0076, amendment 1).
        if let Some(at) = &c.at {
            self.level_test(c, at, field);
        }
    }

    /// The test current of a level: `.voh &= .vdd.voltage - 0.4V at 2mA`. `field` is the field
    /// the statement states, when the statement could be read.
    fn level_test(&mut self, c: &ast::Constraint, at: &Expr, field: Option<FieldId>) {
        let Some(level) = field else {
            if !matches!(c.lhs, Expr::Path(_)) {
                self.error(
                    c.lhs.span(),
                    "`at` needs a level on the left of the statement, such as `.voh &= .vdd.voltage - 0.4V at 2mA`",
                );
            }
            return;
        };
        // `at` after an input level is its supply, read with the statement (issue #1305).
        if self.is_input_level(level) && matches!(c.op, CmpOp::Narrow | CmpOp::Default) {
            return;
        }
        let f = self.model.field(level);
        let name = f.name.clone();
        // The level as the definition that states it names it, so that the message reads the
        // same when the part is checked alone and when a board has made one.
        let path = self.model.field_in_scope(level);
        if !self.model.is_level(level) || !matches!(name.as_str(), "voh" | "vol") {
            let why = if self.model.is_level(level) {
                format!(
                    "`{path}` is a level that a datasheet states without a load: only an output level, `voh` or `vol`, is measured at a current (an input level holds at a supply, stated with `&=`: {SUPPLY_EXAMPLE})"
                )
            } else {
                format!(
                    "`{path}` is not an output level (`voh` or `vol` of a `Logic` or of `Levels`)"
                )
            };
            self.error(
                at.span(),
                format!("`at <current>` states the load of an output level; {why}"),
            );
            return;
        }
        let Some(t) = self.lower(at) else { return };
        let current = match (t.ty, t.e) {
            (VTy::Q(d), RExpr::Const(q)) if d == Dimension::CURRENT => q,
            (VTy::Q(d), _) if d != Dimension::CURRENT => {
                let word = crate::dc::quantity_word(d);
                self.error(
                    at.span(),
                    format!(
                        "`at` takes the current the level is measured at, such as `2mA`, not a {word}"
                    ),
                );
                return;
            }
            (VTy::Q(_), _) => {
                self.error(
                    at.span(),
                    "the test current is the number the datasheet prints (`at 2mA`), not a value that depends on another field",
                );
                return;
            }
            (ty, _) => {
                let word = self.describe(ty);
                self.error(
                    at.span(),
                    format!(
                        "`at` takes the current the level is measured at, such as `2mA`, not {word}"
                    ),
                );
                return;
            }
        };
        if current.lo() != current.hi() {
            self.error(
                at.span(),
                format!("the test current is one number, not the range {current}"),
            );
            return;
        }
        if current.lo() <= 0.0 {
            self.error(
                at.span(),
                format!("the test current must be above zero, not {current}"),
            );
            return;
        }
        if let Some(earlier) = self.model.level_tests.iter().find(|t| t.level == level) {
            let (source, span, amps) = (earlier.source, earlier.span, earlier.current);
            let place = self.place_of(source, span);
            self.error(
                at.span(),
                format!(
                    "`{path}` is already stated at {amps} (at {place}): a level is one value at one load, so keep one `at`"
                ),
            );
            return;
        }
        let source = self.cur_source();
        self.model.level_tests.push(crate::model::LevelTest {
            level,
            op: c.op,
            current,
            source,
            span: c.span,
        });
    }

    /// `&=` narrows now (or queues a relation), `?=` is kept until every statement is read.
    fn narrow_statement(&mut self, c: &ast::Constraint) -> Option<FieldId> {
        let symbol = c.op.symbol();
        let Expr::Path(p) = &c.lhs else {
            let example = if c.op == CmpOp::Default {
                ".voltage ?= 5V"
            } else {
                ".voltage &= 5V"
            };
            self.error(
                c.lhs.span(),
                format!("`{symbol}` needs a field on its left, such as `{example}`"),
            );
            return None;
        };
        // Only a narrowing reaches inside a module (ADR 0116); a default does not.
        self.narrowing = c.op == CmpOp::Narrow;
        let target = self.resolve_path(p);
        self.narrowing = false;
        // `.u.needs &= GNSS`: a feature the design needs of the part's order code (issue 1311).
        if let Res::Field(f) = target
            && self.is_needs(f)
        {
            self.need_statement(f, c);
            return Some(f);
        }
        if let Expr::Steps { steps, span } = &c.rhs {
            return self.steps_statement(target, p, c, steps, *span);
        }
        if let Expr::SupplySteps {
            rows, interpolated, ..
        } = &c.rhs
        {
            let rows: Vec<(&Expr, &Expr)> = rows.iter().map(|r| (&r.value, &r.at)).collect();
            return self.supply_steps_statement(&target, p, c, &rows, *interpolated);
        }
        // `.vih &= 2.0V at 3.0V..3.6V`: one row by the supply (issue #1305).
        if let (Some(at), Res::Field(f)) = (&c.at, &target)
            && self.is_input_level(*f)
        {
            return self.supply_steps_statement(&target, p, c, &[(&c.rhs, at)], false);
        }
        let rhs = match target {
            Res::Field(f) => {
                let beside = self.typed_field(f);
                self.lower_beside(&beside, &c.rhs)
            }
            _ => self.lower(&c.rhs),
        };
        let stated = match target {
            Res::Field(f) => Some(f),
            _ => None,
        };
        match (target, rhs) {
            (Res::Field(f), _) if self.is_pin_limit(f) && !self.stating_row_limits => {
                self.refuse_limit_statement(p, c);
            }
            (Res::Field(f), _) if self.is_branch_off_part(f) => {
                self.refuse_branch_off_part(f, p, c);
            }
            (Res::Field(f), _) if self.is_pad_setting_off_part(f) => {
                self.refuse_pad_setting_off_part(f, p, c.span);
            }
            (Res::Field(f), rhs) => {
                self.refuse_own_statement(f, symbol, c.span);
                if let Some(t) = &rhs {
                    self.refuse_fixed_count(f, p, &t.e, c.span);
                }
                if c.op == CmpOp::Narrow {
                    self.stated.insert(f);
                }
                let Some(t) = rhs else { return stated };
                let mut fields = vec![f];
                t.e.fields(&mut fields);
                if !self.physical_gate(&fields, c.span)
                    || !self.module_frame_narrowing(&fields, c.span)
                {
                    return stated;
                }
                if c.op == CmpOp::Narrow {
                    self.apply(f, t, CmpOp::Narrow, c.span);
                } else if self.check_value(f, &t, c.span, true) {
                    let source = self.cur_source();
                    self.defaults.push(PendingDefault {
                        field: f,
                        value: t,
                        source,
                        span: c.span,
                        own: self.in_kind(DefKind::Module),
                        from_interface: self.in_kind(DefKind::Interface),
                    });
                }
            }
            (Res::Inst(i), _) => {
                let word = self.model.instance(i).kind.word();
                self.error(
                    p.span,
                    format!(
                        "`{symbol}` sets a value, but `{}` is a {word}",
                        p.to_source()
                    ),
                );
            }
            _ => {}
        }
        stated
    }

    /// `.max_voltage &= 5.5V to 70degC, 4.2V to 85degC` (issue #1257): a part's maximum
    /// voltage in steps over temperature. Each value is one voltage and each `to` one
    /// temperature, the temperatures rising. The member is narrowed to the greatest step, as the
    /// datasheet's maximum, and the steps are recorded for the design stage, which judges them
    /// against the board's environment and the voltage across the part.
    fn steps_statement(
        &mut self,
        target: Res,
        p: &ast::Path,
        c: &ast::Constraint,
        steps: &[ast::Step],
        span: Span,
    ) -> Option<FieldId> {
        let Res::Field(f) = target else {
            if matches!(target, Res::Inst(_)) {
                self.error(
                    p.span,
                    format!(
                        "`{}` is not a field: steps over temperature state a part's maximum voltage, {STEPS_EXAMPLE}",
                        p.to_source()
                    ),
                );
            }
            return None;
        };
        let field = self.model.field(f);
        let owner = field.owner;
        let is_rating = field.name == "max_voltage"
            && field.kind == FieldKind::Quantity(Dimension::VOLTAGE)
            && self.model.instance(owner).kind == InstKind::Part;
        if !is_rating {
            self.error(
                p.span,
                format!(
                    "`{}` cannot be stated in steps over temperature: only a part's maximum voltage, its `.max_voltage`, is, as {STEPS_EXAMPLE}",
                    p.to_source()
                ),
            );
            return None;
        }
        if c.op != CmpOp::Narrow {
            self.error(
                span,
                format!(
                    "steps over temperature are stated with `&=`, not `{}`: {STEPS_EXAMPLE}",
                    c.op.symbol()
                ),
            );
            return None;
        }
        let mut read: Vec<(f64, f64)> = Vec::new();
        for step in steps {
            let volts =
                self.step_number(&step.value, Dimension::VOLTAGE, "a voltage such as `4.2V`");
            let kelvin = self.step_number(
                &step.to,
                Dimension::TEMPERATURE,
                "a temperature such as `85degC`",
            );
            let (Some(volts), Some(kelvin)) = (volts, kelvin) else {
                return None;
            };
            if let Some(&(_, before)) = read.last()
                && kelvin <= before
            {
                self.error(
                    step.to.span(),
                    format!(
                        "the temperatures of the steps rise from the first to the last, but `{}` is not above `{}` before it: write the steps from the coldest, {STEPS_EXAMPLE}",
                        step.to.to_source(),
                        crate::environment::show(before)
                    ),
                );
                return None;
            }
            read.push((volts, kelvin));
        }
        let path = self.model.field_in_scope(f);
        if let Some(earlier) = self.model.voltage_steps.iter().find(|s| s.field == f) {
            let place = self.place_of(earlier.source, earlier.span);
            self.error(
                c.span,
                format!(
                    "`{path}` is already stated in steps over temperature (at {place}): a part has one table of its rating, so keep one statement"
                ),
            );
            return None;
        }
        self.refuse_own_statement(f, "&=", c.span);
        self.stated.insert(f);
        let steps = crate::environment::RatingSteps { steps: read };
        let greatest = Quantity::literal(steps.greatest(), Some("V"))
            .expect("volts are a quantity")
            .quantity;
        self.apply(
            f,
            Typed {
                e: RExpr::Const(greatest),
                ty: VTy::Q(Dimension::VOLTAGE),
            },
            CmpOp::Narrow,
            c.span,
        );
        let source = self.cur_source();
        self.model.voltage_steps.push(crate::model::VoltageSteps {
            field: f,
            steps,
            source,
            span: c.span,
        });
        Some(f)
    }

    /// Whether a field is an input level, the `vih` or `vil` of a `Logic` or a `Levels`: the
    /// levels a datasheet gives in rows by the supply (issue #1305).
    fn is_input_level(&self, f: FieldId) -> bool {
        self.model.is_level(f) && matches!(self.model.field(f).name.as_str(), "vih" | "vil")
    }

    /// `.vih &= 0.65 * .vcc.voltage at 1.1V..1.95V, 2.0V at 3.0V..3.6V [interpolated]` (issues
    /// #1305 and #1307): an input level in rows by the supply, as a datasheet's table gives it.
    /// Each row is a voltage, which may name the supply's voltage, and after `at` the supply it
    /// holds at, a range or one voltage; the rows rise and do not overlap. The level is not
    /// narrowed here: the solver reads the rows at the level's reference rail once the rails are
    /// solved (`levels::supply` in `netsmith-solve`).
    fn supply_steps_statement(
        &mut self,
        target: &Res,
        p: &ast::Path,
        c: &ast::Constraint,
        rows: &[(&Expr, &Expr)],
        interpolated: bool,
    ) -> Option<FieldId> {
        let Res::Field(f) = *target else {
            if matches!(target, Res::Inst(_)) {
                self.error(
                    p.span,
                    format!(
                        "`{}` is not a field: rows by the supply state an input level, {SUPPLY_EXAMPLE}",
                        p.to_source()
                    ),
                );
            }
            return None;
        };
        let path = self.model.field_in_scope(f);
        if !self.is_input_level(f) {
            let why = if self.model.is_level(f) {
                "an output level is stated at its load (`at 2mA`), and its rows by the supply are not read"
            } else {
                "only an input level, the `vih` or `vil` of a `Logic` or of `Levels`, is"
            };
            self.error(
                p.span,
                format!(
                    "`{path}` cannot be stated in rows by the supply: {why}, as {SUPPLY_EXAMPLE}"
                ),
            );
            return None;
        }
        if c.op != CmpOp::Narrow {
            self.error(
                c.span,
                format!(
                    "rows by the supply are stated with `&=`, not `{}`: {SUPPLY_EXAMPLE}",
                    c.op.symbol()
                ),
            );
            return None;
        }
        let mut read: Vec<crate::model::SupplyRow> = Vec::new();
        for &(value, at) in rows {
            let t = self.lower(value)?;
            let value_e = match t.ty {
                VTy::Q(d) if d == Dimension::VOLTAGE => t.e,
                ty => {
                    let word = self.describe(ty);
                    self.error(
                        value.span(),
                        format!(
                            "`{}` is {word}, but a row of `{path}` is a voltage, such as `2.0V` or `0.65 * .vcc.voltage`",
                            value.to_source()
                        ),
                    );
                    return None;
                }
            };
            let (lo, hi) = self.supply_of_row(at)?;
            if let Some(before) = read.last()
                && lo < before.hi
            {
                self.error(
                    at.span(),
                    format!(
                        "the supplies of the rows rise from the first to the last and do not overlap, but `{}` starts below {} where the row before it ends: write the rows from the lowest supply, {SUPPLY_EXAMPLE}",
                        at.to_source(),
                        show_volts(before.hi)
                    ),
                );
                return None;
            }
            read.push(crate::model::SupplyRow {
                value: value_e,
                lo,
                hi,
            });
        }
        if interpolated && read.len() < 2 {
            self.error(
                c.span,
                format!(
                    "`interpolated` says that `{path}` is linear in the supply between two rows, and there is one row: state the rows the datasheet gives, as `1.0V at 1.65V, 1.4V at 2.3V interpolated`"
                ),
            );
            return None;
        }
        let mut fields = vec![f];
        for r in &read {
            r.value.fields(&mut fields);
        }
        if !self.physical_gate(&fields, c.span) || !self.module_frame_narrowing(&fields, c.span) {
            return None;
        }
        if let Some(earlier) = self.model.supply_steps.iter().find(|s| s.field == f) {
            let place = self.place_of(earlier.source, earlier.span);
            self.error(
                c.span,
                format!(
                    "`{path}` is already stated in rows by the supply (at {place}): a level has one table, so keep one statement"
                ),
            );
            return None;
        }
        self.refuse_own_statement(f, "&=", c.span);
        self.stated.insert(f);
        let source = self.cur_source();
        self.model.supply_steps.push(crate::model::SupplySteps {
            field: f,
            rows: read,
            interpolated,
            source,
            span: c.span,
        });
        Some(f)
    }

    /// The supply after a row's `at`: a voltage above zero, or a range of them, in volts.
    fn supply_of_row(&mut self, at: &Expr) -> Option<(f64, f64)> {
        let t = self.lower(at)?;
        match (t.ty, t.e) {
            (VTy::Q(d), RExpr::Const(q)) if d == Dimension::VOLTAGE => {
                if q.lo() <= 0.0 || !q.hi().is_finite() {
                    self.error(
                        at.span(),
                        format!(
                            "the supply of a row is a voltage above zero with both ends, such as `3.0V..3.6V`, not {q}"
                        ),
                    );
                    return None;
                }
                Some((q.lo(), q.hi()))
            }
            (VTy::Q(d), RExpr::Const(_)) if d == Dimension::CURRENT => {
                self.error(
                    at.span(),
                    "an input level is not measured at a load: `at` after `vih` or `vil` takes the supply the level holds at, such as `at 3.0V..3.6V`",
                );
                None
            }
            (VTy::Q(d), RExpr::Const(_)) => {
                let word = crate::dc::quantity_word(d);
                self.error(
                    at.span(),
                    format!(
                        "`at` after an input level takes the supply the row holds at, such as `3.0V..3.6V`, not a {word}"
                    ),
                );
                None
            }
            _ => {
                self.error(
                    at.span(),
                    format!(
                        "the supply of a row is the number the datasheet prints, such as `3.0V..3.6V`, not `{}`",
                        at.to_source()
                    ),
                );
                None
            }
        }
    }

    /// One side of a step: a single number of `dim`, in its base unit.
    fn step_number(&mut self, e: &Expr, dim: Dimension, what: &str) -> Option<f64> {
        let t = self.lower(e)?;
        match (t.ty, t.e) {
            (VTy::Q(d), RExpr::Const(q)) if d == dim && q.lo() == q.hi() => Some(q.lo()),
            (VTy::Q(d), RExpr::Const(q)) if d == dim => {
                self.error(
                    e.span(),
                    format!("a step is one number, as the datasheet prints it, not the range {q}"),
                );
                None
            }
            (VTy::Q(d), RExpr::Const(_)) => {
                let word = crate::dc::quantity_word(d);
                let coulomb = if d == Dimension::CHARGE && dim == Dimension::TEMPERATURE {
                    " (`C` alone is the coulomb: a temperature is written in `degC` or `K`)"
                } else {
                    ""
                };
                self.error(
                    e.span(),
                    format!(
                        "`{}` is a {word}{coulomb}, but here a step takes {what}",
                        e.to_source()
                    ),
                );
                None
            }
            _ => {
                self.error(
                    e.span(),
                    format!(
                        "a step is the number the datasheet prints, {what}, not `{}`",
                        e.to_source()
                    ),
                );
                None
            }
        }
    }

    /// Whether the field is the `.abs_min` or the `.abs_max` that every pin has.
    fn is_pin_limit(&self, field: FieldId) -> bool {
        let f = self.model.field(field);
        matches!(f.name.as_str(), "abs_min" | "abs_max")
            && self.model.instance(f.owner).kind == InstKind::Pin
    }

    /// Whether the field is the `.current` or the `.rms_current` of a pin that no part has: a pin of a module, a
    /// board or an interface of one (issue #1113).
    fn is_branch_off_part(&self, field: FieldId) -> bool {
        let f = self.model.field(field);
        matches!(f.name.as_str(), "current" | "rms_current")
            && self.model.instance(f.owner).kind == InstKind::Pin
            && self
                .model
                .owner_of(f.owner)
                .is_none_or(|o| self.model.instance(o).kind != InstKind::Part)
    }

    /// The current of a branch is stated on the pin of the part at its end (issue #1113): a
    /// port's pin stands for whatever pins the module or board joins to it, so its branch is
    /// no one piece of copper.
    fn refuse_branch_off_part(&mut self, field: FieldId, path: &ast::Path, c: &ast::Constraint) {
        let pin = self.model.field(field).owner;
        let word = self
            .model
            .owner_of(pin)
            .map_or("board", |o| self.model.instance(o).kind.word());
        let mut owner = path.clone();
        owner.segments.pop();
        self.error(
            c.span,
            format!(
                "`{}` is a pin of a {word}, not of a part: the current of a branch is stated on the pin of the part the branch ends at, such as `.ldo.bias.{}`, since a {word}'s pin stands for every pin joined to it",
                owner.to_source(),
                if self.model.field(field).name == "rms_current" {
                    "rms_current &= 1mA"
                } else {
                    "current &= 1mA"
                }
            ),
        );
    }

    /// A pin's absolute limit is written in its pin row and nowhere else (ADR 0126): the
    /// statement `.x.abs_max &= 65V` is refused, with the row that says it.
    fn refuse_limit_statement(&mut self, path: &ast::Path, c: &ast::Constraint) {
        let word = path
            .segments
            .last()
            .map_or("abs_max", |s| s.name.as_str())
            .to_string();
        let pin = {
            let mut owner = path.clone();
            owner.segments.pop();
            owner.to_source()
        };
        let value = c.rhs.to_source();
        let what = if word == "abs_min" {
            "minimum"
        } else {
            "maximum"
        };
        self.error(
            c.span,
            format!(
                "a pin's absolute {what} is written in its pin row, not with `{}`: end the row of `{pin}` in the `pins` table of its part with `{word} {value}`, such as `{pin} input \"NAME\" \"3\" {word} {value}` (ADR 0126)",
                c.op.symbol()
            ),
        );
    }

    /// A whole number written as the `.count` of a board's own `CapacitorBank` is `N x Capacitor`
    /// written another way (ADR 0119, ADR 0123): the board has a group for a number it knows. A
    /// count the solver chooses (a range), one that reads another field, and one a module passes
    /// through its interface (`.reg.output_count`, or a bank inside a module) stay. Proposed, for
    /// the owner: ADR 0123.
    fn refuse_fixed_count(&mut self, field: FieldId, path: &ast::Path, e: &RExpr, span: Span) {
        let RExpr::Const(q) = e else { return };
        if !self.in_board() || self.is_library(self.cur_source()) || q.lo() != q.hi() {
            return;
        }
        let n = q.lo();
        if n.fract() != 0.0 || n < 1.0 {
            return;
        }
        let owner = self.model.field(field).owner;
        let own = self.model.bank_count(owner) == Some(field)
            && self
                .model
                .instance(owner)
                .parent
                .is_some_and(|p| self.model.instance(p).kind == InstKind::Board);
        if !own {
            return;
        }
        let name = self.model.instance(owner).name.clone();
        let source = path.to_source();
        let message = if n == 1.0 {
            format!(
                "`{source}` fixes a bank at one capacitor, which is a plain `Capacitor`: write `.{name}: Capacitor`. `.count` is for a number the solver chooses (`.count &= 1..8`) or a module passes through its interface"
            )
        } else {
            let n = n as u32;
            format!(
                "`{source}` fixes the count of a bank the board itself declares: write `{n} x Capacitor` instead, `.{name}: {n} x Capacitor {{ ... }}`, whose members are `.{name}[0]` to `.{name}[{}]`. `.count` is for a number the solver chooses (`.count &= 1..8`) or a module passes through its interface",
                n - 1
            )
        };
        self.error(span, message);
    }

    /// Give each field its default unless a `&=` states it (ADR 0051). The rule looks at
    /// statements only: a value that reaches the field through `==` or `~` is not stated.
    /// A default of an interface's own definition also gives way across a join (ADR 0148).
    /// Two defaults for one field are an error, whatever else is stated.
    pub(crate) fn resolve_defaults(&mut self) {
        let mut pending = std::mem::take(&mut self.defaults);
        pending.sort_by_key(|d| (d.field.0, d.source.0, d.span.start));
        let mut apply = Vec::new();
        let mut at = 0;
        while at < pending.len() {
            let field = pending[at].field;
            let end = pending[at..]
                .iter()
                .position(|d| d.field != field)
                .map_or(pending.len(), |n| at + n);
            if end - at > 1 {
                let places: Vec<String> = pending[at..end]
                    .iter()
                    .map(|d| self.place_of(d.source, d.span))
                    .collect();
                let path = self.model.path_of_field(field);
                let (source, span) = (pending[at + 1].source, pending[at + 1].span);
                self.report(
                    source,
                    span,
                    format!(
                        "`{path}` has {} defaults, at {}: a field has one default; keep one `?=`",
                        end - at,
                        places.join(" and ")
                    ),
                );
            }
            at = end;
        }
        // Decide with every statement in view before narrowing anything: a default that
        // narrows a face for the parts of a module must not change which others are dropped.
        let mut count = std::collections::HashMap::new();
        for d in &pending {
            *count.entry(d.field).or_insert(0) += 1;
        }
        let classes = self.net_classes();
        let stated = self.stated_on_interfaces();
        for d in pending {
            if count[&d.field] == 1
                && !self.stated.contains(&d.field)
                && self.net_default_holds(&d, &classes)
            {
                // Which values the joins hold equal is not known until the nets are built.
                // Only a default that a statement of the same member of another port could
                // meet waits for that.
                if d.from_interface
                    && self
                        .interface_member(d.field)
                        .is_some_and(|m| stated.contains(&m))
                {
                    self.joined_defaults.push(d);
                } else {
                    apply.push(d);
                }
            }
        }
        for d in apply {
            self.apply_default(d);
        }
    }

    /// Give each default of an interface that waited for the joins its value, unless a `&=`
    /// states a value that `~`, a shared bus or a mate holds equal to the field (ADR 0148).
    pub(crate) fn apply_joined_defaults(&mut self) {
        let waiting = std::mem::take(&mut self.joined_defaults);
        if waiting.is_empty() {
            return;
        }
        let mut parent: Vec<usize> = (0..self.model.fields.len()).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for &(a, b) in &self.model.equalities {
            let (ra, rb) = (find(&mut parent, a.0), find(&mut parent, b.0));
            if ra != rb {
                parent[ra] = rb;
            }
        }
        let stated: HashSet<usize> = self.stated.iter().map(|f| find(&mut parent, f.0)).collect();
        for d in waiting {
            if !stated.contains(&find(&mut parent, d.field.0)) {
                self.apply_default(d);
            }
        }
    }

    fn apply_default(&mut self, d: PendingDefault) {
        self.source_override = Some(d.source);
        let from = if self.board_defaulted.contains(&d.field) {
            crate::model::DefaultFrom::Board
        } else {
            crate::model::DefaultFrom::Field
        };
        self.model.fields[d.field.0].default_from = Some(from);
        self.apply_checked(d.field, d.value, CmpOp::Narrow, d.span, d.own);
        self.source_override = None;
    }

    /// Which member of which interface a field is, when a join can equate it with the same
    /// member of another port: `None` for a current, a level, a figure of a pin or a role,
    /// which `~` does not equate, and for a net name, which has its own rule (ADR 0121).
    fn interface_member(&self, field: FieldId) -> Option<InterfaceMember> {
        let f = self.model.field(field);
        let owner = self.model.instance(f.owner);
        if owner.kind != InstKind::Interface
            || f.name == "net"
            || self.model.is_flow(field)
            || self.model.is_level(field)
            || self.model.is_pin_figure(field)
            || self.model.is_role(field)
        {
            return None;
        }
        Some((owner.def?, f.name.clone()))
    }

    /// The members of interfaces that some `&=` states, on any port of the kind.
    fn stated_on_interfaces(&self) -> HashSet<InterfaceMember> {
        self.stated
            .iter()
            .filter_map(|&f| self.interface_member(f))
            .collect()
    }

    /// The classes of pins (joined with `~`) that decide a net default: those with a net named
    /// by a `&=`, those with a pin of a part on them, and those with more than one pin.
    fn net_classes(&mut self) -> NetClasses {
        let pins: Vec<InstId> = self
            .model
            .instances()
            .filter(|(_, i)| i.kind == InstKind::Pin)
            .map(|(id, _)| id)
            .collect();
        let mut classes = NetClasses::default();
        let mut size = std::collections::HashMap::new();
        for pin in pins {
            let class = self.find(pin.0);
            if let Some(Member::Field(f)) = self.model.member(pin, "net")
                && self.stated.contains(&f)
            {
                classes.stated.insert(class);
            }
            if self.model.is_terminal(pin) {
                classes.terminal.insert(class);
            }
            *size.entry(class).or_insert(0usize) += 1;
        }
        classes.joined = size
            .into_iter()
            .filter(|&(_, n)| n > 1)
            .map(|(c, _)| c)
            .collect();
        classes
    }

    /// Whether a default applies. A net name is board-wide, and a default for one (a rail's
    /// ground, ADR 0121) is an offer with three more limits than any other default: it needs a
    /// board to name the net on; it needs a pin of a part on the net and a second pin joined to
    /// it, since a name for a pin nothing is joined to would only make a port that holds it look
    /// connected, or ask a pad of a part that has none (a bus port's reference rail is on no net
    /// until a part joins it); and it gives way to a name
    /// that reaches the pin by a join, since a pin joined to one named `AGND` is on `AGND`,
    /// and a default of `GND` on the other would contradict the join.
    fn net_default_holds(&mut self, d: &PendingDefault, classes: &NetClasses) -> bool {
        let field = self.model.field(d.field);
        if field.name != "net" {
            return true;
        }
        let owner = field.owner;
        if self.model.board_of(owner).is_none() {
            return false;
        }
        if self.model.instance(owner).kind != InstKind::Pin {
            return true;
        }
        let class = self.find(owner.0);
        classes.terminal.contains(&class)
            && classes.joined.contains(&class)
            && !classes.stated.contains(&class)
    }

    /// `file:line` of a span.
    pub(crate) fn place_of(&self, source: SourceId, span: Span) -> String {
        let source = self.sources.get(source);
        let (line, _) = netsmith_lang::ParseError::new(span, "").line_col(&source.text);
        format!("{}:{line}", source.name)
    }

    /// The statement at `span` as the source has it, for a drawing to show, if it is one the
    /// design states: not a statement of a physical file (where parts go on the board, not
    /// what the circuit is), not one inside a part (the part's own model, which its
    /// definition states), and not one of the standard library.
    fn written(&self, span: Span) -> Option<crate::model::Written> {
        let source = self.cur_source();
        if self.phys.is_some()
            || self.is_library(source)
            || !matches!(
                self.model.instance(self.current()).kind,
                InstKind::Board | InstKind::Module
            )
        {
            return None;
        }
        let text = self.sources.get(source).text.as_str();
        let end = netsmith_lang::floor_boundary(text, span.end);
        let start = netsmith_lang::floor_boundary(text, span.start).min(end);
        let (file, line) = self.line_in(source, span);
        Some(crate::model::Written {
            scope: self.current(),
            text: text[start..end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            file,
            line,
            chain: Vec::new(),
        })
    }

    fn relation_statement(&mut self, c: &ast::Constraint) -> Option<FieldId> {
        self.range_ends = matches!(c.op, CmpOp::Le | CmpOp::Ge);
        // A bare name on one side is read beside the other side (ADR 0118).
        let (l, r) = if bare_name(&c.lhs).is_some() && bare_name(&c.rhs).is_none() {
            let r = self.lower(&c.rhs);
            let l = match &r {
                Some(r) => self.lower_beside(r, &c.lhs),
                None => None,
            };
            (l, r)
        } else {
            let l = self.lower(&c.lhs);
            let r = match &l {
                Some(l) => self.lower_beside(l, &c.rhs),
                None => self.lower(&c.rhs),
            };
            (l, r)
        };
        self.range_ends = false;
        let (Some(l), Some(r)) = (l, r) else {
            return None;
        };
        let stated = match &l.e {
            RExpr::Field(f) => Some(*f),
            _ => None,
        };
        let mut fields = Vec::new();
        l.e.fields(&mut fields);
        r.e.fields(&mut fields);
        if !self.physical_gate(&fields, c.span) || !self.module_frame_relation(&l.e, &r.e, c.span) {
            return stated;
        }

        let comparable = match (l.ty, r.ty) {
            (VTy::Q(a), VTy::Q(b)) => a == b,
            (VTy::Text, VTy::Text) => c.op == CmpOp::EqEq,
            (VTy::Enum(a), VTy::Enum(b)) => a == b && c.op == CmpOp::EqEq,
            _ => false,
        };
        if !comparable {
            let mut message = format!(
                "the two sides do not match: left is {}, right is {}",
                self.describe(l.ty),
                self.describe(r.ty)
            );
            if l.ty == r.ty && !matches!(l.ty, VTy::Q(_)) {
                message = format!(
                    "`{}` compares numbers; {} are compared with `==` only",
                    c.op.symbol(),
                    if matches!(l.ty, VTy::Enum(_)) {
                        "variants"
                    } else {
                        "text values"
                    }
                );
            }
            // A variant against a quoted word: the migration from text to the enum.
            for (side, text) in [(&l, &r), (&r, &l)] {
                if let (VTy::Enum(e), VTy::Text, RExpr::Text(word)) = (side.ty, text.ty, &text.e) {
                    message = format!("{message}; {}", self.text_for_enum(e, word));
                }
            }
            self.error(c.span, message);
            return stated;
        }
        if let Some(f) = crate::optional::states(c.op, &l.e, &r.e) {
            self.refuse_own_statement(f, c.op.symbol(), c.span);
        }
        self.note_layer_offset(&l.e, &r.e, c.op, c.span);
        let source = self.cur_source();
        let written = self.written(c.span);
        let own = self.in_used_definition();
        std::sync::Arc::make_mut(&mut self.model.relations).push(Relation {
            lhs: l.e,
            op: c.op,
            rhs: r.e,
            source,
            span: c.span,
            written,
            own,
        });
        stated
    }

    /// Narrow `field` by a constant now, or queue the constraint for the solver.
    fn apply(&mut self, field: FieldId, value: Typed, op: CmpOp, span: Span) {
        if self.check_value(field, &value, span, false) {
            let own = self.in_used_definition();
            self.apply_checked(field, value, op, span, own);
        }
    }

    /// Whether `value` may be stated for `field`, reporting it when not: only a board names
    /// nets, and the value must be the kind the field holds. `default` is a `?=`.
    fn check_value(&mut self, field: FieldId, value: &Typed, span: Span, default: bool) -> bool {
        // Net names are board-wide, so a module or part that named one would give every
        // instance of itself the same net. Only the board names nets: that holds for a
        // pin's `net` and for the `net` of a plane in a manufacturing process alike. The one
        // exception is a default in an interface (`Rail`'s ground): the name is an offer that
        // takes effect only where the interface is on a board, and a rail is the one thing
        // whose instances are meant to share a name (ADR 0116).
        let net_default = default && self.in_kind(DefKind::Interface);
        if self.model.field(field).name == "net" && !self.in_board() && !net_default {
            let path = self.model.path_of_field(field);
            let message = if self.in_system() {
                format!(
                    "`{path}` names a net, and a system does not: each board names its own nets, and a system only says which ports meet"
                )
            } else if default {
                format!(
                    "`{path}` names a net by default, and only a board names nets: an interface such as a rail may offer a net name, since every instance of it is meant to share one; set it where the board uses this"
                )
            } else {
                format!(
                    "`{path}` names a net, and only a board names nets: set it where the board uses this, so that every instance does not share one name"
                )
            };
            self.error(span, message);
            return false;
        }
        let kind = self.model.field(field).kind;
        let matches = match (kind, value.ty) {
            (FieldKind::Quantity(a), VTy::Q(b)) => a == b,
            (FieldKind::Text, VTy::Text) => true,
            (FieldKind::Enum(a), VTy::Enum(b)) => a == b,
            _ => false,
        };
        if !matches {
            let holds = self.describe_kind(kind);
            let path = self.model.path_of_field(field);
            let mut message = format!(
                "`{path}` holds {holds}, but this value is {}",
                self.describe(value.ty)
            );
            if let (FieldKind::Enum(e), VTy::Text, RExpr::Text(word)) = (kind, value.ty, &value.e) {
                message = format!(
                    "`{path}` holds {holds}, but this value is text; {}",
                    self.text_for_enum(e, word)
                );
            }
            self.error(span, message);
            return false;
        }
        true
    }

    fn apply_checked(&mut self, field: FieldId, value: Typed, op: CmpOp, span: Span, own: bool) {
        match value.e {
            RExpr::Const(q) => self.narrow(field, Domain::Quantity(q), span),
            RExpr::Text(s) => self.narrow(field, Domain::Text(s), span),
            other => {
                let source = self.cur_source();
                std::sync::Arc::make_mut(&mut self.model.relations).push(Relation {
                    lhs: RExpr::Field(field),
                    op,
                    rhs: other,
                    source,
                    span,
                    written: None,
                    own,
                });
            }
        }
    }

    /// A face stated for a module is a requirement on every part of it, at any depth
    /// (ADR 0048, "Syntax decisions" 5): a part that needs the other face is stated part by
    /// part and cannot be under a module that states one. Narrow the parts' own faces. A face
    /// stated for the board itself is the same requirement on every part of the board: the
    /// board is assembled on that face only.
    fn face_of_module(&mut self, field: FieldId, face: &str, span: Span) {
        let place = self.model.field(field).owner;
        let Some(module) = self.model.instance(place).parent else {
            return;
        };
        if self.model.field(field).name != "side"
            || !self.model.is_place_field(field)
            || !matches!(
                self.model.instance(module).kind,
                InstKind::Module | InstKind::Board
            )
        {
            return;
        }
        let module_name = self.face_owner(module);
        // A module under a board or a module that states the other face for every part.
        if let Some((outer_name, outer_side, outer_face)) =
            self.outer_face(module, &Domain::Text(face.to_string()))
        {
            let at = self.stated_at(outer_side);
            let source = self.cur_source();
            self.report(
                source,
                span,
                format!(
                    "{module_name} is on the {face} face, but {outer_name} is on the {outer_face} face, which is a requirement on every part of it{at}; {}",
                    self.face_advice(&outer_name, outer_side)
                ),
            );
            return;
        }
        let mut parts = Vec::new();
        let mut stack = vec![module];
        while let Some(inst) = stack.pop() {
            for (_, member) in self.model.instance(inst).children.clone() {
                let Member::Inst(child) = member else {
                    continue;
                };
                match self.model.instance(child).kind {
                    InstKind::Part => parts.push(child),
                    InstKind::Module => stack.push(child),
                    _ => {}
                }
            }
        }
        parts.sort_by_key(|p| p.0);
        for part in parts {
            let Some(Member::Inst(part_place)) = self.model.member(part, "place") else {
                continue;
            };
            let Some(Member::Field(side)) = self.model.member(part_place, "side") else {
                continue;
            };
            if let Domain::Text(old) = &self.model.field(side).domain
                && old != face
            {
                let part_path = self.model.path_of(part);
                let at = self.stated_at(side);
                let source = self.cur_source();
                self.report(
                    source,
                    span,
                    format!(
                        "{module_name} is on the {face} face, which is a requirement on every part of it, but `{part_path}.place.side` is already \"{old}\"{at}; {}",
                        self.face_advice(&module_name, field)
                    ),
                );
                continue;
            }
            self.narrow(side, Domain::Text(face.to_string()), span);
        }
    }

    /// How a message names the module or the board that states a face for every part of it:
    /// `` `sensor` `` for a module, `` the board `Cased` `` for the board.
    fn face_owner(&self, inst: InstId) -> String {
        let i = self.model.instance(inst);
        if i.kind == InstKind::Board {
            format!("the board `{}`", i.type_name)
        } else {
            format!("`{}`", self.model.path_of(inst))
        }
    }

    /// What to do when a part is on the other face from the module or board (`side`, its
    /// `.place.side`) that states one for every part of it.
    fn face_advice(&self, owner: &str, side: FieldId) -> String {
        let board = self
            .model
            .instance(self.model.field(side).owner)
            .parent
            .is_some_and(|b| self.model.instance(b).kind == InstKind::Board);
        if board {
            format!(
                "{owner} is assembled on one face only; to put some parts on the other face, take `.place.side` off the board and state the faces of its parts or modules one by one"
            )
        } else {
            "a module with a part on the other face cannot state a face, state the faces of its parts one by one".to_string()
        }
    }

    /// The module or board above `inst` that states a face for every part of it other than
    /// `face`: how a message names it, its `.place.side`, and the face it states.
    fn outer_face(&self, inst: InstId, face: &Domain) -> Option<(String, FieldId, String)> {
        let mut cur = self.model.instance(inst).parent;
        while let Some(at) = cur {
            if matches!(
                self.model.instance(at).kind,
                InstKind::Module | InstKind::Board
            ) && let Some(Member::Inst(place)) = self.model.member(at, "place")
                && let Some(Member::Field(side)) = self.model.member(place, "side")
                && let Domain::Text(other) = &self.model.field(side).domain
                && &self.model.field(side).domain != face
            {
                return Some((self.face_owner(at), side, other.clone()));
            }
            cur = self.model.instance(at).parent;
        }
        None
    }

    /// Whether `inst` is, or lies inside, a use of a generic that has more than one provider
    /// in scope (ADR 0113).
    pub(crate) fn in_varied_use(&self, inst: InstId) -> bool {
        let mut cur = Some(inst);
        while let Some(at) = cur {
            if self
                .uses
                .iter()
                // A use being made has `InstId(0)`, the root's, until its instance exists.
                .any(|u| u.inst == at && u.inst != InstId(0) && u.candidates.len() > 1)
            {
                return true;
            }
            cur = self.model.instance(at).parent;
        }
        false
    }

    /// ` (stated at file:line)` for the first statement that narrowed `field`, or nothing.
    fn stated_at(&self, field: FieldId) -> String {
        let Some((src, sp)) = self.model.field(field).narrowed_at.first().copied() else {
            return String::new();
        };
        let source = self.sources.get(src);
        let (line, _) = netsmith_lang::ParseError::new(sp, "").line_col(&source.text);
        format!(" (stated at {}:{line})", source.name)
    }

    /// The module above a part that already states the face `old` for every part of it, when
    /// `field` is the part's own `.place.side`: the face it asks for now is the other one.
    fn module_with_face(&self, field: FieldId, old: &Domain) -> Option<(String, FieldId)> {
        if self.model.field(field).name != "side" || !self.model.is_place_field(field) {
            return None;
        }
        let part = self.model.instance(self.model.field(field).owner).parent?;
        let mut cur = self.model.instance(part).parent;
        while let Some(inst) = cur {
            if matches!(
                self.model.instance(inst).kind,
                InstKind::Module | InstKind::Board
            ) && let Some(Member::Inst(place)) = self.model.member(inst, "place")
                && let Some(Member::Field(side)) = self.model.member(place, "side")
                && &self.model.field(side).domain == old
            {
                return Some((self.face_owner(inst), side));
            }
            cur = self.model.instance(inst).parent;
        }
        None
    }

    fn narrow(&mut self, field: FieldId, new: Domain, span: Span) {
        let source = self.cur_source();
        let path = self.model.path_of_field(field);
        let old = self.model.field(field).domain.clone();
        let merged = match (&old, &new) {
            (Domain::Unset, _) => Some(new.clone()),
            (Domain::Quantity(a), Domain::Quantity(b)) => match a.intersect(b) {
                Ok(Some(q)) => Some(Domain::Quantity(q)),
                _ => None,
            },
            (Domain::Text(a), Domain::Text(b)) => (a == b).then(|| new.clone()),
            _ => None,
        };
        match merged {
            Some(domain) => {
                let f = &mut self.model.fields[field.0];
                f.domain = domain;
                f.narrowed_at.push((source, span));
                if let Domain::Text(face) = &new {
                    self.face_of_module(field, face, span);
                }
            }
            None => {
                // A part's face against the face its module states for every part of it: say
                // so, as the other order of the two lines does.
                if let (Domain::Text(face), Domain::Text(other)) = (&old, &new)
                    && let Some((module_path, module_side)) = self.module_with_face(field, &old)
                {
                    let at = self.stated_at(module_side);
                    self.report(
                        source,
                        span,
                        format!(
                            "{module_path} is on the {face} face, which is a requirement on every part of it{at}, but `{path}` is \"{other}\"; {}",
                            self.face_advice(&module_path, module_side)
                        ),
                    );
                    return;
                }
                let (old, new) = (
                    self.model.show_value(field, &old),
                    self.model.show_value(field, &new),
                );
                let message = format!(
                    "contradiction on `{path}`: it is already {old}, which does not overlap {new}"
                );
                // Inside a use with several providers, another provider may not state what
                // this one does: the build tries them before it stops (ADR 0113).
                let owner = self.model.field(field).owner;
                if self.in_varied_use(owner) {
                    self.provider_conflicts.push((
                        vec![owner],
                        crate::diag::Diagnostic {
                            source,
                            span,
                            message: message.clone(),
                        },
                    ));
                }
                self.report(source, span, message);
            }
        }
    }
}

/// The name written bare on one side of a statement (`Red`, `USART1_TX`): one plain segment
/// with no leading dot.
fn bare_name(e: &Expr) -> Option<&ast::Ident> {
    match e {
        Expr::Path(p) if !p.leading_dot && p.segments.len() == 1 && !p.segments[0].quoted => {
            Some(&p.segments[0])
        }
        _ => None,
    }
}

/// Whether a text could be written as a plain name.
fn is_plain_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `` `A`, `B` and `C` ``
pub(crate) fn list_of(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((only, [])) => only.clone(),
        Some((last, init)) => format!("{} and {last}", init.join(", ")),
    }
}

/// The word of `options` that `word` is most likely a slip for: the same letters in another
/// case, or at most two edits away (and fewer than half its length).
pub fn closest(word: &str, options: &[String]) -> Option<String> {
    let lower = word.to_lowercase();
    if let Some(same) = options.iter().find(|o| o.to_lowercase() == lower) {
        return Some(same.clone());
    }
    let limit = (word.chars().count() / 2).min(2);
    options
        .iter()
        .map(|o| (edit_distance(&lower, &o.to_lowercase()), o))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, o)| o.clone())
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(ca != cb));
            diagonal = above;
        }
    }
    row[b.len()]
}
