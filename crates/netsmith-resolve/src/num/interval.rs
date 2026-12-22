//! Interval arithmetic rounded outward (01 4.1–4.4; design 2.3, 4.6): each operation's ends
//! are moved out by one unit in the last place, `ln` and `exp` by four, so an interval always
//! holds the exact value. An open end is an infinity, and zero times an open end is zero (01
//! 4.2). A division by a range that holds zero has no interval.
//!
//! This file belongs to P1 (wave B). The stubs are its entry points, with their final
//! signatures. Until P1 fills them each gives [`Iv::ENTIRE`], which is sound (wider, never
//! narrower).

use std::ops::{Add, Mul, Neg, Sub};

use crate::model::Iv;

#[allow(dead_code)] // P1 fills these, and the evaluator (P1, P3) and DC (P6) call them
impl Iv {
    /// `lo..hi`.
    pub fn new(lo: f64, hi: f64) -> Iv {
        Iv { lo, hi }
    }

    /// One value.
    pub fn point(x: f64) -> Iv {
        Iv { lo: x, hi: x }
    }

    /// `self / divisor`; `None` when the divisor holds zero (01: `the divisor 0A..1A
    /// includes zero`).
    pub fn checked_div(self, _divisor: Iv) -> Option<Iv> {
        Some(Iv::ENTIRE)
    }

    /// The smallest interval that holds both.
    pub fn hull(self, _other: Iv) -> Iv {
        Iv::ENTIRE
    }

    /// What both hold; `None` when they share no value.
    pub fn intersect(self, _other: Iv) -> Option<Iv> {
        Some(Iv::ENTIRE)
    }
}

impl Add for Iv {
    type Output = Iv;

    fn add(self, _other: Iv) -> Iv {
        Iv::ENTIRE
    }
}

impl Sub for Iv {
    type Output = Iv;

    fn sub(self, _other: Iv) -> Iv {
        Iv::ENTIRE
    }
}

impl Mul for Iv {
    type Output = Iv;

    fn mul(self, _other: Iv) -> Iv {
        Iv::ENTIRE
    }
}

impl Neg for Iv {
    type Output = Iv;

    fn neg(self) -> Iv {
        Iv::ENTIRE
    }
}
