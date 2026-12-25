//! Dimensions and quantity types (page 01): [`Dim`], [`QTy`], the named value types, unit
//! expressions, and the arithmetic of dimensions and temperatures.
//!
//! - A [`Dim`] is a whole power of each SI base: kilogram, metre, second, ampere and kelvin,
//!   and of the degree, the unit of an `Angle` (the physical side's question 3). An angle is
//!   a base of its own so that an `Angle` is not a `Number`.
//! - A [`QTy`] is a dimension and a [`TempKind`]: page 01 4.4 keeps a `Temperature` (a point on
//!   the scale) apart from a `TemperatureDifference`. Only the dimension of kelvin carries a
//!   kind other than [`TempKind::None`]; [`QTy::of`] keeps to that.
//! - A `K` literal is a `TemperatureDifference` and a `degC` literal a `Temperature` (open
//!   question 5 of the checker's design).
//! - The arithmetic ([`mul`], [`div`], [`add`], [`neg`], [`sqrt`]) gives the type of a result,
//!   or the [`Refusal`] the spec writes for it. The values themselves are `consts.rs`'s.

use netsmith_syntax::ast::UnitExpr;
use netsmith_syntax::units::{Prefix, Suffix, Unit, UnitSpelling, read_suffix};

use crate::display;

/// The base dimensions, in this order: kilogram, metre, second, ampere, kelvin, degree.
pub const BASES: usize = 6;

/// The symbols of the bases, in the order of [`Dim::exps`].
pub const BASE_SYMBOLS: [&str; BASES] = ["kg", "m", "s", "A", "K", "deg"];

/// A dimension: a whole power of each base. `Dim::NUMBER` has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dim {
    pub exps: [i8; BASES],
}

impl Dim {
    /// No dimension: a `Number`.
    pub const NUMBER: Dim = Dim { exps: [0; BASES] };
    pub const KILOGRAM: Dim = Dim::new([1, 0, 0, 0, 0, 0]);
    pub const METRE: Dim = Dim::new([0, 1, 0, 0, 0, 0]);
    pub const SECOND: Dim = Dim::new([0, 0, 1, 0, 0, 0]);
    pub const AMPERE: Dim = Dim::new([0, 0, 0, 1, 0, 0]);
    pub const KELVIN: Dim = Dim::new([0, 0, 0, 0, 1, 0]);
    pub const VOLT: Dim = Dim::new([1, 2, -3, -1, 0, 0]);
    pub const OHM: Dim = Dim::new([1, 2, -3, -2, 0, 0]);
    pub const SIEMENS: Dim = Dim::new([-1, -2, 3, 2, 0, 0]);
    pub const WATT: Dim = Dim::new([1, 2, -3, 0, 0, 0]);
    pub const FARAD: Dim = Dim::new([-1, -2, 4, 2, 0, 0]);
    pub const HENRY: Dim = Dim::new([1, 2, -2, -2, 0, 0]);
    pub const COULOMB: Dim = Dim::new([0, 0, 1, 1, 0, 0]);
    pub const JOULE: Dim = Dim::new([1, 2, -2, 0, 0, 0]);
    pub const HERTZ: Dim = Dim::new([0, 0, -1, 0, 0, 0]);
    pub const DEGREE: Dim = Dim::new([0, 0, 0, 0, 0, 1]);

    pub const fn new(exps: [i8; BASES]) -> Dim {
        Dim { exps }
    }

    pub fn is_number(self) -> bool {
        self == Dim::NUMBER
    }

    /// The dimension of a product, `None` when a power leaves the range of an `i8`.
    pub fn checked_mul(self, other: Dim) -> Option<Dim> {
        self.zip(other, |a, b| a.checked_add(b))
    }

    /// The dimension of a quotient, `None` when a power leaves the range of an `i8`.
    pub fn checked_div(self, other: Dim) -> Option<Dim> {
        self.zip(other, |a, b| a.checked_sub(b))
    }

    /// `self` to the whole power `n`, `None` when a power leaves the range of an `i8`.
    pub fn checked_pow(self, n: i32) -> Option<Dim> {
        let mut exps = [0i8; BASES];
        for (e, &x) in exps.iter_mut().zip(&self.exps) {
            *e = i8::try_from(i32::from(x).checked_mul(n)?).ok()?;
        }
        Some(Dim { exps })
    }

    /// Half of every power, when every power is even: the dimension of a square root.
    pub fn half(self) -> Option<Dim> {
        if self.exps.iter().any(|e| e % 2 != 0) {
            return None;
        }
        Some(Dim {
            exps: self.exps.map(|e| e / 2),
        })
    }

    fn zip(self, other: Dim, f: impl Fn(i8, i8) -> Option<i8>) -> Option<Dim> {
        let mut exps = [0i8; BASES];
        for i in 0..BASES {
            exps[i] = f(self.exps[i], other.exps[i])?;
        }
        Some(Dim { exps })
    }
}

impl std::ops::Mul for Dim {
    type Output = Dim;

    /// The dimension of a product. Saturates a power at the range of an `i8`: use
    /// [`Dim::checked_mul`] where that matters.
    fn mul(self, other: Dim) -> Dim {
        self.zip(other, |a, b| Some(a.saturating_add(b)))
            .unwrap_or_default()
    }
}

impl std::ops::Div for Dim {
    type Output = Dim;

    /// The dimension of a quotient. Saturates as [`Dim::mul`] does.
    fn div(self, other: Dim) -> Dim {
        self.zip(other, |a, b| Some(a.saturating_sub(b)))
            .unwrap_or_default()
    }
}

/// Whether a quantity is a temperature, and of which kind (page 01, 4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum TempKind {
    /// Not a temperature.
    #[default]
    None,
    /// A `Temperature`: a point on the scale.
    Point,
    /// A `TemperatureDifference`.
    Difference,
}

/// The type of a quantity: its dimension, and whether it is a temperature.
///
/// `temp` is [`TempKind::None`] exactly when `dim` is not [`Dim::KELVIN`]; build one with
/// [`QTy::of`] (a difference, for kelvin) or the constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QTy {
    pub dim: Dim,
    pub temp: TempKind,
}

impl QTy {
    pub const NUMBER: QTy = QTy {
        dim: Dim::NUMBER,
        temp: TempKind::None,
    };
    pub const TEMPERATURE: QTy = QTy {
        dim: Dim::KELVIN,
        temp: TempKind::Point,
    };
    pub const TEMPERATURE_DIFFERENCE: QTy = QTy {
        dim: Dim::KELVIN,
        temp: TempKind::Difference,
    };

    /// The type of a quantity of dimension `dim` that is not a point on the temperature
    /// scale: kelvin is a difference (01 4.4: in a product or a quotient the temperature is a
    /// difference).
    pub const fn of(dim: Dim) -> QTy {
        let temp = if dim.exps[0] == 0
            && dim.exps[1] == 0
            && dim.exps[2] == 0
            && dim.exps[3] == 0
            && dim.exps[4] == 1
            && dim.exps[5] == 0
        {
            TempKind::Difference
        } else {
            TempKind::None
        };
        QTy { dim, temp }
    }

    pub fn is_number(self) -> bool {
        self.dim.is_number()
    }

    /// Whether it is a `Temperature` (a point, not a difference).
    pub fn is_point(self) -> bool {
        self.temp == TempKind::Point
    }
}

/// Why the arithmetic or a unit expression refuses something: the rule's code and the
/// spec's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub rule: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(rule: &'static str, message: impl Into<String>) -> Refusal {
        Refusal {
            rule,
            message: message.into(),
        }
    }
}

/// `3V + 2mA`: a sum or difference of two dimensions.
pub const RULE_ADD_DIMENSIONS: &str = "01-add-dimensions";
/// `10degC + 20degC`: a sum of two temperatures, and the other sums the kinds refuse.
pub const RULE_ADD_TEMPERATURES: &str = "01-add-temperatures";
/// `.tau: ohm*F`: a unit expression for a dimension with a name.
pub const RULE_UNIT_EXPR_NAMED: &str = "01-unit-expr-named";
/// A unit expression that is not one: an unknown unit, a prefix, `degC`, a power too large.
pub const RULE_UNIT_EXPR: &str = "01-unit-expr";
/// `-(25degC)`: a temperature negated.
pub const RULE_NEGATE_TEMPERATURE: &str = "01-negate-temperature";
/// `3V < 2mA`: a comparison of two dimensions.
pub const RULE_COMPARE_DIMENSIONS: &str = "01-compare-dimensions";
/// `sqrt(.r)`: the square root of a dimension with an odd power (11 4.2.3).
pub const RULE_SQRT: &str = "11-sqrt-odd-power";
/// `ln(.v)`: `ln` or `exp` of a quantity that is not a `Number` (11 4.2.3).
pub const RULE_LN_EXP: &str = "11-ln-exp-number";

/// Every rule code of this file and of `consts.rs`.
pub const RULES: &[&str] = &[
    RULE_ADD_DIMENSIONS,
    RULE_ADD_TEMPERATURES,
    RULE_UNIT_EXPR_NAMED,
    RULE_UNIT_EXPR,
    RULE_NEGATE_TEMPERATURE,
    RULE_COMPARE_DIMENSIONS,
    RULE_SQRT,
    RULE_LN_EXP,
    crate::consts::RULE_LOW_ABOVE_HIGH,
    crate::consts::RULE_RANGE_ENDS,
    crate::consts::RULE_TOLERANCE_DEGC,
    crate::consts::RULE_TOLERANCE_NUMBER_ON_TEMPERATURE,
    crate::consts::RULE_TOLERANCE_DIMENSION,
    crate::consts::RULE_TOLERANCE_OPEN_END,
    crate::consts::RULE_DIVISOR_ZERO,
    crate::consts::RULE_OPEN_END,
];

/// The named value types of page 01, with their dimensions. `Temperature` and
/// `TemperatureDifference` share kelvin and differ in [`TempKind`].
pub const NAMED_TYPES: &[(&str, QTy)] = &[
    ("Number", QTy::NUMBER),
    ("Voltage", QTy::of(Dim::VOLT)),
    ("Current", QTy::of(Dim::AMPERE)),
    ("Resistance", QTy::of(Dim::OHM)),
    ("Conductance", QTy::of(Dim::SIEMENS)),
    ("Power", QTy::of(Dim::WATT)),
    ("Time", QTy::of(Dim::SECOND)),
    ("Temperature", QTy::TEMPERATURE),
    ("TemperatureDifference", QTy::TEMPERATURE_DIFFERENCE),
    ("Capacitance", QTy::of(Dim::FARAD)),
    ("Inductance", QTy::of(Dim::HENRY)),
    ("Charge", QTy::of(Dim::COULOMB)),
    ("Energy", QTy::of(Dim::JOULE)),
    ("Frequency", QTy::of(Dim::HERTZ)),
    ("Length", QTy::of(Dim::METRE)),
    ("Angle", QTy::of(Dim::DEGREE)),
];

/// The quantity type a value type's name stands for: `Voltage`, `Number`, `Temperature`.
pub fn named_type(name: &str) -> Option<QTy> {
    NAMED_TYPES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|&(_, q)| q)
}

/// The name of a quantity type, when it has one: the inverse of [`named_type`].
pub fn type_name(q: QTy) -> Option<&'static str> {
    NAMED_TYPES
        .iter()
        .find(|(_, t)| *t == normal(q))
        .map(|&(n, _)| n)
}

/// A kelvin with no kind is a difference; anything else is as it is.
fn normal(q: QTy) -> QTy {
    if q.dim == Dim::KELVIN && q.temp == TempKind::None {
        QTy::TEMPERATURE_DIFFERENCE
    } else {
        q
    }
}

/// The dimension of a unit of page 01's table. `degC` is kelvin's; `%` and `ppm` have none.
pub fn unit_dim(unit: Unit) -> Dim {
    match unit {
        Unit::Volt => Dim::VOLT,
        Unit::Ampere => Dim::AMPERE,
        Unit::Ohm => Dim::OHM,
        Unit::Siemens => Dim::SIEMENS,
        Unit::Watt => Dim::WATT,
        Unit::Second => Dim::SECOND,
        Unit::Kelvin | Unit::DegC => Dim::KELVIN,
        Unit::Farad => Dim::FARAD,
        Unit::Henry => Dim::HENRY,
        Unit::Coulomb => Dim::COULOMB,
        Unit::Joule => Dim::JOULE,
        Unit::Hertz => Dim::HERTZ,
        Unit::Metre => Dim::METRE,
        Unit::Percent | Unit::Ppm => Dim::NUMBER,
        Unit::Degree => Dim::DEGREE,
    }
}

/// The factor of an SI prefix.
pub fn prefix_factor(p: Prefix) -> f64 {
    match p {
        Prefix::Femto => 1e-15,
        Prefix::Pico => 1e-12,
        Prefix::Nano => 1e-9,
        Prefix::Micro => 1e-6,
        Prefix::Milli => 1e-3,
        Prefix::Kilo => 1e3,
        Prefix::Mega => 1e6,
        Prefix::Giga => 1e9,
        Prefix::Tera => 1e12,
    }
}

/// The kelvin of `0degC`.
pub const DEGC_ZERO: f64 = 273.15;

/// The type of a unit as written after a number, and the factor to SI base units.
///
/// - `K` is a `TemperatureDifference` and `degC` a `Temperature` (open question 5). The
///   factor of `degC` is 1, and its zero is [`DEGC_ZERO`]: [`to_si`] adds it.
/// - `%` is a `Number` of factor 0.01 and `ppm` one of 10⁻⁶.
///
/// Every spelling the parser lets through has a type, so this is `None` only for a prefix
/// on a unit that takes none, which the parser has already refused.
pub fn unit(spelling: &UnitSpelling) -> Option<(QTy, f64)> {
    let prefix = match spelling.prefix {
        Some(_) if !spelling.unit.takes_prefix() => return None,
        Some(p) => prefix_factor(p),
        None => 1.0,
    };
    let (q, factor) = match spelling.unit {
        Unit::DegC => (QTy::TEMPERATURE, 1.0),
        Unit::Percent => (QTy::NUMBER, 0.01),
        Unit::Ppm => (QTy::NUMBER, 1e-6),
        u => (QTy::of(unit_dim(u)), 1.0),
    };
    Some((q, prefix * factor))
}

/// The number `x` written with the unit `spelling` (`None`: a `Number`), in SI base units:
/// `(Temperature, 233.15)` for `-40degC`.
///
/// Every factor is a power of ten, so `x` is printed shortest-round-trip and scaled in one
/// decimal parse: `0.47uH` and `470nH` are the same number, the double nearest 4.7e-7, as the
/// old road's `netsmith-quantity` reads them. A product with the factor rounds twice, and gave
/// the two spellings different last bits, so a catalog's `470nH +/- 20%` was not inside a
/// board's `0.47uH +/- 20%`.
pub fn to_si(spelling: Option<&UnitSpelling>, x: f64) -> Option<(QTy, f64)> {
    let Some(s) = spelling else {
        return Some((QTy::NUMBER, x));
    };
    let (q, factor) = unit(s)?;
    let exp = factor.log10().round() as i32;
    let scaled: f64 = if exp == 0 {
        x
    } else {
        format!("{x}e{exp}").parse().ok()?
    };
    let offset = if s.unit == Unit::DegC { DEGC_ZERO } else { 0.0 };
    Some((q, scaled + offset))
}

/// The type of a unit expression (`V/s`, `K/W`), or the message that refuses it
/// (`ohm*F is a Time: write Time`).
///
/// A unit expression stands for a dimension with no name, so one whose dimension has a name
/// (a `Number` too) is refused with the name to write. Its units take no prefix, and `degC`
/// is not one of them: in a product or a quotient the temperature is a difference, `K`.
pub fn unit_expr(expr: &UnitExpr) -> Result<QTy, Refusal> {
    let mut dim = Dim::NUMBER;
    let mut text = String::new();
    for (i, f) in expr.factors.iter().enumerate() {
        if i > 0 {
            text.push(if f.divide { '/' } else { '*' });
        }
        text.push_str(&f.unit.name);
        if f.power != 1 {
            text.push_str(&format!("^{}", f.power));
        }
        let unit = match read_suffix(&f.unit.name) {
            Suffix::Unit(UnitSpelling { prefix: None, unit }) => unit,
            Suffix::Unit(UnitSpelling {
                prefix: Some(_),
                unit,
            }) => {
                return Err(Refusal::new(
                    RULE_UNIT_EXPR,
                    format!(
                        "a unit in a type takes no prefix: write {}, not {}",
                        unit.spelling(),
                        f.unit.name
                    ),
                ));
            }
            _ => {
                return Err(Refusal::new(
                    RULE_UNIT_EXPR,
                    format!("unknown unit '{}'", f.unit.name),
                ));
            }
        };
        if unit == Unit::DegC {
            return Err(Refusal::new(
                RULE_UNIT_EXPR,
                "in a unit expression the temperature is a difference: write K, not degC",
            ));
        }
        let too_large = || {
            Refusal::new(
                RULE_UNIT_EXPR,
                format!("the power of {} is too large", f.unit.name),
            )
        };
        let p = unit_dim(unit).checked_pow(f.power).ok_or_else(too_large)?;
        dim = if f.divide {
            dim.checked_div(p)
        } else {
            dim.checked_mul(p)
        }
        .ok_or_else(too_large)?;
    }
    let q = QTy::of(dim);
    if let Some(name) = type_name(q) {
        return Err(Refusal::new(
            RULE_UNIT_EXPR_NAMED,
            format!(
                "{text} is {}: write {name}",
                crate::display::with_article(name)
            ),
        ));
    }
    Ok(q)
}

/// The type of `a * b`. A temperature in a product is a difference (01 4.4), so a result of
/// kelvin is a `TemperatureDifference`.
pub fn mul(a: QTy, b: QTy) -> QTy {
    QTy::of(a.dim * b.dim)
}

/// The type of `a / b`, as [`mul`].
pub fn div(a: QTy, b: QTy) -> QTy {
    QTy::of(a.dim / b.dim)
}

/// The type of `a + b` and `a - b` (`sub`), or the message that refuses it.
///
/// The two sides have one dimension. Of temperatures (01 4.4): a point minus a point is a
/// difference, a point plus or minus a difference is a point, a difference plus a point is a
/// point, and a difference plus or minus a difference is a difference. Two points are never
/// added, and a point is never subtracted from a difference.
pub fn add(a: QTy, b: QTy, sub: bool) -> Result<QTy, Refusal> {
    let (a, b) = (normal(a), normal(b));
    if a.dim != b.dim {
        // Named by their quantities, for constants and members alike (owner, 2026-12-22).
        let message = if sub {
            format!(
                "{} cannot be subtracted from {}",
                display::ty_words(b),
                display::ty_words(a)
            )
        } else {
            format!(
                "{} and {} cannot be added",
                display::ty_words(a),
                display::ty_words(b)
            )
        };
        return Err(Refusal::new(RULE_ADD_DIMENSIONS, message));
    }
    use TempKind::{Difference, Point};
    match (a.temp, b.temp, sub) {
        (Point, Point, false) => Err(Refusal::new(
            RULE_ADD_TEMPERATURES,
            "cannot add two temperatures; a temperature plus a difference (in K) is a temperature",
        )),
        (Point, Point, true) => Ok(QTy::TEMPERATURE_DIFFERENCE),
        (Point, Difference, _) | (Difference, Point, false) => Ok(QTy::TEMPERATURE),
        (Difference, Point, true) => Err(Refusal::new(
            RULE_ADD_TEMPERATURES,
            "cannot subtract a temperature from a difference; a temperature minus a temperature is a difference",
        )),
        _ => Ok(a),
    }
}

/// The type of `-a`. A temperature is a point on the scale and has no negative; a sign
/// written on a literal (`-40degC`) belongs to the number and is not this.
pub fn neg(a: QTy) -> Result<QTy, Refusal> {
    if a.is_point() {
        return Err(Refusal::new(
            RULE_NEGATE_TEMPERATURE,
            "a temperature has no negative: write the sign on the number (-40degC), or negate a difference",
        ));
    }
    Ok(normal(a))
}

/// Whether `a` and `b` may be compared (`<`, `==`, `in`): one dimension, and for
/// temperatures one kind.
pub fn compare(a: QTy, b: QTy) -> Result<(), Refusal> {
    let (a, b) = (normal(a), normal(b));
    if a.dim != b.dim {
        return Err(Refusal::new(
            RULE_COMPARE_DIMENSIONS,
            format!(
                "cannot compare {} and {}",
                display::unit_words(a),
                display::unit_words(b)
            ),
        ));
    }
    if a.temp != b.temp {
        return Err(Refusal::new(
            RULE_COMPARE_DIMENSIONS,
            "cannot compare a Temperature and a TemperatureDifference",
        ));
    }
    Ok(())
}

/// The type of `sqrt(a)`, when every power of `a` is even (11 4.2.3): half of each.
pub fn sqrt(a: QTy) -> Option<QTy> {
    Some(QTy::of(normal(a).dim.half()?))
}

/// The message for `sqrt(a)` when [`sqrt`] gives `None`: `` the square root of a Resistance
/// has no unit; `sqrt` takes a square, like `.l * .c` ``.
pub fn sqrt_refusal(a: QTy) -> Refusal {
    Refusal::new(
        RULE_SQRT,
        format!(
            "the square root of {} has no unit; `sqrt` takes a square, like `.l * .c`",
            display::ty_words(a)
        ),
    )
}

/// The type of `ln(a)` or `exp(a)` (`name`): a `Number`, of a `Number` (11 4.2.3).
pub fn ln_exp(name: &str, a: QTy) -> Result<QTy, Refusal> {
    if a.is_number() {
        return Ok(QTy::NUMBER);
    }
    Err(Refusal::new(
        RULE_LN_EXP,
        format!(
            "`{name}` takes a Number, and this is {}",
            display::ty_words(a)
        ),
    ))
}
