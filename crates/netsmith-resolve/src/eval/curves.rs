//! Curves (11 4.4; design 2.7): `linear` and `steps` read at a range, each point's y its own
//! atom; past the ends not given; and the breakpoints a split of the x atom starts at.
//!
//! - `steps { x1: y1, x2: y2 }` is `y1` up to and at `x1` and `y2` above it up to and at
//!   `x2`; above the last point it is not given (11 4.4.2). A read at a range is the hull of
//!   the steps it touches.
//! - `linear` is the line between each pair of points, and is not given below the first or
//!   above the last (11 4.4.3). On one segment the value at a fixed x is
//!   `(1 - t) * y1 + t * y2`, which reads each y once, and it is linear in `t`, so its range
//!   over the part of the x range inside the segment is the hull of the two ends: exact.
//! - A point whose x is itself a range (an expression, 11 4.4.5) has no fixed segment: a
//!   segment it bounds counts at its widest, and its value is the hull of its two ys, which
//!   holds the line wherever it runs.
//!
//! The bounds given are outer bounds; the inner bound of a value is the evaluator's, from the
//! points of the box (`eval/expr.rs`).

use netsmith_semantics::ir::CurveKind;

use crate::model::{Bounds, Iv, Val};

/// The curve of `kind` over `points` (each x and y) read at `x`: `Val::Num` where every value
/// of `x` is inside it, `Val::Partial` where some is past an end, `Val::Absent` where all are.
pub fn read(kind: CurveKind, points: &[(Bounds, Bounds)], x: &Bounds) -> Val {
    let x = x.outer;
    if points.is_empty() || x.lo.is_nan() || x.hi.is_nan() {
        return Val::Absent;
    }
    let (given, past) = match kind {
        CurveKind::Steps => steps(points, x),
        CurveKind::Linear => linear(points, x),
    };
    match given {
        None => Val::Absent,
        Some(outer) => {
            let num = Val::Num(Bounds { outer, inner: None });
            if past {
                Val::Partial(Box::new(num))
            } else {
                num
            }
        }
    }
}

/// The steps `x` touches, and whether some of `x` is above the last point.
fn steps(points: &[(Bounds, Bounds)], x: Iv) -> (Option<Iv>, bool) {
    let mut given: Option<Iv> = None;
    for (i, (xi, yi)) in points.iter().enumerate() {
        // Step `i` covers `(x[i-1], x[i]]`, the first from below every value.
        let above_prev = i == 0 || x.hi > points[i - 1].0.outer.lo;
        let up_to = x.lo <= xi.outer.hi;
        if above_prev && up_to {
            given = Some(given.map_or(yi.outer, |g| g.hull(yi.outer)));
        }
    }
    let last = points[points.len() - 1].0.outer;
    (given, x.hi > last.lo)
}

/// The segments `x` touches, and whether some of `x` is past an end.
fn linear(points: &[(Bounds, Bounds)], x: Iv) -> (Option<Iv>, bool) {
    let first = points[0].0.outer;
    let last = points[points.len() - 1].0.outer;
    let past = x.lo < first.hi || x.hi > last.lo;
    if points.len() == 1 {
        let inside = x.intersect(first).is_some();
        return (inside.then_some(points[0].1.outer), past);
    }
    let mut given: Option<Iv> = None;
    for pair in points.windows(2) {
        let ((x1, y1), (x2, y2)) = (&pair[0], &pair[1]);
        let (x1, x2, y1, y2) = (x1.outer, x2.outer, y1.outer, y2.outer);
        let Some(part) = x.intersect(Iv::new(x1.lo, x2.hi)) else {
            continue;
        };
        let value = if x1.is_point() && x2.is_point() && x1.lo < x2.lo {
            segment(x1.lo, x2.lo, y1, y2, part)
        } else {
            y1.hull(y2)
        };
        given = Some(given.map_or(value, |g| g.hull(value)));
    }
    (given, past)
}

/// The line from `(x1, y1)` to `(x2, y2)` over `part`, inside `x1..x2`: the hull of its value
/// at the two ends of `part`.
fn segment(x1: f64, x2: f64, y1: Iv, y2: Iv, part: Iv) -> Iv {
    let dx = Iv::point(x2) - Iv::point(x1);
    let at = |x: f64| {
        let t = (Iv::point(x) - Iv::point(x1))
            .checked_div(dx)
            .and_then(|t| t.intersect(Iv::new(0.0, 1.0)))
            .unwrap_or(Iv::new(0.0, 1.0));
        (Iv::point(1.0) - t) * y1 + t * y2
    };
    at(part.lo).hull(at(part.hi))
}

/// The x values a split of a read at `x` starts at: the curve's points inside `x`, rising,
/// each once.
pub fn breakpoints(points: &[(Bounds, Bounds)], x: &Bounds) -> Vec<f64> {
    let x = x.outer;
    let mut out: Vec<f64> = points
        .iter()
        .map(|(xi, _)| xi.outer.mid())
        .filter(|&b| x.lo < b && b < x.hi)
        .collect();
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}
