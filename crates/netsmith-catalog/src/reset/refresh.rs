//! `catalog refresh --reset` and `catalog age --reset`: the old road's check and age over rows
//! that carry their supplier codes (08 4.5), with the old road's report types, so the text and
//! the JSON keep their shape.

use crate::refresh::http::Got;
use crate::refresh::{
    self, AgeReport, Aged, Fetcher, FileReport, Options, Report, RowReport, Status, Target,
    age_days, date_of, package_matches, parse_product,
};
use crate::supply::{Lookup, PartKey, Supply};

use super::{Row, RowFile, SUPPLIERS};

/// What every refresh of the reset road says about itself, first in its summary.
pub const NOTICE: &str = "\
JLCPCB data is not fetched: netsmith asks LCSC only.
This is a check of each catalog row's `lcsc` code against LCSC's product record: the manufacturer's number against `mpn`, and the package against `package` (CONFLICT if they differ, MISSING if LCSC no longer lists the part).
Nothing is written: a row of page 08 has no `checked` cell, and price and stock are in no file of the source (08 4.5.3); LCSC's answers are kept in the refresh's cache.
LCSC's terms of use have not been read: a person must read them before this command is advertised. Official APIs (JLCAPI, the LCSC API) need an account and are future work.
";

/// Checks the `lcsc` code of every row of `targets` against LCSC's record. `say` is told what is
/// being looked up. Nothing is written, with or without `--dry-run`. An `Err` is a stop (the
/// network refused, an endpoint changed shape, a file could not be read).
pub fn refresh(
    targets: &[Target],
    options: &Options,
    say: &dyn Fn(&str),
) -> Result<Report, String> {
    if targets.is_empty() {
        return Err(format!(
            "there are no catalog files to check: name a catalog file or a folder of them, or run in a project with `catalogs/`, or in the netsmith repository ({})",
            super::STD_DIR
        ));
    }
    let mut fetcher = Fetcher::new(options.network.clone());
    let mut report = Report {
        dry_run: options.dry_run,
        ..Report::default()
    };
    let mut seen = Vec::new();
    for target in targets {
        if !options.only.is_empty() && !options.only.contains(&target.catalog) {
            continue;
        }
        let rows = RowFile::read(target)?.rows()?;
        let total = rows.len();
        let mut reports = Vec::new();
        let mut without_lcsc = 0;
        for (i, row) in rows.iter().enumerate() {
            let Some(lcsc) = row.offer("lcsc") else {
                if row.mpn.is_some() {
                    without_lcsc += 1;
                }
                continue;
            };
            if !options.lcsc.is_empty() && !options.lcsc.iter().any(|c| c == lcsc) {
                continue;
            }
            seen.push(lcsc.to_string());
            say(&format!("{} {}/{total}: {lcsc}", row.family, i + 1));
            reports.push(check_row(row, lcsc, &mut fetcher)?);
        }
        report.files.push(FileReport {
            file: target.shown.clone(),
            catalog: target.catalog.clone(),
            rows: reports,
            without_lcsc,
            written: false,
            notes: Vec::new(),
        });
    }
    report.unknown_lcsc = options
        .lcsc
        .iter()
        .filter(|c| !seen.contains(c))
        .cloned()
        .collect();
    report.requests = fetcher.requests;
    Ok(report)
}

/// Looks one row's code up and checks it against LCSC's record.
fn check_row(row: &Row, lcsc: &str, fetcher: &mut Fetcher) -> Result<RowReport, String> {
    let report = |status: Status, notes: Vec<String>| RowReport {
        line: row.line,
        lcsc: lcsc.to_string(),
        status,
        changes: Vec::new(),
        notes,
    };
    let product = match fetcher.get(lcsc, |b| parse_product(b, lcsc))? {
        Got::Answer { value, .. } => value,
        Got::NotCached => {
            return Ok(report(
                Status::Skipped("offline and not in the cache".to_string()),
                Vec::new(),
            ));
        }
    };
    let Some(product) = product else {
        return Ok(report(
            Status::Missing(format!(
                "LCSC has no record of {lcsc}; the row is as it was"
            )),
            Vec::new(),
        ));
    };
    let mut disagree = Vec::new();
    if let Some(mpn) = &row.mpn
        && !product.mpn.eq_ignore_ascii_case(mpn)
    {
        disagree.push(format!(
            "LCSC lists the manufacturer's number {}, the row has {mpn}",
            product.mpn
        ));
    }
    if let Some(package) = &row.package
        && let Some(theirs) = &product.package
        && !package_matches(package, theirs)
    {
        disagree.push(format!(
            "LCSC lists the package {theirs}, the row has {package}"
        ));
    }
    if !disagree.is_empty() {
        return Ok(report(
            Status::Conflict(format!("{}; the row is as it was", disagree.join("; "))),
            Vec::new(),
        ));
    }
    let mut notes = Vec::new();
    if product.stock == Some(0) {
        notes.push(
            "LCSC lists stock 0: the row is not changed; check JLCPCB's parts page by hand"
                .to_string(),
        );
    }
    Ok(report(Status::Verified, notes))
}

/// What a refresh of the reset road prints at the end: [`refresh::render_summary`] with this
/// road's [`NOTICE`].
pub fn render_summary(report: &Report) -> String {
    let old = refresh::render_summary(report);
    let rest = old.strip_prefix(refresh::NOTICE).unwrap_or(&old);
    format!("{NOTICE}{rest}")
}

/// The rows of `targets` whose price and stock `supply` read more than `days` days before
/// `today`, and those it has no answer for. A row is asked for by its first supplier code (in
/// the order of [`SUPPLIERS`]); a row with none has no price to age. A row has no `date`, so a
/// row the provider has no answer for is unknown.
pub fn age(
    targets: &[Target],
    only: &[String],
    days: u32,
    today: &str,
    supply: &Supply,
) -> Result<AgeReport, String> {
    let mut report = AgeReport {
        today: today.to_string(),
        days,
        rows: 0,
        old: Vec::new(),
        unknown: Vec::new(),
    };
    for row in super::rows_of(targets)? {
        if !only.is_empty() && !only.contains(&row.family) {
            continue;
        }
        let Some(sku) = SUPPLIERS.iter().find_map(|s| row.offer(s)) else {
            continue;
        };
        report.rows += 1;
        let key = PartKey {
            lcsc: Some(sku.to_string()),
            manufacturer: row.manufacturer.clone(),
            mpn: row.mpn.clone(),
        };
        let aged = |date: Option<String>, days: Option<i64>, unknown: Option<String>| Aged {
            file: row.file.clone(),
            line: row.line,
            lcsc: sku.to_string(),
            date,
            days,
            unknown,
        };
        match supply.lookup(&key) {
            Lookup::Quoted(q) => {
                let date = date_of(q.fetched);
                let age = age_days(&date, today);
                if age.is_none_or(|a| a > i64::from(days)) {
                    report.old.push(aged(Some(date), age, None));
                }
            }
            Lookup::Unknown(why) => report.unknown.push(aged(None, None, Some(why))),
        }
    }
    Ok(report)
}
