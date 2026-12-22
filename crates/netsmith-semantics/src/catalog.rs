//! Catalogs (page 08, 4.1–4.2 and 4.5; 13 4.6): which part reads each family, the CSV
//! header line against the order header, `source` and the supplier columns, one part per
//! catalog, a file of no catalog, two project files for one family. Rows are `rows.rs`.
//!
//! - **The header** names the order header's members without their dot, then `source`, then
//!   the supplier columns the file uses ([`SUPPLIERS`], and `lcsc_class` for the supplier
//!   that sorts its parts). It is checked in every check; the rows are checked when they load
//!   (`rows::load_rows`, open question 17).
//! - **A family with no file** in std or the project is an error (open question 16).
//! - **The supplier words** of an inline order row (`lcsc "C25804" basic`, 08 4.5.2) are the
//!   same as the catalog's supplier columns, and are checked here.
//!
//! Awaiting the owner's review (no table row gives these messages): two parts reading one
//! catalog (open question 22), a family with no file (open question 16), and every header
//! error but a column the order header does not list (a missing column, no `source`, a
//! column twice, a member column after `source`, a supplier column before it, a class with
//! no supplier column, a quote left open, an empty file), and a supplier or a class an order
//! row names that does not exist.

use std::collections::BTreeMap;

use netsmith_syntax::Span;
use netsmith_syntax::ast::{ItemKind, OrderBody, StmtKind};

use crate::check::{Asts, CatalogSource, Cx};
use crate::csv::{self, Record};
use crate::diag::{Diagnostic, line_of};
use crate::ids::DefId;
use crate::ir::{CatalogDecl, OrderRows, Place, Program, Step};
use crate::source::{At, CatalogOrigin, FileId};

/// `resistor.csv: `tolerance` is not a column of Resistor's order header` (08 4.1).
pub const NOT_A_COLUMN: &str = "08-catalog-not-a-column";
/// `catalogs/my-parts.csv is not a catalog of any part in scope` (08 4.2.3).
pub const NO_PART: &str = "08-catalog-no-part";
/// `the resistor family has two project files; keep one` (13 4.6).
pub const TWO_FILES: &str = "13-two-family-files";

// The rules below have no table row: their messages await the owner's review.

/// Two parts read one catalog (08 4.2.2).
pub const TWO_PARTS: &str = "08-catalog-two-parts";
/// `order ... from "capacitor"` with no file in std or the project (open question 16).
pub const NO_FILE: &str = "08-catalog-no-file";
/// A header that is not the order header, `source` and the supplier columns.
pub const HEADER: &str = "08-catalog-header";
/// A file that is not CSV: a quote left open.
pub const CSV: &str = "08-catalog-csv";
/// An order row's supplier or class that does not exist (08 4.5).
pub const SUPPLIER: &str = "08-supplier";

/// The suppliers a row may give a number of, in the order of the messages (08 4.5.1).
pub const SUPPLIERS: &[&str] = &["lcsc", "digikey", "mouser"];
/// The suppliers that sort their parts, with their class column and classes.
pub const CLASSES: &[(&str, &str, &[&str])] =
    &[("lcsc", "lcsc_class", &["basic", "preferred", "extended"])];

/// What a column of a catalog file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// The order header's column of this index.
    Column(usize),
    Source,
    /// A supplier's number.
    Supplier(&'static str),
    /// A supplier's class of the part.
    Class(&'static str),
    /// A column the header does not list (its error is the check's).
    Unknown,
}

/// The role of each cell of a header line.
pub(crate) fn roles(columns: &[String], header: &Record) -> Vec<Role> {
    header
        .cells
        .iter()
        .map(|c| {
            let c = c.trim();
            if let Some(i) = columns.iter().position(|n| n == c) {
                Role::Column(i)
            } else if c == "source" {
                Role::Source
            } else if let Some(s) = SUPPLIERS.iter().find(|s| **s == c) {
                Role::Supplier(s)
            } else if let Some((s, _, _)) = CLASSES.iter().find(|(_, col, _)| *col == c) {
                Role::Class(s)
            } else {
                Role::Unknown
            }
        })
        .collect()
}

/// A column's name in a file: its path without the dot (`max_power`, `vout.voltage`).
pub(crate) fn column_name(program: &Program, place: &Place) -> String {
    let names: Vec<&str> = place
        .steps
        .iter()
        .filter_map(|s| match s {
            Step::Member(d, m) => Some(program.member(*d, *m).name.as_str()),
            Step::Field(e, f) => Some(program.enum_(*e).fields[*f].name.as_str()),
            Step::Index(_) => None,
        })
        .collect();
    names.join(".")
}

/// The place of a file's first line, where a message about the whole file points.
pub(crate) fn first_line(text: &str, file: FileId) -> At {
    let end = text.find('\n').unwrap_or(text.len());
    At::new(file, Span::new(0, end))
}

/// Fills `Program::catalogs` from the order tables, and checks every catalog file's header.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    suppliers(asts, cx);

    // The parts that read each family, in the order of the program.
    let mut readers: BTreeMap<String, Vec<DefId>> = BTreeMap::new();
    for (i, d) in cx.program.defs.iter().enumerate() {
        if d.module.is_none() {
            continue;
        }
        if let Some(order) = &d.order
            && let OrderRows::Catalog(family) = &order.rows
        {
            readers
                .entry(family.clone())
                .or_default()
                .push(DefId::new(i));
        }
    }

    two_project_files(asts, cx);

    for (family, parts) in &readers {
        let part = parts[0];
        let first_at = order_at(cx, part);
        for &other in &parts[1..] {
            let message = format!(
                "the {family} catalog belongs to one part, and {} reads it at line {}; {} reads its own family",
                cx.program.def(part).name,
                line_of(&cx.sources, first_at),
                cx.program.def(other).name,
            );
            let at = order_at(cx, other);
            cx.report(Diagnostic::error(TWO_PARTS, at, message));
        }
        let mut files: Vec<&CatalogSource> = asts
            .catalogs
            .iter()
            .filter(|c| &c.family == family)
            .collect();
        files.sort_by_key(|c| c.origin == CatalogOrigin::Project);
        if files.is_empty() {
            cx.report(Diagnostic::error(
                NO_FILE,
                first_at,
                format!("no catalog file `{family}.csv` in std or the project"),
            ));
        }
        let columns = cx
            .program
            .def(part)
            .order
            .as_ref()
            .map(|o| o.columns.clone())
            .unwrap_or_default();
        let names: Vec<String> = columns
            .iter()
            .map(|c| column_name(&cx.program, c))
            .collect();
        for f in &files {
            header(cx, part, &names, f.file);
        }
        cx.program.catalogs.insert(
            family.clone(),
            CatalogDecl {
                family: family.clone(),
                part,
                columns,
                files: files.iter().map(|f| f.file).collect(),
                at: first_at,
            },
        );
    }

    for c in &asts.catalogs {
        if !readers.contains_key(&c.family) {
            let name = cx.sources.name(c.file).to_string();
            let at = first_line(cx.sources.text(c.file), c.file);
            cx.report(Diagnostic::error(
                NO_PART,
                at,
                format!("{name} is not a catalog of any part in scope"),
            ));
        }
    }
}

/// The place of a part's order table.
fn order_at(cx: &Cx, part: DefId) -> At {
    let d = cx.program.def(part);
    d.order.as_ref().map_or(d.at, |o| o.at)
}

/// At most one project file per family (13 4.6).
fn two_project_files(asts: &Asts, cx: &mut Cx) {
    let mut seen: BTreeMap<&str, FileId> = BTreeMap::new();
    for c in &asts.catalogs {
        if c.origin != CatalogOrigin::Project {
            continue;
        }
        match seen.get(c.family.as_str()) {
            None => {
                seen.insert(&c.family, c.file);
            }
            Some(&first) => {
                let at = first_line(cx.sources.text(c.file), c.file);
                let first_at = first_line(cx.sources.text(first), first);
                let note = format!("the other is {}", cx.sources.name(first));
                cx.report(
                    Diagnostic::error(
                        TWO_FILES,
                        at,
                        format!("the {} family has two project files; keep one", c.family),
                    )
                    .with_related(first_at, note),
                );
            }
        }
    }
}

/// A file's header line against the part's order header (08 2, 4.5.1).
fn header(cx: &mut Cx, part: DefId, columns: &[String], file: FileId) {
    let name = cx.sources.name(file).to_string();
    let text = cx.sources.text(file).to_string();
    let records = match csv::records(&text) {
        Ok(r) => r,
        Err((line, message)) => {
            let start = line_start(&text, line);
            cx.report(Diagnostic::error(
                CSV,
                At::new(file, Span::new(start, start)),
                format!("{name} {message}"),
            ));
            return;
        }
    };
    let Some(head) = records.first() else {
        cx.report(Diagnostic::error(
            HEADER,
            At::new(file, Span::default()),
            format!("{name}: the file is empty; its first line names the columns"),
        ));
        return;
    };
    let part_name = cx.program.def(part).name.clone();
    let roles = roles(columns, head);
    let source = roles.iter().position(|r| *r == Role::Source);
    let mut found = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for (i, role) in roles.iter().enumerate() {
        let cell = head.cells[i].trim();
        let at = At::new(file, head.spans[i]);
        if seen.contains(&cell) {
            found.push((HEADER, at, format!("{name}: `{cell}` is a column twice")));
            continue;
        }
        seen.push(cell);
        let message = match role {
            Role::Unknown => Some(format!(
                "{name}: `{cell}` is not a column of {part_name}'s order header"
            )),
            Role::Column(_) if source.is_some_and(|s| i > s) => Some(format!(
                "{name}: `{cell}` comes after `source`; the order header's columns come first, then `source`, then the supplier columns"
            )),
            Role::Supplier(_) | Role::Class(_) if source.is_some_and(|s| i < s) => Some(format!(
                "{name}: `{cell}` is a supplier column, and the supplier columns come after `source`"
            )),
            _ => None,
        };
        if let Some(m) = message {
            let rule = if *role == Role::Unknown {
                NOT_A_COLUMN
            } else {
                HEADER
            };
            found.push((rule, at, m));
        }
    }
    let line = first_line(&text, file);
    for (i, c) in columns.iter().enumerate() {
        if !roles.contains(&Role::Column(i)) {
            found.push((
                HEADER,
                line,
                format!(
                    "{name}: {part_name}'s order header has `.{c}`, and the file has no `{c}` column"
                ),
            ));
        }
    }
    if source.is_none() {
        found.push((
            HEADER,
            line,
            format!("{name}: the file has no `source` column; every row states its source"),
        ));
    }
    for (supplier, column, _) in CLASSES {
        let class = roles.iter().position(|r| *r == Role::Class(supplier));
        if let Some(i) = class
            && !roles.contains(&Role::Supplier(supplier))
        {
            found.push((
                HEADER,
                At::new(file, head.spans[i]),
                format!("{name}: `{column}` is the class of `{supplier}`, and the file has no `{supplier}` column"),
            ));
        }
    }
    for (rule, at, m) in found {
        cx.report(Diagnostic::error(rule, at, m));
    }
}

/// The byte offset of the start of a 1-based line.
pub(crate) fn line_start(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line - 2)
        .map_or(text.len(), |(i, _)| i + 1)
}

/// The supplier words of the parts' inline order rows (08 4.5.2): a supplier of
/// [`SUPPLIERS`], and a class only for one that sorts its parts, one of its classes.
fn suppliers(asts: &Asts, cx: &mut Cx) {
    let mut found = Vec::new();
    for (i, item) in cx.def_items.iter().enumerate() {
        let Some(r) = item else { continue };
        let ItemKind::Definition(d) = &asts.item(*r).kind else {
            continue;
        };
        if cx.program.defs[i].module.is_none() {
            continue;
        }
        let file = asts.file_of(*r);
        for stmt in &d.body.stmts {
            let StmtKind::Order(order) = &stmt.kind else {
                continue;
            };
            let OrderBody::Rows(rows) = &order.body else {
                continue;
            };
            for code in rows.iter().flat_map(|r| &r.suppliers) {
                let word = code.supplier.name.as_str();
                let at = At::new(file, code.supplier.span);
                if !SUPPLIERS.contains(&word) {
                    found.push(Diagnostic::error(
                        SUPPLIER,
                        at,
                        format!(
                            "`{word}` is not a supplier; the suppliers are {}",
                            list(SUPPLIERS)
                        ),
                    ));
                    continue;
                }
                let Some(class) = &code.class else { continue };
                let at = At::new(file, class.span);
                match CLASSES.iter().find(|(s, _, _)| *s == word) {
                    None => found.push(Diagnostic::error(
                        SUPPLIER,
                        at,
                        format!("{word} does not sort its parts, so its code takes no class"),
                    )),
                    Some((_, _, classes)) if !classes.contains(&class.name.as_str()) => {
                        found.push(Diagnostic::error(
                            SUPPLIER,
                            at,
                            format!(
                                "{word} has no class `{}`; its classes are {}",
                                class.name,
                                list(classes)
                            ),
                        ));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    for d in found {
        cx.report(d);
    }
}

/// `a, b and c`.
pub(crate) fn list(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
