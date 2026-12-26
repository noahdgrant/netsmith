//! What `catalog add --from <supplier> <sku or mpn>` (ADR 0143, issue #1460) shares with the
//! command, [`crate::reset::add_from`]: the pick of the one part a provider's record names, and
//! the report of what was written.
//!
//! The provider is asked again for the part ([`super::SearchProvider::record`]): a found part printed by
//! `catalog search` is never written from what was printed. The record must name exactly one part
//! that is the one asked for: one that `supplier` offers under the sku `number`, else one whose
//! `mpn` is `number` exactly (the provider's match ignores `-` and `.`, so its near numbers are
//! not taken) and that `supplier` has exactly one offer of. Anything else writes nothing and says
//! what the record holds, so the sku can be given.

use serde_json::json;

use super::{Answer, FoundPart, SupplierOffer};

/// An offer `catalog add --from` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenOffer {
    pub supplier: String,
    pub sku: String,
    /// The offers file and the line of the offer.
    pub file: String,
    pub line: usize,
}

/// What `catalog add --from` did.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedFrom {
    /// The supplier and the number asked for.
    pub supplier: String,
    pub number: String,
    pub part: FoundPart,
    /// The named supplier's sku of the part.
    pub sku: String,
    /// What the provider is called (`Nexar (Octopart)`).
    pub described: String,
    /// The day the record was read (UTC), as the `source` says.
    pub read: String,
    /// The file and the line of the row written, with `--to`.
    pub written: Option<(String, usize)>,
    pub offers: Vec<WrittenOffer>,
    /// Offers of the record that were not written, and why.
    pub not_written: Vec<String>,
    /// The columns the row has a value in.
    pub filled: Vec<String>,
    /// The columns, and offer cells, a person must fill from the datasheet or a supplier's page.
    pub to_fill: Vec<String>,
    /// What the check of the package found and the person accepted
    /// ([`crate::refresh::Vet`]): empty when the package agrees with its footprint and the
    /// record's description.
    pub package_check: Vec<String>,
}

/// The part of `answer` that is `number` at `supplier`, and the index of that supplier's offer in
/// its offers: see the module's header. The error says what the record holds instead.
pub fn pick<'a>(
    answer: &'a Answer,
    supplier: &str,
    number: &str,
) -> Result<(&'a FoundPart, usize), String> {
    let number = number.trim();
    let at = |p: &FoundPart| -> Vec<usize> {
        p.offers
            .iter()
            .enumerate()
            .filter(|(_, o)| o.supplier == supplier)
            .map(|(i, _)| i)
            .collect()
    };
    let by_sku: Vec<(&FoundPart, usize)> = answer
        .parts
        .iter()
        .filter_map(|p| {
            at(p)
                .into_iter()
                .find(|&i| p.offers[i].sku == number)
                .map(|i| (p, i))
        })
        .collect();
    let name = |p: &FoundPart| format!("{} {}", p.manufacturer, p.mpn);
    match by_sku.as_slice() {
        [one] => return Ok(*one),
        [] => {}
        many => {
            return Err(format!(
                "{}'s record has the {supplier} sku {number} on {} parts ({}): nothing was written",
                answer.described,
                many.len(),
                many.iter()
                    .map(|(p, _)| name(p))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    let by_mpn: Vec<&FoundPart> = answer.parts.iter().filter(|p| p.mpn == number).collect();
    match by_mpn.as_slice() {
        [] => {
            let near: Vec<String> = answer.parts.iter().map(name).collect();
            Err(format!(
                "{}'s record has no part that {supplier} offers as {number}, and none whose mpn is {number}{}: nothing was written",
                answer.described,
                if near.is_empty() {
                    String::new()
                } else {
                    format!(" (it has {})", near.join(", "))
                }
            ))
        }
        [part] => {
            let offers = at(part);
            match offers.as_slice() {
                [i] => Ok((part, *i)),
                [] => Err(format!(
                    "{}'s record of {} has no offer of {supplier}{}: nothing was written",
                    answer.described,
                    name(part),
                    if part.offers.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " (it has offers of {})",
                            part.offers
                                .iter()
                                .map(|o| o.supplier.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                )),
                many => Err(format!(
                    "{}'s record of {} has {} offers of {supplier} ({}): name one by its sku with --from {supplier} <sku>; nothing was written",
                    answer.described,
                    name(part),
                    many.len(),
                    many.iter()
                        .map(|&i| offer_name(&part.offers[i]))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            }
        }
        many => Err(format!(
            "{}'s record has {} parts whose mpn is {number} ({}): name one by its {supplier} sku; nothing was written",
            answer.described,
            many.len(),
            many.iter().map(|p| name(p)).collect::<Vec<_>>().join(", ")
        )),
    }
}

fn offer_name(offer: &SupplierOffer) -> String {
    match &offer.packaging {
        Some(p) => format!("{} ({p})", offer.sku),
        None => offer.sku.clone(),
    }
}

/// What `catalog add --from` prints.
pub fn render_added_from(added: &AddedFrom) -> String {
    let p = &added.part;
    let mut out = format!(
        "{}'s record of {} {} (read {}): {} sku {}{}\n",
        added.described,
        p.manufacturer,
        p.mpn,
        added.read,
        added.supplier,
        added.sku,
        p.package
            .as_deref()
            .map(|k| format!(", package {k}"))
            .unwrap_or_else(|| ", package not stated".to_string())
    );
    match &added.written {
        None => out.push_str(
            "nothing written: name a catalog file with --to <catalogs/x.csv> to add the row\n",
        ),
        Some((file, line)) => {
            out.push_str(&format!(
                "added {} to {file}:{line} with {}\n",
                p.mpn,
                added.filled.join(", ")
            ));
            for o in &added.offers {
                out.push_str(&format!(
                    "added the {} offer {} to {}:{}\n",
                    o.supplier, o.sku, o.file, o.line
                ));
            }
            for why in &added.not_written {
                out.push_str(&format!("not written: {why}\n"));
            }
            if !added.to_fill.is_empty() {
                out.push_str(&format!(
                    "fill from the datasheet (with its source) or the supplier's page: {}\na part that reads an empty one of these refuses the row until it is filled\n",
                    added.to_fill.join(", ")
                ));
            }
        }
    }
    for found in &added.package_check {
        out.push_str(&format!("package check (accepted): {found}\n"));
    }
    out
}

/// What `catalog add --from --format json` prints: what [`render_added_from`] says, as data.
pub fn json_added_from(added: &AddedFrom) -> serde_json::Value {
    json!({
        "command": "catalog add",
        "ok": true,
        "from": {"supplier": added.supplier, "number": added.number},
        "provider": added.described,
        "manufacturer": added.part.manufacturer,
        "mpn": added.part.mpn,
        "package": added.part.package,
        "sku": added.sku,
        "read": added.read,
        "part": super::json_found(&added.part),
        "written": added.written.as_ref().map(|(file, line)| json!({"file": file, "line": line})),
        "offers": added.offers.iter().map(|o| json!({
            "supplier": o.supplier,
            "sku": o.sku,
            "file": o.file,
            "line": o.line,
        })).collect::<Vec<_>>(),
        "not_written": added.not_written,
        "filled": added.filled,
        "to_fill": added.to_fill,
        "package_check": added.package_check,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Stock;

    fn offer(supplier: &str, sku: &str) -> SupplierOffer {
        SupplierOffer {
            supplier: supplier.into(),
            seller: supplier.into(),
            authorized: true,
            sku: sku.into(),
            stock: Stock::Unknown,
            packaging: None,
            moq: None,
            price_breaks: Vec::new(),
            currency: None,
            updated: None,
        }
    }

    fn part(maker: &str, mpn: &str, offers: Vec<SupplierOffer>) -> FoundPart {
        FoundPart {
            manufacturer: maker.into(),
            mpn: mpn.into(),
            description: None,
            package: None,
            values: Vec::new(),
            datasheet: None,
            url: None,
            offers,
            other_sellers: 0,
        }
    }

    fn answer(parts: Vec<FoundPart>) -> Answer {
        Answer {
            provider: "nexar".into(),
            described: "Nexar (Octopart)".into(),
            endpoint: "http://127.0.0.1/graphql".into(),
            hits: Some(parts.len() as u64),
            parts,
            read: 0,
            cached: false,
            details: false,
            requests: 1,
        }
    }

    #[test]
    fn the_record_must_name_one_part_by_its_sku_or_its_exact_mpn() {
        let a = answer(vec![
            part(
                "Acme",
                "ZZ-1",
                vec![offer("digikey", "DK-1"), offer("digikey", "DK-2")],
            ),
            part("Acme", "ZZ1", vec![offer("mouser", "M-1")]),
        ]);
        assert_eq!(pick(&a, "digikey", "DK-2").unwrap().1, 1);
        assert_eq!(pick(&a, "mouser", "ZZ1").unwrap().0.mpn, "ZZ1");
        // Two packagings of one supplier: the sku must say which.
        let e = pick(&a, "digikey", "ZZ-1").unwrap_err();
        assert!(e.contains("2 offers of digikey (DK-1, DK-2)"), "{e}");
        // A near number the provider matched is not the part.
        let e = pick(&a, "mouser", "ZZ-1X").unwrap_err();
        assert!(
            e.contains("none whose mpn is ZZ-1X") && e.contains("Acme ZZ1"),
            "{e}"
        );
        let e = pick(&a, "lcsc", "ZZ1").unwrap_err();
        assert!(
            e.contains("has no offer of lcsc (it has offers of mouser)"),
            "{e}"
        );
        let two = answer(vec![
            part("Acme", "ZZ9", vec![offer("mouser", "M-1")]),
            part("Other", "ZZ9", vec![offer("mouser", "M-2")]),
        ]);
        let e = pick(&two, "mouser", "ZZ9").unwrap_err();
        assert!(e.contains("2 parts whose mpn is ZZ9"), "{e}");
    }
}
