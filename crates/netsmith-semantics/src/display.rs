//! Values, ranges, units and type names as messages print them: `3.3V`, `0W..`, `ohm`,
//! `Voltage over Temperature`.
//!
//! WP2 fills this file. The stubs have their final signatures and print nothing.

use crate::consts::ConstRange;
use crate::ir::{Program, Ty, Value};
use crate::units::QTy;

/// A quantity's unit, as a message names it: `V`, `ohm`, `V/s`.
pub fn unit(_q: QTy) -> String {
    String::new()
}

/// A range of a quantity: `3V..1V`, `0W..`, `3.3V`.
pub fn range(_r: &ConstRange, _q: QTy) -> String {
    String::new()
}

/// A value of type `ty`.
pub fn value(_program: &Program, _v: &Value, _ty: &Ty) -> String {
    String::new()
}

/// A type's name: `Voltage`, `Resistor`, `4 x Capacitor`, `Voltage over Temperature`.
pub fn ty(_program: &Program, _ty: &Ty) -> String {
    String::new()
}
