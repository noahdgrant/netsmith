//! `netsmith catalog refresh`, `catalog add` and `catalog age` (ADR 0039): the network, the
//! records and the report types the catalog commands share. What each command does over catalogs
//! of page 08's format, which carry their supplier codes in the row, is in [`crate::reset`].
//!
//! A refresh is a check, not a data update: it looks each row's LCSC code up at LCSC and compares
//! the manufacturer's number and the package with the row's; it writes nothing. JLCPCB is not
//! asked: the fetcher refuses a JLCPCB host or an `/api` path before it sends anything. It is
//! polite: one request at a time, `--delay` apart, an honest User-Agent, a cache of the answers,
//! and a few retries with a growing wait. `catalog age` lists the rows whose price and stock a
//! supply provider read too long ago, or not at all (ADR 0047). The solver never calls this.
//!
//! **LCSC's terms of use are unread.** The endpoint is unofficial; a person must read LCSC's terms
//! before the command is advertised beyond this repository (issue #10).

pub(crate) mod add;
pub(crate) mod csvfile;
mod date;
pub(crate) mod http;
mod records;
mod targets;

use std::{fs, path::Path};

pub use add::{AddError, Added, Vet, json_added, render_added, source_of};
pub use date::{age_days, date_of, days_of, now_secs};
pub use http::{
    Endpoints, Fetcher, LCSC_URL_VAR, Network, USER_AGENT, cache_base, check_endpoint,
    default_cache_dir, is_lcsc_number,
};
pub use records::{Product, package_matches, parse_product};
pub use targets::{Target, directory};

/// The age in days after which a price is called stale: the bill of materials marks it and
/// `catalog age` lists it unless told another number.
pub const STALE_DAYS: u32 = 90;

/// What a refresh is asked to do.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Say what would change and write nothing.
    pub dry_run: bool,
    /// Only the catalogs with these names (a file's name without `.csv`); empty is all.
    pub only: Vec<String>,
    /// Only the offers with these LCSC numbers (skus); empty is all.
    pub lcsc: Vec<String>,
    pub network: Network,
}

/// One cell of a row that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub column: String,
    pub from: String,
    pub to: String,
}

/// What became of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// LCSC's record agrees with the row about the manufacturer's number and the package. The
    /// `checked` cell (if the file has the column) is today's date; nothing else is written.
    Verified,
    /// The records disagree with the row about the part; the row is as it was.
    Conflict(String),
    /// A record of the part is gone; the row is as it was.
    Missing(String),
    /// Not looked at: offline and not in the cache.
    Skipped(String),
}

impl Status {
    pub fn word(&self) -> &'static str {
        match self {
            Status::Verified => "VERIFIED",
            Status::Conflict(_) => "CONFLICT",
            Status::Missing(_) => "MISSING",
            Status::Skipped(_) => "SKIPPED",
        }
    }

    /// The reason, for the statuses that have one.
    pub fn why(&self) -> Option<&str> {
        match self {
            Status::Conflict(w) | Status::Missing(w) | Status::Skipped(w) => Some(w),
            _ => None,
        }
    }
}

/// What became of one offer of an offers file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowReport {
    /// The 1-based line of the offer.
    pub line: usize,
    /// The offer's `sku`, LCSC's number.
    pub lcsc: String,
    pub status: Status,
    pub changes: Vec<Change>,
    /// Things to know about the row that are not a problem with it: LCSC lists no stock, so
    /// JLCPCB's page is worth a look. Information only; the row's cells are not touched.
    pub notes: Vec<String>,
}

/// What a refresh found of one offers file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    /// The path of the offers file as given, as a message names it.
    pub file: String,
    /// The supplier the file is named for (`lcsc`).
    pub catalog: String,
    pub rows: Vec<RowReport>,
    /// The rows of the catalogs read that have a part number and no offer in this file, which a
    /// refresh has nothing to ask about.
    pub without_lcsc: usize,
    /// Whether the file was written (never in a dry run, never if nothing changed).
    pub written: bool,
    /// About the file as a whole.
    pub notes: Vec<String>,
}

impl FileReport {
    pub fn count(&self, pick: impl Fn(&Status) -> bool) -> usize {
        self.rows.iter().filter(|r| pick(&r.status)).count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub files: Vec<FileReport>,
    pub dry_run: bool,
    /// Requests that went to LCSC (the rest came from the cache).
    pub requests: u32,
    /// Rows asked for by `--lcsc` that no file has.
    pub unknown_lcsc: Vec<String>,
}

impl Report {
    /// Whether any row is a conflict or missing: something a person has to look at.
    pub fn has_findings(&self) -> bool {
        self.files.iter().any(|f| {
            f.rows
                .iter()
                .any(|r| matches!(r.status, Status::Conflict(_) | Status::Missing(_)))
        }) || !self.unknown_lcsc.is_empty()
    }
}

/// Write by renaming a finished file over the old one, so a crash leaves one or the other.
pub(crate) fn write_atomically(path: &Path, text: &str) -> Result<(), String> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".refresh-tmp");
    let temp = std::path::PathBuf::from(temp);
    fs::write(&temp, text).map_err(|e| format!("{}: {e}", temp.display()))?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("{}: {e}", path.display())
    })
}

// ---- the report as text ----------------------------------------------------------------

/// What the command prints at the end, after its notice: the rows that need a look, then a line
/// for each file.
pub fn render_rows(report: &Report) -> String {
    let mut out = String::new();
    for file in &report.files {
        for row in &file.rows {
            if let Some(why) = row.status.why() {
                out.push_str(&format!(
                    "{} {}:{} {}: {why}\n",
                    row.status.word(),
                    file.file,
                    row.line,
                    row.lcsc
                ));
            }
            for note in &row.notes {
                out.push_str(&format!(
                    "note {}:{} {}: {note}\n",
                    file.file, row.line, row.lcsc
                ));
            }
        }
        for note in &file.notes {
            out.push_str(&format!("note {}: {note}\n", file.file));
        }
    }
    for c in &report.unknown_lcsc {
        out.push_str(&format!("MISSING {c}: no offer of LCSC has this number\n"));
    }
    let mut totals = [0usize; 4];
    for file in &report.files {
        if file.rows.is_empty() {
            continue;
        }
        let n = |f: fn(&Status) -> bool| file.count(f);
        let counts = [
            n(|s| *s == Status::Verified),
            n(|s| matches!(s, Status::Conflict(_))),
            n(|s| matches!(s, Status::Missing(_))),
            n(|s| matches!(s, Status::Skipped(_))),
        ];
        for (t, c) in totals.iter_mut().zip(counts) {
            *t += c;
        }
        let changes = file.rows.iter().any(|r| !r.changes.is_empty());
        let verb = match (report.dry_run, changes) {
            (true, true) => "would change",
            (false, _) if file.written => "written",
            _ => "nothing to change",
        };
        out.push_str(&format!(
            "{}: {} offers looked up, {} verified, {} conflict, {} missing, {} skipped; {verb}\n",
            file.file,
            file.rows.len(),
            counts[0],
            counts[1],
            counts[2],
            counts[3],
        ));
    }
    out.push_str(&format!(
        "total: {} verified, {} conflict, {} missing, {} skipped; {} requests to LCSC\n",
        totals[0], totals[1], totals[2], totals[3], report.requests
    ));
    out
}

/// The report of a refresh as `catalog refresh --format json` prints it: what [`render_rows`]
/// says, as data. `ok` is false when a row is a conflict or missing, as the exit
/// code 1 says. Each file has its counts and the `rows` the text names: a row that changed,
/// that is not verified or that has a note (not the rows that were verified with nothing to say).
pub fn json_report(report: &Report) -> serde_json::Value {
    use serde_json::json;
    let files: Vec<serde_json::Value> = report
        .files
        .iter()
        .map(|file| {
            let n = |f: fn(&Status) -> bool| file.count(f);
            let rows: Vec<serde_json::Value> = file
                .rows
                .iter()
                .filter(|r| {
                    r.status != Status::Verified || !r.changes.is_empty() || !r.notes.is_empty()
                })
                .map(|r| {
                    let mut row = json!({
                        "line": r.line,
                        "lcsc": r.lcsc,
                        "status": r.status.word().to_lowercase(),
                        "changes": r.changes.iter().map(|c| json!({
                            "column": c.column,
                            "from": c.from,
                            "to": c.to,
                        })).collect::<Vec<_>>(),
                        "notes": r.notes,
                    });
                    if let Some(why) = r.status.why() {
                        row["why"] = why.into();
                    }
                    row
                })
                .collect();
            json!({
                "file": file.file,
                "catalog": file.catalog,
                "looked_up": file.rows.len(),
                "verified": n(|s| *s == Status::Verified),
                "conflict": n(|s| matches!(s, Status::Conflict(_))),
                "missing": n(|s| matches!(s, Status::Missing(_))),
                "skipped": n(|s| matches!(s, Status::Skipped(_))),
                "without_lcsc": file.without_lcsc,
                "written": file.written,
                "notes": file.notes,
                "rows": rows,
            })
        })
        .collect();
    json!({
        "command": "catalog refresh",
        "ok": !report.has_findings(),
        "dry_run": report.dry_run,
        "requests": report.requests,
        "files": files,
        "unknown_lcsc": report.unknown_lcsc,
    })
}

// ---- age -------------------------------------------------------------------------------

/// A row whose numbers are old, or not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aged {
    pub file: String,
    pub line: usize,
    /// The sku of the row's offer: the `jlcpcb` offer's, else the `lcsc` one's.
    pub lcsc: String,
    /// The day the price and stock were read: the supply provider's answer, else the row's
    /// `date` cell. `None` if they are unknown, or the cell is not a date.
    pub date: Option<String>,
    /// How many days before today, `None` if there is no date or it is not one.
    pub days: Option<i64>,
    /// Why nobody knows the price and stock (ADR 0047), for a row in
    /// [`AgeReport::unknown`]; `None` for a row in [`AgeReport::old`].
    pub unknown: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeReport {
    pub today: String,
    pub days: u32,
    /// Rows with an offer, which are the rows with a price to age.
    pub rows: usize,
    /// Rows whose price and stock were read more than `days` days ago, or whose `date` cell
    /// is not a date.
    pub old: Vec<Aged>,
    /// Rows whose price and stock are unknown: no provider has the part and the row has no
    /// `date`. Unknown is not old, and not zero.
    pub unknown: Vec<Aged>,
}

pub fn render_age(report: &AgeReport) -> String {
    let mut out = String::new();
    for a in &report.old {
        let how = match (&a.date, a.days) {
            (Some(d), Some(n)) => format!("read {d}, {n} days ago"),
            (Some(d), None) => format!("date `{d}` is not like 2026-10-31"),
            (None, _) => "unknown".to_string(),
        };
        out.push_str(&format!("{}:{} {}: {how}\n", a.file, a.line, a.lcsc));
    }
    for a in &report.unknown {
        out.push_str(&format!(
            "{}:{} {}: price and stock unknown ({})\n",
            a.file,
            a.line,
            a.lcsc,
            a.unknown.as_deref().unwrap_or("no answer")
        ));
    }
    out.push_str(&format!(
        "{} of {} rows have a price and stock read more than {} days before {}; {} of {} have them unknown{}\n",
        report.old.len(),
        report.rows,
        report.days,
        report.today,
        report.unknown.len(),
        report.rows,
        if report.old.is_empty() && report.unknown.is_empty() {
            ""
        } else {
            "; configure a supply provider ([supply] in netsmith.toml, ADR 0047) or read the supplier's page by hand (`netsmith catalog refresh` does not write price or stock, ADR 0039)"
        }
    ));
    out
}

/// The report of `catalog age` as `--format json` prints it: what [`render_age`] says, as data.
/// The `old` rows have their `date` and `days` (none when the cell is not a date), the `unknown`
/// ones the `why` nobody knows the price and stock.
pub fn json_age(report: &AgeReport) -> serde_json::Value {
    use serde_json::json;
    let row = |a: &Aged| {
        let mut row = json!({"file": a.file, "line": a.line, "lcsc": a.lcsc});
        if a.unknown.is_none() {
            row["date"] = json!(a.date);
            row["days"] = json!(a.days);
        } else {
            row["why"] = json!(a.unknown);
        }
        row
    };
    json!({
        "command": "catalog age",
        "ok": true,
        "today": report.today,
        "days": report.days,
        "rows": report.rows,
        "old": report.old.iter().map(row).collect::<Vec<_>>(),
        "unknown": report.unknown.iter().map(row).collect::<Vec<_>>(),
    })
}
