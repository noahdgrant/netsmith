//! What the solver worked out for a part and the source did not state: the capacitance in
//! use after the DC bias, the tolerance it chose, the ratings of the row it picked and the
//! row's identity. Read from the solved model, as the power tree is; on the reset road, from
//! the resolve's settled ranges ([`of_reset`]).

use netsmith_check::{Domain, InstId, Member, Model};
use netsmith_design::Sourced;
use netsmith_editor::api::{Range, Rating, Solved, SolvedRow, Tolerance};
use netsmith_quantity::{Dimension, Quantity};

/// The part `inst`, which is sourced as `source`, or `None` if there is nothing to say.
pub fn of(model: &Model, inst: InstId, source: &Sourced) -> Option<Solved> {
    let fields: Vec<(&str, &netsmith_check::Field)> = model
        .instance(inst)
        .children
        .iter()
        .filter_map(|(name, member)| match member {
            Member::Field(f) => Some((name.as_str(), model.field(*f))),
            _ => None,
        })
        .collect();
    // A settled quantity the source did not state: the solver or the catalog row gave it.
    let derived = |name: &str| -> Option<Quantity> {
        let (_, field) = fields.iter().find(|(n, _)| *n == name)?;
        match &field.domain {
            Domain::Quantity(q) if field.narrowed_at.is_empty() => Some(*q),
            _ => None,
        }
    };

    let effective_capacitance = derived("effective_capacitance");
    let bias = effective_capacitance.and(derived("bias"));
    let tolerance = [
        ("resistance", Dimension::RESISTANCE),
        ("capacitance", Dimension::CAPACITANCE),
        ("inductance", Dimension::INDUCTANCE),
    ]
    .into_iter()
    .find_map(|(name, dim)| derived(name).filter(|q| q.dim() == dim))
    .and_then(|q| tolerance_of(&q));
    let ratings: Vec<Rating> = fields
        .iter()
        .filter(|(name, _)| {
            name.starts_with("max_") || name.starts_with("rated_") || *name == "saturation_current"
        })
        .filter_map(|(name, _)| {
            let q = derived(name)?;
            [Dimension::VOLTAGE, Dimension::CURRENT, Dimension::POWER]
                .contains(&q.dim())
                .then(|| Rating {
                    name: (*name).to_string(),
                    range: range_of(&q),
                })
        })
        .collect();
    let catalog = model
        .instance(inst)
        .catalog
        .as_ref()
        .map(|c| c.name.clone());
    finish(
        effective_capacitance,
        bias,
        tolerance,
        ratings,
        catalog,
        source,
    )
}

/// The `part`th part of the design the reset road built (by the design's order), which is
/// sourced as `source`, or `None` if there is nothing to say: the same values as [`of`], read
/// from the resolve of `trace`.
///
/// The part's value members are slots of the elaborated board, and each slot's range is the
/// one the resolve settled. A value counts as solved when no `&=` of its class states it (as
/// the old road's `narrowed_at` is empty): a relation such as `.effective_capacitance >= 1uF`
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
    // Each value member by its name, with the quantity the resolve settled for it, when the
    // source did not state it.
    let values: Vec<(&str, Quantity)> = def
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
            let q = netsmith_pipeline::power::reset::quantity(dim, bounds)?;
            Some((member.name.as_str(), q))
        })
        .collect();
    let derived = |name: &str| values.iter().find(|(n, _)| *n == name).map(|(_, q)| *q);

    let effective_capacitance = derived("effective_capacitance");
    let bias = effective_capacitance.and(derived("bias"));
    let tolerance = [
        ("resistance", Dimension::RESISTANCE),
        ("capacitance", Dimension::CAPACITANCE),
        ("inductance", Dimension::INDUCTANCE),
    ]
    .into_iter()
    .find_map(|(name, dim)| derived(name).filter(|q| q.dim() == dim))
    .and_then(|q| tolerance_of(&q));
    let ratings: Vec<Rating> = values
        .iter()
        .filter(|(name, q)| {
            (name.starts_with("max_")
                || name.starts_with("rated_")
                || *name == "saturation_current")
                && [Dimension::VOLTAGE, Dimension::CURRENT, Dimension::POWER].contains(&q.dim())
        })
        .map(|(name, q)| Rating {
            name: (*name).to_string(),
            range: range_of(q),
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

/// The quantity kind of a value member's type, for the dimensions the card shows.
fn dimension_of(ty: &netsmith_semantics::ir::Ty) -> Option<Dimension> {
    use netsmith_semantics::ir::Ty;
    use netsmith_semantics::units::Dim;
    let q = match ty {
        Ty::Quantity(q) => q,
        Ty::Optional(inner) => return dimension_of(inner),
        _ => return None,
    };
    [
        (Dim::VOLT, Dimension::VOLTAGE),
        (Dim::AMPERE, Dimension::CURRENT),
        (Dim::WATT, Dimension::POWER),
        (Dim::OHM, Dimension::RESISTANCE),
        (Dim::FARAD, Dimension::CAPACITANCE),
        (Dim::HENRY, Dimension::INDUCTANCE),
    ]
    .into_iter()
    .find_map(|(dim, out)| (q.dim == dim).then_some(out))
}

/// The card from what was solved, with the row of `source`; `None` when it is empty.
fn finish(
    effective_capacitance: Option<Quantity>,
    bias: Option<Quantity>,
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
            generic: source.generic.is_some(),
        });
    let solved = Solved {
        effective_capacitance: effective_capacitance.as_ref().map(range_of),
        bias: bias.as_ref().map(range_of),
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

fn range_of(q: &Quantity) -> Range {
    // An open end (`lo..`) is the largest number there is, so the JSON stays numbers; `text`
    // shows it as it is written.
    Range {
        lo: q.lo().max(f64::MIN),
        hi: q.hi().min(f64::MAX),
        text: q.to_string(),
    }
}

/// Half the range over its middle, as a percentage; none for a point or a range that
/// reaches zero or below.
fn tolerance_of(q: &Quantity) -> Option<Tolerance> {
    if q.is_point() || q.lo() <= 0.0 || !q.is_bounded() {
        return None;
    }
    let percent = (q.hi() - q.lo()) / (q.hi() + q.lo()) * 100.0;
    let percent = (percent * 1000.0).round() / 1000.0;
    Some(Tolerance {
        percent,
        text: format!("+/- {percent}%"),
    })
}
