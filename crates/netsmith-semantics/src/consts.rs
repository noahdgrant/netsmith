//! Constants (page 01): literals to values, constant folding, open ends and tolerances.
//!
//! [`eval`] folds an expression that reads no member to its value and type; [`eval_const`]
//! gives the value alone. The arithmetic is over ranges in SI base units (kelvin for a
//! temperature), with open ends kept open (01 4.2):
//!
//! - `(1V..) + 2V` is `3V..`, `6V - (1V..)` is `..5V`, and zero times an open end is zero.
//! - An end that is itself a range counts at its widest (01 4.3).
//! - `x +/- t` is `x - t .. x + t` when `t` has `x`'s dimension, and `x * (1 - t) .. x * (1 +
//!   t)` when it is a `Number`. A tolerance on a temperature is a difference (in `K`): a
//!   `Number` tolerance on one is refused (open question 5), as is one in `degC`.
//! - A divisor whose range includes zero is refused, even when the dividend is not a
//!   constant.
//!
//! The folding is exact for one operation; a later stage that keeps the links between
//! values (01 4.1) does its own arithmetic.

use netsmith_syntax::Span;
use netsmith_syntax::ast::{BinaryOp, Expr, ExprKind, Quantity, UnaryOp};

use crate::display;
use crate::ir::{CurveKind, Ty, Value};
use crate::units::{self, QTy, Refusal};

/// A range of a quantity in SI base units (kelvin for a temperature). `None` is an open end;
/// a single value is a range whose ends are equal.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConstRange {
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

impl ConstRange {
    /// The range of one value.
    pub fn single(x: f64) -> ConstRange {
        ConstRange {
            lo: Some(x),
            hi: Some(x),
        }
    }

    pub fn new(lo: Option<f64>, hi: Option<f64>) -> ConstRange {
        ConstRange { lo, hi }
    }

    /// Whether an end is open.
    pub fn is_open(&self) -> bool {
        self.lo.is_none() || self.hi.is_none()
    }

    /// Whether its ends are equal.
    pub fn is_single(&self) -> bool {
        self.lo.is_some() && self.lo == self.hi
    }

    /// Whether zero is in it.
    pub fn includes_zero(&self) -> bool {
        self.lo.is_none_or(|lo| lo <= 0.0) && self.hi.is_none_or(|hi| hi >= 0.0)
    }

    /// The low end, `-inf` when open.
    fn low(&self) -> f64 {
        self.lo.unwrap_or(f64::NEG_INFINITY)
    }

    /// The high end, `+inf` when open.
    fn high(&self) -> f64 {
        self.hi.unwrap_or(f64::INFINITY)
    }

    fn from_ends(lo: f64, hi: f64) -> ConstRange {
        ConstRange {
            lo: lo.is_finite().then_some(lo),
            hi: hi.is_finite().then_some(hi),
        }
    }

    /// `self + other`.
    pub fn add(&self, other: &ConstRange) -> ConstRange {
        ConstRange::from_ends(self.low() + other.low(), self.high() + other.high())
    }

    /// `self - other`.
    pub fn sub(&self, other: &ConstRange) -> ConstRange {
        ConstRange::from_ends(self.low() - other.high(), self.high() - other.low())
    }

    /// `-self`.
    pub fn neg(&self) -> ConstRange {
        ConstRange {
            lo: self.hi.map(|x| -x),
            hi: self.lo.map(|x| -x),
        }
    }

    /// `self * other`. Zero times an open end is zero.
    pub fn mul(&self, other: &ConstRange) -> ConstRange {
        let times = |a: f64, b: f64| if a == 0.0 || b == 0.0 { 0.0 } else { a * b };
        let c = [
            times(self.low(), other.low()),
            times(self.low(), other.high()),
            times(self.high(), other.low()),
            times(self.high(), other.high()),
        ];
        let lo = c.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = c.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        ConstRange::from_ends(lo, hi)
    }

    /// `self / other`, `None` when `other` includes zero.
    pub fn div(&self, other: &ConstRange) -> Option<ConstRange> {
        if other.includes_zero() {
            return None;
        }
        let inv = ConstRange::from_ends(1.0 / other.high(), 1.0 / other.low());
        // `1 / x` of an open end is zero, which is an end, not an open one.
        let inv = ConstRange {
            lo: inv.lo.or(Some(0.0)),
            hi: inv.hi.or(Some(0.0)),
        };
        Some(self.mul(&inv))
    }

    /// The smallest range that holds both.
    pub fn hull(&self, other: &ConstRange) -> ConstRange {
        ConstRange::from_ends(self.low().min(other.low()), self.high().max(other.high()))
    }

    /// The function `f`, rising, of each end.
    fn map_rising(&self, f: impl Fn(f64) -> f64) -> ConstRange {
        ConstRange::from_ends(f(self.low()), f(self.high()))
    }
}

/// Why a constant expression has no value, at the place it is about, in the spec's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstError {
    pub span: Span,
    pub message: String,
    /// The rule's code: one of [`units::RULES`].
    pub rule: &'static str,
}

impl ConstError {
    fn new(span: Span, r: Refusal) -> ConstError {
        ConstError {
            span,
            message: r.message,
            rule: r.rule,
        }
    }
}

/// `3V..1V`
pub const RULE_LOW_ABOVE_HIGH: &str = "01-low-above-high";
/// `1V..2A`: the ends of a range of two types.
pub const RULE_RANGE_ENDS: &str = "01-range-ends";
/// `85degC +/- 5degC`
pub const RULE_TOLERANCE_DEGC: &str = "01-tolerance-degc";
/// `85degC +/- 5%` (open question 5).
pub const RULE_TOLERANCE_NUMBER_ON_TEMPERATURE: &str = "01-tolerance-number-temperature";
/// `3V +/- 5mA`
pub const RULE_TOLERANCE_DIMENSION: &str = "01-tolerance-dimension";
/// `(100ohm..) +/- 5%`
pub const RULE_TOLERANCE_OPEN_END: &str = "01-tolerance-open-end";
/// `1V / (0A..1A)`
pub const RULE_DIVISOR_ZERO: &str = "01-divisor-zero";
/// `steps { (70degC..): 5.5V }`: an open end where a number is required (01 4.2).
pub const RULE_OPEN_END: &str = "01-open-end";

/// A constant and its type: [`Ty::Quantity`], [`Ty::Bool`], [`Ty::Text`] or [`Ty::Curve`].
#[derive(Debug, Clone, PartialEq)]
pub struct Const {
    pub value: Value,
    pub ty: Ty,
}

impl Const {
    fn quantity(r: ConstRange, q: QTy) -> Const {
        Const {
            value: Value::Range(r),
            ty: Ty::Quantity(q),
        }
    }

    /// Its range and quantity type, when it is a quantity.
    pub fn as_quantity(&self) -> Option<(ConstRange, QTy)> {
        match (&self.value, &self.ty) {
            (Value::Range(r), Ty::Quantity(q)) => Some((*r, *q)),
            _ => None,
        }
    }
}

/// The value of a constant expression: `Ok(None)` when it is not a constant (it reads a
/// member, for instance), and the error when it is one that the spec refuses.
pub fn eval_const(expr: &Expr) -> Result<Option<Value>, ConstError> {
    Ok(eval(expr)?.map(|c| c.value))
}

/// The value and type of a constant expression, as [`eval_const`].
///
/// A constant is a literal (a quantity, `true`, `false`, a text with no `{expr}`), and the
/// arithmetic, ranges, tolerances, `not`, `and`, `or`, curves and `min`, `max`, `nominal`,
/// `abs`, `sqrt`, `ln` and `exp` of constants. Anything else (a member, a variant, a
/// comparison, a question) is `Ok(None)`. Parts of an expression that is not a constant are
/// still folded, so `.x / (0A..1A)` is refused.
pub fn eval(expr: &Expr) -> Result<Option<Const>, ConstError> {
    let span = expr.span;
    Ok(match &expr.kind {
        ExprKind::Quantity(q) => literal(q).map(|(q, x)| Const::quantity(ConstRange::single(x), q)),
        ExprKind::Bool(b) => Some(Const {
            value: Value::Bool(*b),
            ty: Ty::Bool,
        }),
        ExprKind::Text(t) => t.plain().map(|s| Const {
            value: Value::Text(s),
            ty: Ty::Text,
        }),
        ExprKind::Paren(inner) => eval(inner)?,
        ExprKind::Unary { op, operand } => {
            let Some(c) = eval(operand)? else {
                return Ok(None);
            };
            match (op, c.as_quantity(), &c.value) {
                (UnaryOp::Neg, Some((r, q)), _) => {
                    let q = units::neg(q).map_err(|e| ConstError::new(span, e))?;
                    Some(Const::quantity(r.neg(), q))
                }
                (UnaryOp::Not, _, Value::Bool(b)) => Some(Const {
                    value: Value::Bool(!b),
                    ty: Ty::Bool,
                }),
                _ => None,
            }
        }
        ExprKind::Binary {
            op, left, right, ..
        } => binary(span, *op, left, right)?,
        ExprKind::Range { low, high } => range(span, low.as_deref(), high.as_deref())?,
        ExprKind::Tolerance { value, tolerance } => tolerance_of(span, value, tolerance)?,
        ExprKind::Curve { kind, points } => curve(*kind, points)?,
        ExprKind::Call { name, args } if args.len() == 1 => {
            let Some(c) = eval(&args[0])? else {
                return Ok(None);
            };
            let Some((r, q)) = c.as_quantity() else {
                return Ok(None);
            };
            math(span, &name.name, r, q)?
        }
        ExprKind::Call { args, .. } => {
            for a in args {
                eval(a)?;
            }
            None
        }
        _ => None,
    })
}

/// A quantity literal in SI base units: `-40degC` is `(Temperature, 233.15)`.
fn literal(q: &Quantity) -> Option<(QTy, f64)> {
    let x: f64 = q.digits.parse().ok()?;
    // The sign belongs to the number: `-40degC` is minus forty degrees Celsius.
    let x = if q.negative { -x } else { x };
    units::to_si(q.unit.as_ref(), x)
}

fn binary(
    span: Span,
    op: BinaryOp,
    left: &Expr,
    right: &Expr,
) -> Result<Option<Const>, ConstError> {
    let l = eval(left)?;
    let r = eval(right)?;
    if op == BinaryOp::Div
        && let Some((d, q)) = r.as_ref().and_then(Const::as_quantity)
        && d.includes_zero()
    {
        return Err(ConstError {
            span: right.span,
            message: format!("the divisor {} includes zero", display::range(&d, q)),
            rule: RULE_DIVISOR_ZERO,
        });
    }
    let (Some(l), Some(r)) = (l, r) else {
        return Ok(None);
    };
    if let (Value::Bool(a), Value::Bool(b)) = (&l.value, &r.value) {
        let v = match op {
            BinaryOp::And => *a && *b,
            BinaryOp::Or => *a || *b,
            _ => return Ok(None),
        };
        return Ok(Some(Const {
            value: Value::Bool(v),
            ty: Ty::Bool,
        }));
    }
    let (Some((a, qa)), Some((b, qb))) = (l.as_quantity(), r.as_quantity()) else {
        return Ok(None);
    };
    let err = |e| ConstError::new(span, e);
    Ok(Some(match op {
        BinaryOp::Add => Const::quantity(a.add(&b), units::add(qa, qb, false).map_err(err)?),
        BinaryOp::Sub => Const::quantity(a.sub(&b), units::add(qa, qb, true).map_err(err)?),
        BinaryOp::Mul => Const::quantity(a.mul(&b), units::mul(qa, qb)),
        BinaryOp::Div => match a.div(&b) {
            Some(v) => Const::quantity(v, units::div(qa, qb)),
            None => return Ok(None),
        },
        _ => return Ok(None),
    }))
}

fn range(span: Span, low: Option<&Expr>, high: Option<&Expr>) -> Result<Option<Const>, ConstError> {
    let lo = low.map(eval).transpose()?;
    let hi = high.map(eval).transpose()?;
    let end = |c: Option<Option<Const>>| -> Option<Option<(ConstRange, QTy)>> {
        match c {
            None => Some(None),
            Some(c) => Some(Some(c?.as_quantity()?)),
        }
    };
    let (Some(lo), Some(hi)) = (end(lo), end(hi)) else {
        return Ok(None);
    };
    let q = match (lo, hi) {
        (Some((_, a)), Some((_, b))) => {
            if a != b {
                return Err(ConstError {
                    span,
                    message: format!(
                        "the ends of a range have one type: {} and {}",
                        display::ty_words(a),
                        display::ty_words(b)
                    ),
                    rule: RULE_RANGE_ENDS,
                });
            }
            a
        }
        (Some((_, q)), None) | (None, Some((_, q))) => q,
        (None, None) => return Ok(None),
    };
    // An end that is a range counts at its widest (01 4.3).
    let r = ConstRange {
        lo: lo.and_then(|(r, _)| r.lo),
        hi: hi.and_then(|(r, _)| r.hi),
    };
    if let (Some(a), Some(b)) = (r.lo, r.hi)
        && a > b
    {
        return Err(ConstError {
            span,
            message: format!(
                "the low end of the range is above the high end: {}",
                display::range(&r, q)
            ),
            rule: RULE_LOW_ABOVE_HIGH,
        });
    }
    Ok(Some(Const::quantity(r, q)))
}

fn tolerance_of(span: Span, value: &Expr, tolerance: &Expr) -> Result<Option<Const>, ConstError> {
    let x = eval(value)?;
    let t = eval(tolerance)?;
    let (Some((x, qx)), Some((t, qt))) = (
        x.as_ref().and_then(Const::as_quantity),
        t.as_ref().and_then(Const::as_quantity),
    ) else {
        return Ok(None);
    };
    let fail = |rule, message: String| {
        Err(ConstError {
            span,
            message,
            rule,
        })
    };
    if x.is_open() || t.is_open() {
        return fail(
            RULE_TOLERANCE_OPEN_END,
            "cannot give a tolerance to a range with an open end".to_string(),
        );
    }
    let written = |x: &ConstRange, q: QTy| {
        let s = display::literal(x, q);
        if x.is_single() { s } else { format!("({s})") }
    };
    if qt.is_point() {
        // `5degC` meant five kelvin: the suggestion writes the number it was written with.
        let k = ConstRange {
            lo: t.lo.map(|v| v - units::DEGC_ZERO),
            hi: t.hi.map(|v| v - units::DEGC_ZERO),
        };
        return fail(
            RULE_TOLERANCE_DEGC,
            format!(
                "a tolerance is a difference of temperatures: write it in kelvin ({} +/- {})",
                written(&x, qx),
                written(&k, QTy::TEMPERATURE_DIFFERENCE)
            ),
        );
    }
    // The size of the tolerance: its high end, the widest (01 4.3). `x +/- t` is
    // `x - t .. x + t`, so a size below zero can leave the low end above the high end.
    let m = t.high();
    let ends = |r: ConstRange, q: QTy| {
        if r.low() > r.high() {
            return fail(
                RULE_LOW_ABOVE_HIGH,
                format!(
                    "the low end of the range is above the high end: {}",
                    display::range(&r, q)
                ),
            );
        }
        Ok(Some(Const::quantity(r, q)))
    };
    if qt.is_number() {
        if qx.is_point() {
            return fail(
                RULE_TOLERANCE_NUMBER_ON_TEMPERATURE,
                format!(
                    "a tolerance on a temperature is a difference, not a Number: write it in kelvin, as in {} +/- 5K",
                    written(&x, qx)
                ),
            );
        }
        // `x * (1 - t) .. x * (1 + t)`, each end moved away from the other by its own size.
        let r = ConstRange::from_ends(x.low() - x.low().abs() * m, x.high() + x.high().abs() * m);
        return ends(r, qx);
    }
    // A point in `x` takes a difference; every other `x` its own dimension.
    if qt.dim != qx.dim {
        return fail(
            RULE_TOLERANCE_DIMENSION,
            format!(
                "a tolerance on {} is in {} or a Number, and this is {}",
                display::ty_words(qx),
                display::unit_words(qx),
                display::unit_words(qt)
            ),
        );
    }
    ends(ConstRange::from_ends(x.low() - m, x.high() + m), qx)
}

fn curve(
    kind: CurveKind,
    points: &[netsmith_syntax::ast::CurvePoint],
) -> Result<Option<Const>, ConstError> {
    let mut out = Vec::new();
    let mut types: Option<(Ty, QTy)> = None;
    let mut constant = true;
    for p in points {
        let x = eval(&p.x)?;
        // A point is where a step ends or a line bends: a number (01 4.2).
        if let Some((r, q)) = x.as_ref().and_then(Const::as_quantity) {
            let missing = match (r.lo, r.hi) {
                (Some(_), Some(_)) => None,
                (Some(_), None) => Some("high end"),
                (None, Some(_)) => Some("low end"),
                (None, None) => Some("ends"),
            };
            if let Some(missing) = missing {
                let written = display::literal(&r, q);
                return Err(ConstError {
                    span: p.x.span,
                    message: format!(
                        "a curve's point is a number, and `({written})` has no {missing}"
                    ),
                    rule: RULE_OPEN_END,
                });
            }
        }
        let y = eval(&p.y)?;
        let (Some(x), Some(y)) = (x, y) else {
            constant = false;
            continue;
        };
        let (Some((xr, xq)), Value::Range(yr)) = (x.as_quantity(), &y.value) else {
            constant = false;
            continue;
        };
        if let Some((ty, q)) = &types
            && (*ty != y.ty || *q != xq)
        {
            // Points of two types: the typing of curves (page 11) reports it.
            constant = false;
            continue;
        }
        types = Some((y.ty.clone(), xq));
        out.push((xr, *yr));
    }
    match (constant, types) {
        (true, Some((y, x))) => Ok(Some(Const {
            value: Value::Curve(kind, out),
            ty: Ty::Curve { y: Box::new(y), x },
        })),
        _ => Ok(None),
    }
}

fn math(span: Span, name: &str, r: ConstRange, q: QTy) -> Result<Option<Const>, ConstError> {
    let err = |e| ConstError::new(span, e);
    Ok(Some(match name {
        "min" => Const::quantity(ConstRange::new(r.lo, r.lo), q),
        "max" => Const::quantity(ConstRange::new(r.hi, r.hi), q),
        "nominal" => match (r.lo, r.hi) {
            (Some(lo), Some(hi)) => Const::quantity(ConstRange::single((lo + hi) / 2.0), q),
            _ => return Ok(None),
        },
        "abs" => {
            let lo = if r.includes_zero() {
                0.0
            } else {
                r.low().abs().min(r.high().abs())
            };
            let hi = r.low().abs().max(r.high().abs());
            Const::quantity(ConstRange::from_ends(lo, hi), q)
        }
        "sqrt" => {
            let Some(rq) = units::sqrt(q) else {
                return Err(err(units::sqrt_refusal(q)));
            };
            if r.low() < 0.0 {
                // The square root of a negative number has no value: page 11 reports it.
                return Ok(None);
            }
            Const::quantity(r.map_rising(f64::sqrt), rq)
        }
        "ln" | "exp" => {
            let rq = units::ln_exp(name, q).map_err(err)?;
            if name == "ln" {
                if r.low() <= 0.0 {
                    return Ok(None);
                }
                Const::quantity(r.map_rising(f64::ln), rq)
            } else {
                Const::quantity(r.map_rising(f64::exp), rq)
            }
        }
        _ => return Ok(None),
    }))
}
