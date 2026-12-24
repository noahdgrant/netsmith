//! Pin tables (page 07, 4.1): rows declare pins, packages, one kind per pin across
//! packages, aliases.
//!
//! - [`lower_pins`] lowers a table into `Def::pins` (and its pools into `Def::pools`), and
//!   judges it against the tables before it: a package in one header only, one table with no
//!   package or one per package, and one kind, name, `may_float` or `must_join` and set of
//!   absolute limits for a pin in every package (4.1.2–4.1.3).
//! - A row names a pin: one the table declares (`members.rs` declared it from the first row
//!   that names it), a pin of one of the part's interfaces, or one a generic it provides
//!   declares. A pin declared with `: Pin` in the part is an error (4.1.1).
//! - [`run`], after every body is lowered: a table that names packages needs order codes
//!   that give `.package` (4.1.2), and a pin with no row and no alias that is joined is an
//!   error (4.1.4), in the part and from outside it.
//! - A provider's limits against its generic's are `provides.rs`'s (06 4.4.4).
//!
//! Awaiting the owner's review (no table row gives these messages): a row naming what is not
//! a pin, a pin with two rows in one table, a table with no package beside another table, a
//! pin whose datasheet name, `may_float`/`must_join` or limits differ between packages, a
//! table outside a part, tables that name packages with no `.package` column, an order code
//! whose package has no table, and a pin with no row and no alias that is joined.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::diag::{Diagnostic, line_of};
use crate::expr::{snippet, words};
use crate::ids::{BinderId, DefId, MemberId, PoolId};
use crate::ir::TExpr;
use crate::ir::walk::{self, Visitor};
use crate::ir::{
    Base, DefKind, OrderRows, Origin, PinFacts, PinRow, PinTable, Place, Pool, Program, Step, Stmt,
    TExprKind, Ty, Value,
};
use crate::source::At;
use crate::types;

/// `.en: Pin` and a row `.en ...` (07 4.1.1).
pub const ROW_DECLARED: &str = "07-row-declared";
/// A package in two headers (07 4.1.2).
pub const PACKAGE_TWICE: &str = "07-package-twice";
/// A pin whose kind, name, `may_float`/`must_join` or limits differ between packages (07
/// 4.1.3; only the kind has a table row).
pub const PIN_DIFFERS: &str = "07-pin-differs";

// The rules below have no table row: their messages await the owner's review.

/// A row naming an interface or a value (07 4.1.1).
pub const ROW_NOT_PIN: &str = "07-row-not-pin";
/// A pin with two rows in one table (a member of a group of pins is a pin of its own).
pub const ROW_TWICE: &str = "07-row-twice";
/// A table with no package beside another table (07 4.1.2).
pub const TABLES_MIXED: &str = "07-tables-mixed";
/// A pin table in a module, an interface, a board or a system.
pub const PINS_OUTSIDE_PART: &str = "07-pins-outside-part";
/// Tables that name packages, and order codes that do not give `.package` (07 4.1.2).
pub const PACKAGE_UNSET: &str = "07-package-unset";
/// An order code whose `.package` no table names (07 4.1.2).
pub const PACKAGE_NO_TABLE: &str = "07-package-no-table";
/// A pin with no row and no alias that is joined (07 4.1.4).
pub const NOT_ALIAS: &str = "07-not-alias";

/// A pin of a part as the steps from the part to it, without indexes: `.vin.pos` is
/// `[(Ldo9, vin), (Rail, pos)]`.
pub(crate) type Key = Vec<(DefId, MemberId)>;

/// The key of a place's steps, or `None` when one of them is a field.
pub(crate) fn key(steps: &[Step]) -> Option<Key> {
    let mut k = Vec::new();
    for s in steps {
        match s {
            Step::Member(d, m) => k.push((*d, *m)),
            Step::Index(_) => {}
            Step::Field(..) => return None,
        }
    }
    Some(k)
}

/// A row's pin as the steps from the part to it, with each constant index: `.contacts[0]`
/// and `.contacts[1]` are two pins, where [`key`] has one member. An index that is not a
/// whole number is `None`.
type RowKey = Vec<(DefId, MemberId, Vec<Option<i64>>)>;

/// The row key of a place's steps, or `None` when one of them is a field.
fn row_key(steps: &[Step]) -> Option<RowKey> {
    let mut k: RowKey = Vec::new();
    for s in steps {
        match s {
            Step::Member(d, m) => k.push((*d, *m, Vec::new())),
            Step::Index(e) => {
                let i = match &e.kind {
                    TExprKind::Const(Value::Range(r))
                        if r.lo == r.hi && r.lo.is_some_and(|x| x.fract() == 0.0) =>
                    {
                        r.lo.map(|x| x as i64)
                    }
                    _ => None,
                };
                if let Some(last) = k.last_mut() {
                    last.2.push(i);
                }
            }
            Step::Field(..) => return None,
        }
    }
    Some(k)
}

/// A key as a message names it: `.vin.pos`.
pub(crate) fn key_text(program: &Program, k: &[(DefId, MemberId)]) -> String {
    k.iter()
        .map(|(d, m)| format!(".{}", program.member(*d, *m).name))
        .collect()
}

/// `pins "PKG" { rows }`: a table in `Def::pins`, and its pools in `Def::pools`.
pub(crate) fn lower_pins(lw: &mut Lower<'_>, stmt: &ast::PinTable, _out: &mut Vec<Stmt>) {
    let Some(def) = lw.def else {
        return;
    };
    match lw.cx.program.def(def).kind {
        DefKind::Part => {}
        // `kinds.rs` says a generic has no pin table.
        DefKind::Generic => return,
        kind => {
            let message = format!(
                "{} has no pin table: only a part has pads, and its rows give them",
                crate::display::kind_words(kind)
            );
            let at = lw.at(stmt.span);
            lw.cx
                .report(Diagnostic::error(PINS_OUTSIDE_PART, at, message));
            return;
        }
    }
    let at = lw.at(stmt.span);
    let packages: Vec<String> = stmt
        .packages
        .iter()
        .map(|t| t.plain().unwrap_or_default())
        .collect();
    header(lw, def, stmt, &packages, at);

    let mut rows = Vec::new();
    let mut seen: BTreeMap<RowKey, At> = BTreeMap::new();
    for row in &stmt.rows {
        let Some(lowered) = lower_row(lw, def, row) else {
            continue;
        };
        let Some(k) = row_key(&lowered.pin.steps) else {
            continue;
        };
        if let Some(first) = seen.get(&k) {
            let message = format!(
                "`{}` has two rows in this table (line {}); a pin has one row in each package",
                snippet(lw, lw.at(row.pin.span)),
                line_of(&lw.cx.sources, *first)
            );
            lw.cx
                .report(Diagnostic::error(ROW_TWICE, lowered.at, message));
            continue;
        }
        seen.insert(k.clone(), lowered.at);
        differs(lw, def, &k, &lowered, row, &packages);
        rows.push(lowered);
    }
    lw.cx.program.defs[def.index()]
        .pins
        .push(PinTable { packages, rows, at });
}

/// The header against the tables before it: each package in one header, and one table with
/// no package or one per package.
fn header(lw: &mut Lower<'_>, def: DefId, stmt: &ast::PinTable, packages: &[String], at: At) {
    let earlier = &lw.cx.program.def(def).pins;
    let mut found = Vec::new();
    for (p, text) in packages.iter().zip(&stmt.packages) {
        if let Some(t) = earlier.iter().find(|t| t.packages.contains(p)) {
            let message = format!(
                "{p:?} has two tables (lines {} and {})",
                line_of(&lw.cx.sources, t.at),
                line_of(&lw.cx.sources, at)
            );
            found.push(Diagnostic::error(PACKAGE_TWICE, lw.at(text.span), message));
        }
    }
    if let Some(t) = earlier
        .iter()
        .find(|t| packages.is_empty() || t.packages.is_empty())
    {
        let message = format!(
            "a part has one pin table with no package, or one table for each package; another is at line {}",
            line_of(&lw.cx.sources, t.at)
        );
        found.push(Diagnostic::error(TABLES_MIXED, at, message));
    }
    for d in found {
        lw.cx.report(d);
    }
}

/// A row: its pin, which must be a pin the row may name, and its facts.
fn lower_row(lw: &mut Lower<'_>, def: DefId, row: &ast::PinRow) -> Option<PinRow> {
    let at = lw.at(row.span);
    let place = crate::paths::lower_path(lw, &row.pin)?;
    let written = snippet(lw, lw.at(row.pin.span));
    if let [Step::Member(d, m)] = place.steps.as_slice()
        && *d == def
        && place.ty == Ty::Pin
        && let Origin::Declared(declared) = lw.cx.program.member(def, *m).origin
    {
        let message = format!(
            "`{written}` is declared at line {}; a row declares its pin, so drop the declaration",
            line_of(&lw.cx.sources, declared)
        );
        lw.cx.report(Diagnostic::error(
            ROW_DECLARED,
            lw.at(row.pin.span),
            message,
        ));
        return None;
    }
    match &place.ty {
        Ty::Pin => {}
        Ty::Error => return None,
        t => {
            let message = format!("a row names a pin, and `{written}` is {}", words(lw, t));
            lw.cx
                .report(Diagnostic::error(ROW_NOT_PIN, lw.at(row.pin.span), message));
            return None;
        }
    }
    let facts = facts(lw, def, &place, row);
    let pools = pools(lw, def, &place, row);
    Some(PinRow {
        pin: place,
        name: row.name.plain().unwrap_or_default(),
        pads: row
            .pads
            .iter()
            .map(|p| p.plain().unwrap_or_default())
            .collect(),
        facts,
        pools,
        at,
        kind_at: lw.at(row.kind_span),
        abs_min_at: row.facts.iter().find_map(|f| match f {
            ast::PinFact::AbsMin(e) => Some(lw.at(e.span)),
            _ => None,
        }),
        abs_max_at: row.facts.iter().find_map(|f| match f {
            ast::PinFact::AbsMax(e) => Some(lw.at(e.span)),
            _ => None,
        }),
    })
}

/// The facts of a row. The row that declared its pin was read by `members.rs` (its limits'
/// errors reported there), so its member's facts are taken.
fn facts(lw: &mut Lower<'_>, def: DefId, place: &Place, row: &ast::PinRow) -> PinFacts {
    if let [Step::Member(d, m)] = place.steps.as_slice()
        && *d == def
    {
        let member = lw.cx.program.member(def, *m);
        if let (Origin::PinRow(at), Some(facts)) = (&member.origin, &member.pin)
            && row
                .pin
                .segments
                .first()
                .is_some_and(|s| matches!(s, ast::PathSegment::Member(n) if n.span == at.span))
        {
            return facts.clone();
        }
    }
    let mut facts = types::pin_facts(lw.cx, lw.file, Some(row.kind), &row.facts);
    facts.from = types::pin_from(lw, &row.facts);
    facts
}

/// The pools a row puts its pin in, each made at its first mention.
fn pools(
    lw: &mut Lower<'_>,
    def: DefId,
    place: &Place,
    row: &ast::PinRow,
) -> Vec<(PoolId, Option<String>)> {
    let member = match place.steps.as_slice() {
        [Step::Member(d, m)] if *d == def => Some(*m),
        _ => None,
    };
    let mut out = Vec::new();
    for entry in &row.pools {
        let at = lw.at(entry.pool.span);
        let d = &mut lw.cx.program.defs[def.index()];
        let id = match d.pools.iter().position(|p| p.name == entry.pool.name) {
            Some(i) => PoolId::new(i),
            None => {
                d.pools.push(Pool {
                    name: entry.pool.name.clone(),
                    pins: Vec::new(),
                    at,
                });
                PoolId::new(d.pools.len() - 1)
            }
        };
        if let Some(m) = member {
            let pool = &mut d.pools[id.index()];
            if !pool.pins.contains(&m) {
                pool.pins.push(m);
            }
        }
        out.push((id, entry.name.as_ref().and_then(|t| t.plain())));
    }
    out
}

/// One kind, name, `may_float` or `must_join` and set of limits for a pin in every package:
/// this row against the pin's row in the first table before it that has one.
fn differs(
    lw: &mut Lower<'_>,
    def: DefId,
    k: &RowKey,
    row: &PinRow,
    ast_row: &ast::PinRow,
    packages: &[String],
) {
    let found = lw.cx.program.def(def).pins.iter().find_map(|t| {
        t.rows
            .iter()
            .find(|r| row_key(&r.pin.steps).as_ref() == Some(k))
            .map(|r| (t.packages.first().cloned().unwrap_or_default(), r.clone()))
    });
    let Some((then, first)) = found else {
        return;
    };
    let now = packages.first().cloned().unwrap_or_default();
    let pin = snippet(lw, lw.at(ast_row.pin.span));
    let (a, b) = (&first.facts, &row.facts);
    let message = if a.kind != b.kind {
        let word = |f: &PinFacts| f.kind.map_or("of no kind", |k| k.word());
        format!(
            "`{pin}` is {} in {then:?} and {} in {now:?}; a pin has one kind",
            word(a),
            word(b)
        )
    } else if first.name != row.name {
        format!(
            "`{pin}` is {:?} in {then:?} and {:?} in {now:?}; a pin has one datasheet name",
            first.name, row.name
        )
    } else if (a.may_float, a.must_join) != (b.may_float, b.must_join) {
        let word = |f: &PinFacts| match (f.may_float, f.must_join) {
            (true, _) => "may_float",
            (_, true) => "must_join",
            _ => "neither may_float nor must_join",
        };
        format!(
            "`{pin}` is {} in {then:?} and {} in {now:?}; a pin is the same in every package",
            word(a),
            word(b)
        )
    } else if a.abs_min != b.abs_min
        || a.abs_max != b.abs_max
        || a.from.as_ref().and_then(|p| key(&p.steps))
            != b.from.as_ref().and_then(|p| key(&p.steps))
    {
        format!(
            "`{pin}` has other absolute limits in {now:?} than in {then:?}; a pin has one set of absolute limits"
        )
    } else {
        return;
    };
    lw.cx
        .report(Diagnostic::error(PIN_DIFFERS, row.at, message));
}

// ---------------------------------------------------------------------------------------------
// After the bodies: packages and aliases
// ---------------------------------------------------------------------------------------------

/// What a part's tables say about its pins.
struct PartPins {
    /// Every pin of the part: its own and those of its interfaces.
    pins: BTreeSet<Key>,
    /// The pins that have a row, or are joined inside the part to one that has (aliases).
    named: BTreeSet<Key>,
}

/// The rules on a part's tables that need its whole body: packages and their order codes,
/// and aliases.
pub(crate) fn run(cx: &mut Cx) {
    let mut parts: BTreeMap<DefId, PartPins> = BTreeMap::new();
    for i in 0..cx.program.defs.len() {
        let def = DefId::new(i);
        let d = cx.program.def(def);
        if d.module.is_none() || d.kind != DefKind::Part || d.pins.is_empty() {
            continue;
        }
        packages(cx, def);
        parts.insert(def, part_pins(&cx.program, def));
    }
    let mut found = Vec::new();
    let mut reported = BTreeSet::new();
    for (index, d) in cx.program.defs.iter().enumerate() {
        if d.module.is_none() {
            continue;
        }
        let mut joins = Joins {
            def: DefId::new(index),
            prefix: Vec::new(),
            out: Vec::new(),
        };
        walk::def(d, &mut joins);
        for (prefix, join) in joins.out {
            for (a, b) in &join.pairs {
                for side in [a, b] {
                    let Some(rest) = key(&side.steps) else {
                        continue;
                    };
                    let mut full = prefix.clone();
                    full.extend(rest);
                    let Some((i, part)) = unnamed(&parts, &full) else {
                        continue;
                    };
                    if !reported.insert((full.clone(), join.at.file, join.at.span.start)) {
                        continue;
                    }
                    let name = cx.program.def(part).name.clone();
                    let pin = key_text(&cx.program, &full[i..]);
                    let written = key_text(&cx.program, &full);
                    let shown = if i == 0 {
                        format!("`{pin}`")
                    } else {
                        format!("`{written}` (`{pin}` of {name})")
                    };
                    let message = format!(
                        "{shown} has no row in a pin table, and is joined inside {name} to no pin that has one; give it a row, or make it an alias"
                    );
                    found.push(Diagnostic::error(NOT_ALIAS, join.at, message));
                }
            }
        }
    }
    for d in found {
        cx.report(d);
    }
}

/// The joins of a definition at its level and in its declarations' blocks, each with the
/// steps from the definition to the block it is in.
struct Joins<'a> {
    def: DefId,
    prefix: Key,
    out: Vec<(Key, &'a crate::ir::Join)>,
}

impl<'a> Visitor<'a> for Joins<'a> {
    fn stmt(&mut self, s: &'a Stmt) {
        if let Stmt::Join(j) = s
            && j.pairs
                .iter()
                .all(|(a, b)| a.base == crate::ir::Base::Block && b.base == crate::ir::Base::Block)
        {
            self.out.push((self.prefix.clone(), j));
        }
    }

    fn enter_decl(&mut self, member: MemberId) {
        self.prefix.push((self.def, member));
    }

    fn leave_decl(&mut self, _: MemberId) {
        self.prefix.pop();
    }

    /// Skipped on purpose: a `for` holds no join (10 FOR_BODY refuses one).
    fn enter_for(&mut self, _: BinderId, _: &'a TExpr) -> bool {
        false
    }
}

/// The pin of a part with tables that a key reaches and that has no row and no alias: the
/// index of the part's first step, and the part.
fn unnamed(parts: &BTreeMap<DefId, PartPins>, full: &Key) -> Option<(usize, DefId)> {
    for i in 0..full.len() {
        let (d, _) = full[i];
        let Some(p) = parts.get(&d) else {
            continue;
        };
        let rest = &full[i..];
        if p.pins.contains(rest) {
            return (!p.named.contains(rest)).then_some((i, d));
        }
    }
    None
}

/// A part's pins, and those that have a row or are aliases.
fn part_pins(program: &Program, def: DefId) -> PartPins {
    let mut pins = BTreeSet::new();
    let d = program.def(def);
    for (i, m) in d.members.iter().enumerate() {
        if m.support || matches!(m.origin, Origin::BuiltIn | Origin::Offer(_)) {
            continue;
        }
        pins_of(program, vec![(def, MemberId::new(i))], &m.ty, &mut pins, 0);
    }
    let mut rows: BTreeSet<Key> = BTreeSet::new();
    for t in &d.pins {
        for r in &t.rows {
            if let Some(k) = key(&r.pin.steps) {
                rows.insert(k);
            }
        }
    }
    // The classes of the joins inside the part: a pin with no row is an alias when its class
    // holds a pin that has one.
    let mut class: BTreeMap<Key, usize> = BTreeMap::new();
    let mut parent: Vec<usize> = Vec::new();
    fn id(k: Key, class: &mut BTreeMap<Key, usize>, parent: &mut Vec<usize>) -> usize {
        *class.entry(k).or_insert_with(|| {
            parent.push(parent.len());
            parent.len() - 1
        })
    }
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut joins = Joins {
        def,
        prefix: Vec::new(),
        out: Vec::new(),
    };
    // The body only, on purpose: an alias is a join of the part's own pins at its level, and
    // the support section joins its parts to the pins. The bodies of the generics it provides
    // are its body too (06 4.4.1), their members mapped to the part's own.
    walk::stmts(d, &d.body, &mut joins);
    let mut generics: Vec<DefId> = d.provides.clone();
    let mut i = 0;
    while i < generics.len() {
        for &g in &program.def(generics[i]).provides {
            if !generics.contains(&g) {
                generics.push(g);
            }
        }
        i += 1;
    }
    for &g in &generics {
        let gd = program.def(g);
        let mut theirs = Joins {
            def: g,
            prefix: Vec::new(),
            out: Vec::new(),
        };
        walk::stmts(gd, &gd.body, &mut theirs);
        joins.out.extend(theirs.out);
    }
    // A key from a generic's body, its first member mapped to the part's.
    let own = |k: Key| -> Option<Key> {
        let mut k = k;
        let (from, m) = *k.first()?;
        if from != def {
            k[0] = (def, *d.inherited.get(&(from, m))?);
        }
        Some(k)
    };
    for (prefix, j) in joins.out {
        if !prefix.is_empty() {
            continue;
        }
        for (a, b) in &j.pairs {
            let (Some(a), Some(b)) = (key(&a.steps).and_then(own), key(&b.steps).and_then(own))
            else {
                continue;
            };
            if !pins.contains(&a) || !pins.contains(&b) {
                continue;
            }
            let x = id(a, &mut class, &mut parent);
            let y = id(b, &mut class, &mut parent);
            let (x, y) = (root(&mut parent, x), root(&mut parent, y));
            parent[x] = y;
        }
    }
    let mut rooted = BTreeSet::new();
    for r in &rows {
        if let Some(&c) = class.get(r) {
            rooted.insert(root(&mut parent, c));
        }
    }
    let mut named = rows.clone();
    for (k, &c) in &class {
        if rooted.contains(&root(&mut parent, c)) {
            named.insert(k.clone());
        }
    }
    PartPins { pins, named }
}

/// The pins of a member of type `ty`: the member itself, or its interface's pins.
fn pins_of(program: &Program, at: Key, ty: &Ty, out: &mut BTreeSet<Key>, depth: usize) {
    match ty {
        Ty::Pin => {
            out.insert(at);
        }
        Ty::Inst { def, .. } if depth < 8 && program.def(*def).kind == DefKind::Interface => {
            for (i, m) in program.def(*def).members.iter().enumerate() {
                // An `optional` pin of an interface is one a part may lack (04 4.2.2): with no
                // row it is absent, and a whole join leaves it unjoined.
                if m.origin == Origin::BuiltIn || (m.optional && m.ty == Ty::Pin) {
                    continue;
                }
                let mut k = at.clone();
                k.push((*def, MemberId::new(i)));
                pins_of(program, k, &m.ty, out, depth + 1);
            }
        }
        // A group of pins or interfaces: its members' pins, by one key (no index).
        Ty::Group { elem, .. } if depth < 8 => pins_of(program, at, elem, out, depth + 1),
        _ => {}
    }
}

/// The package a part with no order codes states itself, `.package &= "QFN-32"` (or `==`)
/// at the top of its body, and where.
fn stated_package(program: &Program, def: DefId) -> Option<(String, At)> {
    program.def(def).body.iter().find_map(|s| {
        let Stmt::Relation(r) = s else {
            return None;
        };
        if !matches!(r.op, ast::RelationOp::Narrow | ast::RelationOp::Equate) {
            return None;
        }
        let TExprKind::Place(p) = &r.left.kind else {
            return None;
        };
        let [Step::Member(d, m)] = p.steps.as_slice() else {
            return None;
        };
        if !matches!(p.base, Base::Block) || *d != def || program.member(def, *m).name != "package"
        {
            return None;
        }
        match &r.right.kind {
            TExprKind::Const(Value::Text(t)) => Some((t.clone(), r.at)),
            _ => None,
        }
    })
}

/// Tables that name packages need order codes that give `.package`, or a part with none
/// states it, and each code's package needs a table.
fn packages(cx: &mut Cx, def: DefId) {
    let d = cx.program.def(def);
    let named: Vec<&String> = d.pins.iter().flat_map(|t| &t.packages).collect();
    let Some(first) = d.pins.iter().find(|t| !t.packages.is_empty()) else {
        return;
    };
    let name = d.name.clone();
    let unset = || {
        Diagnostic::error(
            PACKAGE_UNSET,
            first.at,
            format!(
                "the pin tables of {name} name packages, so its order codes give `.package`: add it as a column"
            ),
        )
    };
    let mut found = Vec::new();
    match &d.order {
        // A part with no order codes may state its package itself (owner, 2026-12-22).
        None => match stated_package(&cx.program, def) {
            Some((p, _)) if named.contains(&&p) => {}
            Some((p, at)) => found.push(Diagnostic::error(
                PACKAGE_NO_TABLE,
                at,
                format!("{p:?} has no pin table in {name}"),
            )),
            None => found.push(Diagnostic::error(
                PACKAGE_UNSET,
                first.at,
                format!(
                    "the pin tables of {name} name packages, and it has no order codes: state its package (`.package &= {:?}`)",
                    first.packages[0]
                ),
            )),
        },
        Some(order) => {
            let column = order.columns.iter().position(|c| {
                matches!(c.steps.as_slice(), [Step::Member(cd, m)]
                    if *cd == def && cx.program.member(def, *m).name == "package")
            });
            match (&order.rows, column) {
                (_, None) => found.push(unset()),
                (OrderRows::Inline(rows), Some(c)) => {
                    for row in rows {
                        if let Some(Some(Value::Text(p))) = row.cells.get(c)
                            && !named.contains(&p)
                        {
                            found.push(Diagnostic::error(
                                PACKAGE_NO_TABLE,
                                row.at,
                                format!("{p:?} has no pin table in {name}"),
                            ));
                        }
                    }
                }
                // A catalog's header is the order header (08 2); its rows' packages are
                // checked when they load (`rows::load_rows`).
                (OrderRows::Catalog(_), Some(_)) => {}
            }
        }
    }
    for f in found {
        cx.report(f);
    }
}
