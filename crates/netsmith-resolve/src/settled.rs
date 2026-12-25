//! Settled values (design-seam design 4.1): what a solved board says of one slot, read so the
//! design stage (`netsmith-realize`) can give a part its designator, package, kind, assembly
//! and fitting, and a pin its kind, with no evaluator of its own.
//!
//! A slot is read in this order, and the first that answers settles it:
//! 1. **A number** (a quantity) is its range in the base state, `Resolved::values`.
//! 2. **A part's `.label`** is its rendered text, `Resolved::labels` (12 4.1.5).
//! 3. **What the design knows** before the solve (`Design::Known`), then the class's constant
//!    narrowings (`ValueClass::narrowed`), when they leave one value.
//! 4. **A narrowing that reads members** (a template, or another slot), when it holds on
//!    every solve. A narrowing in an arm the solver decides leaves it [`Settled::Either`].
//! 5. **The picked row's cell**, when the class is a column of an order (`from_order`). An
//!    empty cell says nothing, and the reading goes on.
//! 6. **The default in force** (`?=`, `Yields::InForce` with no guard).
//! 7. **The built-in default** (12 2.1, `builtins::default_of`); for a pin's `.kind`, the
//!    kind its pin row declares (12 2.2).
//!
//! What is left more than one value is [`Settled::Either`]: constant narrowings to a set of
//! variants no row or statement makes one, a statement in an arm the solver decides (a guard,
//! a default that holds only where those arms do not, `Yields::Unless`), or an expression this
//! reading does not evaluate. What nothing states is [`Settled::None`].
//!
//! [`stated_pieces`] is also what the judge's rendering reads for a `.label`
//! (`judge/render.rs`).
//!
//! This file belongs to R0 of the seam's design (`docs/research/design-seam-design.md`).

use netsmith_elaborate::model::{
    Board, Design, IExpr, IPiece, InstId, InstKind, SlotId, Slotted, ValueClass, Yields,
};
use netsmith_semantics::Program;
use netsmith_semantics::default_of;
use netsmith_semantics::display;
use netsmith_semantics::ids::{EnumId, VariantId};
use netsmith_semantics::ir::{Origin, QTy, RelOp, Ty, Value};

use crate::judge::render::{NOT_GIVEN, NOT_KNOWN};
use crate::messages;
use crate::model::{Bounds, Iv, Resolved};

/// The most slots one reading follows through templates and narrowings that read members: a
/// bound on the work, which also stops a cycle of statements.
pub const DEPTH: u32 = 8;

/// What a solved board says of a slot.
#[derive(Debug, Clone, PartialEq)]
pub enum Settled {
    /// A quantity's range in the base state; [`Bounds::UNKNOWN`] when it has none.
    Num(Bounds),
    Text(String),
    Variant(EnumId, VariantId),
    Bool(bool),
    /// More than one value is left, or the value is one this reading does not evaluate.
    Either,
    /// Nothing states it: an optional member not given, or a member with no default.
    None,
}

impl Settled {
    /// Its text, when it is one.
    pub fn text(&self) -> Option<&str> {
        match self {
            Settled::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Its variant, when it is one.
    pub fn variant(&self) -> Option<(EnumId, VariantId)> {
        match self {
            Settled::Variant(e, v) => Some((*e, *v)),
            _ => None,
        }
    }

    /// Its truth, when it is one.
    pub fn bool(&self) -> Option<bool> {
        match self {
            Settled::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

impl Resolved {
    /// What the solved board says of `slot` (the order of the module's documentation).
    /// `program` is the one the board was resolved against.
    pub fn settled(&self, program: &Program, slot: SlotId) -> Settled {
        settle(program, self, slot, DEPTH)
    }

    /// What the solved board says of the built-in member `name` of the part `inst` (12 2.1:
    /// `designator`, `mpn`, `manufacturer`, `package`, `assembly`, `fitted`, `kind`,
    /// `label`; P3 3.1: `height`, `standoff`, `pin_protrusion`); `None` when the instance has
    /// no such member.
    pub fn settled_builtin(&self, program: &Program, inst: InstId, name: &str) -> Option<Settled> {
        let slot = builtin_slot(program, &self.elaborated.board, inst, name)?;
        Some(self.settled(program, slot))
    }

    /// Whether the built-in member `name` of the part `inst` takes its value from the picked
    /// row alone: its class is a column of an order, the row's cell is not empty, and no
    /// statement narrows it (P3 3.1.1: a part's height from its row). What a report reads to
    /// say a figure is a catalog row's.
    pub fn from_row_alone(&self, program: &Program, inst: InstId, name: &str) -> bool {
        let board = &self.elaborated.board;
        let Some(slot) = builtin_slot(program, board, inst, name) else {
            return false;
        };
        let class = board.class(board.slot(slot).class);
        class.narrowed.is_none() && class.narrowings.is_empty() && cell(self, class).is_some()
    }
}

/// The slot of the built-in member `name` of the part `inst` (12 2.1).
pub(crate) fn builtin_slot(
    program: &Program,
    board: &Board,
    inst: InstId,
    name: &str,
) -> Option<SlotId> {
    let i = board.inst(inst);
    let def = program.def(i.def);
    let m = def
        .members
        .iter()
        .position(|m| m.name == name && is_part_builtin(program, &m.origin))?;
    match i.members.get(m)? {
        Slotted::Value(s) => Some(*s),
        _ => None,
    }
}

/// Whether a member of this origin is a part's built-in (12 2.1): declared by the language,
/// or inherited from `Part`.
fn is_part_builtin(program: &Program, origin: &Origin) -> bool {
    match origin {
        Origin::BuiltIn => true,
        Origin::Inherited { from, .. } => Some(*from) == program.builtins.part,
        _ => false,
    }
}

fn settle(program: &Program, r: &Resolved, s: SlotId, depth: u32) -> Settled {
    let board = &r.elaborated.board;
    let slot = board.slot(s);
    let ty = match &slot.ty {
        Ty::Optional(t) => (**t).clone(),
        t => t.clone(),
    };
    if let Ty::Quantity(_) = ty {
        return Settled::Num(r.values.get(s.index()).copied().unwrap_or(Bounds::UNKNOWN));
    }
    // The member's name, when the slot is a part's built-in or a pin's.
    let builtin = if slot.pin.is_some() {
        program
            .builtins
            .pin
            .and_then(|p| program.def(p).members.get(slot.member.index()))
            .map(|m| m.name.as_str())
    } else {
        let m = program.member(board.inst(slot.owner).def, slot.member);
        is_part_builtin(program, &m.origin).then_some(m.name.as_str())
    };
    if slot.pin.is_none() && builtin == Some("label") {
        return match r.labels.get(&slot.owner) {
            Some(t) => Settled::Text(t.clone()),
            None => Settled::None,
        };
    }
    let class = board.class(slot.class);
    if let Design::Known(v) = &class.design
        && let Some(x) = one(v)
    {
        return x;
    }
    let mut many = false;
    if let Some(v) = &class.narrowed {
        match one(v) {
            Some(x) => return x,
            None => many = true,
        }
    }
    // A narrowing that reads members: the constant ones are `narrowed`.
    for &rel in &class.narrowings {
        let rel = &board.relations[rel.index()];
        if rel.case.is_some() {
            continue;
        }
        // In an arm the solver decides, it may or may not hold.
        if rel.guard.is_some() {
            return Settled::Either;
        }
        if constant(&rel.right) {
            continue;
        }
        if depth == 0 {
            return Settled::Either;
        }
        match eval(program, r, &rel.right, &ty, depth - 1) {
            Settled::None => {}
            x => return x,
        }
    }
    if let Some(x) = cell(r, class) {
        return match one(&x) {
            Some(x) => x,
            None => Settled::Either,
        };
    }
    if many {
        return Settled::Either;
    }
    if let Some(rel) = class.default {
        let rel = &board.relations[rel.index()];
        match &rel.default {
            Some(Yields::InForce) if rel.guard.is_none() && depth > 0 => {
                match eval(program, r, &rel.right, &ty, depth - 1) {
                    Settled::None => {}
                    x => return x,
                }
            }
            Some(Yields::GaveWay) => {}
            _ => return Settled::Either,
        }
    }
    match (slot.pin, builtin) {
        (None, Some(name)) => default_of(program, name)
            .as_ref()
            .and_then(one)
            .unwrap_or(Settled::None),
        (Some(pin), Some("kind")) => row_kind(program, board, pin).unwrap_or(Settled::None),
        _ => Settled::None,
    }
}

/// The kind a pin's row declares (12 2.2), as a variant of the built-in `PinKind`.
fn row_kind(
    program: &Program,
    board: &Board,
    pin: netsmith_elaborate::model::PinId,
) -> Option<Settled> {
    let node = board.pin(pin);
    let netsmith_elaborate::model::PinSource::Row { table, row, .. } = &node.source else {
        return None;
    };
    // The table is the part's: walk up from an interface of it (`.vin.pos`) to the part.
    let mut part = node.owner;
    while !matches!(board.inst(part).kind, InstKind::Part | InstKind::Contract) {
        part = board.inst(part).parent?.0;
    }
    let def = program.def(board.inst(part).def);
    let kind = def.pins.get(*table)?.rows.get(*row)?.facts.kind?;
    let e = program.builtins.pin_kind?;
    // The built-in enum lists `PinKind`'s variants in its order (`builtins::PIN_KIND`).
    let v = VariantId::new(kind as usize);
    (v.index() < program.enum_(e).variants.len()).then_some(Settled::Variant(e, v))
}

/// The picked row's cell of the column `class` is, when the class is one and the cell is not
/// empty.
fn cell(r: &Resolved, class: &ValueClass) -> Option<Value> {
    let order = class.from_order?;
    let board = &r.elaborated.board;
    let pick = r.picks.iter().find(|p| p.order == order)?;
    let o = &board.orders[order.index()];
    let column = o.columns.iter().find_map(|cols| {
        cols.iter()
            .position(|c| c.is_some_and(|c| class.slots.contains(&c)))
    })?;
    pick.cells.get(column)?.clone()
}

/// A constant value as a settled one, when it is one value.
fn one(v: &Value) -> Option<Settled> {
    match v {
        Value::Text(t) => Some(Settled::Text(t.clone())),
        Value::Bool(b) => Some(Settled::Bool(*b)),
        Value::Variant(e, x) => Some(Settled::Variant(*e, *x)),
        Value::Variants(e, set) if set.len() == 1 => {
            Some(Settled::Variant(*e, *set.first().expect("one variant")))
        }
        _ => None,
    }
}

/// Whether a narrowing's right side is a constant, which `ValueClass::narrowed` holds.
fn constant(e: &IExpr) -> bool {
    match e {
        IExpr::Const(_) => true,
        IExpr::Template(pieces) => pieces.iter().all(|p| matches!(p, IPiece::Text(_))),
        _ => false,
    }
}

/// A statement's right side, as far as this reading evaluates one: a constant, a slot, or a
/// template of texts, `{self}` and slots.
fn eval(program: &Program, r: &Resolved, e: &IExpr, ty: &Ty, depth: u32) -> Settled {
    match e {
        IExpr::Const(v) => one(v).unwrap_or(Settled::Either),
        IExpr::Absent => Settled::None,
        IExpr::Slot(s) => settle(program, r, *s, depth),
        IExpr::Template(pieces) if *ty == Ty::Text => {
            let board = &r.elaborated.board;
            let mut out = String::new();
            for p in pieces {
                match p {
                    IPiece::Text(t) => out.push_str(t),
                    IPiece::SelfPath(path) => {
                        let Some(i) = board.insts.iter().position(|i| &i.path == path) else {
                            return Settled::Either;
                        };
                        out.push_str(&messages::self_path(program, board, InstId::new(i)));
                    }
                    IPiece::Expr(IExpr::Slot(s)) => {
                        let qty = match &board.slot(*s).ty {
                            Ty::Quantity(q) => Some(*q),
                            Ty::Optional(t) => match **t {
                                Ty::Quantity(q) => Some(q),
                                _ => None,
                            },
                            _ => None,
                        };
                        match settle(program, r, *s, depth) {
                            Settled::Either => return Settled::Either,
                            x => out.push_str(&text_of(program, &x, qty)),
                        }
                    }
                    IPiece::Expr(_) => return Settled::Either,
                }
            }
            Settled::Text(out)
        }
        _ => Settled::Either,
    }
}

/// A settled value as `{expr}` prints it (09 4.5).
fn text_of(program: &Program, x: &Settled, qty: Option<QTy>) -> String {
    match x {
        Settled::Num(b) if b.outer == Iv::ENTIRE => NOT_KNOWN.to_string(),
        Settled::Num(b) => messages::range(b.outer, qty.unwrap_or(QTy::NUMBER)),
        Settled::Text(t) => t.clone(),
        Settled::Variant(e, v) => display::value(program, &Value::Variant(*e, *v), &Ty::Error),
        Settled::Bool(b) => b.to_string(),
        Settled::Either => NOT_KNOWN.to_string(),
        Settled::None => NOT_GIVEN.to_string(),
    }
}

/// The text a `.label` slot is given: its narrowing, else its default in force, as pieces.
/// Each is the first relation on a slot of the class outside cases and guards whose right side
/// is a template or a text.
pub(crate) fn stated_pieces(board: &Board, label: SlotId) -> Option<Vec<IPiece>> {
    let class = &board.class(board.slot(label).class).slots;
    let of = |op: RelOp| {
        board.relations.iter().find_map(|r| {
            let IExpr::Slot(s) = r.left else { return None };
            if r.op != op
                || r.case.is_some()
                || r.guard.is_some()
                || !class.contains(&s)
                || matches!(r.default, Some(Yields::GaveWay))
            {
                return None;
            }
            match &r.right {
                IExpr::Template(pieces) => Some(pieces.clone()),
                IExpr::Const(Value::Text(t)) => Some(vec![IPiece::Text(t.clone())]),
                _ => None,
            }
        })
    };
    of(RelOp::Narrow).or_else(|| of(RelOp::Default))
}
