//! DC statements (page 07, 4.2; 14 2): the element, its operands by name and their
//! quantities, one statement per rail, an equation the element already writes.
//!
//! - The elements and their operands are `builtins::dc_element` (open question 3). Each
//!   operand is a member of the part ([`expected`] says of what): a pin, a rail (open question
//!   4: an interface with exactly two pins, the first declared positive), or a value of one
//!   quantity. An optional member may be given to any operand (open question 6).
//! - A part has one DC statement, or one for each rail it gives (the `output` of a regulator
//!   or a load switch, the `rail` of a source); a generic may state it for its providers, who
//!   then state none (4.2.1).
//! - The element writes its equations (4.2.2): a resistor's `.drop == .current * .resistance`,
//!   a diode's `.current >= 0A` and a linear regulator's `.input.current == -.output.current +
//!   .quiescent`, each with the operands' members. The part writing one again is an error.
//!   A switching regulator's power balance reads its rails' voltages, which the language does
//!   not name (open question 4), so it is not looked for.
//! - A `reverse_max_current` with no `reverse_drop` (14 2).
//! - A switching regulator's `catch:` (4.2.3, 4.2.10) names a part, not a pin, a rail or a
//!   value: one member (no group) whose definition has a `dc diode` statement, its own or a
//!   generic's it provides, and no other of the definition's DC statements names it.
//!
//! Awaiting the owner's review (no table row gives these messages): a DC statement outside a
//! part or a generic, an element that does not exist, an operand the element does not have, an
//! operand it needs left out, an operand that is not a path or not a member
//! (other than a pin), an operand of the wrong shape (a pin or a rail), a second statement that
//! gives no rail, and a provider stating a DC statement its generic states.

use std::collections::BTreeMap;

use netsmith_syntax::ast::{self, BinaryOp, ExprKind, PathSegment, RelationOp, StmtKind, UnaryOp};

use crate::body::Lower;
use crate::builtins;
use crate::consts;
use crate::diag::{Diagnostic, line_of};
use crate::display;
use crate::expr::{same_q, snippet, words};
use crate::ids::DefId;
use crate::ir::{DcElement, DcStmt, DefKind, Place, QTy, Stmt, Ty};
use crate::kinds;
use crate::paths;
use crate::pins::key;
use crate::source::At;
use crate::suggest::did_you_mean;
use crate::units;

/// `dc resistor(from: .a, to: .c, ...)` with no `.c` (07 4.2.3).
pub const NOT_A_MEMBER: &str = "07-dc-not-a-member";
/// `resistance: .current` (07 4.2.3).
pub const QUANTITY: &str = "07-dc-quantity";
/// Two DC statements for one rail (07 4.2.1).
pub const TWICE: &str = "07-dc-twice";
/// `.drop == .current * .resistance` beside `dc resistor` (07 4.2.2).
pub const EQUATION: &str = "07-dc-equation";
/// A `reverse_max_current` with no `reverse_drop` (14 2).
pub const REVERSE_MAX: &str = "14-reverse-max-current";

// The rules below have no table row: their messages await the owner's review.

/// A DC statement in a module, an interface, a board or a system.
pub const OUTSIDE_PART: &str = "07-dc-outside-part";
/// `dc capacitor(...)`.
pub const ELEMENT: &str = "07-dc-element";
/// An operand the element does not have (the parser reports one given twice).
pub const OPERAND: &str = "07-dc-operand";
/// An operand the element needs, left out.
pub const MISSING: &str = "07-dc-missing";
/// `resistance: 10ohm`: an operand that is not a member's path.
pub const NOT_A_PATH: &str = "07-dc-not-a-path";
/// A provider's DC statement where its generic states one (07 4.2.1).
pub const GENERIC_STATES: &str = "07-dc-generic-states";
/// `catch: .boost`, a capacitor (07 4.2.3).
pub const CATCH_NOT_DIODE: &str = "07-dc-catch-not-diode";
/// `catch: .catch`, a group of parts (07 4.2.3).
pub const CATCH_TAIL: &str = "07-dc-catch-tail";
/// One diode named by two switching regulators' `catch:` (07 4.2.3).
pub const CATCH_TWICE: &str = "07-dc-catch-twice";

/// What an operand must be.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Expect {
    Pin,
    /// An interface with exactly two pins (open question 4).
    Rail,
    PinOrRail,
    Value(QTy),
    Bool,
    /// A part with a `dc diode` statement: a switching regulator's catch diode.
    Diode,
}

fn q(name: &str) -> QTy {
    units::named_type(name).unwrap_or(QTy::NUMBER)
}

/// What the operand `name` of `element` must be.
fn expected(element: DcElement, name: &str) -> Expect {
    use DcElement as E;
    match (element, name) {
        (E::LinearRegulator | E::SwitchingRegulator, "input" | "output") => Expect::Rail,
        (E::LoadSwitch, "input" | "output") => Expect::PinOrRail,
        (E::Source, "rail") => Expect::Rail,
        (E::Source, "on") => Expect::Bool,
        (E::SwitchingRegulator, "catch") => Expect::Diode,
        (
            _,
            "from" | "to" | "anode" | "cathode" | "a" | "b" | "gate" | "drain" | "source"
            | "enable",
        ) => Expect::Pin,
        (_, "resistance" | "on_resistance") => Expect::Value(q("Resistance")),
        (_, "current" | "quiescent" | "reverse_max_current") => Expect::Value(q("Current")),
        (_, "drop" | "forward_voltage" | "threshold" | "enable_threshold" | "reverse_drop") => {
            Expect::Value(q("Voltage"))
        }
        (_, "rise" | "enable_delay" | "soft_start") => Expect::Value(q("Time")),
        _ => Expect::Value(QTy::NUMBER),
    }
}

/// The words for what an operand must be: `a Resistance`, `a pin`.
fn expect_words(e: Expect) -> String {
    match e {
        Expect::Pin => "a pin".to_string(),
        Expect::Rail => "a rail, an interface with two pins".to_string(),
        Expect::PinOrRail => "a pin or a rail".to_string(),
        Expect::Value(q) => display::ty_words(q),
        Expect::Bool => "a Bool".to_string(),
        Expect::Diode => "a part with a `dc diode` statement".to_string(),
    }
}

/// Whether `ty` is a rail: an interface with exactly two pins (open question 4).
pub fn is_rail(program: &crate::ir::Program, ty: &Ty) -> bool {
    let Ty::Inst { def, .. } = ty else {
        return false;
    };
    let d = program.def(*def);
    d.kind == DefKind::Interface && d.members.iter().filter(|m| m.ty == Ty::Pin).count() == 2
}

/// Whether `ty` is one part with a `dc diode` statement: its definition's own, or that of a
/// generic it provides (a generic member, such as a `Schottky`).
fn is_diode(program: &crate::ir::Program, ty: &Ty) -> bool {
    let Ty::Inst { def, .. } = ty else {
        return false;
    };
    program
        .def(*def)
        .dc_terminals
        .as_ref()
        .is_some_and(|t| t.element == DcElement::Diode)
}

/// Whether a member of type `ty` fits `e`; `None` when `ty` did not resolve.
fn fits(program: &crate::ir::Program, e: Expect, ty: &Ty) -> Option<bool> {
    let ty = match ty {
        Ty::Optional(t) => t,
        t => t,
    };
    Some(match (e, ty) {
        (_, Ty::Error) => return None,
        (Expect::Pin, t) => *t == Ty::Pin,
        (Expect::Rail, t) => is_rail(program, t),
        (Expect::PinOrRail, t) => *t == Ty::Pin || is_rail(program, t),
        (Expect::Value(want), Ty::Quantity(have)) => same_q(*have, want),
        (Expect::Bool, Ty::Bool) => true,
        (Expect::Diode, t) => is_diode(program, t),
        _ => false,
    })
}

/// The name an element is written with.
fn element_name(e: DcElement) -> &'static str {
    match e {
        DcElement::Resistor => "resistor",
        DcElement::Diode => "diode",
        DcElement::Nmos => "nmos",
        DcElement::Pmos => "pmos",
        DcElement::LinearRegulator => "linear_regulator",
        DcElement::SwitchingRegulator => "switching_regulator",
        DcElement::LoadSwitch => "load_switch",
        DcElement::Source => "source",
        DcElement::Open => "open",
    }
}

const ELEMENTS: &[&str] = &[
    "resistor",
    "diode",
    "nmos",
    "pmos",
    "linear_regulator",
    "switching_regulator",
    "load_switch",
    "source",
    "open",
];

/// The operand that names the rail an element gives, if it gives one.
fn rail_operand(e: DcElement) -> Option<&'static str> {
    match e {
        DcElement::LinearRegulator | DcElement::SwitchingRegulator | DcElement::LoadSwitch => {
            Some("output")
        }
        DcElement::Source => Some("rail"),
        _ => None,
    }
}

/// `dc element(operand: .member, ...)`: a statement in `Def::dc`.
pub(crate) fn lower_dc(lw: &mut Lower<'_>, stmt: &ast::Dc, _out: &mut Vec<Stmt>) {
    let Some(def) = lw.def else {
        return;
    };
    let kind = lw.cx.program.def(def).kind;
    if !matches!(kind, DefKind::Part | DefKind::Generic) {
        let message = format!(
            "{} has no DC statement: only a part or a generic states its DC physics",
            crate::display::kind_words(kind)
        );
        report(lw, OUTSIDE_PART, lw.at(stmt.span), message);
        return;
    }
    let Some((element, operands)) = builtins::dc_element(&stmt.element.name) else {
        // The parser knows the elements too, and has said so.
        if crate::diag::syntax_within(&lw.cx.diags, lw.at(stmt.element.span)) {
            return;
        }
        let near = did_you_mean(&stmt.element.name, ELEMENTS.iter().copied())
            .map(|n| format!("; did you mean {n}?"))
            .unwrap_or_default();
        let message = format!(
            "there is no DC element `{}`; the elements are {}{near}",
            stmt.element.name,
            crate::enums::words(ELEMENTS)
        );
        report(lw, ELEMENT, lw.at(stmt.element.span), message);
        return;
    };
    let name = element_name(element);
    let at = lw.at(stmt.span);

    let mut given: BTreeMap<&'static str, Place> = BTreeMap::new();
    let mut written: BTreeMap<&'static str, (String, At)> = BTreeMap::new();
    let mut unknown = false;
    for op in &stmt.operands {
        let Some(&(oname, _)) = operands.iter().find(|(n, _)| *n == op.name.name) else {
            let all: Vec<&str> = operands.iter().map(|(n, _)| *n).collect();
            let near = did_you_mean(&op.name.name, all.iter().copied())
                .map(|n| format!("; did you mean {n}?"))
                .unwrap_or_default();
            let message = format!(
                "{name} has no operand `{}`; its operands are {}{near}",
                op.name.name,
                all.join(", ")
            );
            report(lw, OPERAND, lw.at(op.name.span), message);
            unknown = true;
            continue;
        };
        let value_at = lw.at(op.value.span);
        written.insert(oname, (snippet(lw, value_at), value_at));
        if let Some(place) = operand(lw, element, oname, op) {
            given.insert(oname, place);
        }
    }
    let missing: Vec<&str> = operands
        .iter()
        .filter(|(n, optional)| !optional && !written.contains_key(n))
        .map(|(n, _)| *n)
        .collect();
    // An operand the element does not have is likely the one left out, misspelled.
    if !missing.is_empty() && !unknown {
        let message = format!("dc {name} needs {}", with_colons(&missing));
        report(lw, MISSING, at, message);
    }
    if let Some((_, op_at)) = written.get("reverse_max_current")
        && !written.contains_key("reverse_drop")
    {
        report(
            lw,
            REVERSE_MAX,
            *op_at,
            "a part that blocks reverse current passes none; give reverse_drop, or leave both out",
        );
    }

    once(lw, def, element, &given, &written, at);
    catch_once(lw, def, &given, &written, at);
    equations(lw, def, element, &written);

    lw.cx.program.defs[def.index()].dc.push(DcStmt {
        element,
        operands: given,
        at,
    });
}

/// `resistance:, current:` as a list in a message.
fn with_colons(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|n| format!("{n}:")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    crate::enums::words(&names)
}

/// One operand: a path to a member of the part, of what its place needs.
fn operand(
    lw: &mut Lower<'_>,
    element: DcElement,
    oname: &'static str,
    op: &ast::DcOperand,
) -> Option<Place> {
    let mut value = &op.value;
    while let ExprKind::Paren(inner) = &value.kind {
        value = inner;
    }
    let value_at = lw.at(value.span);
    let text = snippet(lw, value_at);
    let want = expected(element, oname);
    let ExprKind::Path(path) = &value.kind else {
        let message = format!(
            "an operand of a DC statement is a member of the part: give `{oname}:` a path, such as `.{oname}`"
        );
        report(lw, NOT_A_PATH, value_at, message);
        return None;
    };
    let Some(place) = paths::resolve_quiet(lw, path) else {
        let what = if matches!(want, Expect::Pin | Expect::PinOrRail) {
            "pin"
        } else {
            "member"
        };
        let message = format!("`{text}` is not a {what} of this part");
        report(lw, NOT_A_MEMBER, value_at, message);
        return None;
    };
    if want == Expect::Diode {
        return catch(lw, place, &text, value_at);
    }
    match fits(&lw.cx.program, want, &place.ty)? {
        true => Some(place),
        false => {
            let message = format!(
                "the {}'s {oname} is {}, and `{text}` is {}",
                element_name(element),
                expect_words(want),
                words(lw, &place.ty)
            );
            report(lw, QUANTITY, value_at, message);
            None
        }
    }
}

/// A switching regulator's `catch:` (07 4.2.3): one part with a `dc diode` statement.
fn catch(lw: &mut Lower<'_>, place: Place, text: &str, at: At) -> Option<Place> {
    let program = &lw.cx.program;
    let mut ty = &place.ty;
    while let Ty::Optional(inner) = ty {
        ty = inner;
    }
    let message = match ty {
        Ty::Error => return None,
        Ty::Group { count, .. } => {
            let count = match count {
                crate::ir::Count::Fixed(n) => format!("a group of {n} parts"),
                crate::ir::Count::Range { lo, hi: Some(hi) } => {
                    format!("a tail of {lo}..{hi} parts")
                }
                crate::ir::Count::Range { lo, hi: None } => format!("a tail of {lo}.. parts"),
                _ => "a group of parts".to_string(),
            };
            let message =
                format!("`catch:` names `{text}`, {count}; a regulator has one catch diode");
            report(lw, CATCH_TAIL, at, message);
            return None;
        }
        t if is_diode(program, t) => return Some(place),
        t => {
            let what = match t {
                Ty::Inst { def, .. } => display::with_article(&program.def(*def).name),
                t => words(lw, t),
            };
            format!(
                "`catch:` names `{text}`, {what}; a catch diode is a part with a `dc diode` statement"
            )
        }
    };
    report(lw, CATCH_NOT_DIODE, at, message);
    None
}

/// The other DC statement of the definition whose `catch:` names the diode this one's does
/// (07 4.2.3): one diode is the catch path of one regulator.
fn catch_once(
    lw: &mut Lower<'_>,
    def: DefId,
    given: &BTreeMap<&'static str, Place>,
    written: &BTreeMap<&'static str, (String, At)>,
    at: At,
) {
    let Some(mine) = given.get("catch").and_then(|p| key(&p.steps)) else {
        return;
    };
    let program = &lw.cx.program;
    let Some(earlier) = program.def(def).dc.iter().find(|d| {
        d.operands
            .get("catch")
            .and_then(|p| key(&p.steps))
            .is_some_and(|k| k == mine)
    }) else {
        return;
    };
    let first = line_of(&lw.cx.sources, earlier.at);
    let second = line_of(&lw.cx.sources, at);
    let (text, op_at) = written.get("catch").cloned().unwrap_or((String::new(), at));
    let message = format!(
        "`{text}` is the catch diode of two switching regulators (lines {first} and {second}); give each its own"
    );
    report(lw, CATCH_TWICE, op_at, message);
}

/// One DC statement, or one for each rail the part gives; none where a generic it provides
/// states one.
fn once(
    lw: &mut Lower<'_>,
    def: DefId,
    element: DcElement,
    given: &BTreeMap<&'static str, Place>,
    written: &BTreeMap<&'static str, (String, At)>,
    at: At,
) {
    let program = &lw.cx.program;
    let d = program.def(def);
    if d.kind == DefKind::Part
        && let Some(g) = d.provides.iter().copied().find(|&g| {
            program
                .def(g)
                .dc_terminals
                .as_ref()
                .is_some_and(|t| t.from != def)
        })
    {
        let message = format!(
            "{} provides {}, whose DC statement holds for it; drop this one",
            d.name,
            program.def(g).name
        );
        report(lw, GENERIC_STATES, at, message);
        return;
    }
    let rail = rail_operand(element);
    let mut found = None;
    for earlier in &d.dc {
        let (Some(a), Some(b)) = (rail_operand(earlier.element), rail) else {
            let message = format!(
                "a part has one DC statement, or one for each rail it gives; another is at line {}",
                line_of(&lw.cx.sources, earlier.at)
            );
            found = Some((at, message));
            break;
        };
        let (Some(x), Some(y)) = (earlier.operands.get(a), given.get(b)) else {
            continue;
        };
        if key(&x.steps).is_some() && key(&x.steps) == key(&y.steps) {
            let (text, op_at) = written.get(b).cloned().unwrap_or((String::new(), at));
            found = Some((op_at, format!("`{text}` is given twice by DC statements")));
            break;
        }
    }
    if let Some((at, message)) = found {
        report(lw, TWICE, at, message);
    }
}

// ---------------------------------------------------------------------------------------------
// The equations the element writes
// ---------------------------------------------------------------------------------------------

/// An expression up to the order of a sum's terms and a product's factors.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Canon {
    Path(String),
    Zero,
    Neg(Box<Canon>),
    Sum(Vec<Canon>),
    Product(Vec<Canon>),
    Other,
}

/// A path of member names only, as written (`.a.b`); `None` when it holds an index.
fn member_path(p: &ast::Path) -> Option<String> {
    let mut s = String::new();
    for (i, seg) in p.segments.iter().enumerate() {
        let PathSegment::Member(id) = seg else {
            return None;
        };
        if i > 0 || p.dotted {
            s.push('.');
        }
        s.push_str(&id.name);
    }
    Some(s)
}

fn canon(e: &ast::Expr) -> Canon {
    match &e.kind {
        ExprKind::Paren(inner) => canon(inner),
        ExprKind::Path(p) => member_path(p).map_or(Canon::Other, Canon::Path),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => neg(canon(operand)),
        ExprKind::Binary {
            op, left, right, ..
        } => match op {
            BinaryOp::Add => sum(canon(left), canon(right)),
            BinaryOp::Sub => sum(canon(left), neg(canon(right))),
            BinaryOp::Mul => product(canon(left), canon(right)),
            _ => Canon::Other,
        },
        _ => match consts::eval_const(e) {
            Ok(Some(crate::ir::Value::Range(r))) if r.is_single() && r.lo == Some(0.0) => {
                Canon::Zero
            }
            _ => Canon::Other,
        },
    }
}

fn neg(c: Canon) -> Canon {
    match c {
        Canon::Neg(inner) => *inner,
        Canon::Zero => Canon::Zero,
        c => Canon::Neg(Box::new(c)),
    }
}

fn sum(a: Canon, b: Canon) -> Canon {
    let mut terms = Vec::new();
    for c in [a, b] {
        match c {
            Canon::Sum(t) => terms.extend(t),
            c => terms.push(c),
        }
    }
    terms.sort();
    Canon::Sum(terms)
}

fn product(a: Canon, b: Canon) -> Canon {
    let mut factors = Vec::new();
    for c in [a, b] {
        match c {
            Canon::Product(f) => factors.extend(f),
            c => factors.push(c),
        }
    }
    factors.sort();
    Canon::Product(factors)
}

/// An equation the element writes: the relation, its two sides, and how the message says it.
struct Written {
    op: RelationOp,
    left: Canon,
    right: Canon,
    text: String,
}

/// The equations `element` writes, with the operands as the statement gives them.
fn written_by(element: DcElement, ops: &BTreeMap<&'static str, (String, At)>) -> Vec<Written> {
    let get = |n: &str| ops.get(n).map(|(t, _)| t.clone());
    let path = |t: &str| Canon::Path(t.to_string());
    let mut out = Vec::new();
    match element {
        DcElement::Resistor => {
            if let (Some(d), Some(i), Some(r)) = (get("drop"), get("current"), get("resistance")) {
                out.push(Written {
                    op: RelationOp::Equate,
                    left: path(&d),
                    right: product(path(&i), path(&r)),
                    text: format!("{d} == {i} * {r}"),
                });
            }
        }
        DcElement::Diode => {
            if let Some(i) = get("current") {
                out.push(Written {
                    op: RelationOp::AtLeast,
                    left: path(&i),
                    right: Canon::Zero,
                    text: format!("{i} >= 0A"),
                });
            }
        }
        DcElement::LinearRegulator => {
            if let (Some(x), Some(y)) = (get("input"), get("output")) {
                let out_current = neg(path(&format!("{y}.current")));
                let (right, text) = match get("quiescent") {
                    Some(qc) => (
                        sum(out_current, path(&qc)),
                        format!("{x}.current == -{y}.current + {qc}"),
                    ),
                    None => (out_current, format!("{x}.current == -{y}.current")),
                };
                out.push(Written {
                    op: RelationOp::Equate,
                    left: path(&format!("{x}.current")),
                    right,
                    text,
                });
            }
        }
        _ => {}
    }
    out
}

/// Whether a relation says what `w` says.
fn says(r: &ast::Relation, w: &Written) -> bool {
    let (l, rt) = (canon(&r.left), canon(&r.right));
    let flipped = match w.op {
        RelationOp::AtLeast => RelationOp::AtMost,
        RelationOp::AtMost => RelationOp::AtLeast,
        op => op,
    };
    (r.op == w.op && l == w.left && rt == w.right)
        || (r.op == flipped && l == w.right && rt == w.left)
}

/// The relations of the definition that say an equation the element writes.
fn equations(
    lw: &mut Lower<'_>,
    def: DefId,
    element: DcElement,
    ops: &BTreeMap<&'static str, (String, At)>,
) {
    let eqs = written_by(element, ops);
    if eqs.is_empty() {
        return;
    }
    let Some(item) = lw.cx.def_item(def) else {
        return;
    };
    let Some(d) = lw.asts.definition(item) else {
        return;
    };
    let mut found = Vec::new();
    kinds::each_stmt(&d.body, &mut |s| {
        if let StmtKind::Relation(r) = &s.kind
            && let Some(w) = eqs.iter().find(|w| says(r, w))
        {
            found.push((r.span, w.text.clone()));
        }
    });
    for (span, text) in found {
        let message = format!("the DC statement already says {text}; drop this line");
        report(lw, EQUATION, lw.at(span), message);
    }
}

fn report(lw: &mut Lower<'_>, rule: &'static str, at: At, message: impl Into<String>) {
    lw.cx.report(Diagnostic::error(rule, at, message));
}
