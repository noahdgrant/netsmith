//! Order tables (page 07, 4.3): header paths, cell types, `.mpn` always a column and
//! unique, a source on every row, never both rows and `from`.
//!
//! - A column is a member of the part that holds a value: a quantity, `Bool`, text, an enum
//!   or a curve (4.3.2). A cell is a constant of its column's type ([`cell`]): a quantity, a
//!   range or a tolerance of the column's quantity (a narrowing), `true` or `false`, a text, a
//!   variant or a set of variants of the column's enum, a curve of its type or a value of the
//!   curve's `Y`.
//! - `.mpn` is a column, and no two rows have one `.mpn` (4.3.3). A row with no source is the
//!   parser's error (4.3.1).
//! - A part has one order table: its rows or a family catalog, never both (4.3.7). Whether the
//!   catalog exists and has the columns is `catalog.rs`'s (page 08).
//!
//! Awaiting the owner's review (no table row gives these messages): an order table outside a
//! part, a second order table, a column that is not a value or is named twice, no `.mpn`
//! column, a row with the wrong number of cells, and a cell that is not a constant.

use std::collections::BTreeMap;

use netsmith_syntax::ast::{self, ExprKind};

use crate::body::Lower;
use crate::consts;
use crate::diag::{Diagnostic, line_of};
use crate::display;
use crate::enums;
use crate::expr::{snippet, words};
use crate::ir::{DefKind, OrderRow, OrderRows, OrderTable, Place, Step, Stmt, Supplier, Ty, Value};
use crate::pins::key;
use crate::source::At;

/// `"3.3"` for `.vout.voltage` (07 4.3.2).
pub const CELL_TYPE: &str = "07-order-cell-type";
/// Two rows with one `.mpn` (07 4.3.3).
pub const MPN_TWICE: &str = "07-order-mpn-twice";

// The rules below have no table row: their messages await the owner's review.

/// An order table in a module, an interface, a board or a system.
pub const OUTSIDE_PART: &str = "07-order-outside-part";
/// A second order table: rows and `from` both, or two of one (07 4.3.7).
pub const TWICE: &str = "07-order-twice";
/// A column that is not a value, or one named twice.
pub const COLUMN: &str = "07-order-column";
/// No `.mpn` column (07 4.3.3).
pub const NO_MPN: &str = "07-order-no-mpn";
/// A row with more or fewer cells than the header has columns.
pub const CELLS: &str = "07-order-cells";
/// A cell that is not a constant.
pub const NOT_CONSTANT: &str = "07-order-not-constant";

/// `order (...) { rows }` or `order (...) from "name"`: `Def::order`.
pub(crate) fn lower_order(lw: &mut Lower<'_>, stmt: &ast::Order, _out: &mut Vec<Stmt>) {
    let Some(def) = lw.def else {
        return;
    };
    let at = lw.at(stmt.span);
    match lw.cx.program.def(def).kind {
        DefKind::Part => {}
        // `kinds.rs` says a generic has no order codes.
        DefKind::Generic => return,
        kind => {
            let message = format!(
                "{} has no order codes: only a part is bought, and each of its rows is one code",
                display::kind_words(kind)
            );
            report(lw, OUTSIDE_PART, at, message);
            return;
        }
    }
    if let Some(first) = &lw.cx.program.def(def).order {
        let line = line_of(&lw.cx.sources, first.at);
        let both = matches!(first.rows, OrderRows::Catalog(_))
            != matches!(stmt.body, ast::OrderBody::From(_));
        let message = if both {
            format!(
                "a part's order codes are its rows or a family catalog, never both; the other is at line {line}"
            )
        } else {
            format!("a part has one order table; the other is at line {line}")
        };
        report(lw, TWICE, at, message);
        return;
    }

    let columns = columns(lw, stmt);
    let has_mpn = columns.iter().flatten().any(|c| {
        matches!(c.steps.as_slice(), [Step::Member(d, m)]
            if *d == def && lw.cx.program.member(def, *m).name == "mpn")
    });
    if !has_mpn {
        report(
            lw,
            NO_MPN,
            at,
            "an order table has `.mpn` as a column: each row is one order code",
        );
    }

    let rows = match &stmt.body {
        ast::OrderBody::From(name) => OrderRows::Catalog(name.plain().unwrap_or_default()),
        ast::OrderBody::Rows(rows) => {
            let mpn = columns.iter().position(|c| {
                c.as_ref().is_some_and(|c| {
                    matches!(c.steps.as_slice(), [Step::Member(d, m)]
                        if *d == def && lw.cx.program.member(def, *m).name == "mpn")
                })
            });
            let mut seen: BTreeMap<String, At> = BTreeMap::new();
            let mut out = Vec::new();
            for row in rows {
                let lowered = lower_row(lw, &columns, stmt, row);
                if let Some(i) = mpn
                    && let Some(Some(Value::Text(code))) = lowered.cells.get(i)
                {
                    let cell_at = lw.at(row.cells[i].span);
                    if seen.contains_key(code) {
                        report(lw, MPN_TWICE, cell_at, format!("{code:?} is in two rows"));
                    } else {
                        seen.insert(code.clone(), cell_at);
                    }
                }
                out.push(lowered);
            }
            OrderRows::Inline(out)
        }
    };
    let columns = columns.into_iter().flatten().collect();
    lw.cx.program.defs[def.index()].order = Some(OrderTable { columns, rows, at });
}

/// The header's columns, each a member of the part that holds a value (`None` where it is
/// not, its error reported).
fn columns(lw: &mut Lower<'_>, stmt: &ast::Order) -> Vec<Option<Place>> {
    let mut out: Vec<Option<Place>> = Vec::new();
    for path in &stmt.columns {
        let Some(place) = crate::paths::lower_path(lw, path) else {
            out.push(None);
            continue;
        };
        let at = lw.at(path.span);
        let text = snippet(lw, at);
        let value = matches!(
            &place.ty,
            Ty::Quantity(_)
                | Ty::Bool
                | Ty::Text
                | Ty::Enum(_)
                | Ty::EnumSet(_)
                | Ty::Curve { .. }
                | Ty::Error
        );
        if !value {
            let message = format!(
                "a column of an order table is a value, and `{text}` is {}",
                words(lw, &place.ty)
            );
            report(lw, COLUMN, at, message);
            out.push(None);
            continue;
        }
        let k = key(&place.steps);
        if k.is_some() && out.iter().flatten().any(|c| key(&c.steps) == k) {
            report(lw, COLUMN, at, format!("`{text}` is a column twice"));
            out.push(None);
            continue;
        }
        out.push(Some(place));
    }
    out
}

/// A row: a value for each column, its source and its supplier codes.
fn lower_row(
    lw: &mut Lower<'_>,
    columns: &[Option<Place>],
    stmt: &ast::Order,
    row: &ast::OrderRow,
) -> OrderRow {
    let at = lw.at(row.span);
    if row.cells.len() != columns.len() {
        let message = format!(
            "this row has {} values, and the header {} columns",
            row.cells.len(),
            columns.len()
        );
        report(lw, CELLS, at, message);
    }
    let mut cells = Vec::new();
    for (i, column) in columns.iter().enumerate() {
        let value = match (column, row.cells.get(i)) {
            (Some(c), Some(e)) => {
                let path = snippet(lw, lw.at(stmt.columns[i].span));
                cell(lw, &path, &c.ty, e)
            }
            _ => None,
        };
        cells.push(value);
    }
    OrderRow {
        cells,
        source: row
            .source
            .as_ref()
            .and_then(|t| t.plain())
            .unwrap_or_default(),
        suppliers: row
            .suppliers
            .iter()
            .map(|s| Supplier {
                supplier: s.supplier.name.clone(),
                code: s.code.plain().unwrap_or_default(),
                class: s.class.as_ref().map(|c| c.name.clone()),
            })
            .collect(),
        at,
    }
}

/// What a column holds or a cell is, in a message: `V`, `text`, `a Bool`, `a Dielectric`.
fn what(lw: &Lower<'_>, ty: &Ty) -> String {
    match ty {
        Ty::Quantity(q) => {
            let unit = display::unit(*q);
            if unit.is_empty() {
                "a number".to_string()
            } else {
                unit
            }
        }
        Ty::Text => "text".to_string(),
        t => words(lw, t),
    }
}

/// A cell: a constant of its column's type, or `None` with its error reported.
fn cell(lw: &mut Lower<'_>, path: &str, column: &Ty, e: &ast::Expr) -> Option<Value> {
    let at = lw.at(e.span);
    let mut inner = e;
    while let ExprKind::Paren(x) = &inner.kind {
        inner = x;
    }
    let (value, ty) = match &inner.kind {
        ExprKind::Variant { enum_name, variant } => {
            let en = enums::resolve(lw.cx, lw.file, enum_name)?;
            let v = enums::variant(lw.cx, lw.file, en, variant)?;
            (Value::Variant(en, v), Ty::Enum(en))
        }
        ExprKind::VariantSet {
            enum_name,
            variants,
        } => {
            let en = enums::resolve(lw.cx, lw.file, enum_name)?;
            let mut set = std::collections::BTreeSet::new();
            for v in variants {
                set.insert(enums::variant(lw.cx, lw.file, en, v)?);
            }
            (Value::Variants(en, set), Ty::EnumSet(en))
        }
        // A bare name: a variant written without its enum (page 03), or a type; the
        // expression's own message says which.
        ExprKind::TypeName(_) => {
            crate::expr::lower_expr_for(lw, inner, Some(column));
            return None;
        }
        _ => match consts::eval(inner) {
            Ok(Some(c)) => (c.value, c.ty),
            Ok(None) => {
                // A cell is a constant (07 4.3.2): nothing here needs a full expression.
                let message = format!(
                    "a cell of an order table is a constant, and `{}` is not",
                    snippet(lw, at)
                );
                report(lw, NOT_CONSTANT, at, message);
                return None;
            }
            Err(err) => {
                lw.cx
                    .report(Diagnostic::error(err.rule, lw.at(err.span), err.message));
                return None;
            }
        },
    };
    if fits(column, &ty) {
        return Some(value);
    }
    let message = format!(
        "`{path}` holds {}, but this cell is {}",
        what(lw, column),
        what(lw, &ty)
    );
    report(lw, CELL_TYPE, at, message);
    None
}

/// Whether a constant of type `have` fits a column of type `column`.
fn fits(column: &Ty, have: &Ty) -> bool {
    match (column, have) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::Quantity(a), Ty::Quantity(b)) => crate::expr::same_q(*a, *b),
        (Ty::Enum(a) | Ty::EnumSet(a), Ty::Enum(b) | Ty::EnumSet(b)) => a == b,
        (Ty::Curve { y, .. }, Ty::Quantity(_)) => fits(y, have),
        (Ty::Curve { y: ya, x: xa }, Ty::Curve { y: yb, x: xb }) => {
            crate::expr::same_q(*xa, *xb) && fits(ya, yb)
        }
        (a, b) => a == b,
    }
}

fn report(lw: &mut Lower<'_>, rule: &'static str, at: At, message: impl Into<String>) {
    lw.cx.report(Diagnostic::error(rule, at, message));
}
