//! What the resolve worked out for a part and the source did not state: the capacitance in
//! use after the DC bias, the tolerance it chose, the ratings of the row it picked and the
//! row's identity, read from the resolve's settled ranges.

use netsmith_core::Sourced;
use netsmith_editor::api::{Range, Rating, Solved, SolvedRow, Tolerance};
use netsmith_semantics::units::Dim;

/// The `part`th part of the design the reset road built (by the design's order), which is
/// sourced as `source`, or `None` if there is nothing to say, read from the resolve of `trace`.
///
/// The part's value members are slots of the elaborated board, and each slot's range is the
/// one the resolve settled. A value counts as solved when no `&=` of its class states it: a
/// relation such as `.effective_capacitance >= 1uF`
/// bounds it without stating it. The row's catalog is the family catalog of the order the
/// resolve picked a row of for the part.
pub fn of_reset(
    trace: &netsmith_pipeline::ResetTrace,
    part: usize,
    source: &Sourced,
) -> Option<Solved> {
    use netsmith_elaborate::model::{OrderRowsRef, Slotted};

    let inst_id = *trace.origins.get(part)?;
    let resolved = &trace.resolved;
    let board = &resolved.elaborated.board;
    let inst = board.inst(inst_id);
    let def = trace.checked.program.def(inst.def);
    // Each value member by its name, with its unit and the range the resolve settled for it,
    // when the source did not state it.
    let values: Vec<(&str, Dim, Range)> = def
        .members
        .iter()
        .zip(&inst.members)
        .filter_map(|(member, slotted)| {
            let Slotted::Value(slot) = slotted else {
                return None;
            };
            let slot_info = board.slot(*slot);
            if !board.class(slot_info.class).narrowings.is_empty() {
                return None;
            }
            let dim = dimension_of(&slot_info.ty)?;
            let bounds = *resolved.values.get(slot.index())?;
            let range = netsmith_pipeline::power::reset::settled_range(dim, bounds)?;
            Some((member.name.as_str(), dim, range))
        })
        .collect();
    let derived = |name: &str| {
        values
            .iter()
            .find(|(n, _, _)| *n == name)
            .map(|(_, d, r)| (*d, r.clone()))
    };

    let effective_capacitance = derived("effective_capacitance").map(|(_, r)| r);
    let bias = effective_capacitance
        .as_ref()
        .and(derived("bias"))
        .map(|(_, r)| r);
    let tolerance = [
        ("resistance", Dim::OHM),
        ("capacitance", Dim::FARAD),
        ("inductance", Dim::HENRY),
    ]
    .into_iter()
    .find_map(|(name, dim)| derived(name).filter(|(d, _)| *d == dim))
    .and_then(|(_, r)| tolerance_of(&r));
    let ratings: Vec<Rating> = values
        .iter()
        .filter(|(name, dim, _)| {
            (name.starts_with("max_")
                || name.starts_with("rated_")
                || *name == "saturation_current")
                && [Dim::VOLT, Dim::AMPERE, Dim::WATT].contains(dim)
        })
        .map(|(name, _, range)| Rating {
            name: (*name).to_string(),
            range: range.clone(),
        })
        .collect();
    let catalog = resolved.picks.iter().find_map(|pick| {
        let order = board.orders.get(pick.order.index())?;
        match &order.rows {
            OrderRowsRef::Catalog(family) if order.insts.contains(&inst_id) => Some(family.clone()),
            _ => None,
        }
    });
    finish(
        effective_capacitance,
        bias,
        tolerance,
        ratings,
        catalog,
        source,
    )
}

/// The unit of a value member's type, a quantity's or an optional quantity's.
fn dimension_of(ty: &netsmith_semantics::ir::Ty) -> Option<Dim> {
    use netsmith_semantics::ir::Ty;
    match ty {
        Ty::Quantity(q) => Some(q.dim),
        Ty::Optional(inner) => dimension_of(inner),
        _ => None,
    }
}

/// The card from what was solved, with the row of `source`; `None` when it is empty.
fn finish(
    effective_capacitance: Option<Range>,
    bias: Option<Range>,
    tolerance: Option<Tolerance>,
    ratings: Vec<Rating>,
    catalog: Option<String>,
    source: &Sourced,
) -> Option<Solved> {
    let row =
        (catalog.is_some() || source.sku.is_some() || source.mpn.is_some()).then(|| SolvedRow {
            catalog,
            mpn: source.mpn.clone(),
            sku: source.sku.clone(),
            library: source.library.map(|l| l.to_string()),
            generic: source.is_generic(),
        });
    let solved = Solved {
        effective_capacitance,
        bias,
        tolerance,
        ratings: (!ratings.is_empty()).then_some(ratings),
        row,
    };
    (solved.effective_capacitance.is_some()
        || solved.tolerance.is_some()
        || solved.ratings.is_some()
        || solved.row.is_some())
    .then_some(solved)
}

/// Half the range over its middle, as a percentage; none for a point or a range that
/// reaches zero or below.
fn tolerance_of(r: &Range) -> Option<Tolerance> {
    if r.lo == r.hi || r.lo <= 0.0 || !r.lo.is_finite() || !r.hi.is_finite() {
        return None;
    }
    let percent = (r.hi - r.lo) / (r.hi + r.lo) * 100.0;
    let percent = (percent * 1000.0).round() / 1000.0;
    Some(Tolerance {
        percent,
        text: format!("+/- {percent}%"),
    })
}
