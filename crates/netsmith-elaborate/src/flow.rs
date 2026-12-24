//! The design-stated value flow (04 4.1, 4.4; 03; design 3.3): per class, the constant
//! narrowings and their intersection, contradictions, the default in force, and the
//! three-valued truth of the branch conditions over them (11 4.1). [`Flow`] is the
//! [`Oracle`] the tree grows by.
//!
//! What a round reads, per class, is every `&=`, `?=` and `==` whose left side is a slot of
//! it, from a statement that is unconditional or in arms that are all taken. A statement in an
//! arm not decided (or left to the solver) is *guarded*: it states nothing here, but it keeps
//! the class from being known by a default alone. A case's statements are kept out (14
//! 4.1.2).
//!
//! - **Constant narrowings intersect** (04 4.1.1): ranges by their ends, variants as sets,
//!   texts and `Bool`s by equality. A set member (`{SimClass}`) is stated once (03).
//! - **A default stands** when no narrowing (constant or reading members) states the class
//!   (04 4.4.1–2). Two that differ are an error (04 4.4.3); the same value twice is one.
//! - **The design value** a condition reads is `Known` when constant narrowings give one, or
//!   when nothing states the class and its default is a constant; `Pending` when a slot of it
//!   is inside an open contract that could still state it; `Either` otherwise. A default on a
//!   column of an order is `Either`: a row's cell replaces it (open question 10).
//! - **A group's count** (02 rule 7, the reading taken) is its design value when that is one
//!   number, or else what the equations on it give, when each reads only design values the
//!   round before knows: `.dielectric_count == .layers - 1` with `.layers &= 4` is 3
//!   ([`Flow::count`]). Only an equation on a count that waits is worked out.
//! - **`given(.x)`** is true once anything states, defaults or equates `.x`, false when nothing
//!   can, and either while a guarded statement or an order column might.
//!
//! [`run`] gives one round's flow; contradictions and two defaults are reported by
//! [`record`], once, over the final round.
//!
//! Rules: rows 1 and 2 of design 1.2, 03's enum contradiction, and 04's two defaults.
//!
//! This file belongs to EP3.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::display;
use netsmith_semantics::ids::{BranchId, DefId, EnumId, VariantId};
use netsmith_semantics::ir::walk::Section;
use netsmith_semantics::ir::{
    BinOp, MathFn, Program, QTy, RelOp, Stmt, TExpr, TExprKind, Ty, Value,
};
use netsmith_semantics::source::At;

use crate::choices::ChoiceKey;
use crate::elab::{Cx, Oracle, Placed};
use crate::messages;
use crate::model::{
    Board, BranchState, ClassId, Design, IExpr, InstId, InstKind, OrderId, RelId, SlotId, Why,
    Yields,
};
use crate::places::{self, Env, Resolved};
use crate::tree::{self, ArmState};

/// Two constant narrowings of one class that do not overlap (04 4.1.1; row 2).
pub const CONTRADICTION: &str = "04-contradiction";
/// Two narrowings of a variant that leave none (03 rule 1).
pub const ENUM_CONTRADICTION: &str = "03-contradiction";
/// A set member stated with two different sets (03, "Sets of variants"; row 1).
pub const SET_TWICE: &str = "03-set-stated-once";
/// Two different defaults on one class, across depth or joins (04 4.4.3).
pub const TWO_DEFAULTS: &str = "04-two-defaults";

/// How often one round looks again at its own values, for an index or a field that reads
/// one: each pass only adds what the last made known. A guard, not a limit a board meets.
const PASSES: usize = 8;

/// Whether a statement holds, by the arms it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    /// Unconditional, or every arm around it is taken.
    Taken,
    /// An arm around it is not decided yet, or is the solver's.
    Open,
    /// An arm around it is not taken.
    NotTaken,
}

/// Whether the statement `p` holds, by the arms it is in.
pub(crate) fn guard(program: &Program, board: &Board, p: &Placed<'_>) -> Guard {
    let mut g = Guard::Taken;
    for (inst, arm) in &p.arms {
        match tree::arm_state(program, board, *inst, p.def, *arm) {
            ArmState::Taken => {}
            ArmState::Open => g = Guard::Open,
            ArmState::NotTaken => return Guard::NotTaken,
        }
    }
    g
}

/// One `&=`, `?=` or `==` on a slot.
#[derive(Debug, Clone, PartialEq)]
struct Fact {
    slot: SlotId,
    op: RelOp,
    /// The right side, when it is a constant.
    value: Option<Value>,
    /// An equation's right side, when it is on a group's count that waits (02 rule 7) and
    /// every operand it reads is known to the round before (`Flow::count`).
    worked: Option<Value>,
    /// The right side as written, to tell two defaults that read members apart.
    rhs: String,
    at: At,
    guarded: bool,
    /// The definition and the instance whose statement it is.
    def: DefId,
    owner: InstId,
}

/// What the flow found of one class.
#[derive(Debug, Clone, PartialEq)]
struct ClassFlow {
    design: Design,
    given: Design,
    narrowed: Option<Value>,
    /// The default in force, as an index into `Flow::facts`.
    default: Option<usize>,
    /// Whether a default is on it at all.
    defaulted: bool,
    /// Its first narrowing in source order, constant or not.
    first_narrowing: Option<usize>,
    problems: Vec<Problem>,
}

/// A fault of one class, by the facts it names.
#[derive(Debug, Clone, PartialEq)]
enum Problem {
    Overlap {
        first: usize,
        second: usize,
    },
    Enum {
        first: usize,
        already: Value,
        second: usize,
    },
    Set {
        first: usize,
        second: usize,
    },
    Defaults {
        first: usize,
        second: usize,
    },
}

impl Problem {
    /// The two facts it names, the first and the one that clashes with it.
    fn facts(&self) -> (usize, usize) {
        match *self {
            Problem::Overlap { first, second }
            | Problem::Enum { first, second, .. }
            | Problem::Set { first, second }
            | Problem::Defaults { first, second } => (first, second),
        }
    }
}

/// What the design states before the solve, for one round of the driver's loop.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flow {
    /// Each slot's class, as the round's classes were.
    class_of: Vec<ClassId>,
    classes: Vec<ClassFlow>,
    branches: BTreeMap<(InstId, DefId, BranchId), BranchState>,
    facts: Vec<Fact>,
}

impl Flow {
    fn class(&self, slot: SlotId) -> Option<&ClassFlow> {
        let c = self.class_of.get(slot.index())?;
        self.classes.get(c.index())
    }

    /// What the design says of `slot`.
    pub(crate) fn design(&self, slot: SlotId) -> Design {
        self.class(slot)
            .map_or(Design::Either, |c| c.design.clone())
    }

    /// `given(slot)`, three-valued.
    pub(crate) fn given(&self, slot: SlotId) -> Design {
        self.class(slot).map_or(Design::Either, |c| c.given.clone())
    }

    /// What the design says of `slot` as a group's count (02 rule 7): its design value when
    /// that is one number, or else what the equations on its class give, when there is one
    /// and each reads only values the design states before the solve (narrowings, defaults,
    /// constants) and they meet. A count an equation does not settle so keeps its design
    /// value, and its group waits.
    pub(crate) fn count(&self, slot: SlotId) -> Design {
        let design = self.design(slot);
        if matches!(&design, Design::Known(Value::Range(r)) if r.lo == r.hi) {
            return design;
        }
        let Some(class) = self.class_of.get(slot.index()) else {
            return design;
        };
        let mut worked: Option<Value> = None;
        for f in &self.facts {
            if f.op != RelOp::Equate
                || f.guarded
                || self.class_of.get(f.slot.index()) != Some(class)
            {
                continue;
            }
            let Some(v) = &f.worked else {
                return design;
            };
            worked = match &worked {
                None => Some(v.clone()),
                Some(w) => match intersect(w, v) {
                    Some(x) => Some(x),
                    None => return design,
                },
            };
        }
        worked.map_or(design, Design::Known)
    }

    /// Where `slot`'s class is first narrowed, and whether a default gave way to it.
    pub(crate) fn stated_at(&self, slot: SlotId) -> Option<(At, bool)> {
        let c = self.class(slot)?;
        let f = &self.facts[c.first_narrowing?];
        Some((f.at, c.defaulted))
    }
}

impl Oracle for Flow {
    fn branch(&self, _: &Board, inst: InstId, def: DefId, branch: BranchId) -> BranchState {
        self.branches
            .get(&(inst, def, branch))
            .cloned()
            .unwrap_or(BranchState::Undecided)
    }

    fn value(&self, _: &Board, slot: SlotId) -> Design {
        self.design(slot)
    }

    fn count(&self, _: &Board, slot: SlotId) -> Design {
        Flow::count(self, slot)
    }
}

/// Runs the flow over the narrowings and defaults of `stmts` that are unconditional or in
/// taken arms. Contradictions are reported once, by [`record`].
pub(crate) fn run(cx: &mut Cx<'_>, stmts: &[Placed<'_>]) -> Flow {
    let mut flow = Flow::default();
    for _ in 0..PASSES {
        let next = pass(cx, stmts, &flow);
        let done = next.classes == flow.classes && next.branches == flow.branches;
        flow = next;
        if done {
            break;
        }
    }
    flow
}

/// One pass: the facts and classes with `prev` giving the values places read, then the
/// branches over the new classes.
fn pass(cx: &mut Cx<'_>, stmts: &[Placed<'_>], prev: &Flow) -> Flow {
    let facts = facts(cx, stmts, prev);
    let class_of: Vec<ClassId> = cx.board.slots.iter().map(|s| s.class).collect();
    let classes = analyse_all(cx, &facts);
    let mut flow = Flow {
        class_of,
        classes,
        branches: BTreeMap::new(),
        facts,
    };
    let mut branches: BTreeMap<(InstId, DefId, BranchId), BranchState> = BTreeMap::new();
    for p in stmts {
        if guard(cx.program, &cx.board, p) == Guard::NotTaken {
            continue;
        }
        let (branch, state) = match p.stmt {
            Stmt::If { cond, branch, .. } => (*branch, if_state(eval(cx, &flow, &p.env, cond))),
            Stmt::Match {
                scrutinee,
                arms,
                branch,
            } => {
                let d = eval(cx, &flow, &p.env, scrutinee);
                let arms: Vec<&[VariantId]> = arms.iter().map(|(v, _)| v.as_slice()).collect();
                (*branch, match_state(d, &arms))
            }
            _ => continue,
        };
        let key = (p.env.scope(), p.def, branch);
        // One branch listed twice (in a `for`) is decided when every listing agrees; a
        // group's block is listed at each member, each its own branch.
        match branches.get(&key) {
            Some(s) if *s != state => {
                branches.insert(key, BranchState::Either);
            }
            Some(_) => {}
            None => {
                branches.insert(key, state);
            }
        }
    }
    flow.branches = branches;
    flow
}

/// The facts of `stmts`: every `&=`, `?=` and `==` on a slot, outside cases.
fn facts(cx: &mut Cx<'_>, stmts: &[Placed<'_>], prev: &Flow) -> Vec<Fact> {
    let empty = Flow::default();
    // The classes of the counts that wait (02 rule 7): only an equation on one of them is
    // worked out here.
    let counts: BTreeSet<ClassId> = cx
        .board
        .not_evaluated
        .iter()
        .filter_map(|n| match n.why {
            Why::Count(s) => Some(cx.board.slot(s).class),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for p in stmts {
        let Stmt::Relation(r) = p.stmt else { continue };
        if !matches!(r.op, RelOp::Narrow | RelOp::Default | RelOp::Equate)
            || matches!(p.section, Section::Case(_))
        {
            continue;
        }
        let g = guard(cx.program, &cx.board, p);
        if g == Guard::NotTaken {
            continue;
        }
        let TExprKind::Place(left) = &r.left.kind else {
            continue;
        };
        let Resolved::Slot(slot) = places::resolve(cx, prev, &p.env, left) else {
            continue;
        };
        let value = match r.op {
            RelOp::Equate => None,
            _ => match eval(cx, &empty, &p.env, &r.right) {
                Design::Known(v) => Some(v),
                _ => None,
            },
        };
        let worked = match r.op {
            RelOp::Equate if counts.contains(&cx.board.slot(slot).class) => {
                match eval(cx, prev, &p.env, &r.right) {
                    Design::Known(v) => Some(v),
                    _ => None,
                }
            }
            _ => None,
        };
        out.push(Fact {
            slot,
            op: r.op,
            value,
            worked,
            rhs: cx.sources.snippet(r.right.at).trim().to_string(),
            at: r.at,
            guarded: g == Guard::Open,
            def: p.def,
            owner: p.env.owner(),
        });
    }
    out
}

/// The flow of every class of `cx.board`, from `facts`.
fn analyse_all(cx: &Cx<'_>, facts: &[Fact]) -> Vec<ClassFlow> {
    let program = cx.program;
    let board = &cx.board;
    let columns = columns(program, board);
    let mut by_class: Vec<Vec<usize>> = vec![Vec::new(); board.classes.len()];
    for (i, f) in facts.iter().enumerate() {
        by_class[board.slot(f.slot).class.index()].push(i);
    }
    let mut keys_of: BTreeMap<InstId, Option<ChoiceKey>> = BTreeMap::new();
    board
        .classes
        .iter()
        .zip(by_class)
        .map(|(class, mut idx)| {
            idx.sort_by_key(|&i| (facts[i].at.file, facts[i].at.span.start));
            let mut keys = BTreeSet::new();
            for s in &class.slots {
                let owner = board.slot(*s).owner;
                let key = keys_of
                    .entry(owner)
                    .or_insert_with(|| contract_of(program, board, owner));
                keys.extend(key.clone());
            }
            let column = class.slots.iter().any(|s| columns.contains(s));
            let ty = class
                .slots
                .first()
                .map_or(Ty::Error, |s| board.slot(*s).ty.clone());
            analyse(facts, &idx, &ty, keys.into_iter().collect(), column)
        })
        .collect()
}

/// The choice the nearest open contract around `inst` waits for.
fn contract_of(program: &Program, board: &Board, mut inst: InstId) -> Option<ChoiceKey> {
    loop {
        let i = board.inst(inst);
        if i.kind == InstKind::Contract {
            return places::contract_key(program, board, inst);
        }
        inst = i.parent?.0;
    }
}

/// The slots that are columns of a part's order: a row's cell may state them.
fn columns(program: &Program, board: &Board) -> BTreeSet<SlotId> {
    let mut out = BTreeSet::new();
    for (i, inst) in board.insts.iter().enumerate() {
        if !matches!(inst.kind, InstKind::Part | InstKind::Contract) {
            continue;
        }
        let env = Env::at(InstId::new(i));
        for d in tree::run_defs(program, inst.def) {
            let Some(order) = &program.def(d).order else {
                continue;
            };
            for col in &order.columns {
                if let Resolved::Slot(s) = places::lookup(program, board, &crate::NoFlow, &env, col)
                {
                    out.insert(s);
                }
            }
        }
    }
    out
}

/// The flow of one class: its facts `idx` (indexes into `facts`, in source order), the type
/// of its slots, the choices that may still state it, and whether an order column feeds it.
fn analyse(
    facts: &[Fact],
    idx: &[usize],
    ty: &Ty,
    keys: Vec<ChoiceKey>,
    column: bool,
) -> ClassFlow {
    let set_ty = matches!(ty, Ty::EnumSet(_));
    let mut narrowed: Option<Value> = None;
    let mut consts: Vec<usize> = Vec::new();
    let mut problems = Vec::new();
    let mut broken = false;
    let mut stated = false;
    let mut guarded = false;
    let mut equated = false;
    let mut first_narrowing = None;
    let mut defaults: Vec<usize> = Vec::new();
    for &i in idx {
        let f = &facts[i];
        if f.guarded {
            guarded = true;
            continue;
        }
        match f.op {
            RelOp::Narrow => {
                stated = true;
                first_narrowing.get_or_insert(i);
                let Some(v) = &f.value else { continue };
                if broken {
                    continue;
                }
                let Some(cur) = &narrowed else {
                    narrowed = Some(v.clone());
                    consts.push(i);
                    continue;
                };
                if set_ty {
                    if v != cur {
                        problems.push(Problem::Set {
                            first: consts[0],
                            second: i,
                        });
                        broken = true;
                    }
                    continue;
                }
                match intersect(cur, v) {
                    Some(x) => {
                        narrowed = Some(x);
                        consts.push(i);
                    }
                    None => {
                        let p = if variants(cur).is_some() {
                            Problem::Enum {
                                first: consts[0],
                                already: cur.clone(),
                                second: i,
                            }
                        } else {
                            let first = consts
                                .iter()
                                .copied()
                                .find(|&j| {
                                    facts[j]
                                        .value
                                        .as_ref()
                                        .is_some_and(|w| intersect(w, v).is_none())
                                })
                                .unwrap_or(consts[0]);
                            Problem::Overlap { first, second: i }
                        };
                        problems.push(p);
                        broken = true;
                    }
                }
            }
            RelOp::Equate => equated = true,
            RelOp::Default => defaults.push(i),
            _ => {}
        }
    }
    // Two defaults that differ, from two statements the checker did not already compare
    // (it compares those of one definition, 04 4.4.3).
    let mut two_defaults = false;
    if let Some(&first) = defaults.first() {
        for &d in &defaults[1..] {
            let (a, b) = (&facts[first], &facts[d]);
            let same = match (&a.value, &b.value) {
                (Some(x), Some(y)) => x == y,
                _ => a.rhs == b.rhs,
            };
            if !same && !(a.def == b.def && a.owner == b.owner) {
                problems.push(Problem::Defaults { first, second: d });
                two_defaults = true;
                break;
            }
        }
    }
    let default = if stated {
        None
    } else {
        defaults.first().copied()
    };
    let design = if broken {
        Design::Either
    } else if let Some(v) = &narrowed {
        Design::Known(v.clone())
    } else if stated || guarded {
        Design::Either
    } else if !keys.is_empty() {
        Design::Pending(keys.clone())
    } else if let Some(d) = default {
        match (&facts[d].value, column || two_defaults) {
            (Some(v), false) => Design::Known(v.clone()),
            _ => Design::Either,
        }
    } else {
        Design::Either
    };
    let given = if stated || equated || !defaults.is_empty() {
        Design::Known(Value::Bool(true))
    } else if !keys.is_empty() {
        Design::Pending(keys)
    } else if guarded || column {
        Design::Either
    } else {
        Design::Known(Value::Bool(false))
    };
    ClassFlow {
        design,
        given,
        narrowed: if broken { None } else { narrowed },
        default,
        defaulted: !defaults.is_empty(),
        first_narrowing,
        problems,
    }
}

/// Writes what the final flow found into `cx.board.classes` (`narrowed`, `narrowings`,
/// `default`, `from_order`, `design`), once the relations and orders are built, and reports
/// the final flow's contradictions and two defaults. It reads the classes as they are now,
/// so the `.net` slots a net merged ([`crate::classes::merge`]) are one class; their faults
/// are the nets' (05 4.5).
pub(crate) fn record(cx: &mut Cx<'_>, flow: &Flow) {
    let classes = analyse_all(cx, &flow.facts);
    let program = cx.program;
    let index = RecordIndex::build(&mut cx.work.steps, &cx.board);
    let mut found = Vec::new();
    for (c, cf) in classes.iter().enumerate() {
        let class = &cx.board.classes[c];
        let narrowings: Vec<RelId> = index.narrowings[c]
            .iter()
            .copied()
            .map(RelId::new)
            .collect();
        let default = cf.default.and_then(|d| {
            let f = &flow.facts[d];
            index
                .defaults
                .get(&f.slot)
                .into_iter()
                .flatten()
                .copied()
                .find(|&i| cx.board.relations[i].written.at == f.at)
                .map(RelId::new)
        });
        let from_order = index.from_order[c].map(OrderId::new);
        let named = class.slots.iter().any(|s| builtin(program, &cx.board, *s));
        if !named {
            found.extend(cf.problems.iter().cloned());
        }
        mark_defaults(&mut cx.board, &index.unguarded_defaults[c], &narrowings);
        let class = &mut cx.board.classes[c];
        class.narrowed = cf.narrowed.clone();
        class.narrowings = narrowings;
        class.default = default;
        class.from_order = from_order;
        class.design = cf.design.clone();
    }
    // A fault of a group's block (or of a `for` over a group) is one fault, whichever member
    // it is found at: reported once, at its first member.
    let mut seen = std::collections::HashSet::new();
    for p in found {
        let (first, second) = p.facts();
        let (a, b) = (&flow.facts[first], &flow.facts[second]);
        let path = messages::slot_path(program, &cx.board, a.slot);
        let key = (
            std::mem::discriminant(&p),
            a.at,
            b.at,
            crate::model::InstPath(path).key(),
        );
        if !seen.insert(key) {
            continue;
        }
        let d = problem(cx, &flow.facts, &p);
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
}

/// Marks the `defaults` on the slots of a class (outside cases) by the class's `narrowings`
/// (04 4.4.2):
/// one that holds on every solve makes them give way; those in arms left to the solver
/// replace them only under their guards, so each default's guard gains `not (g1 or g2 ...)`.
fn mark_defaults(board: &mut Board, defaults: &[usize], narrowings: &[RelId]) {
    if defaults.is_empty() {
        return;
    }
    let guards: Vec<Option<IExpr>> = narrowings
        .iter()
        .map(|r| board.relations[r.index()].guard.clone())
        .collect();
    let yields = if narrowings.is_empty() {
        Yields::InForce
    } else if guards.iter().any(Option::is_none) {
        Yields::GaveWay
    } else {
        Yields::Unless(narrowings.to_vec())
    };
    let unless = match &yields {
        Yields::Unless(_) => guards
            .into_iter()
            .flatten()
            .reduce(|a, b| IExpr::Bin(BinOp::Or, Box::new(a), Box::new(b))),
        _ => None,
    };
    for &d in defaults {
        let r = &mut board.relations[d];
        if r.default == Some(yields.clone()) {
            continue;
        }
        r.default = Some(yields.clone());
        if let Some(any) = &unless {
            let not = IExpr::Not(Box::new(any.clone()));
            r.guard = Some(match r.guard.take() {
                None => not,
                Some(g) => IExpr::Bin(BinOp::And, Box::new(g), Box::new(not)),
            });
        }
    }
}

/// What `record` looks up per class, built in one pass over the relations and the orders
/// rather than one per class (finding 11 of the review).
struct RecordIndex {
    /// Each class's narrowings outside cases on one of its slots, in the relations' order.
    narrowings: Vec<Vec<usize>>,
    /// Each class's defaults outside cases on one of its slots, in the relations' order.
    unguarded_defaults: Vec<Vec<usize>>,
    /// Every default on each slot, in the relations' order.
    defaults: BTreeMap<SlotId, Vec<usize>>,
    /// Each class's first order with a column on one of its slots.
    from_order: Vec<Option<usize>>,
}

impl RecordIndex {
    fn build(steps: &mut u64, board: &Board) -> RecordIndex {
        let n = board.classes.len();
        let mut class_of: BTreeMap<SlotId, usize> = BTreeMap::new();
        for (c, class) in board.classes.iter().enumerate() {
            for &s in &class.slots {
                *steps += 1;
                class_of.insert(s, c);
            }
        }
        let mut index = RecordIndex {
            narrowings: vec![Vec::new(); n],
            unguarded_defaults: vec![Vec::new(); n],
            defaults: BTreeMap::new(),
            from_order: vec![None; n],
        };
        for (i, r) in board.relations.iter().enumerate() {
            *steps += 1;
            let IExpr::Slot(s) = r.left else { continue };
            if r.op == RelOp::Default {
                index.defaults.entry(s).or_default().push(i);
            }
            let Some(&c) = class_of.get(&s) else { continue };
            match r.op {
                RelOp::Narrow if r.case.is_none() => index.narrowings[c].push(i),
                RelOp::Default if r.case.is_none() => index.unguarded_defaults[c].push(i),
                _ => {}
            }
        }
        for (o, order) in board.orders.iter().enumerate() {
            for s in order.columns.iter().flatten().flatten() {
                *steps += 1;
                if let Some(&c) = class_of.get(s) {
                    index.from_order[c].get_or_insert(o);
                }
            }
        }
        index
    }
}

/// Whether `slot` is a pin's built-in `.net` or `.pin`, whose faults are the nets' and the
/// lines'.
fn builtin(program: &Program, board: &Board, slot: SlotId) -> bool {
    let s = board.slot(slot);
    match (s.pin, program.builtins.pin) {
        (Some(_), Some(pin)) => {
            matches!(program.member(pin, s.member).name.as_str(), "net" | "pin")
        }
        _ => false,
    }
}

/// A problem's diagnostic.
fn problem(cx: &Cx<'_>, facts: &[Fact], p: &Problem) -> Diagnostic {
    let program = cx.program;
    let board = &cx.board;
    let path = |i: usize| messages::slot_path(program, board, facts[i].slot);
    let shown = |i: usize, v: &Value| display::value(program, v, &board.slot(facts[i].slot).ty);
    match p {
        Problem::Overlap { first, second } => {
            let (a, b) = (&facts[*first], &facts[*second]);
            let (va, vb) = (a.value.as_ref(), b.value.as_ref());
            let (va, vb) = (
                va.map(|v| shown(*first, v)).unwrap_or_default(),
                vb.map(|v| shown(*second, v)).unwrap_or_default(),
            );
            Diagnostic::error(
                CONTRADICTION,
                b.at,
                format!(
                    "contradiction on `{}`: {va} {} and {vb} {} do not overlap",
                    path(*first),
                    messages::line(cx.sources, a.at, a.at),
                    messages::line(cx.sources, a.at, b.at),
                ),
            )
            .with_related(a.at, "the first narrowing")
        }
        Problem::Enum {
            first,
            already,
            second,
        } => {
            let b = &facts[*second];
            let vb = b
                .value
                .as_ref()
                .map(|v| shown(*second, v))
                .unwrap_or_default();
            Diagnostic::error(
                ENUM_CONTRADICTION,
                b.at,
                format!(
                    "contradiction on `{}`: it is already {}, which is not {vb}",
                    path(*first),
                    shown(*first, already)
                ),
            )
            .with_related(facts[*first].at, "the first narrowing")
        }
        Problem::Set { first, second } => {
            let names = match &facts[*first].value {
                Some(v) => match variants(v) {
                    Some((e, set)) => {
                        let e = program.enum_(e);
                        let names: Vec<&str> = set
                            .iter()
                            .map(|v| e.variants[v.index()].name.as_str())
                            .collect();
                        format!("{{{}}}", names.join(", "))
                    }
                    None => shown(*first, v),
                },
                None => String::new(),
            };
            Diagnostic::error(
                SET_TWICE,
                facts[*second].at,
                format!(
                    "contradiction on `{}`: it is already {names}; a set member is stated once",
                    path(*first)
                ),
            )
            .with_related(facts[*first].at, "the first statement")
        }
        Problem::Defaults { first, second } => {
            let (a, b) = (&facts[*first], &facts[*second]);
            let (wa, wb) = messages::two_lines(cx.sources, a.at, b.at);
            Diagnostic::error(
                TWO_DEFAULTS,
                b.at,
                format!(
                    "{} has two defaults, at {wa} and {wb}; keep one, and state the other with &=",
                    path(*first),
                ),
            )
            .with_related(a.at, "the first default")
        }
    }
}

/// `line 9` for `at` in a message whose first statement is at `first`, or
/// `src/power.nsm line 9` when `at` is in another file (open question 5).
pub(crate) fn line_words(cx: &Cx<'_>, first: At, at: At) -> String {
    let n = netsmith_semantics::diag::line_of(cx.sources, at);
    if at.file == first.file {
        format!("line {n}")
    } else {
        format!("{} line {n}", cx.sources.name(at.file))
    }
}

// ---------------------------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------------------------

/// The variants a value of an enum may be, as a set.
fn variants(v: &Value) -> Option<(EnumId, BTreeSet<VariantId>)> {
    match v {
        Value::Variant(e, x) => Some((*e, BTreeSet::from([*x]))),
        Value::Variants(e, s) => Some((*e, s.clone())),
        _ => None,
    }
}

fn of_variants(e: EnumId, s: BTreeSet<VariantId>) -> Value {
    if s.len() == 1 {
        Value::Variant(e, *s.iter().next().expect("one variant"))
    } else {
        Value::Variants(e, s)
    }
}

/// A range from two ends, an infinite end open.
fn finite(lo: f64, hi: f64) -> ConstRange {
    ConstRange::new(lo.is_finite().then_some(lo), hi.is_finite().then_some(hi))
}

fn low(r: &ConstRange) -> f64 {
    r.lo.unwrap_or(f64::NEG_INFINITY)
}

fn high(r: &ConstRange) -> f64 {
    r.hi.unwrap_or(f64::INFINITY)
}

/// What two narrowings leave, `None` when nothing (04 4.1.1). Values of two kinds (a fault
/// the checker reports) leave the first.
fn intersect(a: &Value, b: &Value) -> Option<Value> {
    match (a, b) {
        (Value::Range(x), Value::Range(y)) => {
            let lo = match (x.lo, y.lo) {
                (Some(p), Some(q)) => Some(p.max(q)),
                (p, q) => p.or(q),
            };
            let hi = match (x.hi, y.hi) {
                (Some(p), Some(q)) => Some(p.min(q)),
                (p, q) => p.or(q),
            };
            match (lo, hi) {
                (Some(l), Some(h)) if l > h => None,
                _ => Some(Value::Range(ConstRange::new(lo, hi))),
            }
        }
        (Value::Bool(_), Value::Bool(_))
        | (Value::Text(_), Value::Text(_))
        | (Value::Curve(..), Value::Curve(..)) => (a == b).then(|| a.clone()),
        _ => match (variants(a), variants(b)) {
            (Some((e, x)), Some((f, y))) if e == f => {
                let s: BTreeSet<VariantId> = x.intersection(&y).copied().collect();
                (!s.is_empty()).then(|| of_variants(e, s))
            }
            _ => Some(a.clone()),
        },
    }
}

fn truth(b: bool) -> Design {
    Design::Known(Value::Bool(b))
}

fn pending(a: &Design, b: &Design) -> Option<Design> {
    let mut keys = Vec::new();
    for d in [a, b] {
        if let Design::Pending(k) = d {
            for x in k {
                if !keys.contains(x) {
                    keys.push(x.clone());
                }
            }
        }
    }
    (!keys.is_empty()).then_some(Design::Pending(keys))
}

fn as_bool(d: &Design) -> Option<bool> {
    match d {
        Design::Known(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

/// `a and b`, three-valued (11 4.1.2).
fn and(a: Design, b: Design) -> Design {
    match (as_bool(&a), as_bool(&b)) {
        (Some(false), _) | (_, Some(false)) => truth(false),
        (Some(true), Some(true)) => truth(true),
        _ => pending(&a, &b).unwrap_or(Design::Either),
    }
}

/// `a or b`, three-valued.
fn or(a: Design, b: Design) -> Design {
    match (as_bool(&a), as_bool(&b)) {
        (Some(true), _) | (_, Some(true)) => truth(true),
        (Some(false), Some(false)) => truth(false),
        _ => pending(&a, &b).unwrap_or(Design::Either),
    }
}

/// A comparison of two known values: true when it holds for every value they can take, false
/// when for none, either otherwise (11 4.1.1).
fn compare(op: BinOp, a: &Value, b: &Value) -> Design {
    let three = |all: bool, none: bool| {
        if all {
            truth(true)
        } else if none {
            truth(false)
        } else {
            Design::Either
        }
    };
    match (a, b) {
        (Value::Range(x), Value::Range(y)) => {
            let (xl, xh, yl, yh) = (low(x), high(x), low(y), high(y));
            let apart = xh < yl || yh < xl;
            let equal = x.is_single() && x == y;
            match op {
                BinOp::Le => three(xh <= yl, xl > yh),
                BinOp::Lt => three(xh < yl, xl >= yh),
                BinOp::Ge => three(xl >= yh, xh < yl),
                BinOp::Gt => three(xl > yh, xh <= yl),
                BinOp::Eq => three(equal, apart),
                BinOp::Ne => three(apart, equal),
                BinOp::In => three(yl <= xl && xh <= yh, apart),
                _ => Design::Either,
            }
        }
        (Value::Bool(_), Value::Bool(_)) | (Value::Text(_), Value::Text(_)) => match op {
            BinOp::Eq => truth(a == b),
            BinOp::Ne => truth(a != b),
            _ => Design::Either,
        },
        _ => match (variants(a), variants(b)) {
            (Some((_, x)), Some((_, y))) => {
                let apart = x.is_disjoint(&y);
                let equal = x.len() == 1 && x == y;
                match op {
                    BinOp::Eq => three(equal, apart),
                    BinOp::Ne => three(apart, equal),
                    BinOp::In => three(x.is_subset(&y), apart),
                    _ => Design::Either,
                }
            }
            _ => Design::Either,
        },
    }
}

fn arith(op: BinOp, a: &ConstRange, b: &ConstRange) -> Option<ConstRange> {
    match op {
        BinOp::Add => Some(a.add(b)),
        BinOp::Sub => Some(a.sub(b)),
        BinOp::Mul => Some(a.mul(b)),
        BinOp::Div => a.div(b),
        _ => None,
    }
}

fn known_range(d: &Design) -> Option<ConstRange> {
    match d {
        Design::Known(Value::Range(r)) => Some(*r),
        _ => None,
    }
}

/// The state of an `if` whose condition is `d`.
fn if_state(d: Design) -> BranchState {
    match d {
        Design::Known(Value::Bool(b)) => BranchState::Taken(if b { 0 } else { 1 }),
        Design::Pending(k) => BranchState::Pending(k),
        _ => BranchState::Either,
    }
}

/// The state of a `match` whose scrutinee is `d`: the arm that holds every variant it may be.
fn match_state(d: Design, arms: &[&[VariantId]]) -> BranchState {
    match d {
        Design::Known(v) => match variants(&v) {
            Some((_, set)) if !set.is_empty() => arms
                .iter()
                .position(|a| set.iter().all(|v| a.contains(v)))
                .map_or(BranchState::Either, |k| BranchState::Taken(k as u32)),
            _ => BranchState::Either,
        },
        Design::Pending(k) => BranchState::Pending(k),
        Design::Either => BranchState::Either,
    }
}

// ---------------------------------------------------------------------------------------------
// Three-valued evaluation
// ---------------------------------------------------------------------------------------------

/// What `e`, written at `env`, is by what the design states (11 4.1).
pub(crate) fn eval(cx: &mut Cx<'_>, flow: &Flow, env: &Env, e: &TExpr) -> Design {
    Eval {
        cx,
        flow,
        env,
        reads: Vec::new(),
    }
    .expr(e)
}

/// The slots `e` reads, in the order it reads them, with what the design says of each.
pub(crate) fn reads(cx: &mut Cx<'_>, flow: &Flow, env: &Env, e: &TExpr) -> Vec<SlotId> {
    let mut ev = Eval {
        cx,
        flow,
        env,
        reads: Vec::new(),
    };
    ev.expr(e);
    ev.reads
}

struct Eval<'a, 'p> {
    cx: &'a mut Cx<'p>,
    flow: &'a Flow,
    env: &'a Env,
    reads: Vec<SlotId>,
}

impl Eval<'_, '_> {
    fn resolve(&mut self, p: &netsmith_semantics::ir::Place) -> Resolved {
        places::resolve(self.cx, self.flow, self.env, p)
    }

    fn read(&mut self, s: SlotId) {
        if !self.reads.contains(&s) {
            self.reads.push(s);
        }
    }

    fn expr(&mut self, e: &TExpr) -> Design {
        match &e.kind {
            TExprKind::Const(v) => Design::Known(v.clone()),
            TExprKind::Place(p) => match self.resolve(p) {
                Resolved::Slot(s) => {
                    self.read(s);
                    self.flow.design(s)
                }
                Resolved::Field(s, en, f) => {
                    self.read(s);
                    self.field(s, en, f)
                }
                Resolved::Pending(k) => Design::Pending(k),
                Resolved::Undecided { inst, arm, .. } => {
                    match places::undecided_keys(self.cx.program, &self.cx.board, inst, arm) {
                        Some(k) => Design::Pending(k),
                        None => Design::Either,
                    }
                }
                _ => Design::Either,
            },
            TExprKind::Given(p) => match self.resolve(p) {
                Resolved::Slot(s) => {
                    self.read(s);
                    self.flow.given(s)
                }
                Resolved::Pin(pin)
                    if let Some(key) =
                        places::open_optional(self.cx.program, &self.cx.board, pin) =>
                {
                    Design::Pending(vec![key])
                }
                Resolved::Pin(_) | Resolved::Inst(_) | Resolved::Element(..) => truth(true),
                Resolved::NotGiven | Resolved::Absent { .. } => truth(false),
                Resolved::Pending(k) => Design::Pending(k),
                _ => Design::Either,
            },
            TExprKind::Not(a) => match self.expr(a) {
                Design::Known(Value::Bool(b)) => truth(!b),
                d @ Design::Pending(_) => d,
                _ => Design::Either,
            },
            TExprKind::Neg(a) => match self.expr(a) {
                Design::Known(Value::Range(r)) => Design::Known(Value::Range(r.neg())),
                d @ Design::Pending(_) => d,
                _ => Design::Either,
            },
            TExprKind::Bin(op, a, b) => {
                let (x, y) = (self.expr(a), self.expr(b));
                match op {
                    BinOp::And => and(x, y),
                    BinOp::Or => or(x, y),
                    BinOp::Else => match x {
                        Design::Known(v) => Design::Known(v),
                        _ => Design::Either,
                    },
                    _ => match (&x, &y) {
                        (Design::Known(u), Design::Known(v)) => match op {
                            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => match (u, v) {
                                (Value::Range(r), Value::Range(s)) => arith(*op, r, s)
                                    .map_or(Design::Either, |r| Design::Known(Value::Range(r))),
                                _ => Design::Either,
                            },
                            _ => compare(*op, u, v),
                        },
                        _ => pending(&x, &y).unwrap_or(Design::Either),
                    },
                }
            }
            TExprKind::Range(a, b) => {
                let lo = a.as_ref().map(|a| self.expr(a));
                let hi = b.as_ref().map(|b| self.expr(b));
                let end = |d: &Option<Design>, f: fn(&ConstRange) -> Option<f64>| match d {
                    None => Some(None),
                    Some(d) => known_range(d).map(|r| f(&r)),
                };
                match (end(&lo, |r| r.lo), end(&hi, |r| r.hi)) {
                    (Some(l), Some(h)) => Design::Known(Value::Range(ConstRange::new(l, h))),
                    _ => Design::Either,
                }
            }
            TExprKind::Tolerance(x, t) => {
                let (dx, dt) = (self.expr(x), self.expr(t));
                match (known_range(&dx), known_range(&dt)) {
                    (Some(x), Some(t)) => {
                        let w = low(&t).abs().max(high(&t).abs());
                        let number =
                            matches!(&t_ty(&e.kind), Some(Ty::Quantity(q)) if *q == QTy::NUMBER);
                        let r = if number {
                            x.mul(&ConstRange::new(Some(1.0 - w), Some(1.0 + w)))
                        } else {
                            x.add(&ConstRange::new(Some(-w), Some(w)))
                        };
                        Design::Known(Value::Range(r))
                    }
                    _ => pending(&dx, &dt).unwrap_or(Design::Either),
                }
            }
            TExprKind::Math(f, args) => {
                let ds: Vec<Design> = args.iter().map(|a| self.expr(a)).collect();
                let rs: Option<Vec<ConstRange>> = ds.iter().map(known_range).collect();
                let Some(rs) = rs else {
                    return Design::Either;
                };
                let r = match (f, rs.as_slice()) {
                    (MathFn::Min, [r]) => r.lo.map(ConstRange::single),
                    (MathFn::Max, [r]) => r.hi.map(ConstRange::single),
                    (MathFn::Nominal, [r]) => match (r.lo, r.hi) {
                        (Some(l), Some(h)) => Some(ConstRange::single((l + h) / 2.0)),
                        _ => None,
                    },
                    (MathFn::Min, [_, ..]) => Some(rs[1..].iter().fold(rs[0], |a, b| {
                        finite(low(&a).min(low(b)), high(&a).min(high(b)))
                    })),
                    (MathFn::Max, [_, ..]) => Some(rs[1..].iter().fold(rs[0], |a, b| {
                        finite(low(&a).max(low(b)), high(&a).max(high(b)))
                    })),
                    _ => None,
                };
                r.map_or(Design::Either, |r| Design::Known(Value::Range(r)))
            }
            TExprKind::If(c, a, b) => {
                let c = self.expr(c);
                let (a, b) = (self.expr(a), self.expr(b));
                match as_bool(&c) {
                    Some(true) => a,
                    Some(false) => b,
                    None => match (&a, &b) {
                        _ if a == b => a,
                        (Design::Known(Value::Range(x)), Design::Known(Value::Range(y))) => {
                            Design::Known(Value::Range(x.hull(y)))
                        }
                        _ => Design::Either,
                    },
                }
            }
            TExprKind::Match(x, arms) => {
                let d = self.expr(x);
                let values: Vec<Design> = arms.iter().map(|(_, e)| self.expr(e)).collect();
                let list: Vec<&[VariantId]> = arms.iter().map(|(v, _)| v.as_slice()).collect();
                match match_state(d, &list) {
                    BranchState::Taken(k) => values[k as usize].clone(),
                    BranchState::Pending(k) => Design::Pending(k),
                    _ => Design::Either,
                }
            }
            _ => Design::Either,
        }
    }

    /// A field of an enum slot: the variant's value, or the range that covers the values of
    /// every variant it may be (03 rule 6).
    fn field(&self, s: SlotId, en: EnumId, f: usize) -> Design {
        let program = self.cx.program;
        let e = program.enum_(en);
        let set: BTreeSet<VariantId> = match self.flow.design(s) {
            Design::Known(v) => match variants(&v) {
                Some((_, set)) => set,
                None => return Design::Either,
            },
            Design::Pending(k) => return Design::Pending(k),
            Design::Either => (0..e.variants.len()).map(VariantId::new).collect(),
        };
        let mut out: Option<Value> = None;
        for v in set {
            let Some(Some(x)) = e.variants[v.index()].values.get(f) else {
                return Design::Either;
            };
            out = Some(match (out, x) {
                (None, x) => x.clone(),
                (Some(Value::Range(a)), Value::Range(b)) => Value::Range(a.hull(b)),
                (Some(a), b) if a == *b => a,
                _ => return Design::Either,
            });
        }
        out.map_or(Design::Either, Design::Known)
    }
}

/// The type of a tolerance's tolerance.
fn t_ty(kind: &TExprKind) -> Option<Ty> {
    match kind {
        TExprKind::Tolerance(_, t) => Some(t.ty.clone()),
        _ => None,
    }
}
