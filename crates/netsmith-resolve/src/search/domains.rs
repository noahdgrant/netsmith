//! Finite domains (07 4.3; 08 4.1–4.4; 12 4.1.4; design 4.4.2–4.4.3): each order's rows, from
//! its inline table or its catalog (`load_rows`), filtered by the board's column narrowings
//! (a text, enum or `Bool` cell equal, a range cell inside) and by the packages a joined pin
//! needs, in the project's order of preference (the lock, the preferred list, the channel's
//! class, the file); and row S7, a fitted part with no `.mpn` (`messages::NO_MPN`).
//!
//! - **Rows.** An inline order's rows are its table's, in the table's order; a catalog's are
//!   `load_rows`'s, read once per family, in file order (std's files, then the project's).
//!   The rows that do not load are reported here, once: the checker does not read the files.
//! - **Filters** (08 4.3.2; open question 2). A column whose slot's class has a constant
//!   narrowing keeps a row whose cell is inside it: a text, `Bool` or variant equal (a set of
//!   variants holding it), a range inside, never only overlapping. An empty cell does not give
//!   what the board asks for, and is refused. A curve cell is not filtered: the search judges
//!   it. A row a filter refuses is kept with why ([`Refused`]), for the nearest rows of S4 and
//!   S6.
//! - **Packages** (07 4.1.3). A pin that only some packages have, joined on the board, keeps
//!   only the rows whose `.package` is one of them.
//! - **Preference** (08 4.4.1; open question 10): the lock's row for the order's instance
//!   path, then the project's preferred list in its order, then each supply channel in the
//!   manifest's order (a channel that sorts by class, `jlcpcb-assembly` and the default:
//!   `basic`, `preferred`, `extended`, then none; any other channel: a row its supplier sells
//!   first), then the file. Price and stock are not read.
//! - **Atoms.** A cell's atom ranges over its row's value: a range is its interval; a `Bool`
//!   is state 0 or 1, a variant its `VariantId`, a text its index in [`OrderDomain::texts`]
//!   of its column. A curve cell keeps the graph's domain (its points are read from the row by
//!   whoever reads the curve), and so does an empty cell of an `optional` member with no
//!   default: the row's pick makes its node not given (`dfs.rs`'s patches; 08 4.1.5), so
//!   `.esr_growth else 1` is 1 for that row.
//! - **Defaults** (08 4.1.4; the owner's decision of 2026-12-22): an empty cell of a member
//!   with a constant default in force (`.bias_ratio ?= 1`) is that default, before the
//!   filters, as if the row wrote it. [`Domains::fill`] sets each cell atom's
//!   domain before any pick: the hull over its order's rows left.
//!
//! This file belongs to P5 (wave C).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::{
    Board, Design, IExpr, InstId, InstKind, OrderId, OrderRowsRef, PinId, PinSource, SlotId,
    Slotted,
};
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ir::{OrderRows, Origin, Program, Supplier, Value};

use crate::Cx;
use crate::messages::NO_MPN;
use crate::model::{AtomId, AtomKind, Dom, Graph, Iv, Pick, Row, RowRef};

/// Each order's rows left, in the order of preference, by `OrderId`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Domains {
    pub orders: Vec<OrderDomain>,
}

/// One order's domain.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderDomain {
    pub order: OrderId,
    /// The rows the filters leave, most preferred first.
    pub rows: Vec<Row>,
    /// The rows a filter refused, in the table's or the files' order, each with why.
    pub refused: Vec<Refused>,
    /// The cell atom of each column, where the graph has one.
    pub atoms: Vec<Option<AtomId>>,
    /// The texts of each column, in the order they are first met over every row (refused
    /// ones too): a text cell's state is its index here.
    pub texts: Vec<Vec<String>>,
    /// The columns of the built-in `.mpn` and `.manufacturer` (12 2.1).
    pub mpn: Option<usize>,
    pub manufacturer: Option<usize>,
}

/// A row a filter refused.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub row: Row,
    pub why: Why,
}

/// Why a filter refused a row.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /// The cell of `column` is not inside what the board states of `slot`, `narrowed` (an
    /// empty cell is inside nothing).
    Column {
        column: usize,
        slot: SlotId,
        narrowed: Value,
    },
    /// The board joins `pin`, which only the packages `packages` have, and the row's package
    /// is another (07 4.1.3).
    Package {
        pin: PinId,
        packages: BTreeSet<String>,
    },
}

impl Domains {
    /// The domain of `order`.
    pub fn of(&self, order: OrderId) -> &OrderDomain {
        &self.orders[order.index()]
    }

    /// Sets each cell atom's domain in `graph` to the hull of its order's rows left (design
    /// 2.1: a cell's domain before any pick). An order with no row left keeps the graph's.
    pub fn fill(&self, graph: &mut Graph) {
        for d in &self.orders {
            for (a, dom) in d.envelope() {
                graph.atoms[a.index()].dom = dom;
            }
        }
    }
}

impl OrderDomain {
    /// The domain each cell atom takes when `row` is picked: one value. A column whose cell
    /// is empty or a curve, or that has no atom, is left out.
    pub fn doms(&self, row: &Row) -> Vec<(AtomId, Dom)> {
        let mut out = Vec::new();
        for (j, atom) in self.atoms.iter().enumerate() {
            let Some(a) = *atom else { continue };
            if let Some(dom) = row
                .cells
                .get(j)
                .and_then(|c| c.as_ref())
                .and_then(|v| self.dom(j, v))
            {
                out.push((a, dom));
            }
        }
        out
    }

    /// The hull of the rows left in each cell atom: what an atom may be before the pick.
    pub fn envelope(&self) -> Vec<(AtomId, Dom)> {
        let mut hull: BTreeMap<AtomId, Dom> = BTreeMap::new();
        for row in &self.rows {
            for (a, dom) in self.doms(row) {
                let merged = match (hull.remove(&a), dom) {
                    (None, d) => d,
                    (Some(Dom::Range(x)), Dom::Range(y)) => Dom::Range(x.hull(y)),
                    (Some(Dom::States(mut x)), Dom::States(y)) => {
                        x.extend(y);
                        Dom::States(x)
                    }
                    (Some(x), _) => x,
                };
                hull.insert(a, merged);
            }
        }
        hull.into_iter().collect()
    }

    /// The row's manufacturer and `.mpn`, its identity (08 4.1.1), where its cells give them.
    pub fn identity(&self, row: &Row) -> (Option<String>, Option<String>) {
        let text = |c: Option<usize>| match c.and_then(|j| row.cells.get(j)) {
            Some(Some(Value::Text(t))) => Some(t.clone()),
            _ => None,
        };
        (text(self.manufacturer), text(self.mpn))
    }

    /// The pick of `row` for this order.
    pub fn pick(&self, row: &Row) -> Pick {
        let (manufacturer, mpn) = self.identity(row);
        Pick {
            order: self.order,
            row: row.at.clone(),
            manufacturer,
            mpn: mpn.unwrap_or_default(),
            cells: row.cells.clone(),
            source: row.source.clone(),
            suppliers: row.suppliers.clone(),
        }
    }

    /// A cell's value as its atom's domain.
    fn dom(&self, column: usize, v: &Value) -> Option<Dom> {
        match v {
            Value::Range(r) => Some(Dom::Range(iv(r))),
            Value::Bool(b) => Some(Dom::States(BTreeSet::from([u32::from(*b)]))),
            Value::Variant(_, var) => Some(Dom::States(BTreeSet::from([var.0]))),
            Value::Variants(_, set) => Some(Dom::States(set.iter().map(|v| v.0).collect())),
            Value::Text(t) => {
                let i = self.texts.get(column)?.iter().position(|x| x == t)?;
                Some(Dom::States(BTreeSet::from([i as u32])))
            }
            Value::Curve(..) => None,
        }
    }
}

/// A constant range as an interval, an open end infinite.
fn iv(r: &ConstRange) -> Iv {
    Iv::new(
        r.lo.unwrap_or(f64::NEG_INFINITY),
        r.hi.unwrap_or(f64::INFINITY),
    )
}

/// The domains of `board`'s orders.
pub(crate) fn domains(cx: &mut Cx<'_>, board: &Board, graph: &Graph) -> Domains {
    let program = cx.program();
    let mut families: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut cells: BTreeMap<(OrderId, usize), AtomId> = BTreeMap::new();
    for (i, a) in graph.atoms.iter().enumerate() {
        if let AtomKind::Cell { order, column } = a.kind {
            cells.insert((order, column), AtomId::new(i));
        }
    }
    let mut orders = Vec::with_capacity(board.orders.len());
    for (o, order) in board.orders.iter().enumerate() {
        let id = OrderId::new(o);
        let rows = match &order.rows {
            OrderRowsRef::Inline => inline_rows(program, order.table_of),
            OrderRowsRef::Catalog(family) => {
                if !families.contains_key(family) {
                    let rows = catalog_rows(cx, family);
                    families.insert(family.clone(), rows);
                }
                families[family].clone()
            }
        };
        cx.work.work += rows.len() as u64;
        let width = order.columns.iter().map(Vec::len).max().unwrap_or(0);
        let column_slot = |j: usize| {
            order
                .columns
                .iter()
                .find_map(|c| c.get(j).copied().flatten())
        };
        let builtin = |name: &str| {
            (0..width).find(|&j| {
                column_slot(j).is_some_and(|s| {
                    let slot = board.slot(s);
                    let m = program.member(board.inst(slot.owner).def, slot.member);
                    m.name == name && matches!(m.origin, Origin::BuiltIn)
                })
            })
        };
        let (mpn, manufacturer, package) =
            (builtin("mpn"), builtin("manufacturer"), builtin("package"));
        // A member's default fills an empty cell (08 4.1.4; the owner's decision of
        // 2026-12-22): `.bias_ratio ?= 1` for a row that publishes no curve.
        let defaults: Vec<Option<Value>> = (0..width)
            .map(|j| {
                let slot = column_slot(j)?;
                let rel = board.class(board.slot(slot).class).default?;
                match &board.relations[rel.index()].right {
                    IExpr::Const(v) => Some(v.clone()),
                    _ => None,
                }
            })
            .collect();
        let mut rows = rows;
        if defaults.iter().any(Option::is_some) {
            for row in &mut rows {
                for (j, default) in defaults.iter().enumerate() {
                    if let Some(v) = default
                        && let Some(cell @ None) = row.cells.get_mut(j)
                    {
                        *cell = Some(v.clone());
                    }
                }
            }
        }
        let mut texts: Vec<Vec<String>> = vec![Vec::new(); width];
        for row in &rows {
            for (j, cell) in row.cells.iter().enumerate().take(width) {
                if let Some(Value::Text(t)) = cell
                    && !texts[j].contains(t)
                {
                    texts[j].push(t.clone());
                }
            }
        }
        // What the board states of each column, by its slots' classes.
        let mut narrowings: Vec<(usize, SlotId, Value)> = Vec::new();
        for columns in &order.columns {
            for (j, slot) in columns.iter().enumerate() {
                let Some(slot) = *slot else { continue };
                if let Some(v) = &board.class(board.slot(slot).class).narrowed
                    && !narrowings.iter().any(|(k, _, w)| *k == j && w == v)
                {
                    narrowings.push((j, slot, v.clone()));
                }
            }
        }
        // The pins only some packages have, joined.
        let needs: Vec<(PinId, BTreeSet<String>)> = order
            .pin_packages
            .iter()
            .filter(|(pin, _)| joined(board, *pin))
            .cloned()
            .collect();
        let mut left = Vec::new();
        let mut refused = Vec::new();
        for row in rows {
            cx.work.work += 1;
            match refusal(&row, &narrowings, package, &needs) {
                Some(why) => refused.push(Refused { row, why }),
                None => left.push(row),
            }
        }
        let domain = OrderDomain {
            order: id,
            rows: Vec::new(),
            refused,
            atoms: (0..width).map(|j| cells.get(&(id, j)).copied()).collect(),
            texts,
            mpn,
            manufacturer,
        };
        let key = board.inst(order.insts[0]).path.key().0;
        let rows = prefer(cx, &domain, &key, left);
        orders.push(OrderDomain { rows, ..domain });
    }
    Domains { orders }
}

/// The rows of `def`'s own order table.
fn inline_rows(program: &Program, def: netsmith_semantics::ids::DefId) -> Vec<Row> {
    let Some(table) = &program.def(def).order else {
        return Vec::new();
    };
    let OrderRows::Inline(rows) = &table.rows else {
        return Vec::new();
    };
    rows.iter()
        .enumerate()
        .map(|(i, r)| Row {
            at: RowRef::Inline(i),
            cells: r.cells.clone(),
            source: r.source.clone(),
            suppliers: r.suppliers.clone(),
            written: Some(r.at),
        })
        .collect()
}

/// A catalog's rows, reporting those that do not load.
fn catalog_rows(cx: &mut Cx<'_>, family: &str) -> Vec<Row> {
    let (rows, diagnostics) = netsmith_semantics::load_rows(cx.project.checked, family);
    for d in diagnostics {
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
    rows.into_iter()
        .map(|r| Row {
            at: RowRef::Catalog {
                file: r.file,
                line: r.line,
            },
            cells: r.cells,
            source: r.source,
            suppliers: r.suppliers,
            written: None,
        })
        .collect()
}

/// Why `row` is refused, if it is: the first column whose cell is not inside the board's
/// narrowing, then the first joined pin its package lacks.
fn refusal(
    row: &Row,
    narrowings: &[(usize, SlotId, Value)],
    package: Option<usize>,
    needs: &[(PinId, BTreeSet<String>)],
) -> Option<Why> {
    for (j, slot, narrowed) in narrowings {
        if !inside(row.cells.get(*j).and_then(|c| c.as_ref()), narrowed) {
            return Some(Why::Column {
                column: *j,
                slot: *slot,
                narrowed: narrowed.clone(),
            });
        }
    }
    let pkg = match package.and_then(|j| row.cells.get(j)) {
        Some(Some(Value::Text(t))) => Some(t.as_str()),
        _ => None,
    };
    for (pin, packages) in needs {
        if !pkg.is_some_and(|p| packages.contains(p)) {
            return Some(Why::Package {
                pin: *pin,
                packages: packages.clone(),
            });
        }
    }
    None
}

/// Whether a cell is inside a narrowing (open question 2): equal, or a range inside. A cell
/// and a narrowing of different kinds, and a curve, are not the filter's to judge.
fn inside(cell: Option<&Value>, narrowed: &Value) -> bool {
    let Some(cell) = cell else { return false };
    match (cell, narrowed) {
        (Value::Range(c), Value::Range(n)) => {
            let lo = match (c.lo, n.lo) {
                (_, None) => true,
                (Some(c), Some(n)) => c >= n,
                (None, Some(_)) => false,
            };
            let hi = match (c.hi, n.hi) {
                (_, None) => true,
                (Some(c), Some(n)) => c <= n,
                (None, Some(_)) => false,
            };
            lo && hi
        }
        (Value::Text(c), Value::Text(n)) => c == n,
        (Value::Bool(c), Value::Bool(n)) => c == n,
        (Value::Variant(e, c), Value::Variant(f, n)) => e != f || c == n,
        (Value::Variant(e, c), Value::Variants(f, n)) => e != f || n.contains(c),
        (Value::Variants(e, c), Value::Variants(f, n)) => e != f || c.is_subset(n),
        (Value::Variants(e, c), Value::Variant(f, n)) => e != f || c.iter().all(|v| v == n),
        _ => true,
    }
}

/// Whether the board joins `pin`: its net holds a pin of another part, or of the board's own
/// bundle (as the elaborator counts a join, open question 2 of elaboration).
fn joined(board: &Board, pin: PinId) -> bool {
    let net = board.net(board.pin(pin).net);
    if net.boundary {
        return true;
    }
    let part = part_of(board, board.pin(pin).owner);
    net.pins.iter().any(|&q| {
        q != pin
            && match &board.pin(q).source {
                PinSource::Alias(p) if *p == pin => false,
                _ => part_of(board, board.pin(q).owner).is_some_and(|p| Some(p) != part),
            }
    })
}

/// The part an instance is, or is inside.
fn part_of(board: &Board, mut inst: InstId) -> Option<InstId> {
    loop {
        let i = board.inst(inst);
        if i.kind == InstKind::Part {
            return Some(inst);
        }
        inst = i.parent?.0;
    }
}

/// `rows` in the project's order of preference for the order at instance path `key`.
fn prefer(cx: &Cx<'_>, domain: &OrderDomain, key: &str, rows: Vec<Row>) -> Vec<Row> {
    let prefs = &cx.project.prefs;
    let locked = cx.project.lock.and_then(|l| l.picks.get(key));
    let default_channels = [String::new()];
    let channels: &[String] = if prefs.channels.is_empty() {
        &default_channels
    } else {
        &prefs.channels
    };
    let mut keyed: Vec<(Vec<usize>, Row)> = rows
        .into_iter()
        .enumerate()
        .map(|(file, row)| {
            let (maker, mpn) = domain.identity(&row);
            let same = |m: &Option<String>, p: &str| {
                mpn.as_deref() == Some(p) && (m.is_none() || *m == maker)
            };
            let mut k = Vec::with_capacity(channels.len() + 3);
            k.push(usize::from(
                !locked.is_some_and(|l| same(&l.manufacturer, &l.mpn)),
            ));
            k.push(
                prefs
                    .preferred
                    .iter()
                    .position(|(m, p)| same(m, p))
                    .unwrap_or(prefs.preferred.len()),
            );
            for channel in channels {
                k.push(channel_rank(channel, &row.suppliers));
            }
            k.push(file);
            (k, row)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, r)| r).collect()
}

/// A row's rank in a supply channel, lowest first. A channel that sorts by class (JLCPCB's
/// assembly stock, and the default, the empty word) ranks `basic`, `preferred`, `extended`,
/// then a row with no class; any other channel ranks a row its supplier sells first.
fn channel_rank(channel: &str, suppliers: &[Supplier]) -> usize {
    match channel {
        "" | "jlcpcb-assembly" => suppliers
            .iter()
            .filter(|s| s.supplier == "lcsc")
            .filter_map(|s| match s.class.as_deref() {
                Some("basic") => Some(0),
                Some("preferred") => Some(1),
                Some("extended") => Some(2),
                _ => None,
            })
            .min()
            .unwrap_or(3),
        other => {
            let supplier = if other == "lcsc-retail" {
                "lcsc"
            } else {
                other
            };
            usize::from(!suppliers.iter().any(|s| s.supplier == supplier))
        }
    }
}

/// Reports every fitted part with no order table and no `.mpn` (S7): static, before the
/// search. A part is fitted unless its `.fitted` is known `false` (12 2.1), and has its
/// `.mpn` when the design knows its text (a narrowing, or a default in force). A part whose
/// `.assembly` is known `None` is made by the board and ordered by nobody, so it needs none.
pub(crate) fn check_mpn(cx: &mut Cx<'_>, board: &Board) {
    let program = cx.program();
    let ordered: BTreeSet<InstId> = board
        .orders
        .iter()
        .flat_map(|o| o.insts.iter().copied())
        .collect();
    let mut found = Vec::new();
    for (i, inst) in board.insts.iter().enumerate() {
        let id = InstId::new(i);
        if inst.kind != InstKind::Part || ordered.contains(&id) {
            continue;
        }
        let def = program.def(inst.def);
        let design = |name: &str| {
            let m = def
                .members
                .iter()
                .position(|m| m.name == name && matches!(m.origin, Origin::BuiltIn))?;
            match inst.members.get(m)? {
                Slotted::Value(s) => Some(&board.class(board.slot(*s).class).design),
                _ => None,
            }
        };
        if matches!(design("fitted"), Some(Design::Known(Value::Bool(false)))) {
            continue;
        }
        // A part nobody fits, which the board makes itself (a hole, a fiducial, a test pad),
        // has no order code (06 4.1 rule 0), so nothing is ordered by its `.mpn`.
        if let Some(Design::Known(Value::Variant(e, v))) = design("assembly")
            && program.enum_(*e).variants[v.index()].name == "None"
        {
            continue;
        }
        if matches!(design("mpn"), Some(Design::Known(Value::Text(_)))) {
            continue;
        }
        let message = format!(
            "`{}` ({}) has no .mpn: give it an order table (page 07) or state .mpn",
            inst.path.key().dotted(),
            def.name
        );
        found.push(Diagnostic::error(NO_MPN, inst.declared, message));
    }
    for d in found {
        if !cx.diagnostics.iter().any(|x| x.message == d.message) {
            cx.report(d);
        }
    }
}

/// The domains of an elaborated board's orders with its lines on `pins`, the quantity graph
/// they fill, and what reading them reported and counted: for the tests (`internals`). A
/// resolve finds them itself.
pub fn order_domains(
    project: &crate::Project<'_>,
    elaborated: &netsmith_elaborate::Elaborated,
    pins: &crate::model::Pins,
) -> (Domains, Graph, Vec<Diagnostic>, crate::Work) {
    let board = &elaborated.board;
    let mut cx = Cx::new(project, crate::Work::default());
    let mut graph = crate::graph::build(&mut cx, board, elaborated.system.as_ref(), pins);
    let found = domains(&mut cx, board, &graph);
    found.fill(&mut graph);
    (found, graph, cx.diagnostics, cx.work)
}

/// What the `.mpn` rule (S7) reports of an elaborated board: for the tests (`internals`).
pub fn mpn_findings(
    project: &crate::Project<'_>,
    elaborated: &netsmith_elaborate::Elaborated,
) -> Vec<Diagnostic> {
    let mut cx = Cx::new(project, crate::Work::default());
    check_mpn(&mut cx, &elaborated.board);
    cx.diagnostics
}
