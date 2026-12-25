//! The rows near a pick (switch plan E, #1864): for each order a resolve picked a row of, the
//! other rows its filters leave (what the board states of the part's columns, the packages a
//! joined pin needs), nearest the row picked first, each with the cells it would change; and
//! the judgement of one of them in the pick's place. The editor's swap and `board swap` offer
//! them, and write the one chosen into the lock.
//!
//! - **Near.** A row's distance from the row picked is, over the columns both fill, `|ln(a /
//!   b)|` of the middles of two range cells of one sign (`|a - b| / max(|a|, |b|)` otherwise),
//!   and `1` for two other cells that differ; a cell one row fills and the other leaves empty
//!   is `1` too. The `.mpn` and `.manufacturer` columns are left out. Ties keep the order of
//!   preference ([`super::domains`]). A row with the picked row's identity is not offered.
//! - **Judged.** A row is judged by resolving the board again with the lock of the build, its
//!   order's pick changed to the row, and `locked: true` (13 4.6.3): every other choice stays,
//!   and a row that breaks a relation is the error of the locked choice that no longer works.

use netsmith_elaborate::model::{Board, OrderId};
use netsmith_semantics::Severity;
use netsmith_semantics::ir::Value;

use super::domains::domains;
use crate::model::{LockedPick, Pick, Resolved};
use crate::{Cx, Project, Work};

/// A row near the one picked for an order.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearby {
    pub order: OrderId,
    /// The row as the pick it would be.
    pub pick: Pick,
    /// The cells it would change, by column, as `(member, text)`: `("resistance", "297Ω..303Ω")`.
    pub changes: Vec<(String, String)>,
    /// How far it is from the row picked (the module's doc).
    pub distance: f64,
}

/// The rows near each pick of `resolved`, up to `k` an order, nearest first, by `OrderId`: an
/// order with no pick, or with no other row, has none. `project` is the one `resolved` was
/// resolved with.
pub fn nearby<'p>(project: &'p Project<'p>, resolved: &Resolved, k: usize) -> Vec<Vec<Nearby>> {
    let board = &resolved.elaborated.board;
    let mut cx = Cx::new(project, Work::default());
    let graph = crate::graph::build(
        &mut cx,
        board,
        resolved.elaborated.system.as_ref(),
        &resolved.pins,
    );
    let found = domains(&mut cx, board, &graph);
    let program = cx.program();
    let mut out = vec![Vec::new(); board.orders.len()];
    for picked in &resolved.picks {
        let domain = found.of(picked.order);
        let names = columns(program, board, picked.order);
        let mut near: Vec<Nearby> = domain
            .rows
            .iter()
            .filter(|row| {
                let (maker, mpn) = domain.identity(row);
                row.at != picked.row
                    && !(mpn.as_deref() == Some(picked.mpn.as_str())
                        && maker == picked.manufacturer)
            })
            .map(|row| {
                let mut distance = 0.0;
                let mut changes = Vec::new();
                for (j, name) in names.iter().enumerate() {
                    if Some(j) == domain.mpn || Some(j) == domain.manufacturer {
                        continue;
                    }
                    let (Some((member, ty)), now, then) = (
                        name,
                        picked.cells.get(j).and_then(Option::as_ref),
                        row.cells.get(j).and_then(Option::as_ref),
                    ) else {
                        continue;
                    };
                    let d = apart(now, then);
                    if d > 0.0 {
                        distance += d;
                        let text = match then {
                            Some(Value::Text(t)) => t.clone(),
                            Some(v) => netsmith_semantics::display::value(program, v, ty),
                            None => "(empty)".to_string(),
                        };
                        changes.push((member.clone(), text));
                    }
                }
                Nearby {
                    order: picked.order,
                    pick: domain.pick(row),
                    changes,
                    distance,
                }
            })
            .collect();
        // A stable sort: ties keep the order of preference.
        near.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        near.truncate(k);
        out[picked.order.index()] = near;
    }
    out
}

/// Whether the board of `resolved` holds with `near` in its order's place, every other choice
/// of the build kept: `Err` with the first error of the resolve, in its words.
pub fn judge_nearby<'p>(
    project: &'p Project<'p>,
    resolved: &Resolved,
    near: &Nearby,
) -> Result<(), String> {
    let lock = lock_with(resolved, near, None);
    let again = Project {
        checked: project.checked,
        prefs: project.prefs.clone(),
        lock: Some(&lock),
        locked: true,
    };
    let done = crate::resolve(&again, resolved.unit);
    if let Some(error) = done
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
    {
        return Err(error.message.clone());
    }
    match done.picks.iter().find(|p| p.order == near.order) {
        Some(p) if p.mpn == near.pick.mpn => Ok(()),
        _ => Err(format!(
            "the build picks another row than {}",
            near.pick.mpn
        )),
    }
}

/// The key the lock keeps the pick of `order` by: the path of its first instance
/// (`reg.output_cap` for a group).
pub fn order_key(resolved: &Resolved, order: OrderId) -> String {
    crate::lock::order_key(&resolved.elaborated.board, order)
}

/// The lock the build of `resolved` records, with `near` the pick of its order, held for
/// `held` when it is given.
pub fn lock_with(
    resolved: &Resolved,
    near: &Nearby,
    held: Option<&str>,
) -> crate::model::BoardLock {
    let mut lock = resolved.lock.clone();
    let key = order_key(resolved, near.order);
    let count = lock.picks.get(&key).and_then(|p| p.count);
    lock.picks.insert(
        key,
        LockedPick {
            manufacturer: near.pick.manufacturer.clone(),
            mpn: near.pick.mpn.clone(),
            count,
            held: held.map(str::to_string),
        },
    );
    lock
}

/// Each column of `order` by its member's name and type, where an instance of the order has a
/// value for it.
fn columns(
    program: &netsmith_semantics::Program,
    board: &Board,
    order: OrderId,
) -> Vec<Option<(String, netsmith_semantics::ir::Ty)>> {
    let order = &board.orders[order.index()];
    let width = order.columns.iter().map(Vec::len).max().unwrap_or(0);
    (0..width)
        .map(|j| {
            let slot = order
                .columns
                .iter()
                .find_map(|c| c.get(j).copied().flatten())?;
            let slot = board.slot(slot);
            let member = program.member(board.inst(slot.owner).def, slot.member);
            Some((member.name.clone(), slot.ty.clone()))
        })
        .collect()
}

/// How far apart two cells of one column are: `0` when they are the same.
fn apart(a: Option<&Value>, b: Option<&Value>) -> f64 {
    match (a, b) {
        (None, None) => 0.0,
        (Some(Value::Range(x)), Some(Value::Range(y))) => {
            let mid = |r: &netsmith_semantics::consts::ConstRange| match (r.lo, r.hi) {
                (Some(lo), Some(hi)) => Some((lo + hi) / 2.0),
                (Some(v), None) | (None, Some(v)) => Some(v),
                (None, None) => None,
            };
            match (mid(x), mid(y)) {
                (Some(p), Some(q)) if p == q => 0.0,
                (Some(p), Some(q)) if (p > 0.0 && q > 0.0) || (p < 0.0 && q < 0.0) => {
                    (p / q).ln().abs()
                }
                (Some(p), Some(q)) => (p - q).abs() / p.abs().max(q.abs()),
                _ if x == y => 0.0,
                _ => 1.0,
            }
        }
        (Some(x), Some(y)) if x == y => 0.0,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsmith_semantics::consts::ConstRange;

    fn range(lo: f64, hi: f64) -> Value {
        Value::Range(ConstRange {
            lo: Some(lo),
            hi: Some(hi),
        })
    }

    #[test]
    fn a_value_ten_percent_away_is_nearer_than_another_package() {
        let r330 = range(326.7, 333.3);
        let r300 = range(297.0, 303.0);
        let near = apart(Some(&r330), Some(&r300));
        assert!(near > 0.0 && near < 0.1, "{near}");
        let package = apart(
            Some(&Value::Text("0402".into())),
            Some(&Value::Text("0603".into())),
        );
        assert_eq!(package, 1.0);
        assert_eq!(apart(Some(&r330), Some(&r330.clone())), 0.0);
        assert_eq!(apart(Some(&r330), None), 1.0);
        // Temperatures below zero: a relative difference.
        let cold = apart(Some(&range(-55.0, -55.0)), Some(&range(-40.0, -40.0)));
        assert!(cold > 0.0 && cold < 1.0, "{cold}");
    }
}
