//! Dimensions and quantity types (page 01): [`Dim`], [`QTy`], the named value types, unit
//! expressions, and the arithmetic of dimensions and temperatures.
//!
//! WP2 fills this file. The stubs have their final signatures and answer nothing.

use netsmith_syntax::ast::UnitExpr;
use netsmith_syntax::units::UnitSpelling;

/// The base dimensions, in this order: kilogram, metre, second, ampere, kelvin.
pub const BASES: usize = 5;

/// A dimension: a whole power of each base. `Dim::NUMBER` has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dim {
    pub exps: [i8; BASES],
}

impl Dim {
    /// No dimension: a `Number`.
    pub const NUMBER: Dim = Dim { exps: [0; BASES] };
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
}

/// The quantity type a value type's name stands for: `Voltage`, `Number`, `Temperature`.
pub fn named_type(_name: &str) -> Option<QTy> {
    None
}

/// The name of a quantity type, when it has one: the inverse of [`named_type`].
pub fn type_name(_q: QTy) -> Option<&'static str> {
    None
}

/// The type of a unit as written after a number, and the factor to SI base units.
pub fn unit(_spelling: &UnitSpelling) -> Option<(QTy, f64)> {
    None
}

/// The type of a unit expression (`V/s`, `K/W`), or the message that refuses it
/// (`ohm*F is a Time: write Time`).
pub fn unit_expr(_expr: &UnitExpr) -> Result<QTy, String> {
    Err(String::new())
}

/// The type of `a * b`.
pub fn mul(a: QTy, _b: QTy) -> QTy {
    a
}

/// The type of `a / b`.
pub fn div(a: QTy, _b: QTy) -> QTy {
    a
}

/// The type of `a + b` and `a - b` (`sub`), or the message that refuses it.
pub fn add(a: QTy, _b: QTy, _sub: bool) -> Result<QTy, String> {
    Ok(a)
}

/// The type of `sqrt(a)`, when every power of `a` is even.
pub fn sqrt(_a: QTy) -> Option<QTy> {
    None
}
