//! Typed expressions to [`IExpr`] (design 1.1 step 5): places resolved (`places::resolve`),
//! user functions inlined (11 4.5.2), aggregates expanded over the sets the tree resolves
//! (10 4.2), questions answered (`questions::answer`), and the guard of a statement in arms
//! the flow left to the solver (11 4.1.4).
//!
//! - **A place** is its slot. A read of an enum's field is a `Match` over the variants, each
//!   arm the variant's value (page 03). A member that is not given, or absent, is `Absent`;
//!   one inside an open generic, or declared in an arm that waits for a choice, is `Pending`
//!   with its key; one in an arm the solver decides is `Unknown` (never `Absent`: it may be
//!   there). What has nothing to say (a place
//!   that did not resolve, whose error is reported, or one through a group whose count
//!   waits) is `Unknown`, never an empty `Pending`.
//! - **`given(.x)`** is `true` for a pin or an instance that exists, `false` for one that is
//!   not given, `Pending` for an optional pin of an open generic (a provider may lack it),
//!   and `Given(slot)` for a value, which the flow and the solver read (gap 10).
//! - **A call** of a user function is its body, with each parameter the argument's
//!   expression (a function is pure, 11 4.5.2–3): there is no call left in an [`IExpr`].
//! - **An aggregate** is an `Agg`: its body per explicit element and once for a tail, with its
//!   count and `lo`, a `where` wrapping a term in `If(filter, term, Absent)`.
//! - **A place through a group whose count waits** (02 rule 7) makes the whole statement wait:
//!   [`Lowered::waits`] says why, and the statement goes on the not-evaluated list.
//!
//! [`expand`] binds the binder of a `for` over a question's answer to each instance the
//! answer gives (`tree::statements` lists the body once, bound to `Resolved::Each`).
//!
//! This file belongs to EP4.

use std::collections::BTreeMap;

use netsmith_semantics::ids::{BranchId, DefId, EnumId, VariantId};
use netsmith_semantics::ir::{
    AggKind, Arm, Base, BinOp, ConstRange, Place, QArg, Step, Stmt, TExpr, TExprKind, Template,
    TemplatePiece, Value,
};

use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::model::{Answer, IExpr, IPiece, InstId, Mult, Why};
use crate::places::{self, Env, Resolved};
use crate::questions;
use crate::tree::{self, ArmState};

/// How deep inlined functions may nest: a guard against a bug, since the checker refuses a
/// function that calls itself.
const MAX_INLINE: u32 = 64;

/// An expression lowered, and whether its statement must wait.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lowered {
    pub expr: IExpr,
    /// A place reached a group whose count, or an index, the flow does not give yet.
    pub waits: Option<Why>,
}

/// `e`, a typed expression of the definition `def` written at `env`, with every place
/// resolved.
pub(crate) fn expr(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    env: &Env,
    _def: DefId,
    e: &TExpr,
) -> IExpr {
    lower(cx, oracle, env, e).expr
}

/// `e` written at `env`, lowered, with whether it waits.
pub(crate) fn lower(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, e: &TExpr) -> Lowered {
    let mut l = Lower {
        cx,
        oracle,
        params: Vec::new(),
        waits: None,
        depth: 0,
    };
    let expr = l.expr(env, e);
    Lowered {
        expr,
        waits: l.waits,
    }
}

/// A message or a text's pieces, written at `env`, with `{self}` the instance `this`.
pub(crate) fn template(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    env: &Env,
    t: &Template,
    this: InstId,
) -> (Vec<IPiece>, Option<Why>) {
    let mut l = Lower {
        cx,
        oracle,
        params: Vec::new(),
        waits: None,
        depth: 0,
    };
    let pieces = l.pieces(env, t, this);
    (pieces, l.waits)
}

/// The guard of the statement `s` of `stmts` at `env` (`&s.env`, or one [`expand`] gives):
/// the conjunction of the conditions of the arms it is inside whose branch is not `Taken`,
/// each lowered where its `if` or `match` is written with its binders bound as `env` binds
/// them (so `if given(e.sink_current)` in a `for` reads each element), or `None` when every
/// one is taken.
pub(crate) fn guard(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    stmts: &Branches<'_, '_>,
    s: &Placed<'_>,
    env: &Env,
) -> Option<IExpr> {
    let mut out: Option<IExpr> = None;
    for &(inst, arm) in &s.arms {
        if tree::arm_state(cx.program, &cx.board, inst, s.def, arm) == ArmState::Taken {
            continue;
        }
        let Some(branch) = stmts.of(s, inst, arm) else {
            continue;
        };
        let at = Env {
            blocks: branch.env.blocks.clone(),
            binders: env
                .binders
                .iter()
                .take(branch.env.binders.len())
                .cloned()
                .collect(),
        };
        let cond = arm_condition(cx, oracle, branch, &at, arm);
        out = Some(match out {
            None => cond,
            Some(prev) => IExpr::Bin(BinOp::And, Box::new(prev), Box::new(cond)),
        });
    }
    out
}

/// A list of statements with its `if`s and `match`es indexed by `(definition, block's
/// instance, branch)`, built once per list: a search of the whole list per guard made
/// elaboration quadratic in the parts (finding 11 of the review).
pub(crate) struct Branches<'s, 'p> {
    stmts: &'s [Placed<'p>],
    of: BTreeMap<(DefId, InstId, BranchId), Vec<usize>>,
}

impl<'s, 'p> Branches<'s, 'p> {
    pub fn new(cx: &mut Cx<'_>, stmts: &'s [Placed<'p>]) -> Branches<'s, 'p> {
        let mut of: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (k, p) in stmts.iter().enumerate() {
            cx.work.steps += 1;
            if let Stmt::If { branch, .. } | Stmt::Match { branch, .. } = p.stmt {
                of.entry((p.def, p.env.scope(), *branch))
                    .or_default()
                    .push(k);
            }
        }
        Branches { stmts, of }
    }

    /// The listed statements of the branch `branch` of `def` at `inst`, in the list's order.
    pub fn at(
        &self,
        def: DefId,
        inst: InstId,
        branch: BranchId,
    ) -> impl Iterator<Item = &'s Placed<'p>> + '_ {
        self.of
            .get(&(def, inst, branch))
            .into_iter()
            .flatten()
            .map(|&k| &self.stmts[k])
    }

    /// The `if` or `match` of `arm` at `inst` that `s` is inside: the innermost listed
    /// statement of that branch whose env `s`'s env extends.
    fn of(&self, s: &Placed<'_>, inst: InstId, arm: Arm) -> Option<&'s Placed<'p>> {
        self.at(s.def, inst, arm.branch)
            .filter(|p| extends(&s.env, &p.env))
            .max_by_key(|p| (p.env.blocks.len(), p.env.binders.len()))
    }
}

/// Whether `inner` is `outer`, or `outer` inside more blocks or binders.
fn extends(inner: &Env, outer: &Env) -> bool {
    inner.blocks.starts_with(&outer.blocks) && inner.binders.starts_with(&outer.binders)
}

/// The condition under which `arm` of the branch statement `b` is taken.
fn arm_condition(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    b: &Placed<'_>,
    env: &Env,
    arm: Arm,
) -> IExpr {
    match b.stmt {
        Stmt::If { cond, .. } => {
            let c = lower(cx, oracle, env, cond).expr;
            if arm.arm == 0 {
                c
            } else {
                IExpr::Not(Box::new(c))
            }
        }
        Stmt::Match {
            scrutinee, arms, ..
        } => {
            let s = lower(cx, oracle, env, scrutinee).expr;
            let list = arms
                .iter()
                .enumerate()
                .map(|(k, (vs, _))| (vs.clone(), IExpr::Const(Value::Bool(k == arm.arm as usize))))
                .collect();
            IExpr::Match(Box::new(s), list)
        }
        _ => IExpr::Const(Value::Bool(true)),
    }
}

/// `env` once per instance a `for` over a question's answer runs over: every binder bound to
/// `Resolved::Each` is bound to each instance of the answer, with its multiplicity. A binder
/// whose answer waits stays as it is (its places lower to `Pending`).
pub(crate) fn expand(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env) -> Vec<Env> {
    let mut done = Vec::new();
    let mut todo = vec![env.clone()];
    while let Some(e) = todo.pop() {
        let each = e
            .binders
            .iter()
            .position(|(_, r)| matches!(r, Resolved::Each(_)));
        let Some(k) = each else {
            done.push(e);
            continue;
        };
        let Resolved::Each(set) = &e.binders[k].1 else {
            unreachable!()
        };
        let set = (**set).clone();
        match set_elements(cx, oracle, &e, &set) {
            Ok(items) => {
                // In reverse, so that the stack gives them back in order.
                for (item, _) in items.into_iter().rev() {
                    let mut next = e.clone();
                    next.binders[k].1 = item;
                    todo.push(next);
                }
            }
            Err(_) => done.push(e),
        }
    }
    done
}

/// The elements of a set: a group's, `{.a, .b}`'s, or a question's answer's instances, each
/// with how many it stands for in the set (`places::elements`). An answer that waits is
/// `Err` with its keys.
fn set_elements(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    env: &Env,
    set: &TExpr,
) -> Result<Vec<(Resolved, Mult)>, IExpr> {
    match &set.kind {
        TExprKind::Question(q, args) => match questions::answer(cx, oracle, env, *q, args) {
            Answer::Insts(list) => Ok(list
                .into_iter()
                .map(|(i, m)| (Resolved::Element(i, m.clone()), m))
                .collect()),
            Answer::Inst(i) => Ok(vec![(Resolved::Element(i, Mult::ONE), Mult::ONE)]),
            Answer::Absent => Ok(Vec::new()),
            Answer::Pending(keys) => Err(IExpr::Pending(keys)),
            Answer::Unknown => Err(IExpr::Unknown),
            Answer::Expr(e) => Err(e),
        },
        TExprKind::Set(items) => {
            let mut out = Vec::new();
            for item in items {
                out.extend(set_elements(cx, oracle, env, item)?);
            }
            Ok(out)
        }
        _ => {
            if let TExprKind::Place(p) = &set.kind {
                match places::resolve(cx, oracle, env, p) {
                    Resolved::Pending(keys) => return Err(IExpr::Pending(keys)),
                    Resolved::Each(inner) => return set_elements(cx, oracle, env, &inner),
                    _ => {}
                }
            }
            Ok(places::elements(cx.program, &cx.board, oracle, env, set).unwrap_or_default())
        }
    }
}

struct Lower<'a, 'c, 'p> {
    cx: &'a mut Cx<'p>,
    oracle: &'c dyn Oracle,
    /// The arguments of the functions being inlined, innermost last: a parameter is binder
    /// `i` of the function, and its argument's expression.
    params: Vec<Vec<IExpr>>,
    waits: Option<Why>,
    depth: u32,
}

impl Lower<'_, '_, '_> {
    fn expr(&mut self, env: &Env, e: &TExpr) -> IExpr {
        let b = |x: IExpr| Box::new(x);
        match &e.kind {
            TExprKind::Const(v) => IExpr::Const(v.clone()),
            TExprKind::Place(p) => self.place(env, p),
            TExprKind::Neg(a) => IExpr::Neg(b(self.expr(env, a))),
            TExprKind::Not(a) => IExpr::Not(b(self.expr(env, a))),
            TExprKind::Bin(op, x, y) => IExpr::Bin(*op, b(self.expr(env, x)), b(self.expr(env, y))),
            TExprKind::Range(x, y) => IExpr::Range(
                x.as_ref().map(|x| b(self.expr(env, x))),
                y.as_ref().map(|y| b(self.expr(env, y))),
            ),
            TExprKind::Tolerance(x, y) => {
                IExpr::Tolerance(b(self.expr(env, x)), b(self.expr(env, y)))
            }
            TExprKind::Else(x, y) => IExpr::Else(b(self.expr(env, x)), b(self.expr(env, y))),
            TExprKind::Given(p) => self.given(env, p),
            TExprKind::Math(f, args) => {
                IExpr::Math(*f, args.iter().map(|a| self.expr(env, a)).collect())
            }
            TExprKind::Question(q, args) => self.question(env, *q, args),
            TExprKind::Aggregate {
                kind,
                binder,
                set,
                filter,
                body,
            } => {
                // `count(.lanes)` of a group with no tail is its count.
                if *kind == AggKind::Count
                    && filter.is_none()
                    && let TExprKind::Place(p) = &set.kind
                    && let Resolved::Group(g) =
                        places::lookup(self.cx.program, &self.cx.board, self.oracle, env, p)
                    && g.tail.is_none()
                    && let Some(n) = groups::fixed_count(&g)
                {
                    return IExpr::Const(Value::Range(ConstRange::single(f64::from(n))));
                }
                // A group whose count waits makes the statement wait (02 rule 7).
                if let TExprKind::Place(p) = &set.kind
                    && let r @ (Resolved::Waiting { .. } | Resolved::WaitingIndex(_)) =
                        places::lookup(self.cx.program, &self.cx.board, self.oracle, env, p)
                {
                    return self.resolved(env, r);
                }
                let items = match set_elements(self.cx, self.oracle, env, set) {
                    Ok(items) => items,
                    Err(pending) => return pending,
                };
                let mut terms = Vec::new();
                let mut tail = None;
                for (item, mult) in items {
                    let inner = env.bind(*binder, item);
                    let mut term = self.expr(&inner, body);
                    if let Some(f) = filter {
                        let f = self.expr(&inner, f);
                        term = IExpr::If(b(f), b(term), b(IExpr::Absent));
                    }
                    if mult.is_one() {
                        terms.push(term);
                    } else if tail.is_none() {
                        tail = Some((mult, b(term)));
                    } else {
                        terms.push(IExpr::Agg {
                            kind: *kind,
                            terms: Vec::new(),
                            tail: Some((mult, b(term))),
                        });
                    }
                }
                IExpr::Agg {
                    kind: *kind,
                    terms,
                    tail,
                }
            }
            TExprKind::Curve(kind, points) => IExpr::Curve(
                *kind,
                points
                    .iter()
                    .map(|(x, y)| (self.expr(env, x), self.expr(env, y)))
                    .collect(),
            ),
            TExprKind::CurveRead(c, x) => {
                IExpr::CurveRead(b(self.expr(env, c)), b(self.expr(env, x)))
            }
            TExprKind::If(c, x, y) => IExpr::If(
                b(self.expr(env, c)),
                b(self.expr(env, x)),
                b(self.expr(env, y)),
            ),
            TExprKind::Match(s, arms) => IExpr::Match(
                b(self.expr(env, s)),
                arms.iter()
                    .map(|(vs, x)| (vs.clone(), self.expr(env, x)))
                    .collect(),
            ),
            TExprKind::Call(f, args) => self.call(env, *f, args),
            TExprKind::Template(t) => {
                let this = env.scope();
                IExpr::Template(self.pieces(env, t, this))
            }
            // A set outside an aggregate or a question, and what did not type (its error is
            // reported): nothing to say.
            TExprKind::Set(_) | TExprKind::Error => IExpr::Unknown,
        }
    }

    fn pieces(&mut self, env: &Env, t: &Template, this: InstId) -> Vec<IPiece> {
        t.pieces
            .iter()
            .map(|p| match p {
                TemplatePiece::Text(s) => IPiece::Text(s.clone()),
                // An instance in a message (`{e}` of a `for` over `ends`) is named as
                // `{self}` is.
                TemplatePiece::Expr(e) => match self.instance(env, e) {
                    Some(i) => IPiece::SelfPath(self.cx.board.inst(i).path.clone()),
                    None => IPiece::Expr(self.expr(env, e)),
                },
                TemplatePiece::SelfRef => IPiece::SelfPath(self.cx.board.inst(this).path.clone()),
            })
            .collect()
    }

    /// The instance `e` names, when it is a place that names one.
    fn instance(&mut self, env: &Env, e: &TExpr) -> Option<InstId> {
        let TExprKind::Place(p) = &e.kind else {
            return None;
        };
        if self.param(env, p).is_some() {
            return None;
        }
        match places::resolve(self.cx, self.oracle, env, p) {
            Resolved::Inst(i) | Resolved::Element(i, _) => Some(i),
            _ => None,
        }
    }

    fn place(&mut self, env: &Env, p: &Place) -> IExpr {
        if let Some(arg) = self.param(env, p) {
            return arg;
        }
        let r = places::resolve(self.cx, self.oracle, env, p);
        self.resolved(env, r)
    }

    /// A function's parameter, when `p` is one: binder `i` of the innermost function being
    /// inlined that no aggregate of its body binds.
    fn param(&self, env: &Env, p: &Place) -> Option<IExpr> {
        let Base::Binder(b) = p.base else {
            return None;
        };
        if env.binders.iter().any(|(x, _)| *x == b) {
            return None;
        }
        let args = self.params.last()?;
        let arg = args.get(b.index())?;
        Some(match (p.steps.as_slice(), arg) {
            ([], _) => arg.clone(),
            // `d.temp_min` of an enum parameter: the argument's field (page 03).
            ([Step::Field(e, f)], IExpr::Slot(s)) => self.field(*s, *e, *f),
            ([Step::Field(_, f)], IExpr::Const(Value::Variant(e, v))) => self
                .cx
                .program
                .enum_(*e)
                .variants
                .get(v.index())
                .and_then(|x| x.values.get(*f).cloned().flatten())
                .map_or(IExpr::Absent, IExpr::Const),
            // A field of an argument that is no member and no variant (an `else` or an `if`
            // of variants): the checker types it, and elaboration has nothing to say of it.
            _ => IExpr::Unknown,
        })
    }

    fn resolved(&mut self, env: &Env, r: Resolved) -> IExpr {
        match r {
            Resolved::Slot(s) => IExpr::Slot(s),
            Resolved::Pin(p) => IExpr::Pin(p),
            Resolved::Field(s, e, f) => self.field(s, e, f),
            Resolved::Absent { .. } | Resolved::NotGiven => IExpr::Absent,
            // Not decided, which is not absent: an arm that waits for a choice is `Pending`;
            // one the solver's at the end of the loop is 11 4.3.6's error for a declaration
            // (`branches.rs`), and has nothing to say.
            Resolved::Undecided { inst, arm, .. } => {
                match places::undecided_keys(self.cx.program, &self.cx.board, inst, arm) {
                    Some(keys) => IExpr::Pending(keys),
                    None => IExpr::Unknown,
                }
            }
            Resolved::Pending(keys) => IExpr::Pending(keys),
            Resolved::Waiting { at, count } => {
                let (program, board) = (self.cx.program, &self.cx.board);
                let why = match places::lookup(program, board, self.oracle, &Env::at(at), &count) {
                    Resolved::Slot(s) => Why::Count(s),
                    Resolved::Pending(keys) => Why::Pending(keys),
                    _ => Why::Pending(Vec::new()),
                };
                self.waits.get_or_insert(why);
                IExpr::Unknown
            }
            Resolved::WaitingIndex(place) => {
                let (program, board) = (self.cx.program, &self.cx.board);
                let why = match places::lookup(program, board, self.oracle, env, &place) {
                    Resolved::Slot(s) => Why::Index(s),
                    Resolved::Pending(keys) => Why::Pending(keys),
                    _ => Why::Pending(Vec::new()),
                };
                self.waits.get_or_insert(why);
                IExpr::Unknown
            }
            Resolved::Each(set) => match set_elements(self.cx, self.oracle, env, &set) {
                Err(pending) => pending,
                Ok(_) => IExpr::Unknown,
            },
            // An instance or a group as a value is a question's argument or a set, which their
            // own lowering reads; what does not resolve is reported.
            Resolved::Inst(_)
            | Resolved::Element(..)
            | Resolved::Group(_)
            | Resolved::Unresolved => IExpr::Unknown,
        }
    }

    /// `.dielectric.temp_min`: per variant, its value of the field.
    fn field(&self, slot: crate::model::SlotId, e: EnumId, f: usize) -> IExpr {
        let en = self.cx.program.enum_(e);
        let arms = en
            .variants
            .iter()
            .enumerate()
            .map(|(k, v)| {
                let value = v.values.get(f).cloned().flatten();
                (
                    vec![VariantId::new(k)],
                    value.map_or(IExpr::Absent, IExpr::Const),
                )
            })
            .collect();
        IExpr::Match(Box::new(IExpr::Slot(slot)), arms)
    }

    fn given(&mut self, env: &Env, p: &Place) -> IExpr {
        if let Some(arg) = self.param(env, p) {
            return IExpr::Given(Box::new(arg));
        }
        match places::resolve(self.cx, self.oracle, env, p) {
            Resolved::Pin(pin)
                if let Some(key) = places::open_optional(self.cx.program, &self.cx.board, pin) =>
            {
                IExpr::Pending(vec![key])
            }
            Resolved::Slot(s) => IExpr::Given(Box::new(IExpr::Slot(s))),
            Resolved::Field(s, e, f) => IExpr::Given(Box::new(self.field(s, e, f))),
            Resolved::Pin(_) | Resolved::Inst(_) | Resolved::Element(..) | Resolved::Group(_) => {
                IExpr::Const(Value::Bool(true))
            }
            Resolved::Absent { .. } | Resolved::NotGiven => IExpr::Const(Value::Bool(false)),
            r @ Resolved::Undecided { .. } => match self.resolved(env, r) {
                pending @ IExpr::Pending(_) => pending,
                x => IExpr::Given(Box::new(x)),
            },
            r => {
                let x = self.resolved(env, r);
                IExpr::Given(Box::new(x))
            }
        }
    }

    fn question(&mut self, env: &Env, q: netsmith_semantics::ir::Question, args: &[QArg]) -> IExpr {
        match questions::answer(self.cx, self.oracle, env, q, args) {
            Answer::Expr(e) => e,
            Answer::Absent => IExpr::Absent,
            Answer::Pending(keys) => IExpr::Pending(keys),
            Answer::Unknown => IExpr::Unknown,
            // A set or an instance is an aggregate's or a place's (`board(T).x`), which read
            // it there.
            Answer::Insts(_) | Answer::Inst(_) => IExpr::Unknown,
        }
    }

    /// A user function's body, with its parameters the arguments (11 4.5.2).
    fn call(&mut self, env: &Env, f: netsmith_semantics::ids::FnId, args: &[TExpr]) -> IExpr {
        let args: Vec<IExpr> = args.iter().map(|a| self.expr(env, a)).collect();
        let program = self.cx.program;
        // A function with no body did not lower: the checker reported it.
        let Some(body) = program.function(f).body.as_ref() else {
            return IExpr::Unknown;
        };
        assert!(
            self.depth < MAX_INLINE,
            "elaboration's inlining of functions hung"
        );
        // The body reads its parameters and its own aggregates' binders only: its env holds
        // no binder of the caller's.
        let inner = Env {
            blocks: env.blocks.clone(),
            binders: Vec::new(),
        };
        self.params.push(args);
        self.depth += 1;
        let out = self.expr(&inner, body);
        self.depth -= 1;
        self.params.pop();
        out
    }
}
