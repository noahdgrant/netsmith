//! What `catalog add --lcsc C123 [--to catalogs/x.csv]` (#454) and `catalog add --from` share:
//! the report of a row made from a record, its `source`, and the package check. The command is
//! [`crate::reset::add`].

use super::records::Product;

/// What `catalog add` did.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub product: Product,
    /// The day the record was read (UTC), as the `source` says.
    pub read: String,
    /// The file and the line of the row written, with `--to`.
    pub written: Option<(String, usize)>,
    /// The file and the line of the LCSC offer written beside it.
    pub offer: Option<(String, usize)>,
    /// The columns the row has a value in.
    pub filled: Vec<String>,
    /// The columns a person must fill from the datasheet or JLCPCB's page.
    pub to_fill: Vec<String>,
    /// What the check of the package found and the person accepted ([`Vet`]): empty when the
    /// package agrees with its footprint and the record's description.
    pub package_check: Vec<String>,
}

/// The check `catalog add` makes before it writes a row (issue #1658): given the package the
/// record states and the record's descriptions, `Ok` with what it found (empty when nothing)
/// writes the row, and `Err` with why writes nothing ([`AddError::Refused`]).
pub type Vet<'a> = &'a mut dyn FnMut(Option<&str>, &[&str]) -> Result<Vec<String>, String>;

/// Why `catalog add` wrote nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddError {
    /// LCSC has no record of the number, or the file already has it: exit 1.
    Refused(String),
    /// The run could not be made (a file, the network, an answer of another shape): exit 2.
    Stopped(String),
}

/// The `source` of a row made from LCSC's record of `product`, read on `day`.
pub fn source_of(product: &Product, endpoint: &str, day: &str) -> String {
    let package = product.package.as_deref().unwrap_or("no package listed");
    format!(
        "LCSC product record for {lcsc} (the data behind https://www.lcsc.com/product-detail/{lcsc}.html, fetched from {endpoint}?productCode={lcsc}) read {day} ({mpn}, {package}); written by `netsmith catalog add`",
        lcsc = product.lcsc,
        mpn = product.mpn,
    )
}

/// A CSV field: quoted when it holds a comma, a quote or a line break, with a quote doubled.
pub(crate) fn csv_cell(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// What `catalog add` prints: the record, the row written, and the columns to fill.
pub fn render_added(added: &Added) -> String {
    let p = &added.product;
    let mut out = format!(
        "LCSC's record of {} (read {}): mpn {}, package {}{}\n",
        p.lcsc,
        added.read,
        p.mpn,
        p.package.as_deref().unwrap_or("not listed"),
        p.manufacturer
            .as_deref()
            .map(|m| format!(", manufacturer {m}"))
            .unwrap_or_default()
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
            if let Some((offers, at)) = &added.offer {
                out.push_str(&format!("added the offer of {} to {offers}:{at}\n", p.lcsc));
            }
            if !added.to_fill.is_empty() {
                out.push_str(&format!(
                    "fill from the datasheet (with its source) or JLCPCB's page: {}\na part that reads an empty one of these refuses the row until it is filled\n",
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

/// What `catalog add --format json` prints: what [`render_added`] says, as data. `written` is the
/// `file` and `line` of the row made (null with no `--to`), `filled` the columns it has a value
/// in and `to_fill` the columns a person must fill.
pub fn json_added(added: &Added) -> serde_json::Value {
    use serde_json::json;
    let p = &added.product;
    json!({
        "command": "catalog add",
        "ok": true,
        "lcsc": p.lcsc,
        "manufacturer": p.manufacturer,
        "mpn": p.mpn,
        "package": p.package,
        "read": added.read,
        "written": added.written.as_ref().map(|(file, line)| json!({"file": file, "line": line})),
        "offer": added.offer.as_ref().map(|(file, line)| json!({"file": file, "line": line})),
        "filled": added.filled,
        "to_fill": added.to_fill,
        "package_check": added.package_check,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_quoted_only_when_it_must_be() {
        assert_eq!(csv_cell("C25104"), "C25104");
        assert_eq!(csv_cell("a, b"), "\"a, b\"");
        assert_eq!(csv_cell("say \"x\""), "\"say \"\"x\"\"\"");
    }

    #[test]
    fn the_source_names_the_record_the_endpoint_and_the_day() {
        let p = Product {
            lcsc: "C25104".into(),
            manufacturer: Some("UNI-ROYAL".into()),
            mpn: "0402WGF3300TCE".into(),
            package: Some("0402".into()),
            descriptions: Vec::new(),
            stock: None,
        };
        assert_eq!(
            source_of(
                &p,
                "https://wmsc.lcsc.com/ftps/wm/product/detail",
                "2026-11-12"
            ),
            "LCSC product record for C25104 (the data behind https://www.lcsc.com/product-detail/C25104.html, fetched from https://wmsc.lcsc.com/ftps/wm/product/detail?productCode=C25104) read 2026-11-12 (0402WGF3300TCE, 0402); written by `netsmith catalog add`"
        );
    }
}
