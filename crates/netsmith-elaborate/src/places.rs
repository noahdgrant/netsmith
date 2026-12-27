//! Resolving a place of a statement to what it names on this board: a slot, a pin, an
//! instance, a group (design 3.1). It starts at the statement's block, an enclosing block, a
//! binder or a question's answer, maps each step through `Def::inherited` when the step's
//! definition is a generic the instance provides, evaluates an index from the flow, and
//! reads variant data.
//!
//! - [`resolve`] is what the areas call: it reports an index past the end of a group whose
//!   count is a member (02 rule 6), once however often it is resolved.
//! - [`lookup`] is the same over a `&Board`, reporting nothing and answering no question: for
//!   the tree while it grows, and for `tree::statements`.
//! - [`elements`] expands a set (a group, `{.a, .b}`, a question's answer) to its elements,
//!   for a `for` and an aggregate.
//! - [`map_member`] maps a generic's (or a bound's) member to an instance's own.
//!
//! This file belongs to EP1.

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ids::{BinderId, DefId, EnumId, MemberId};
use netsmith_semantics::ir::{
    Arm, Base, Link, Place, Program, Step, Stmt, TExpr, TExprKind, TemplatePiece, Ty, Value,
};

use crate::choices::ChoiceKey;
use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::model::{Answer, Board, Design, Group, InstId, InstKind, Mult, PinId, SlotId, Slotted};
use crate::questions;

/// An index past the end of a group (02 rule 6): the checker's rule, for a group whose count
/// is a member, which only elaboration knows.
pub const INDEX_PAST_END: &str = "02-index-past-end";

/// Where a statement's places start.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Env {
    /// The instances of the blocks it is written in, the innermost last: `Base::Block` is the
    /// last, `Base::Outer(k)` the one `k` before it. The first is the instance whose
    /// definition's statement it is ([`Env::owner`]).
    pub blocks: Vec<InstId>,
    /// What each binder of a `for` or an aggregate it is inside is bound to.
    pub binders: Vec<(BinderId, Resolved)>,
}

impl Env {
    /// The body of the instance `inst`.
    pub fn at(inst: InstId) -> Env {
        Env {
            blocks: vec![inst],
            binders: Vec::new(),
        }
    }

    /// The instance whose block it is.
    pub fn scope(&self) -> InstId {
        *self.blocks.last().unwrap_or(&InstId::BOARD)
    }

    /// The instance whose definition's statement it is: the outermost block.
    pub fn owner(&self) -> InstId {
        *self.blocks.first().unwrap_or(&InstId::BOARD)
    }

    /// This env inside a declaration's block whose member is the instance `inst`.
    pub fn enter(&self, inst: InstId) -> Env {
        let mut e = self.clone();
        e.blocks.push(inst);
        e
    }

    /// This env with `binder` bound to `to`.
    pub fn bind(&self, binder: BinderId, to: Resolved) -> Env {
        let mut e = self.clone();
        e.binders.push((binder, to));
        e
    }
}

/// What a place names.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Resolved {
    Slot(SlotId),
    Pin(PinId),
    Inst(InstId),
    /// An instance with its multiplicity: an element of a set a binder runs over.
    Element(InstId, Mult),
    Group(Group),
    /// A field of a slot of enum type (page 03): `.dielectric.temp_min`.
    Field(SlotId, EnumId, usize),
    /// A member declared only in an arm decided not taken (row 8 of design 1.2).
    Absent {
        inst: InstId,
        member: MemberId,
        arm: Arm,
    },
    /// A member in an arm that is not decided yet.
    Undecided {
        inst: InstId,
        member: MemberId,
        arm: Arm,
    },
    /// Through a group whose count is a member with no value yet (02 rule 7): the count's
    /// place, written at the instance `at` the group is a member of.
    Waiting {
        at: InstId,
        count: Place,
    },
    /// Through an index whose value the flow does not give yet: the index's place, written
    /// where the place that holds it is.
    WaitingIndex(Place),
    /// Inside an open generic (the contract view).
    Pending(Vec<ChoiceKey>),
    /// An optional member that is not given: a part's optional pin its tables leave out
    /// (`Slotted::NotGiven`), or `board(T)` with no `T` (10 4.3.6).
    NotGiven,
    /// The binder of a `for` over a question's answer, which `tree::statements` cannot
    /// answer (the nets are not built yet): the set. A place that starts at it resolves to it
    /// whole; EP5 expands it once the nets are built.
    Each(Box<TExpr>),
    /// What does not resolve on this board: an error already reported.
    Unresolved,
}

impl Resolved {
    /// What a member's [`Slotted`] names, for the member `member` of `inst`.
    pub fn of(inst: InstId, member: MemberId, s: &Slotted) -> Resolved {
        match s {
            Slotted::Inst(i) => Resolved::Inst(*i),
            Slotted::Pin(p) => Resolved::Pin(*p),
            Slotted::Value(v) => Resolved::Slot(*v),
            Slotted::Group(g) => Resolved::Group(g.clone()),
            Slotted::Absent(arm) => Resolved::Absent {
                inst,
                member,
                arm: *arm,
            },
            Slotted::Undecided(arm) => Resolved::Undecided {
                inst,
                member,
                arm: *arm,
            },
            Slotted::Waiting(p) => Resolved::Waiting {
                at: inst,
                count: p.clone(),
            },
            Slotted::NotGiven => Resolved::NotGiven,
        }
    }

    /// An element of a set, as a binder is bound to it.
    pub fn element(s: &Slotted, mult: Mult) -> Option<Resolved> {
        match s {
            Slotted::Inst(i) => Some(Resolved::Element(*i, mult)),
            Slotted::Pin(p) => Some(Resolved::Pin(*p)),
            Slotted::Value(v) => Some(Resolved::Slot(*v)),
            _ => None,
        }
    }
}

/// The member of `def` that the member `m` of `from` is: `m` itself when `from` is `def`,
/// else through `Def::inherited`, directly or through the generics `def` provides (a
/// generic's member in a provider, a bound's member through a parameter, `Part`'s member in
/// a part).
pub(crate) fn map_member(
    program: &Program,
    def: DefId,
    from: DefId,
    m: MemberId,
) -> Option<MemberId> {
    fn go(program: &Program, def: DefId, from: DefId, m: MemberId, depth: u32) -> Option<MemberId> {
        let d = program.def(def);
        if def == from {
            return (m.index() < d.members.len()).then_some(m);
        }
        if let Some(&x) = d.inherited.get(&(from, m)) {
            return Some(x);
        }
        if depth > 32 {
            return None;
        }
        d.provides.iter().find_map(|&g| {
            let gm = go(program, g, from, m, depth + 1)?;
            d.inherited.get(&(g, gm)).copied()
        })
    }
    go(program, def, from, m, 0)
}

/// The choice an open instance waits for: for a contract, its member's provider, or the type
/// argument its member's type names, keyed with no element's index (`InstPath::key`).
pub(crate) fn contract_key(program: &Program, board: &Board, inst: InstId) -> Option<ChoiceKey> {
    let i = board.inst(inst);
    if i.kind != InstKind::Contract {
        return None;
    }
    let (parent, member) = i.parent?;
    let p = board.inst(parent);
    let decl = program.member(p.def, member);
    let mut ty = &decl.ty;
    while let Ty::Group { elem, .. } | Ty::Optional(elem) = ty {
        ty = elem;
    }
    Some(match ty {
        Ty::Param(param) => ChoiceKey::arg(&p.path.key().0, *param),
        _ => ChoiceKey::provider(&p.path.member(&decl.name).key().0),
    })
}

/// The choice that decides whether the pin `pin` is there: an optional pin of an open generic
/// (the contract view), which a provider may lack (`Zbuck2` has no `.en`; gap 10), waits for
/// the provider. `None` for a pin that is there.
pub(crate) fn open_optional(program: &Program, board: &Board, pin: PinId) -> Option<ChoiceKey> {
    let node = board.pin(pin);
    if node.source != crate::model::PinSource::Contract {
        return None;
    }
    let owner = board.inst(node.owner);
    if !program.member(owner.def, node.member).optional {
        return None;
    }
    let mut cur = node.owner;
    loop {
        let i = board.inst(cur);
        if i.kind == InstKind::Contract {
            return contract_key(program, board, cur);
        }
        cur = i.parent?.0;
    }
}

/// The choices a member declared only in arms waits for, when an arm around it (its own, or
/// one its arm is inside) waits for a choice (the contract view): `None` when none does, and
/// the member is not decided for another reason (the flow left its branch to the solver).
pub(crate) fn undecided_keys(
    program: &Program,
    board: &Board,
    inst: InstId,
    arm: Arm,
) -> Option<Vec<ChoiceKey>> {
    let def = board.inst(inst).def;
    let mut cur = Some(arm);
    while let Some(a) = cur {
        if let Some(b) = board.branch(inst, def, a.branch)
            && let crate::model::BranchState::Pending(keys) = &b.state
        {
            return Some(keys.clone());
        }
        cur = program
            .def(def)
            .branches
            .get(a.branch.index())
            .and_then(|b| b.parent);
    }
    None
}

/// What `place`, written in a statement at `env`, names on `cx.board`. An index past a
/// group's end is reported with 02's message, and the place is `Unresolved`.
pub(crate) fn resolve(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, place: &Place) -> Resolved {
    let start = match &place.base {
        Base::Value(e) => match &e.kind {
            TExprKind::Question(q, args) => match questions::answer(cx, oracle, env, *q, args) {
                Answer::Inst(i) => Resolved::Inst(i),
                Answer::Absent => Resolved::NotGiven,
                Answer::Pending(keys) => Resolved::Pending(keys),
                Answer::Expr(_) | Answer::Insts(_) | Answer::Unknown => Resolved::Unresolved,
            },
            _ => Resolved::Unresolved,
        },
        _ => start(env, &place.base),
    };
    let walk = Walk {
        program: cx.program,
        board: &cx.board,
        oracle,
        env,
    };
    match walk.steps(start, &place.steps) {
        Ok(r) => r,
        Err(d) => {
            if !cx.diagnostics.contains(&d) {
                cx.diagnostics.push(d);
            }
            Resolved::Unresolved
        }
    }
}

/// [`resolve`] over a `&Board`: it reports nothing (a fault is `Unresolved`), and a place that
/// starts at a question's answer is `Unresolved`.
pub(crate) fn lookup(
    program: &Program,
    board: &Board,
    oracle: &dyn Oracle,
    env: &Env,
    place: &Place,
) -> Resolved {
    let walk = Walk {
        program,
        board,
        oracle,
        env,
    };
    walk.steps(start(env, &place.base), &place.steps)
        .unwrap_or(Resolved::Unresolved)
}

/// The elements of the set `set`, written at `env`: a group's explicit members and its tail,
/// each place of `{.a, .b}`, one instance alone. Each comes with how many members it stands
/// for in the set: `Mult::ONE`, or for a group's tail the group's own factor (whatever tails
/// the group is inside, which every element shares). `None` for a question's answer, which
/// [`lookup`] cannot give; an empty list for a set that waits, is absent or does not resolve.
pub(crate) fn elements(
    program: &Program,
    board: &Board,
    oracle: &dyn Oracle,
    env: &Env,
    set: &TExpr,
) -> Option<Vec<(Resolved, Mult)>> {
    match &set.kind {
        TExprKind::Place(p) => Some(match lookup(program, board, oracle, env, p) {
            Resolved::Group(g) => groups::elements(&g)
                .into_iter()
                .filter_map(|(s, m)| Some((Resolved::element(&s, m.clone())?, m)))
                .collect(),
            Resolved::Inst(i) => vec![(Resolved::Element(i, Mult::ONE), Mult::ONE)],
            Resolved::Element(i, m) => vec![(Resolved::Element(i, m.clone()), m)],
            r @ (Resolved::Pin(_) | Resolved::Slot(_)) => vec![(r, Mult::ONE)],
            _ => Vec::new(),
        }),
        TExprKind::Set(items) => {
            let mut out = Vec::new();
            for item in items {
                out.extend(elements(program, board, oracle, env, item)?);
            }
            Some(out)
        }
        TExprKind::Question(..) => None,
        _ => Some(Vec::new()),
    }
}

/// Resolves every place of `stmts`, so that what does not resolve is reported: what the tree
/// alone can find (`Elaborator::tree_with`), with no statement built.
pub(crate) fn resolve_all(cx: &mut Cx<'_>, oracle: &dyn Oracle, stmts: &[Placed<'_>]) {
    for s in stmts {
        let mut places = Vec::new();
        stmt_places(cx.program, s.def, s.stmt, &mut places);
        for p in places {
            resolve(cx, oracle, &s.env, p);
        }
    }
}

/// The places a statement of `def` holds itself, not those of the statements inside it: a
/// check's are its condition's and its message's. A place that starts at a binder is listed
/// too; it resolves where its binder is bound (a `for`'s, in the env of its body).
pub(crate) fn stmt_places<'a>(
    program: &'a Program,
    def: DefId,
    s: &'a Stmt,
    out: &mut Vec<&'a Place>,
) {
    match s {
        Stmt::Relation(r) => {
            expr_places(&r.left, out);
            expr_places(&r.right, out);
        }
        Stmt::Join(j) => {
            out.push(&j.left);
            out.push(&j.right);
            for (l, r) in &j.pairs {
                out.push(l);
                out.push(r);
            }
        }
        Stmt::Chain(c) => {
            for l in &c.links {
                match l {
                    Link::Pin(p) | Link::Part(p) | Link::Group(p) => out.push(p),
                    Link::Inline(_) => {}
                }
            }
        }
        Stmt::If { cond, .. } => expr_places(cond, out),
        Stmt::Match { scrutinee, .. } => expr_places(scrutinee, out),
        Stmt::For { set, .. } => expr_places(set, out),
        Stmt::Unused(list) => out.extend(list),
        Stmt::Accept(a) => out.push(&a.target),
        Stmt::Check(i) => {
            if let Some(c) = program.def(def).checks.get(*i) {
                expr_places(&c.cond, out);
                template_places(&c.message, out);
            }
        }
        Stmt::Decl { .. } => {}
    }
}

fn template_places<'a>(t: &'a netsmith_semantics::ir::Template, out: &mut Vec<&'a Place>) {
    for piece in &t.pieces {
        if let TemplatePiece::Expr(x) = piece {
            expr_places(x, out);
        }
    }
}

fn expr_places<'a>(e: &'a TExpr, out: &mut Vec<&'a Place>) {
    let mut each = |e: &'a TExpr| expr_places(e, out);
    match &e.kind {
        TExprKind::Place(p) | TExprKind::Given(p) => {
            out.push(p);
            for s in &p.steps {
                if let Step::Index(i) = s {
                    expr_places(i, out);
                }
            }
        }
        TExprKind::Neg(a) | TExprKind::Not(a) => each(a),
        TExprKind::Bin(_, a, b)
        | TExprKind::Tolerance(a, b)
        | TExprKind::Else(a, b)
        | TExprKind::CurveRead(a, b) => {
            each(a);
            each(b);
        }
        TExprKind::Range(a, b) => {
            for x in [a, b].into_iter().flatten() {
                each(x);
            }
        }
        TExprKind::Math(_, list) | TExprKind::Set(list) | TExprKind::Call(_, list) => {
            list.iter().for_each(each)
        }
        TExprKind::Aggregate { set, .. } => each(set),
        TExprKind::Curve(_, points) => {
            for (x, y) in points {
                each(x);
                each(y);
            }
        }
        TExprKind::If(a, b, c) => {
            each(a);
            each(b);
            each(c);
        }
        TExprKind::Match(a, arms) => {
            each(a);
            for (_, x) in arms {
                each(x);
            }
        }
        TExprKind::Template(t) => template_places(t, out),
        TExprKind::Question(..) | TExprKind::Const(_) | TExprKind::Error => {}
    }
}

fn start(env: &Env, base: &Base) -> Resolved {
    match base {
        Base::Block => Resolved::Inst(env.scope()),
        Base::Outer(k) => {
            let k = usize::from(*k);
            match env.blocks.len().checked_sub(k + 1) {
                Some(i) => Resolved::Inst(env.blocks[i]),
                None => Resolved::Unresolved,
            }
        }
        Base::Binder(b) => env
            .binders
            .iter()
            .rev()
            .find(|(x, _)| x == b)
            .map_or(Resolved::Unresolved, |(_, r)| r.clone()),
        Base::Value(_) => Resolved::Unresolved,
    }
}

struct Walk<'a> {
    program: &'a Program,
    board: &'a Board,
    oracle: &'a dyn Oracle,
    env: &'a Env,
}

impl Walk<'_> {
    fn steps(&self, mut cur: Resolved, steps: &[Step]) -> Result<Resolved, Diagnostic> {
        // The group the last step reached, for an index's message: its instance and member.
        let mut group_of: Option<(InstId, MemberId)> = None;
        for step in steps {
            if matches!(
                cur,
                Resolved::Absent { .. }
                    | Resolved::Undecided { .. }
                    | Resolved::Waiting { .. }
                    | Resolved::WaitingIndex(_)
                    | Resolved::Pending(_)
                    | Resolved::NotGiven
                    | Resolved::Each(_)
                    | Resolved::Unresolved
            ) {
                return Ok(cur);
            }
            let next = match step {
                Step::Member(d, m) => {
                    let r = self.member(&cur, *d, *m);
                    group_of = match (&r, &cur) {
                        (Resolved::Group(_), Resolved::Inst(i) | Resolved::Element(i, _)) => {
                            let inst = self.board.inst(*i);
                            map_member(self.program, inst.def, *d, *m).map(|mm| (*i, mm))
                        }
                        _ => None,
                    };
                    r
                }
                Step::Field(e, f) => match cur {
                    Resolved::Slot(s) => Resolved::Field(s, *e, *f),
                    _ => Resolved::Unresolved,
                },
                Step::Index(e) => {
                    let Resolved::Group(g) = &cur else {
                        return Ok(Resolved::Unresolved);
                    };
                    let r = self.index(g, e, group_of)?;
                    group_of = None;
                    r
                }
            };
            cur = next;
        }
        Ok(cur)
    }

    fn member(&self, cur: &Resolved, d: DefId, m: MemberId) -> Resolved {
        match cur {
            Resolved::Inst(i) | Resolved::Element(i, _) => {
                let inst = self.board.inst(*i);
                match map_member(self.program, inst.def, d, m) {
                    // An open generic's optional part member: whether it is given waits for
                    // the provider (06 4.3.1).
                    Some(mm)
                        if inst.kind == InstKind::Contract
                            && matches!(inst.member(mm), Slotted::NotGiven)
                            && crate::tree::unfilled_part_member(self.program, inst.def, mm) =>
                    {
                        match contract_key(self.program, self.board, *i) {
                            Some(key) => Resolved::Pending(vec![key]),
                            None => Resolved::NotGiven,
                        }
                    }
                    Some(mm) => Resolved::of(*i, mm, inst.member(mm)),
                    None => match contract_key(self.program, self.board, *i) {
                        Some(key) => Resolved::Pending(vec![key]),
                        None => Resolved::Unresolved,
                    },
                }
            }
            Resolved::Pin(p) if Some(d) == self.program.builtins.pin => {
                let pin = self.board.pin(*p);
                match self.program.member(d, m).name.as_str() {
                    "net" => Resolved::Slot(pin.net_name),
                    "current" => Resolved::Slot(pin.current),
                    "pin" => Resolved::Slot(pin.part_pin),
                    "kind" => Resolved::Slot(pin.kind),
                    _ => Resolved::Unresolved,
                }
            }
            _ => Resolved::Unresolved,
        }
    }

    fn index(
        &self,
        g: &Group,
        e: &TExpr,
        group_of: Option<(InstId, MemberId)>,
    ) -> Result<Resolved, Diagnostic> {
        let value = match &e.kind {
            TExprKind::Const(Value::Range(r)) => r.lo.filter(|_| r.lo == r.hi),
            TExprKind::Place(p) => match lookup(self.program, self.board, self.oracle, self.env, p)
            {
                Resolved::Slot(s) => match self.oracle.value(self.board, s) {
                    Design::Known(Value::Range(r)) => r.lo.filter(|_| r.lo == r.hi),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let Some(n) = value.filter(|n| *n >= 0.0 && n.fract() == 0.0) else {
            return Ok(match &e.kind {
                TExprKind::Place(p) => Resolved::WaitingIndex(p.clone()),
                _ => Resolved::Unresolved,
            });
        };
        let n = n as usize;
        if let Some(s) = g.explicit.get(n) {
            let (inst, member) = group_of.unwrap_or((InstId::BOARD, MemberId::new(0)));
            return Ok(Resolved::of(inst, member, s));
        }
        // Past the explicit members: the checker has refused a constant index of a fixed
        // count or a range; one of a member count is refused here.
        if g.tail.is_some() || g.explicit.is_empty() {
            return Ok(Resolved::Unresolved);
        }
        let path = match group_of {
            Some((i, m)) => crate::messages::member_path(self.program, self.board, i, m),
            None => "the group".to_string(),
        };
        let c = g.explicit.len();
        Err(Diagnostic::error(
            INDEX_PAST_END,
            e.at,
            format!("`{path}` is a group of {c}, `[0]` to `[{}]`", c - 1),
        ))
    }
}
