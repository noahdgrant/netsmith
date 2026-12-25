//! `catalog add --reset`: a row of page 08's format made from LCSC's record ([`add`]) or a
//! search provider's ([`add_from`]), with its supplier codes in its own cells (08 4.5), checked
//! against its family's part before it is written ([`RowCheck`]).
//!
//! - **The file** is the catalog file `--to` names; its family is its name. A file that is not
//!   there is made with the header of the part that reads the family (its order header's
//!   members, `source`, `lcsc`, `lcsc_class`). A file with no column for a supplier code the
//!   record gives gains the column at the end of its header; its other rows leave it empty.
//! - **The row** has `mpn`, `manufacturer` and `package` as the record spells them, a `source`
//!   that names the record and the day it was read (and so where its codes were read, 08
//!   4.5.1), and the supplier codes. `lcsc_class` is left empty: JLCPCB's library is on
//!   JLCPCB's page, which no record read here gives.
//! - **The check.** The row is checked as the build would load it (`netsmith_semantics`, with
//!   the file as it would be written, std and the project's sources): an empty cell its part
//!   needs is listed to fill from the datasheet (the row does not load until it is), and any
//!   other fault of the row or of the header (a cell of the wrong type or outside the part's
//!   narrowing, a part already in the catalog, a file of no part's family) refuses the row, so
//!   nothing is written. What the record gives is never a guess: an empty cell is a person's to
//!   fill, with its source (`data/jlcpcb/README.md`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use netsmith_semantics::ir::Step;
use netsmith_semantics::{
    CatalogFile, CatalogOrigin, Options, Severity, SourceSet, load_rows, rows,
};

use crate::refresh::add::csv_cell;
use crate::refresh::http::Got;
use crate::refresh::{
    AddError, Added, Fetcher, Network, Target, Vet, date_of, is_lcsc_number, parse_product,
    source_of, write_atomically,
};
use crate::search::add::{AddedFrom, WrittenOffer, pick};
use crate::search::{SearchProvider, SupplyError};

use super::{LCSC_CLASS, Row, RowFile, SUPPLIERS};

/// What a row is checked with before it is written: std and the project, as the reset road
/// reads them, and where the file the row goes in is.
#[derive(Debug, Clone)]
pub struct RowCheck {
    /// std's and the project's sources and catalogs.
    pub sources: SourceSet,
    pub options: Options,
    /// Whether `--to` is one of std's catalogs (in the repository) or the project's.
    pub origin: CatalogOrigin,
}

/// What `--to` holds before the row is added.
struct Draft<'a> {
    path: &'a Path,
    shown: &'a str,
    family: String,
    /// The text the row is appended to, its header with any column it gains.
    text: String,
    header: Vec<String>,
    /// The rows of this file, then of the family's other file (std's, or the project's).
    rows: Vec<Row>,
}

/// Reads `--to`, or makes its header from the part that reads its family.
fn draft<'a>(path: &'a Path, shown: &'a str, check: &RowCheck) -> Result<Draft<'a>, AddError> {
    let stopped = AddError::Stopped;
    let family = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|_| path.extension().is_some_and(|e| e == "csv"))
        .ok_or_else(|| {
            stopped(format!(
                "{shown}: a catalog file is named after its family and ends in .csv"
            ))
        })?
        .to_string();
    let target = Target {
        path: path.to_path_buf(),
        shown: shown.to_string(),
        catalog: family.clone(),
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => header_of(&family, shown, check)?,
        Err(e) => return Err(stopped(format!("{shown}: {e}"))),
    };
    let file = RowFile::parse(target, text).map_err(stopped)?;
    for needed in ["mpn", "source"] {
        if file.column(needed).is_none() {
            return Err(stopped(format!(
                "{shown}: the file has no `{needed}` column, which a row from a record needs"
            )));
        }
    }
    Ok(Draft {
        path,
        shown,
        family: family.clone(),
        text: file.text().to_string(),
        header: file.header.clone(),
        rows: {
            let mut rows = file.rows().map_err(stopped)?;
            for other in check
                .sources
                .catalogs
                .iter()
                .filter(|c| c.family == family && c.origin != check.origin)
            {
                let shown = match other.origin {
                    CatalogOrigin::Std => format!("{}/{family}.csv", super::STD_DIR),
                    CatalogOrigin::Project => other.name.clone(),
                };
                let target = Target {
                    path: shown.clone().into(),
                    shown,
                    catalog: family.clone(),
                };
                let file = RowFile::parse(target, other.text.clone()).map_err(stopped)?;
                rows.extend(file.rows().map_err(stopped)?);
            }
            rows
        },
    })
}

/// The header of a new file of `family`: the order header of the part that reads it, `source`,
/// and LCSC's columns.
fn header_of(family: &str, shown: &str, check: &RowCheck) -> Result<String, AddError> {
    let checked = netsmith_semantics::check(&check.sources, &check.options);
    let Some(decl) = checked.program.catalogs.get(family) else {
        return Err(AddError::Refused(format!(
            "{shown}: `{family}` is not a catalog of any part in scope, so there is no header to make the file with: a part reads it with `order (...) from \"{family}\"` (page 08)"
        )));
    };
    let mut columns: Vec<String> = decl
        .columns
        .iter()
        .map(|place| {
            place
                .steps
                .iter()
                .filter_map(|s| match s {
                    Step::Member(d, m) => Some(checked.program.member(*d, *m).name.clone()),
                    Step::Field(e, f) => Some(checked.program.enum_(*e).fields[*f].name.clone()),
                    Step::Index(_) => None,
                })
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect();
    columns.extend(["source", "lcsc", LCSC_CLASS].map(str::to_string));
    Ok(format!("{}\n", columns.join(",")))
}

impl Draft<'_> {
    /// Adds `columns` that the header lacks, at its end.
    fn ensure(&mut self, columns: &[&str]) {
        let missing: Vec<&str> = columns
            .iter()
            .copied()
            .filter(|c| !self.header.iter().any(|h| h == c))
            .collect();
        if missing.is_empty() {
            return;
        }
        let end = self.text.find('\n').unwrap_or(self.text.len());
        let end = if self.text[..end].ends_with('\r') {
            end - 1
        } else {
            end
        };
        let added: String = missing.iter().map(|c| format!(",{c}")).collect();
        self.text.insert_str(end, &added);
        self.header.extend(missing.iter().map(|c| c.to_string()));
    }

    /// The place (`file:line`) of a row of one of these codes, or of this part, in the family's
    /// files (08 4.1.1: a part is in a catalog once).
    fn has(
        &self,
        codes: &[(&str, &str)],
        manufacturer: Option<&str>,
        mpn: Option<&str>,
    ) -> Option<String> {
        self.rows
            .iter()
            .find(|r| {
                codes.iter().any(|(s, sku)| r.offer(s) == Some(*sku))
                    || (mpn.is_some()
                        && r.mpn.as_deref() == mpn
                        && match (r.manufacturer.as_deref(), manufacturer) {
                            (Some(a), Some(b)) => a == b,
                            _ => true,
                        })
            })
            .map(|r| format!("{}:{}", r.file, r.line))
    }

    /// Appends the row of `cells` (by column), checks it, and writes the file. Gives the row's
    /// line, the columns filled and the columns to fill.
    fn write(
        mut self,
        cells: &BTreeMap<&str, String>,
        check: &RowCheck,
    ) -> Result<(usize, Vec<String>, Vec<String>), AddError> {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
        let line = self.text.lines().count() + 1;
        let mut filled = Vec::new();
        let row: Vec<String> = self
            .header
            .iter()
            .map(|c| match cells.get(c.as_str()).filter(|v| !v.is_empty()) {
                Some(v) => {
                    filled.push(c.clone());
                    csv_cell(v)
                }
                None => String::new(),
            })
            .collect();
        self.text.push_str(&row.join(","));
        self.text.push('\n');
        let mut to_fill =
            check_row(check, &self.family, self.shown, &self.text, line).map_err(|wrong| {
                AddError::Refused(format!("{}: nothing was written", wrong.join("; ")))
            })?;
        if self.header.iter().any(|h| h == LCSC_CLASS)
            && cells.get("lcsc").is_some_and(|c| !c.is_empty())
        {
            to_fill.push(format!(
                "{LCSC_CLASS}: the class of the LCSC code (basic, preferred or extended, the library on JLCPCB's page) for a part JLCPCB assembles"
            ));
        }
        if let Some(dir) = self.path.parent()
            && !dir.as_os_str().is_empty()
        {
            fs::create_dir_all(dir)
                .map_err(|e| AddError::Stopped(format!("{}: {e}", dir.display())))?;
        }
        write_atomically(self.path, &self.text).map_err(AddError::Stopped)?;
        Ok((line, filled, to_fill))
    }
}

/// Checks the row at `line` of `text`, the file `shown` of `family` as it would be written,
/// against std and the project. `Ok` with the columns that are empty and that its part needs
/// filled (08 4.1.5), `Err` with every other fault of the row or of the header. Faults of the
/// file's other rows are theirs, not this row's.
fn check_row(
    check: &RowCheck,
    family: &str,
    shown: &str,
    text: &str,
    line: usize,
) -> Result<Vec<String>, Vec<String>> {
    let mut set = check.sources.clone();
    set.catalogs
        .retain(|c| !(c.family == family && c.origin == check.origin));
    set.catalogs.push(CatalogFile {
        family: family.to_string(),
        name: shown.to_string(),
        text: text.to_string(),
        origin: check.origin,
    });
    let checked = netsmith_semantics::check(&set, &check.options);
    let (_, row_errors) = load_rows(&checked, family);
    let mut to_fill = Vec::new();
    let mut wrong = Vec::new();
    for d in checked.diagnostics.iter().chain(&row_errors) {
        if d.severity != Severity::Error || checked.sources.text(d.at.file) != text {
            continue;
        }
        let at = checked.sources.line_col(d.at).0;
        if at != line && at != 1 {
            continue;
        }
        if d.rule == rows::EMPTY
            && let Some(column) = d.message.split('`').nth(1)
        {
            to_fill.push(column.to_string());
        } else if !wrong.contains(&d.message) {
            wrong.push(d.message.clone());
        }
    }
    if wrong.is_empty() {
        Ok(to_fill)
    } else {
        Err(wrong)
    }
}

/// Asks LCSC for `lcsc` and, with `to` (the catalog file and what messages call it), appends a
/// row of page 08's format with the code in its `lcsc` cell, checked with `check` first.
pub fn add(
    lcsc: &str,
    to: Option<(&Path, &str)>,
    network: Network,
    vet: Vet<'_>,
    check: &RowCheck,
) -> Result<Added, AddError> {
    let stopped = AddError::Stopped;
    // The file first: a file that cannot take the row is said before anything is asked.
    let draft = to
        .map(|(path, shown)| draft(path, shown, check))
        .transpose()?;
    if let Some(d) = &draft
        && let Some(place) = d.has(&[("lcsc", lcsc)], None, None)
    {
        return Err(AddError::Refused(format!(
            "{place}: the catalog already has a row of {lcsc}; `netsmith catalog refresh --reset --lcsc {lcsc}` checks it"
        )));
    }
    let endpoint = network.endpoints.lcsc.clone();
    let mut fetcher = Fetcher::new(network);
    let (product, secs) = match fetcher
        .get(lcsc, |body| parse_product(body, lcsc))
        .map_err(stopped)?
    {
        Got::Answer {
            value: Some(product),
            secs,
            ..
        } => (product, secs),
        Got::Answer { value: None, .. } => {
            return Err(AddError::Refused(format!(
                "LCSC has no record of {lcsc}: nothing was written"
            )));
        }
        Got::NotCached => {
            return Err(stopped(format!(
                "--offline, and no answer for {lcsc} is kept: run without --offline to ask LCSC"
            )));
        }
    };
    let read = date_of(secs);
    let mut added = Added {
        product: product.clone(),
        read: read.clone(),
        written: None,
        offer: None,
        filled: Vec::new(),
        to_fill: Vec::new(),
        package_check: Vec::new(),
    };
    let Some(mut draft) = draft else {
        return Ok(added);
    };
    if let Some(place) = draft.has(&[], product.manufacturer.as_deref(), Some(&product.mpn)) {
        return Err(AddError::Refused(format!(
            "{place}: the catalog already has a row for {}, the part {lcsc} is of (a part is in a catalog once): write its code in that row's `lcsc` cell instead",
            product.mpn
        )));
    }
    let descriptions: Vec<&str> = product.descriptions.iter().map(String::as_str).collect();
    added.package_check =
        vet(product.package.as_deref(), &descriptions).map_err(AddError::Refused)?;
    draft.ensure(&["lcsc", LCSC_CLASS]);
    let mut source = source_of(&product, &endpoint, &read);
    if let Some(maker) = &product.manufacturer {
        source.push_str(&format!(
            "; manufacturer: `{maker}`, the record's `brandNameEn`, as LCSC spells it"
        ));
    }
    source.push_str("; lcsc: the record's `productCode`");
    let mut cells: BTreeMap<&str, String> = BTreeMap::new();
    cells.insert("mpn", product.mpn.clone());
    cells.insert(
        "manufacturer",
        product.manufacturer.clone().unwrap_or_default(),
    );
    cells.insert("package", product.package.clone().unwrap_or_default());
    cells.insert("source", source);
    cells.insert("lcsc", product.lcsc.clone());
    let shown = draft.shown.to_string();
    let (line, filled, to_fill) = draft.write(&cells, check)?;
    added.written = Some((shown, line));
    added.filled = filled;
    added.to_fill = to_fill;
    Ok(added)
}

/// Asks `provider` for the record of `number` at `supplier`, checks it names one part (as
/// `catalog add --from` does on the old road), and with `to` appends a row of page 08's format
/// with the named supplier's code and each other supplier's only code in their cells.
pub fn add_from(
    provider: &mut dyn SearchProvider,
    (supplier, number): (&str, &str),
    details: bool,
    to: Option<(&Path, &str)>,
    vet: Vet<'_>,
    check: &RowCheck,
) -> Result<AddedFrom, AddError> {
    let stopped = AddError::Stopped;
    if !SUPPLIERS.contains(&supplier) {
        return Err(stopped(format!(
            "`{supplier}` is not a supplier a catalog row has a code of: {}",
            SUPPLIERS.join(", ")
        )));
    }
    if supplier == "lcsc" && !is_lcsc_number(number) && number.starts_with('C') {
        return Err(stopped(format!(
            "`{number}` is not an LCSC number like C25104"
        )));
    }
    let draft = to
        .map(|(path, shown)| draft(path, shown, check))
        .transpose()?;
    let answer = provider
        .record(supplier, number, details)
        .map_err(|e| match e {
            SupplyError::Offline => stopped(format!(
                "--offline, and no answer for {supplier} {number} is kept: run without --offline to ask {}",
                provider.describe()
            )),
            SupplyError::Unavailable(why) => stopped(why),
        })?;
    let (part, named) = pick(&answer, supplier, number).map_err(AddError::Refused)?;
    let read = date_of(answer.read);
    let mut added = AddedFrom {
        supplier: supplier.to_string(),
        number: number.to_string(),
        part: part.clone(),
        sku: part.offers[named].sku.clone(),
        described: answer.described.clone(),
        read: read.clone(),
        written: None,
        offers: Vec::new(),
        not_written: Vec::new(),
        filled: Vec::new(),
        to_fill: Vec::new(),
        package_check: Vec::new(),
    };
    if supplier == "lcsc" && !is_lcsc_number(&added.sku) {
        return Err(AddError::Refused(format!(
            "{}'s record gives LCSC's number for {} as `{}`, which is not an LCSC number like C25104: nothing was written",
            answer.described, part.mpn, added.sku
        )));
    }
    let Some(mut draft) = draft else {
        return Ok(added);
    };
    // The codes to write: the named one, and each other supplier's only offer.
    let mut codes: Vec<(&'static str, String)> = Vec::new();
    for s in SUPPLIERS {
        let of: Vec<_> = part.offers_of(s).collect();
        if s == supplier {
            codes.push((s, part.offers[named].sku.clone()));
        } else if let [one] = of.as_slice() {
            if s == "lcsc" && !is_lcsc_number(&one.sku) {
                added.not_written.push(format!(
                    "the lcsc offer `{}`: not an LCSC number like C25104",
                    one.sku
                ));
            } else {
                codes.push((s, one.sku.clone()));
            }
        } else if of.len() > 1 {
            added.not_written.push(format!(
                "{} offers of {s} ({}): which packaging the project buys is its choice; write its code in the row's `{s}` cell by hand",
                of.len(),
                of.iter()
                    .map(|o| match &o.packaging {
                        Some(p) => format!("{} ({p})", o.sku),
                        None => o.sku.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    let pairs: Vec<(&str, &str)> = codes.iter().map(|(s, c)| (*s, c.as_str())).collect();
    if let Some(place) = draft.has(&pairs, Some(&part.manufacturer), Some(&part.mpn)) {
        return Err(AddError::Refused(format!(
            "{place}: the catalog already has a row of {} or of one of its codes (a part is in a catalog once): nothing was written",
            part.mpn
        )));
    }
    let descriptions: Vec<&str> = part.description.as_deref().into_iter().collect();
    added.package_check = vet(part.package.as_deref(), &descriptions).map_err(AddError::Refused)?;
    let mut columns: Vec<&str> = codes.iter().map(|(s, _)| *s).collect();
    if codes.iter().any(|(s, _)| *s == "lcsc") {
        columns.push(LCSC_CLASS);
    }
    draft.ensure(&columns);

    let mut source = format!(
        "{} record of {} by {}{}, read {read} from {} (the match of `{number}` at {supplier})",
        answer.described,
        part.mpn,
        part.manufacturer,
        part.url
            .as_deref()
            .map(|u| format!(" ({u})"))
            .unwrap_or_default(),
        answer.endpoint,
    );
    source.push_str("; manufacturer: as the record spells it");
    if part.package.is_some() {
        source.push_str("; package: the record's `case_package`, as it spells it");
    }
    for (s, code) in &codes {
        let seller = part
            .offers_of(s)
            .find(|o| &o.sku == code)
            .map(|o| o.seller.clone())
            .unwrap_or_default();
        source.push_str(&format!("; {s}: {seller}'s offer {code} in the record"));
    }
    source.push_str("; written by `netsmith catalog add --from`");
    let mut cells: BTreeMap<&str, String> = BTreeMap::new();
    cells.insert("mpn", part.mpn.clone());
    cells.insert("manufacturer", part.manufacturer.clone());
    cells.insert("package", part.package.clone().unwrap_or_default());
    cells.insert("source", source);
    for (s, code) in &codes {
        cells.insert(s, code.clone());
    }
    let shown = draft.shown.to_string();
    let (line, filled, to_fill) = draft.write(&cells, check)?;
    added.written = Some((shown.clone(), line));
    added.filled = filled;
    added.to_fill = to_fill;
    added.offers = codes
        .into_iter()
        .map(|(s, sku)| WrittenOffer {
            supplier: s.to_string(),
            sku,
            file: shown.clone(),
            line,
        })
        .collect();
    Ok(added)
}
