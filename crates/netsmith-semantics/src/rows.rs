//! Catalog rows (page 08, 4.1), typed by their part's order header. The solve calls
//! [`load_rows`], and a CI test runs it over std's catalogs (open question 17).
//!
//! - **A cell is a value as page 01 writes it** (08 2): a quantity with its unit, a range or a
//!   tolerance; a curve, as page 11 writes it; an enum variant's name (`X7R`, or
//!   `Dielectric::X7R`); `true` or `false`; or text with no quotes (`0402`).
//! - **A cell is inside every narrowing the part states of its member** in its own body, with
//!   a constant (`.max_power >= 0W`, `.x &= 1V..5V`), 08 4.1.3.
//! - **An empty cell is allowed for an `optional` member, or one with a default** (08 4.1.4;
//!   the owner, 2026-12-22): the default fills it. Any other empty cell is an error.
//! - **A row states its source** (08 4.1.2), and **is one part,** known by its manufacturer and
//!   `.mpn`, across every file of the catalog (08 4.1.1).
//! - **Its offers are its supplier columns** (08 4.5.1): an empty cell is a supplier that does
//!   not sell it, and a class is one of its supplier's classes.
//! - **A package** in a part whose pin tables name packages has a pin table (07 4.1.2).
//!
//! A row with an error does not load. Header errors are the check's (`catalog.rs`): a column
//! the header does not list is skipped here.
//!
//! Awaiting the owner's review (no table row gives these messages): a cell of the wrong type
//! other than a number with no unit, a row with more cells than the header, a class that is
//! not one of its supplier's, a class with no number, a package with no pin table, a file
//! that is not CSV.

use std::collections::BTreeMap;

use netsmith_syntax::Span;
use netsmith_syntax::ast::RelationOp;

use crate::Checked;
use crate::catalog::{self, CLASSES, Role};
use crate::consts::{self, ConstRange};
use crate::csv;
use crate::diag::Diagnostic;
use crate::display;
use crate::expr::same_q;
use crate::ids::{DefId, MemberId};
use crate::ir::{
    Base, CatalogDecl, CatalogRow, Program, QTy, Step, Stmt, Supplier, TExpr, TExprKind, TempKind,
    Ty, Value,
};
use crate::source::{At, FileId, Sources};

/// `resistor.csv line 2: every row states its source` (08 4.1.2).
pub const NO_SOURCE: &str = "08-row-no-source";
/// `` resistor.csv line 2, resistance: `10k` has no unit; write `10kohm` `` (08 4.1.3).
pub const CELL_TYPE: &str = "08-row-cell-type";
/// `` resistor.csv line 3: `max_power` is empty, and `.max_power` is not optional `` (08 4.1.4).
pub const EMPTY: &str = "08-row-empty";
/// `resistor.csv line 4: max_power -1W is outside what Resistor states (0W..)` (08 4.1.3).
pub const OUTSIDE: &str = "08-row-outside";
/// `UNI-ROYAL 0402WGF1001TCE is in resistor.csv line 2 and catalogs/resistor.csv line 7`.
pub const TWICE: &str = "08-row-twice";

// The rules below have no table row: their messages await the owner's review.

/// A row with more cells than the header has columns.
pub const CELLS: &str = "08-row-cells";
/// A supplier's class that is not one of its classes, or a class with no number (08 4.5.1).
pub const CLASS: &str = "08-row-class";
/// A package with no pin table (07 4.1.2).
pub const PACKAGE: &str = "08-row-package";

/// Every row of the family's files, and the errors of the rows that do not load.
pub fn load_rows(checked: &Checked, family: &str) -> (Vec<CatalogRow>, Vec<Diagnostic>) {
    let Some(decl) = checked.program.catalogs.get(family) else {
        return (Vec::new(), Vec::new());
    };
    let mut loader = Loader::new(&checked.program, &checked.sources, decl);
    for &file in &decl.files {
        loader.file(file);
    }
    (loader.rows, loader.diags)
}

/// A column of the order header, as the rows read it.
struct Column {
    name: String,
    ty: Ty,
    optional: bool,
    /// The part, or a generic it provides, gives it a default (`?=`), which fills an empty
    /// cell (the owner, 2026-12-22).
    default: bool,
    /// What the part states of it, with a constant.
    narrowing: Option<ConstRange>,
}

struct Loader<'a> {
    program: &'a Program,
    sources: &'a Sources,
    part: DefId,
    columns: Vec<Column>,
    /// The packages the part's pin tables name (none: every package).
    packages: Vec<&'a str>,
    /// Each part's first row: its file and line.
    seen: BTreeMap<(String, String), (FileId, usize)>,
    rows: Vec<CatalogRow>,
    diags: Vec<Diagnostic>,
}

impl<'a> Loader<'a> {
    fn new(program: &'a Program, sources: &'a Sources, decl: &'a CatalogDecl) -> Loader<'a> {
        let def = program.def(decl.part);
        let columns = decl
            .columns
            .iter()
            .map(|place| {
                let member = place.steps.iter().rev().find_map(|s| match s {
                    Step::Member(d, m) => Some((*d, *m)),
                    _ => None,
                });
                let optional = member.is_some_and(|(d, m)| program.member(d, m).optional);
                let (narrowing, default) = match place.steps.as_slice() {
                    [Step::Member(d, m)] if *d == decl.part => (
                        narrowing(&def.body, decl.part, *m),
                        has_default(program, decl.part, *m),
                    ),
                    _ => (None, false),
                };
                Column {
                    name: catalog::column_name(program, place),
                    ty: place.ty.clone(),
                    optional,
                    default,
                    narrowing,
                }
            })
            .collect();
        Loader {
            program,
            sources,
            part: decl.part,
            columns,
            packages: def
                .pins
                .iter()
                .flat_map(|t| &t.packages)
                .map(String::as_str)
                .collect(),
            seen: BTreeMap::new(),
            rows: Vec::new(),
            diags: Vec::new(),
        }
    }

    fn file(&mut self, file: FileId) {
        let text = self.sources.text(file);
        let name = self.sources.name(file).to_string();
        let records = match csv::records(text) {
            Ok(r) => r,
            Err((line, message)) => {
                let start = catalog::line_start(text, line);
                let at = At::new(file, Span::new(start, start));
                self.diags.push(Diagnostic::error(
                    catalog::CSV,
                    at,
                    format!("{name} {message}"),
                ));
                return;
            }
        };
        let Some((head, rows)) = records.split_first() else {
            return;
        };
        let names: Vec<String> = self.columns.iter().map(|c| c.name.clone()).collect();
        let roles = catalog::roles(&names, head);
        for record in rows {
            if let Some(row) = self.row(file, &name, &roles, record) {
                self.rows.push(row);
            }
        }
    }

    /// A row, or `None` with its errors reported.
    fn row(
        &mut self,
        file: FileId,
        name: &str,
        roles: &[Role],
        record: &csv::Record,
    ) -> Option<CatalogRow> {
        let line = record.line;
        let mut ok = true;
        let mut errors = Vec::new();
        if record.cells.len() > roles.len() {
            errors.push(Diagnostic::error(
                CELLS,
                At::new(file, record.span()),
                format!(
                    "{name} line {line}: this row has {} cells, and the header {} columns",
                    record.cells.len(),
                    roles.len()
                ),
            ));
            ok = false;
        }
        let cell = |i: usize| record.cells.get(i).map_or("", |c| c.trim());
        let cell_at = |i: usize| {
            At::new(
                file,
                record
                    .spans
                    .get(i)
                    .copied()
                    .unwrap_or_else(|| Span::at(record.span().end)),
            )
        };

        let mut cells: Vec<Option<Value>> = vec![None; self.columns.len()];
        let mut source = String::new();
        let mut codes: BTreeMap<&str, String> = BTreeMap::new();
        let mut classes: BTreeMap<&str, (String, At)> = BTreeMap::new();
        for (i, role) in roles.iter().enumerate() {
            let text = cell(i);
            match *role {
                Role::Column(c) => {
                    let column = &self.columns[c];
                    if text.is_empty() {
                        if !column.optional && !column.default {
                            errors.push(Diagnostic::error(
                                EMPTY,
                                cell_at(i),
                                format!(
                                    "{name} line {line}: `{n}` is empty, and `.{n}` is not optional",
                                    n = column.name
                                ),
                            ));
                            ok = false;
                        }
                        continue;
                    }
                    match self.value(column, text) {
                        Ok(v) => cells[c] = Some(v),
                        Err((rule, message)) => {
                            errors.push(Diagnostic::error(
                                rule,
                                cell_at(i),
                                format!("{name} line {line}{message}"),
                            ));
                            ok = false;
                        }
                    }
                }
                Role::Source => source = text.to_string(),
                Role::Supplier(s) if !text.is_empty() => {
                    codes.insert(s, text.to_string());
                }
                Role::Class(s) if !text.is_empty() => {
                    classes.insert(s, (text.to_string(), cell_at(i)));
                }
                _ => {}
            }
        }
        if source.is_empty() {
            errors.push(Diagnostic::error(
                NO_SOURCE,
                At::new(file, record.span()),
                format!("{name} line {line}: every row states its source"),
            ));
            ok = false;
        }

        let mut suppliers = Vec::new();
        for s in catalog::SUPPLIERS {
            let class = classes.remove(s);
            if let Some((class, at)) = &class {
                let known = CLASSES
                    .iter()
                    .find(|(c, _, _)| c == s)
                    .map_or(&[][..], |(_, _, k)| *k);
                if !known.contains(&class.as_str()) {
                    errors.push(Diagnostic::error(
                        CLASS,
                        *at,
                        format!(
                            "{name} line {line}: {s} has no class `{class}`; its classes are {}",
                            catalog::list(known)
                        ),
                    ));
                    ok = false;
                } else if !codes.contains_key(s) {
                    errors.push(Diagnostic::error(
                        CLASS,
                        *at,
                        format!("{name} line {line}: the row gives a {s} class and no {s} number"),
                    ));
                    ok = false;
                }
            }
            if let Some(code) = codes.remove(s) {
                suppliers.push(Supplier {
                    supplier: s.to_string(),
                    code,
                    class: class.map(|(c, _)| c),
                });
            }
        }

        let text_of = |want: &str| {
            self.columns
                .iter()
                .position(|c| c.name == want)
                .and_then(|i| match &cells[i] {
                    Some(Value::Text(t)) => Some(t.clone()),
                    _ => None,
                })
        };
        if let Some(package) = text_of("package")
            && !self.packages.is_empty()
            && !self.packages.contains(&package.as_str())
        {
            let i = roles
                .iter()
                .position(|r| matches!(r, Role::Column(c) if self.columns[*c].name == "package"))
                .unwrap_or(0);
            errors.push(Diagnostic::error(
                PACKAGE,
                cell_at(i),
                format!(
                    "{name} line {line}: {package:?} has no pin table in {}",
                    self.program.def(self.part).name
                ),
            ));
            ok = false;
        }

        if ok && let Some(mpn) = text_of("mpn") {
            let maker = text_of("manufacturer").unwrap_or_default();
            let key = (maker.clone(), mpn.clone());
            if let Some(&(first, first_line)) = self.seen.get(&key) {
                let part = if maker.is_empty() {
                    mpn
                } else {
                    format!("{maker} {mpn}")
                };
                errors.push(
                    Diagnostic::error(
                        TWICE,
                        At::new(file, record.span()),
                        format!(
                            "{part} is in {} line {first_line} and {name} line {line}",
                            self.sources.name(first)
                        ),
                    )
                    .with_related(
                        {
                            let start = catalog::line_start(self.sources.text(first), first_line);
                            At::new(first, Span::new(start, start))
                        },
                        "the first row",
                    ),
                );
                ok = false;
            } else {
                self.seen.insert(key, (file, line));
            }
        }

        self.diags.extend(errors);
        ok.then_some(CatalogRow {
            file,
            line,
            cells,
            source,
            suppliers,
        })
    }

    /// A cell's value, or its rule and its message after the line (`, resistance: ...`).
    fn value(&self, column: &Column, text: &str) -> Result<Value, (&'static str, String)> {
        let col = &column.name;
        let part = &self.program.def(self.part).name;
        match &column.ty {
            Ty::Text => Ok(Value::Text(text.to_string())),
            Ty::Bool => match text {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                _ => Err((CELL_TYPE, format!(", {col}: `{text}` is not true or false"))),
            },
            Ty::Enum(e) | Ty::EnumSet(e) => {
                let en = self.program.enum_(*e);
                let bare = |w: &str| {
                    let w = w.trim();
                    let w = w
                        .strip_prefix(&format!("{}::", en.name))
                        .unwrap_or(w)
                        .to_string();
                    en.variant_named(&w).ok_or(w)
                };
                let unknown = |w: String| {
                    let names: Vec<&str> = en.variants.iter().map(|v| v.name.as_str()).collect();
                    (
                        CELL_TYPE,
                        format!(
                            ", {col}: {} has no variant `{w}`; its variants are {}",
                            en.name,
                            catalog::list(&names)
                        ),
                    )
                };
                if matches!(column.ty, Ty::Enum(_)) {
                    return bare(text).map(|v| Value::Variant(*e, v)).map_err(unknown);
                }
                let inner = text.trim_start_matches('{').trim_end_matches('}');
                let mut set = std::collections::BTreeSet::new();
                for w in inner.split(',').filter(|w| !w.trim().is_empty()) {
                    set.insert(bare(w).map_err(unknown)?);
                }
                Ok(Value::Variants(*e, set))
            }
            Ty::Quantity(q) => {
                let r = self.quantity(column, text)?;
                if let Some(n) = column.narrowing
                    && !inside(&r, &n)
                {
                    return Err((
                        OUTSIDE,
                        format!(
                            ": {col} {text} is outside what {part} states ({})",
                            display::literal(&n, *q)
                        ),
                    ));
                }
                Ok(Value::Range(r))
            }
            Ty::Curve { y, x } => {
                let (expr, errors) = netsmith_syntax::parse_expr(text);
                let value = if errors.is_empty() {
                    consts::eval(&expr).ok().flatten()
                } else {
                    None
                };
                match value {
                    Some(c) if curve_fits(y, *x, &c.ty) => Ok(c.value),
                    _ => Err((
                        CELL_TYPE,
                        format!(
                            ", {col}: `{text}` is not a {}",
                            display::ty(self.program, &column.ty)
                        ),
                    )),
                }
            }
            // A column that did not type: its error is the check's.
            _ => Err((CELL_TYPE, format!(", {col}: `{text}` cannot be read"))),
        }
    }

    /// A quantity cell: its range and its type.
    fn quantity(&self, column: &Column, text: &str) -> Result<ConstRange, (&'static str, String)> {
        let col = &column.name;
        let Ty::Quantity(want) = column.ty else {
            unreachable!("a quantity column")
        };
        let read = |t: &str| -> Option<(ConstRange, QTy)> {
            let (expr, errors) = netsmith_syntax::parse_expr(t);
            if !errors.is_empty() {
                return None;
            }
            consts::eval(&expr).ok().flatten()?.as_quantity()
        };
        if let Some((r, q)) = read(text) {
            if same_q(q, want) {
                return Ok(r);
            }
            // `10` in a column of ohm reads as a Number: say it has no unit.
            if !q.is_number() {
                return Err((
                    CELL_TYPE,
                    format!(
                        ", {col}: `.{col}` holds {}, but `{text}` is {}",
                        display::unit_words(want),
                        display::unit_words(q)
                    ),
                ));
            }
        }
        let unit = if want.temp == TempKind::Point {
            "degC".to_string()
        } else {
            display::unit(want)
        };
        let with_unit = format!("{text}{unit}");
        if !unit.is_empty() && read(&with_unit).is_some_and(|(_, q)| same_q(q, want)) {
            return Err((
                CELL_TYPE,
                format!(", {col}: `{text}` has no unit; write `{with_unit}`"),
            ));
        }
        Err((
            CELL_TYPE,
            format!(
                ", {col}: `{text}` is not a value of {}",
                display::unit_words(want)
            ),
        ))
    }
}

/// Whether a curve constant of type `have` fits a column `y over x`: the same curve, or one
/// value of `y` (11 4.4.1).
fn curve_fits(y: &Ty, x: QTy, have: &Ty) -> bool {
    match (y, have) {
        (Ty::Quantity(a), Ty::Quantity(b)) => same_q(*a, *b),
        (_, Ty::Curve { y: hy, x: hx }) => same_q(x, *hx) && curve_fits(y, x, hy),
        _ => false,
    }
}

/// Whether every value of `r` is in `n`.
fn inside(r: &ConstRange, n: &ConstRange) -> bool {
    let lo = match (n.lo, r.lo) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(a), Some(b)) => b >= a,
    };
    let hi = match (n.hi, r.hi) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(a), Some(b)) => b <= a,
    };
    lo && hi
}

/// What a part's body states of one of its members with a constant: `.x >= 0W`,
/// `.x <= 5V`, `.x &= 1V..5V`, `0W <= .x`. The statements inside an `if`, a `match` or a
/// `for` hold only on some boards, and are not read.
/// Whether the part `part`, or a generic it has `member` from, gives `member` a default
/// (`.bias_ratio ?= 1`) at the top of its body.
fn has_default(program: &Program, part: DefId, member: MemberId) -> bool {
    let defaults = |body: &[Stmt], d: DefId, m: MemberId| {
        body.iter().any(|s| {
            matches!(s, Stmt::Relation(r) if r.op == RelationOp::Default
                && matches!(&r.left.kind, TExprKind::Place(p)
                    if p.base == Base::Block
                        && matches!(p.steps.as_slice(), [Step::Member(x, y)] if *x == d && *y == m)))
        })
    };
    let def = program.def(part);
    defaults(&def.body, part, member)
        || def
            .inherited
            .iter()
            .filter(|(_, own)| **own == member)
            .any(|(&(g, m), _)| defaults(&program.def(g).body, g, m))
}

fn narrowing(body: &[Stmt], part: DefId, member: MemberId) -> Option<ConstRange> {
    let mut out: Option<ConstRange> = None;
    let is_member = |e: &TExpr| {
        matches!(&e.kind, TExprKind::Place(p)
            if p.base == Base::Block && matches!(p.steps.as_slice(), [Step::Member(d, m)] if *d == part && *m == member))
    };
    for stmt in body {
        let Stmt::Relation(rel) = stmt else { continue };
        let (constant, op, flipped) = if is_member(&rel.left) {
            (constant(&rel.right), rel.op, false)
        } else if is_member(&rel.right) {
            (constant(&rel.left), rel.op, true)
        } else {
            continue;
        };
        let Some(c) = constant else { continue };
        let bound = match (op, flipped) {
            (RelationOp::Narrow | RelationOp::Equate, _) => c,
            // `.x >= c` holds for every value of `c`: at least its high end.
            (RelationOp::AtLeast, false) | (RelationOp::AtMost, true) => {
                ConstRange::new(c.hi, None)
            }
            (RelationOp::AtMost, false) | (RelationOp::AtLeast, true) => {
                ConstRange::new(None, c.lo)
            }
            (RelationOp::Default, _) => continue,
        };
        out = Some(match out {
            None => bound,
            Some(o) => ConstRange::new(
                max_end(o.lo, bound.lo, f64::max),
                max_end(o.hi, bound.hi, f64::min),
            ),
        });
    }
    out
}

/// The tighter of two ends, `None` being open.
fn max_end(a: Option<f64>, b: Option<f64>, pick: fn(f64, f64) -> f64) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(pick(a, b)),
        (a, b) => a.or(b),
    }
}

/// A constant range: a literal, or a range whose ends are literals.
fn constant(e: &TExpr) -> Option<ConstRange> {
    match &e.kind {
        TExprKind::Const(Value::Range(r)) => Some(*r),
        TExprKind::Range(lo, hi) => {
            let end = |x: &Option<Box<TExpr>>, low: bool| match x {
                None => Some(None),
                Some(x) => constant(x).map(|r| if low { r.lo } else { r.hi }),
            };
            Some(ConstRange::new(end(lo, true)?, end(hi, false)?))
        }
        _ => None,
    }
}
