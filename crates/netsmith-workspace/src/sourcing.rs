//! The bill of materials: the sourcing the design stage made, grouped as `bom.csv` is, with what the
//! catalog records about each part and what the supply provider says about its price and
//! stock (ADR 0047). A generic part is first resolved to the catalog row that stands for it.
//! A price or stock nobody can give is unknown, and the line says why.

use netsmith_core::Assembly;
use netsmith_editor::{
    ApiError,
    api::{Bom, BomLine},
};
use netsmith_solve::Catalogs;

use super::analysis::BoardData;
use netsmith_catalog::refresh;
use netsmith_catalog::supply::{Channel, Lookup, PartKey, Quote, Supply};
use netsmith_core::Sourced;
use netsmith_pipeline::BuildPolicy;
use netsmith_pipeline::resolve::{Unresolved, resolve_generics};

/// What the note of the bill of materials says of a run with `--offline` (issue #803).
pub const OFFLINE_NOTE: &str = "Offline (--offline): no supplier was asked, so stock and price are not checked now; a price shown is an answer kept earlier or the project's own file, with the day it was read.";

/// Parts that are the same kind, value, package and number go on one line. `old` is the old
/// road's catalogs, for a board the old road built: its generic parts are resolved against them,
/// and a catalog row's own price and stock cells are the last resort for a price. The
/// language's road resolves every part before the design, and its catalogs have no such cells.
pub fn bom(
    data: &BoardData,
    policy: &BuildPolicy,
    old: Option<&Catalogs>,
    supply: &Supply,
    today: &str,
    own_catalogs: Vec<String>,
) -> Result<Bom, ApiError> {
    let built = &data.built;
    let libraries = data.libraries()?;
    let mut lines: Vec<BomLine> = Vec::new();
    let (sourcing, unresolved) = resolved(&built.sourcing, old);
    // A part with `.assembly` `none` is on no bill of materials, unless it is a part that is
    // not fitted (issue #1273), which is a `DNP` line.
    for (part, source) in built
        .design
        .parts
        .iter()
        .zip(&sourcing)
        .filter(|(_, s)| s.assembly != Assembly::None || s.not_fitted.is_some())
    {
        let value = match &source.not_fitted {
            Some(dnp) => netsmith_fabricate::fab::dnp_comment(&source.value, dnp),
            None => source.value.clone(),
        };
        // A part that is not fitted has no number to buy, and nothing to price.
        let (sku, channel) = match source.not_fitted {
            Some(_) => (None, None),
            None => (
                source.sku.clone(),
                source.channel.map(|c| c.word().to_string()),
            ),
        };
        let consigned = source.assembly == Assembly::Consigned;
        let footprint = libraries
            .mapping
            .map_part(&part.path, &source.kind, source.package.as_deref())
            .ok()
            .map(|m| {
                m.footprint
                    .rsplit(':')
                    .next()
                    .unwrap_or(&m.footprint)
                    .to_string()
            });
        // The generic a picked provider stands for (ADR 0068), for a part that is a use itself.
        // Every capacitor of a bank stands for it: the capacitors of a bank of two or more are `x[0]`, `x[1]` of the use.
        let via = built
            .providers
            .iter()
            .find(|p| p.path == part.path)
            .or_else(|| {
                built
                    .providers
                    .iter()
                    .find(|p| p.path == use_path(&part.path))
            })
            .map(|p| p.generic.clone())
            .filter(|generic| *generic != source.kind);
        let existing = lines.iter_mut().find(|l| {
            l.via == via
                && l.value == value
                && l.footprint == footprint
                && l.sku == sku
                && l.channel == channel
                && l.kind == source.kind
                && l.hand_solder == (source.assembly == Assembly::Hand)
                && l.consigned == consigned
        });
        match existing {
            Some(line) => {
                line.designators.push(part.refdes.clone());
                line.quantity += 1;
            }
            None => {
                lines.push(BomLine {
                    designators: vec![part.refdes.clone()],
                    quantity: 1,
                    value,
                    kind: source.kind.clone(),
                    package: source.package.clone(),
                    footprint,
                    sku,
                    channel,
                    manufacturer: source.manufacturer.clone(),
                    mpn: source.mpn.clone(),
                    library: source.library.map(|l| l.to_string()),
                    unit_usd: None,
                    line_usd: None,
                    stock: None,
                    date: None,
                    age_days: None,
                    stale: false,
                    supply: None,
                    unknown: None,
                    unresolved: unresolved
                        .iter()
                        .find(|u| u.refdes == part.refdes)
                        .and_then(|u| Some(u.checked(&built.old.rechecks, old?))),
                    hand_solder: source.assembly == Assembly::Hand,
                    consigned,
                    via,
                });
            }
        }
    }
    for line in &mut lines {
        line.designators.sort_by_key(|d| designator_key(d));
        price(line, old, supply, today);
    }
    lines.sort_by_key(|l| designator_key(&l.designators[0]));
    let dnp: std::collections::HashSet<&str> = built
        .design
        .features
        .not_fitted
        .iter()
        .map(|n| n.refdes.as_str())
        .collect();
    let (not_fitted, lines): (Vec<_>, Vec<_>) = lines
        .into_iter()
        .partition(|l| l.designators.iter().any(|d| dnp.contains(d.as_str())));
    let (hand, lines): (Vec<_>, Vec<_>) = lines.into_iter().partition(|l| l.hand_solder);
    let total_usd = {
        let priced: Vec<f64> = lines.iter().filter_map(|l| l.line_usd).collect();
        (!priced.is_empty()).then(|| priced.iter().sum())
    };
    let unpriced = lines
        .iter()
        .filter(|l| l.unit_usd.is_none() && (l.sku.is_some() || l.unresolved.is_some()))
        .count();
    let mut note = String::from(
        "Price and stock come from the supply provider the project configures ([supply] in \
         netsmith.toml), cached with the time they were read. Where no provider has the part, \
         a catalog row's own price, stock and date cells (JLCPCB's numbers, entered by hand) \
         are used if it has them; otherwise they are unknown: nothing guesses them, and an \
         unknown stock is not 0. They move, so check the supplier before ordering. JLCPCB \
         assembly stock and LCSC retail stock differ; each line says which one it shows. \
         \"Check parts against LCSC\" only verifies each row's manufacturer's number and \
         package against LCSC's record and never writes a price or stock. \
         The total is for one board, without the feeder fee JLCPCB charges for each Extended \
         part and without shipping.",
    );
    if supply.is_offline() {
        note.push_str(&format!(" {OFFLINE_NOTE}"));
    }
    if unpriced > 0 {
        note.push_str(&format!(
            " The total leaves out {unpriced} line{} with no known price.",
            if unpriced == 1 { "" } else { "s" }
        ));
    }
    let mut not_fitted = not_fitted;
    not_fitted.extend(alternate_lines(
        data,
        old,
        supply,
        today,
        &libraries.mapping,
    ));
    Ok(Bom {
        board: built.label(),
        lines,
        hand,
        not_fitted,
        total_usd,
        note,
        stale_after_days: refresh::STALE_DAYS,
        catalogs: own_catalogs,
        swaps: swaps(data, policy),
    })
}

/// The designators whose part has rows near its pick, which the swap offers, on the reset road
/// (#1864); none on the old road, where the swap is the unresolved lines'.
fn swaps(data: &BoardData, policy: &BuildPolicy) -> Vec<String> {
    let Some(trace) = data.built.trace.reset() else {
        return Vec::new();
    };
    let resolved = &trace.resolved;
    let project = netsmith_resolve::Project {
        checked: &trace.checked,
        prefs: netsmith_pipeline::reset::preferences(policy),
        lock: Some(&resolved.lock),
        locked: false,
    };
    let near = netsmith_resolve::nearby(&project, resolved, 1);
    let orders = &resolved.elaborated.board.orders;
    data.built
        .design
        .parts
        .iter()
        .zip(&trace.origins)
        .filter(|(_, inst)| {
            orders
                .iter()
                .position(|o| o.insts.contains(inst))
                .is_some_and(|o| near.get(o).is_some_and(|rows| !rows.is_empty()))
        })
        .map(|(part, _)| part.refdes.clone())
        .collect()
}

/// The lines of the parts that are not fitted (DNP): each alternate of the board (issue 1312), on
/// the designator of the part it may take the place of, with what its sourcing says.
fn alternate_lines(
    data: &BoardData,
    old: Option<&Catalogs>,
    supply: &Supply,
    today: &str,
    mapping: &netsmith_kicad::Mapping,
) -> Vec<BomLine> {
    let built = &data.built;
    let sourcing: Vec<_> = built
        .alternates
        .iter()
        .map(|a| a.sourcing.clone())
        .collect();
    let (sourcing, unresolved) = resolved(&sourcing, old);
    let mut lines: Vec<BomLine> = built
        .alternates
        .iter()
        .zip(&sourcing)
        .map(|(alternate, source)| {
            let footprint = mapping
                .map_part(&alternate.path, &source.kind, source.package.as_deref())
                .ok()
                .map(|m| {
                    m.footprint
                        .rsplit(':')
                        .next()
                        .unwrap_or(&m.footprint)
                        .to_string()
                });
            let mut line = BomLine {
                designators: vec![alternate.refdes.clone()],
                quantity: 1,
                value: source.value.clone(),
                kind: source.kind.clone(),
                package: source.package.clone(),
                footprint,
                sku: source.sku.clone(),
                channel: source.channel.map(|c| c.word().to_string()),
                manufacturer: source.manufacturer.clone(),
                mpn: source.mpn.clone(),
                library: source.library.map(|l| l.to_string()),
                unit_usd: None,
                line_usd: None,
                stock: None,
                date: None,
                age_days: None,
                stale: false,
                supply: None,
                unknown: None,
                unresolved: unresolved
                    .iter()
                    .find(|u| u.refdes == source.refdes)
                    .and_then(|u| Some(u.checked(&built.old.rechecks, old?))),
                hand_solder: source.assembly == Assembly::Hand,
                consigned: source.assembly == Assembly::Consigned,
                via: None,
            };
            price(&mut line, old, supply, today);
            line
        })
        .collect();
    lines.sort_by_key(|l| designator_key(&l.designators[0]));
    lines
}

/// `sourcing` with its generic parts resolved against the old road's catalogs, and the ones no row
/// stands for; with none (a board of the language's road) it is resolved already.
fn resolved(sourcing: &[Sourced], old: Option<&Catalogs>) -> (Vec<Sourced>, Vec<Unresolved>) {
    match old {
        Some(catalogs) => resolve_generics(sourcing, catalogs),
        None => (sourcing.to_vec(), Vec::new()),
    }
}

/// Fill in a line's price, stock and the day they were read from the provider; if it has
/// nothing, from the catalog row's own cells; and if that has nothing, say they are unknown
/// and why.
fn price(line: &mut BomLine, old: Option<&Catalogs>, supply: &Supply, today: &str) {
    // A made-up part (no number) has nothing to look up and shows nothing.
    let Some(lcsc) = line.sku.clone() else {
        return;
    };
    let key = PartKey {
        lcsc: Some(lcsc.clone()),
        manufacturer: line.manufacturer.clone(),
        mpn: line.mpn.clone(),
    };
    // The quote of the channel that buys the part (ADR 0143); where the provider has none
    // there, the one it answers first for the project's channels, which names its channel.
    let channel = line.channel.as_deref().and_then(Channel::parse);
    let reason = match supply.lookup(&key) {
        Lookup::Quoted(first) => {
            let quote = channel
                .and_then(|c| supply.quote_in(&key, c))
                .unwrap_or(first);
            if quote.currency == "USD" {
                use_quote(line, &quote, today);
                return;
            }
            format!(
                "{} answered in {}, and only US dollars are shown",
                quote.provider, quote.currency
            )
        }
        Lookup::Unknown(why) => why,
    };
    // The cells of the catalog row, entered by hand, are the last resort.
    if let Some(record) = old.and_then(|catalogs| catalogs.supplier(&lcsc))
        && (record.unit_price_usd.is_some() || record.stock.is_some())
    {
        line.unit_usd = record.unit_price_usd;
        line.stock = record.stock;
        line.date = record.date.clone();
        line.supply = Some("catalog file, entered by hand".to_string());
        age(line, today, record.date.as_deref());
        line.line_usd = line.unit_usd.map(|p| p * f64::from(line.quantity));
        return;
    }
    line.unknown = Some(reason);
}

fn use_quote(line: &mut BomLine, quote: &Quote, today: &str) {
    let day = refresh::date_of(quote.fetched);
    line.stock = quote.stock;
    line.date = Some(day.clone());
    line.supply = Some(quote.source());
    if let Some((unit, from)) = quote.price_for(u64::from(line.quantity)) {
        line.unit_usd = Some(unit);
        line.line_usd = Some(unit * f64::from(line.quantity));
        if let Some(from) = from {
            line.supply = Some(format!(
                "{}; the price is for {from} pieces or more",
                quote.source()
            ));
        }
    }
    age(line, today, Some(&day));
}

/// How old the numbers are, and whether that is more than the stale age.
fn age(line: &mut BomLine, today: &str, date: Option<&str>) {
    let age = date.and_then(|d| refresh::age_days(d, today));
    line.age_days = age.and_then(|a| i32::try_from(a).ok());
    line.stale = age.is_some_and(|a| a > i64::from(refresh::STALE_DAYS));
}

/// The path of the use a part belongs to: the capacitors of a bank of two or more are the use's
/// path and `[0]`, `[1]`, ... (ADR 0052), as the members of `N x Kind` are (ADR 0119). Whether a
/// path ending in an index is a bank's capacitor or a member of its own is for the caller to
/// say, by looking for the whole path first.
fn use_path(part_path: &str) -> &str {
    match part_path.strip_suffix(']').and_then(|p| p.rsplit_once('[')) {
        Some((use_path, k)) if !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()) => use_path,
        _ => part_path,
    }
}

/// `C2` before `C10`: the letters, then the number.
fn designator_key(designator: &str) -> (String, u32) {
    let split = designator
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(designator.len());
    let (letters, digits) = designator.split_at(split);
    (letters.to_string(), digits.parse().unwrap_or(0))
}
