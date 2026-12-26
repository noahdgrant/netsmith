//! A range of a value of one of the kinds the power tree and the part card show, and its text
//! in engineering notation (`8mA`, `2.55V..3.45V`, `300Ω`): what the editor writes beside a
//! settled value.

/// The kind of a value: volts, amperes, watts, ohms, farads, henries or a plain number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dimension(Option<&'static str>);

impl Dimension {
    pub const NONE: Self = Self(None);
    pub const CURRENT: Self = Self(Some("A"));
    pub const POWER: Self = Self(Some("W"));
    pub const VOLTAGE: Self = Self(Some("V"));
    pub const RESISTANCE: Self = Self(Some("Ω"));
    pub const CAPACITANCE: Self = Self(Some("F"));
    pub const INDUCTANCE: Self = Self(Some("H"));
}

/// A closed range `lo..hi` of a value of kind `dim`, its ends finite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    dim: Dimension,
    lo: f64,
    hi: f64,
}

impl Quantity {
    /// `lo..hi`; `None` when an end is not finite or `lo` is above `hi`.
    pub fn interval(dim: Dimension, lo: f64, hi: f64) -> Option<Self> {
        if !lo.is_finite() || !hi.is_finite() || lo > hi {
            return None;
        }
        // `+ 0.0` turns a negative zero into a zero, so a range never prints as `-0V`.
        Some(Self {
            dim,
            lo: lo + 0.0,
            hi: hi + 0.0,
        })
    }

    pub fn lo(&self) -> f64 {
        self.lo
    }

    pub fn hi(&self) -> f64 {
        self.hi
    }

    fn mid(&self) -> f64 {
        self.lo / 2.0 + self.hi / 2.0
    }
}

const PREFIXES: [(i32, &str); 9] = [
    (-15, "f"),
    (-12, "p"),
    (-9, "n"),
    (-6, "u"),
    (-3, "m"),
    (0, ""),
    (3, "k"),
    (6, "M"),
    (9, "G"),
];

/// Significant digits shown: enough to read, few enough to be a number a person says.
const SIGNIFICANT: i32 = 4;

/// The most digits a range goes to when fewer would round it much wider than it is.
const WIDEST: i32 = 9;

/// Below this (the smallest prefix, femto) a value is what interval arithmetic leaves of a
/// cancellation, not a quantity: it is shown as `0`.
const NEGLIGIBLE: f64 = 1e-15;

/// Which way a value is rounded to the digits shown.
#[derive(Clone, Copy)]
enum Round {
    Nearest,
    /// Toward minus infinity: the low end of a range, so the text never claims a narrower
    /// range than the quantity is.
    Down,
    Up,
}

impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let render = |v: f64, round: Round, digits: i32| match self.dim.0 {
            Some(s) => with_prefix(v, s, round, digits),
            None => trim(round_to(v, round, digits), digits),
        };
        // Outward rounding leaves computed "points" a hair wide; show them as points.
        let scale = self.lo.abs().max(self.hi.abs());
        // What interval arithmetic leaves of a cancellation (`137mA - 137mA` is a few
        // thousandths of a femtoampere, or less) is zero.
        let tidy = |v: f64| {
            if v.abs() < NEGLIGIBLE || v.abs() < scale * 1e-12 {
                0.0
            } else {
                v
            }
        };
        if self.hi - self.lo <= scale * 1e-12 {
            let mid = if self.mid().abs() < NEGLIGIBLE {
                0.0
            } else {
                self.mid()
            };
            write!(f, "{}", render(mid, Round::Nearest, SIGNIFICANT))
        } else {
            let (lo, hi) = (tidy(self.lo), tidy(self.hi));
            // Digits are added until rounding outward has not made the range much wider than
            // it is (`1.000001..1.000004` is not `1..1.001`).
            let mut digits = SIGNIFICANT;
            while digits < WIDEST
                && round_to(hi, Round::Up, digits) - round_to(lo, Round::Down, digits)
                    > (hi - lo) * 1.25
            {
                digits += 1;
            }
            write!(
                f,
                "{}..{}",
                render(lo, Round::Down, digits),
                render(hi, Round::Up, digits)
            )
        }
    }
}

/// `value` rounded to `digits` significant digits, in the direction `round`.
fn round_to(value: f64, round: Round, digits: i32) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return 0.0 * value;
    }
    let magnitude = value.abs().log10().floor() as i32 + 1;
    let factor = 10f64.powi(digits - magnitude);
    let scaled = value * factor;
    let nearest = scaled.round();
    // `3.58` times 100 is `358.00000000000006` or `357.99999999999994`: a value that is a
    // whole number of steps, to within what a float can say, is one.
    let steps = if (scaled - nearest).abs() < 1e-6 * nearest.abs().max(1.0) {
        nearest
    } else {
        match round {
            Round::Nearest => nearest,
            Round::Down => scaled.floor(),
            Round::Up => scaled.ceil(),
        }
    };
    let out = steps / factor;
    if out == 0.0 { 0.0 } else { out }
}

fn with_prefix(value: f64, symbol: &str, round: Round, digits: i32) -> String {
    let value = round_to(value, round, digits);
    if value == 0.0 {
        return format!("0{symbol}");
    }
    let exp3 = ((value.abs().log10() / 3.0).floor() as i32 * 3).clamp(-15, 9);
    let (_, prefix) = PREFIXES
        .iter()
        .find(|(e, _)| *e == exp3)
        .copied()
        .unwrap_or((0, ""));
    let mantissa = value / 10f64.powi(exp3);
    format!("{}{prefix}{symbol}", trim(mantissa, digits))
}

/// `significant` significant digits, without trailing zeros.
fn trim(value: f64, significant: i32) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let magnitude = value.abs().log10().floor() as i32 + 1;
    let decimals = (significant - magnitude).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::{Dimension, Quantity};

    fn interval(dim: Dimension, lo: f64, hi: f64) -> String {
        Quantity::interval(dim, lo, hi).unwrap().to_string()
    }

    #[test]
    fn points_use_engineering_prefixes() {
        assert_eq!(interval(Dimension::CURRENT, 8e-3, 8e-3), "8mA");
        assert_eq!(interval(Dimension::RESISTANCE, 300.0, 300.0), "300Ω");
        assert_eq!(interval(Dimension::RESISTANCE, 1e3, 1e3), "1kΩ");
        assert_eq!(interval(Dimension::CAPACITANCE, 1e-7, 1e-7), "100nF");
        assert_eq!(interval(Dimension::VOLTAGE, 3.3, 3.3), "3.3V");
        assert_eq!(interval(Dimension::VOLTAGE, 0.0, 0.0), "0V");
        assert_eq!(interval(Dimension::VOLTAGE, -2.5e-3, -2.5e-3), "-2.5mV");
        assert_eq!(interval(Dimension::NONE, 2.5, 2.5), "2.5");
        assert_eq!(interval(Dimension::VOLTAGE, 1.8, 2.2), "1.8V..2.2V");
    }

    #[test]
    fn what_cancellation_leaves_is_zero() {
        // The sums of a power tree leave a few thousandths of a femtoampere, or a number
        // so small it has hundreds of zeros; both are zero.
        for tiny in [7.41098e-300_f64, 3.3e-19, 1e-16, -2e-17] {
            let range = interval(Dimension::CURRENT, -0.137, tiny.max(-0.137 + 1e-9));
            assert_eq!(range, "-137mA..0A", "{tiny}");
            let range = interval(Dimension::CURRENT, tiny.min(0.0), 0.137);
            assert_eq!(range, "0A..137mA", "{tiny}");
        }
        assert_eq!(interval(Dimension::CURRENT, 1e-17, 1e-17), "0A");
        assert_eq!(interval(Dimension::CAPACITANCE, 0.5e-12, 0.5e-12), "500fF");
        assert_eq!(interval(Dimension::CURRENT, 1e-6, 1e-3), "1uA..1mA");
    }

    #[test]
    fn numbers_have_four_significant_digits_and_ranges_round_outward() {
        assert_eq!(
            interval(Dimension::VOLTAGE, 3.58464, 3.76509),
            "3.584V..3.766V"
        );
        assert_eq!(interval(Dimension::VOLTAGE, 3.135, 3.465), "3.135V..3.465V");
        // Rounding up past a prefix changes the prefix.
        assert_eq!(interval(Dimension::CURRENT, 0.5, 0.99996), "500mA..1A");
        assert_eq!(interval(Dimension::CURRENT, 0.123456, 0.123456), "123.5mA");
        assert_eq!(
            interval(Dimension::RESISTANCE, 12345.678, 12345.678),
            "12.35kΩ"
        );
        // A range narrower than four digits shows the digits that tell its ends apart.
        assert_eq!(
            interval(Dimension::VOLTAGE, 1.000001, 1.000004),
            "1.000001V..1.000004V"
        );
    }
}
