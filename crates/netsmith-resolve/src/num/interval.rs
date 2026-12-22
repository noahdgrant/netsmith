//! Interval arithmetic rounded outward (01 4.1–4.4; design 2.3, 4.6; ADR 0150): each
//! operation's ends are moved out by one unit in the last place, `ln` and `exp` by four, so an
//! interval always holds the exact value. An open end is an infinity, and zero times an open
//! end is zero (01 4.2). A division by a range that holds zero has no interval.
//!
//! - A sum or a difference is rounded only where it is inexact: the error of each end is
//!   found exactly (Knuth's two-sum, `+` and `-` alone), and an end moves out by its one ulp
//!   only when the exact value lies outside it. So `1 + 2` is `3` and stays a point, and a
//!   formula of exact sums stays exact.
//! - A product and a quotient are rounded the same way: Dekker's two-product (`+ - ×`
//!   alone) finds each end's error, so an exact product (`2 * 3`) is not moved. Near
//!   overflow or underflow, where the error cannot be found, the end moves out both ways.
//!   `sqrt` moves an end out unless it squares back exactly. A zero, an infinity and a
//!   negation are exact.
//! - `ln` and `exp` move each end out by four ulps: their libraries are accurate to an ulp or
//!   two, so the bound holds on every platform (ADR 0150, cost).
//! - An infinite end stays infinite: an open end is not a large number (01 4.2), and an end
//!   that overflows to an infinity is moved back to the largest finite number only where that
//!   still holds the exact value.
//!
//! Every operation is IEEE `+ − × ÷ sqrt` and comparison, with no fused multiply-add, so the
//! bits are the same on every target (design 4.6).

use std::ops::{Add, Mul, Neg, Sub};

use crate::model::Iv;

/// The ulps an end of `ln` and `exp` moves out (ADR 0150).
pub(crate) const LIBM_ULPS: u32 = 4;

/// `x` moved down by one ulp; minus infinity stays (an open end).
fn down(x: f64) -> f64 {
    if x == f64::NEG_INFINITY || x.is_nan() {
        x
    } else {
        x.next_down()
    }
}

/// `x` moved up by one ulp; infinity stays (an open end).
fn up(x: f64) -> f64 {
    if x == f64::INFINITY || x.is_nan() {
        x
    } else {
        x.next_up()
    }
}

/// `x` moved down by `n` ulps.
fn down_by(x: f64, n: u32) -> f64 {
    (0..n).fold(x, |x, _| down(x))
}

/// `x` moved up by `n` ulps.
fn up_by(x: f64, n: u32) -> f64 {
    (0..n).fold(x, |x, _| up(x))
}

/// `a + b` with its rounding error (Knuth's two-sum): `s + e` is the exact sum. The error is
/// zero when the sum is exact, or when an operand is infinite.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    if !s.is_finite() {
        return (s, 0.0);
    }
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    (s, e)
}

/// The low end of `a + b`: the sum, moved down only when the exact sum is below it.
fn add_lo(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY || b == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    let (s, e) = two_sum(a, b);
    if s == f64::INFINITY && a.is_finite() && b.is_finite() {
        // An overflow: the exact sum is above the largest number.
        return f64::MAX;
    }
    if e < 0.0 { down(s) } else { s }
}

/// The high end of `a + b`: the sum, moved up only when the exact sum is above it.
fn add_hi(a: f64, b: f64) -> f64 {
    if a == f64::INFINITY || b == f64::INFINITY {
        return f64::INFINITY;
    }
    let (s, e) = two_sum(a, b);
    if s == f64::NEG_INFINITY && a.is_finite() && b.is_finite() {
        return f64::MIN;
    }
    if e > 0.0 { up(s) } else { s }
}

/// Where the exact value of an end lies against the number computed for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Err {
    /// It is the number.
    Exact,
    /// It is above the number.
    Above,
    /// It is below the number.
    Below,
    /// Either side, within an ulp.
    Unknown,
}

impl Err {
    fn of(e: f64) -> Err {
        if e > 0.0 {
            Err::Above
        } else if e < 0.0 {
            Err::Below
        } else {
            Err::Exact
        }
    }
}

/// Beyond this a Dekker split could overflow; such products are rounded both ways.
const SPLIT_LIMIT: f64 = 1e300;
/// Below this a product's error could underflow; such products are rounded both ways.
const TINY: f64 = 1e-290;

/// Dekker's split of `a` into two halves of 26 bits each, `a == hi + lo` exactly.
fn split(a: f64) -> (f64, f64) {
    let c = 134_217_729.0 * a; // 2^27 + 1
    let hi = c - (c - a);
    (hi, a - hi)
}

/// `a * b` with its rounding error (Dekker's two-product, with `+ - ×` alone): `p + e` is
/// the exact product, for finite operands far from overflow and underflow.
fn two_product(a: f64, b: f64) -> Option<(f64, f64)> {
    let p = a * b;
    let big = a.abs() > SPLIT_LIMIT || b.abs() > SPLIT_LIMIT || p.abs() > SPLIT_LIMIT;
    if !p.is_finite() || big || p.abs() < TINY {
        return None;
    }
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    let e = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
    Some((p, e))
}

/// `a * b` at one end: zero times anything, an open end too, is zero (01 4.2), and a product
/// with an infinity is that infinity with the product's sign.
fn times(a: f64, b: f64) -> (f64, Err) {
    if a == 0.0 || b == 0.0 {
        return (0.0, Err::Exact);
    }
    if a.is_infinite() || b.is_infinite() {
        return (a * b, Err::Exact);
    }
    match two_product(a, b) {
        Some((p, e)) => (p, Err::of(e)),
        None => (a * b, Err::Unknown),
    }
}

/// The quotient `a / b` at one end: zero over anything nonzero is zero, a finite number over
/// an infinity is zero, and an infinity over a finite number keeps its sign. `inf / inf` is
/// either `0` or an infinity, so it is given as both.
fn quotient(a: f64, b: f64) -> [(f64, Err); 2] {
    if a == 0.0 {
        return [(0.0, Err::Exact); 2];
    }
    match (a.is_infinite(), b.is_infinite()) {
        (false, true) => [(0.0, Err::Exact); 2],
        (true, false) => [(a / b, Err::Exact); 2],
        (true, true) => {
            let sign = a.signum() * b.signum();
            [(0.0, Err::Exact), (f64::INFINITY * sign, Err::Exact)]
        }
        (false, false) => {
            let q = a / b;
            // The remainder `a - q * b` is a number, found exactly; the exact quotient is
            // `q + r / b`.
            let err = match two_product(q, b) {
                Some((p, e)) => {
                    let r = (a - p) - e;
                    Err::of(r * b.signum())
                }
                None => Err::Unknown,
            };
            [(q, err); 2]
        }
    }
}

/// The hull of candidate ends, each moved out by one ulp on the side its exact value may be.
fn fold_ends(candidates: impl IntoIterator<Item = (f64, Err)>) -> Iv {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for (x, err) in candidates {
        let l = match err {
            Err::Below | Err::Unknown => down(x),
            Err::Exact | Err::Above => x,
        };
        let h = match err {
            Err::Above | Err::Unknown => up(x),
            Err::Exact | Err::Below => x,
        };
        lo = lo.min(l);
        hi = hi.max(h);
    }
    Iv { lo, hi }
}

impl Iv {
    /// `lo..hi`.
    pub fn new(lo: f64, hi: f64) -> Iv {
        Iv { lo, hi }
    }

    /// One value.
    pub fn point(x: f64) -> Iv {
        Iv { lo: x, hi: x }
    }

    /// `lo..`, with an open high end.
    pub fn at_least(lo: f64) -> Iv {
        Iv {
            lo,
            hi: f64::INFINITY,
        }
    }

    /// `..hi`, with an open low end.
    pub fn at_most(hi: f64) -> Iv {
        Iv {
            lo: f64::NEG_INFINITY,
            hi,
        }
    }

    /// Whether its ends are equal.
    pub fn is_point(self) -> bool {
        self.lo == self.hi
    }

    /// Whether `x` is in it.
    pub fn contains(self, x: f64) -> bool {
        self.lo <= x && x <= self.hi
    }

    /// Whether every value of `other` is in it.
    pub fn encloses(self, other: Iv) -> bool {
        self.lo <= other.lo && other.hi <= self.hi
    }

    /// Whether zero is in it.
    pub fn holds_zero(self) -> bool {
        self.contains(0.0)
    }

    /// `hi - lo`, rounded up; infinite when an end is open.
    pub fn width(self) -> f64 {
        if self.lo.is_infinite() || self.hi.is_infinite() {
            return f64::INFINITY;
        }
        add_hi(self.hi, -self.lo)
    }

    /// The centre, `(lo + hi) / 2`, as one number (not rounded outward: for picking points
    /// and splitting, never for a bound). An open end gives the finite end, or zero.
    pub fn mid(self) -> f64 {
        match (self.lo.is_finite(), self.hi.is_finite()) {
            (true, true) => self.lo / 2.0 + self.hi / 2.0,
            (true, false) => self.lo,
            (false, true) => self.hi,
            (false, false) => 0.0,
        }
    }

    /// `self / divisor`; `None` when the divisor holds zero (01: `the divisor 0A..1A
    /// includes zero`).
    pub fn checked_div(self, divisor: Iv) -> Option<Iv> {
        if divisor.holds_zero() {
            return None;
        }
        let mut ends = Vec::with_capacity(8);
        for a in [self.lo, self.hi] {
            for b in [divisor.lo, divisor.hi] {
                ends.extend(quotient(a, b));
            }
        }
        Some(fold_ends(ends))
    }

    /// The smallest interval that holds both.
    pub fn hull(self, other: Iv) -> Iv {
        Iv {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    /// What both hold; `None` when they share no value.
    pub fn intersect(self, other: Iv) -> Option<Iv> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        (lo <= hi).then_some(Iv { lo, hi })
    }

    /// `|x|`, exact.
    pub fn abs(self) -> Iv {
        if self.lo >= 0.0 {
            self
        } else if self.hi <= 0.0 {
            -self
        } else {
            Iv {
                lo: 0.0,
                hi: (-self.lo).max(self.hi),
            }
        }
    }

    /// `sqrt(x)` over the part of `x` at or above zero, each end moved out unless it is
    /// exact; `None` when no part is.
    pub fn sqrt(self) -> Option<Iv> {
        if self.hi < 0.0 {
            return None;
        }
        // The root's error, from the exact square: `x - r * r` has the sign of `sqrt(x) - r`.
        let root = |x: f64| -> (f64, Err) {
            let r = x.sqrt();
            if x == 0.0 || x.is_infinite() {
                return (r, Err::Exact);
            }
            match two_product(r, r) {
                Some((p, e)) => (r, Err::of((x - p) - e)),
                None => (r, Err::Unknown),
            }
        };
        let lo = fold_ends([root(self.lo.max(0.0))]).lo.max(0.0);
        let hi = fold_ends([root(self.hi)]).hi;
        Some(Iv { lo, hi })
    }

    /// `ln(x)` over the part of `x` above zero, each end four ulps out; `None` when none is.
    /// A range that reaches zero has an open low end.
    pub fn ln(self) -> Option<Iv> {
        if self.hi <= 0.0 {
            return None;
        }
        let lo = if self.lo <= 0.0 {
            f64::NEG_INFINITY
        } else {
            down_by(self.lo.ln(), LIBM_ULPS)
        };
        let hi = up_by(self.hi.ln(), LIBM_ULPS);
        Some(Iv { lo, hi })
    }

    /// `exp(x)`, each end four ulps out, never below zero.
    pub fn exp(self) -> Iv {
        let lo = if self.lo == f64::NEG_INFINITY {
            0.0
        } else {
            down_by(self.lo.exp(), LIBM_ULPS).max(0.0)
        };
        let hi = up_by(self.hi.exp(), LIBM_ULPS);
        Iv { lo, hi }
    }

    /// The least of two values, each over its range: `min lo .. min hi` (10 4.2.3).
    pub fn min_of(self, other: Iv) -> Iv {
        Iv {
            lo: self.lo.min(other.lo),
            hi: self.hi.min(other.hi),
        }
    }

    /// The greatest of two values: `max lo .. max hi`.
    pub fn max_of(self, other: Iv) -> Iv {
        Iv {
            lo: self.lo.max(other.lo),
            hi: self.hi.max(other.hi),
        }
    }
}

impl Add for Iv {
    type Output = Iv;

    fn add(self, other: Iv) -> Iv {
        Iv {
            lo: add_lo(self.lo, other.lo),
            hi: add_hi(self.hi, other.hi),
        }
    }
}

impl Sub for Iv {
    type Output = Iv;

    fn sub(self, other: Iv) -> Iv {
        self + -other
    }
}

impl Mul for Iv {
    type Output = Iv;

    fn mul(self, other: Iv) -> Iv {
        let mut ends = Vec::with_capacity(4);
        for a in [self.lo, self.hi] {
            for b in [other.lo, other.hi] {
                ends.push(times(a, b));
            }
        }
        fold_ends(ends)
    }
}

impl Neg for Iv {
    type Output = Iv;

    fn neg(self) -> Iv {
        Iv {
            lo: -self.hi,
            hi: -self.lo,
        }
    }
}
