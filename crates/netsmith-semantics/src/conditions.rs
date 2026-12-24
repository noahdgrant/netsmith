//! Statement conditionals (page 11, 4.3): lowering a statement `if` and `match`; then, over
//! the program, that a join's or a declaration's condition is known before the solve.
//!
//! - A statement `if`'s condition is a `Bool`; `else if` is an `if` alone in the `else` arm.
//!   The bodies keep the definition as their scope (section 1 of the design).
//! - A statement `match` covers every variant once (11 4.3.4); the arms are typed as the
//!   expression `match`'s are (`expr::pattern_variants`). Its coverage is checked as it is
//!   lowered, where the patterns are.
//! - A condition on a join or a declaration (11 4.3.6), checked statically by open question
//!   18's recommendation, may not read: a DC operand, an order column, a pin's `.current`, the
//!   left side of an `==`; a member through a generic-typed member; or `voltage`, `up_at`,
//!   `time_at` or `connected`. A member whose type is a type parameter is not generic-typed:
//!   it is one known part in each instance (`.ic` of `Buck<Ic: BuckIc>`), so a condition may
//!   read through it (`if given(.ic.en) { ... }`). A pin that is a DC operand is no value the
//!   solver gives, so `given` of it is the design's. Conditions nest and join with `and` (11
//!   4.3.5), so every `if` or `match` around a join or a declaration is checked. Elaboration
//!   checks the rest.
//! - An `if` or a `match` inside a `for` is lowered as anywhere else (open question 8).

use std::collections::BTreeSet;

use netsmith_syntax::ast::{self, ElseBranch};

use crate::body::{self, Lower};
use crate::check::Cx;
use crate::diag::Diagnostic;
use crate::expr::{self, words};
use crate::ids::{BranchId, DefId, MemberId, VariantId};
use crate::ir::walk::{self, Visitor};
use crate::ir::{
    Base, Branch, Count, Def, DefKind, Program, QArg, Question, RelOp, Step, Stmt, TExpr,
    TExprKind, TemplatePiece, Ty,
};
use crate::source::At;

/// `match .enable { Enable::Tied => { ... } }` that misses a variant.
pub const STATEMENT_MATCH_COVER: &str = "11-statement-match-cover";
/// `if .led.current > 1mA { .r ~ .gnd }`: a condition the solver decides.
pub const SOLVER_CONDITION: &str = "11-solver-condition";

/// `if c { } else { }`: a `Stmt::If`, with its branch in `Def::branches`.
pub(crate) fn lower_if(lw: &mut Lower<'_>, stmt: &ast::IfStmt, out: &mut Vec<Stmt>) {
    let at = lw.at(stmt.span);
    let cond = expr::lower_expr_for(lw, &stmt.cond, Some(&Ty::Bool));
    if !matches!(cond.ty, Ty::Bool | Ty::Error) {
        let w = words(lw, &cond.ty);
        lw.cx.report(Diagnostic::error(
            expr::IF_CONDITION,
            cond.at,
            format!("the condition of an if is a Bool, and this is {w}"),
        ));
    }
    let branch = branch(lw, at);
    let mut then = Vec::new();
    body::lower_block(lw, &stmt.then_block, &mut then);
    let mut otherwise = Vec::new();
    match &stmt.else_branch {
        Some(ElseBranch::Block(b)) => body::lower_block(lw, b, &mut otherwise),
        Some(ElseBranch::If(next)) => lower_if(lw, next, &mut otherwise),
        None => {}
    }
    out.push(Stmt::If {
        cond,
        then,
        otherwise,
        branch,
    });
}

/// `match x { V => { } }`: a `Stmt::Match`, with its branch in `Def::branches`.
pub(crate) fn lower_match(lw: &mut Lower<'_>, stmt: &ast::MatchStmt, out: &mut Vec<Stmt>) {
    let at = lw.at(stmt.span);
    let scrutinee = expr::lower_expr(lw, &stmt.scrutinee);
    let en = match &scrutinee.ty {
        Ty::Enum(e) => Some(*e),
        Ty::Error => None,
        t => {
            let w = words(lw, t);
            lw.cx.report(Diagnostic::error(
                expr::MATCH_SCRUTINEE,
                scrutinee.at,
                format!("a match chooses by a variant, and this is {w}"),
            ));
            None
        }
    };
    let branch = branch(lw, at);
    let mut arms: Vec<(Vec<VariantId>, Vec<Stmt>)> = Vec::new();
    let mut patterns_ok = en.is_some();
    for arm in &stmt.arms {
        let vars = en.and_then(|e| expr::pattern_variants(lw, e, &arm.pattern));
        if vars.is_none() {
            patterns_ok = false;
        }
        let mut block = Vec::new();
        body::lower_block(lw, &arm.block, &mut block);
        arms.push((vars.unwrap_or_default(), block));
    }
    if let (Some(e), true) = (en, patterns_ok) {
        let covered: Vec<Vec<VariantId>> = arms.iter().map(|(v, _)| v.clone()).collect();
        let ats: Vec<At> = stmt.arms.iter().map(|a| lw.at(a.pattern.span)).collect();
        if expr::covered_once(lw, e, &covered, &ats) {
            let missing = expr::uncovered(&lw.cx.program, e, &covered);
            if !missing.is_empty() {
                let names = expr::variant_names(&lw.cx.program, e, &missing);
                lw.cx.report(Diagnostic::error(
                    STATEMENT_MATCH_COVER,
                    at,
                    cover_message(&lw.cx.program.enum_(e).name, &names),
                ));
            }
        }
    }
    out.push(Stmt::Match {
        scrutinee,
        arms,
        branch,
    });
}

/// `the match does not cover Enable::External; write `Enable::External => {}` if it states
/// nothing`. With several variants missing (no table row: awaiting the owner's review), one
/// arm names them all.
fn cover_message(enum_name: &str, names: &[String]) -> String {
    let list = names.join(", ");
    match names {
        [one] => {
            format!("the match does not cover {one}; write `{one} => {{}}` if it states nothing")
        }
        _ => {
            let variants: Vec<&str> = names
                .iter()
                .map(|n| n.rsplit("::").next().unwrap_or(n))
                .collect();
            format!(
                "the match does not cover {list}; write `{enum_name}::{{{}}} => {{}}` if they state nothing",
                variants.join(", ")
            )
        }
    }
}

/// The branch `members::run` numbered for the statement at `at`; a new one when it numbered
/// none (a statement it did not walk).
fn branch(lw: &mut Lower<'_>, at: At) -> BranchId {
    let Some(def) = lw.def else {
        return BranchId::new(0);
    };
    let d = &mut lw.cx.program.defs[def.index()];
    if let Some(b) = crate::members::branch_at(d, at) {
        return b;
    }
    d.branches.push(Branch { parent: None, at });
    BranchId::new(d.branches.len() - 1)
}

// ---------------------------------------------------------------------------------------------
// Conditions known before the solve
// ---------------------------------------------------------------------------------------------

/// Checks that a join's or a declaration's condition is known before the solve (open
/// question 18). Statement `match` coverage is checked as it is lowered.
pub(crate) fn run(cx: &mut Cx) {
    let solved = solver_members(&cx.program);
    let mut found = Vec::new();
    for def in &cx.program.defs {
        if def.module.is_none() {
            continue;
        }
        let mut walk = Walk {
            program: &cx.program,
            def,
            solved: &solved,
            found: &mut found,
        };
        walk::def(def, &mut walk);
    }
    for (at, join) in found {
        let text = cx.sources.snippet(at).trim().to_string();
        let whose = if join { "a join's" } else { "a declaration's" };
        cx.report(Diagnostic::error(
            SOLVER_CONDITION,
            at,
            format!("{whose} condition must be known before the solve; `{text}` is the solver's"),
        ));
    }
}

/// The members whose value the solve or the DC analysis gives: every DC operand that is not a
/// pin, every order column, a pin's `.current`, and the left side of every `==`; and each of
/// those that a provider inherits, as the provider's member.
pub fn solver_members(program: &Program) -> BTreeSet<(DefId, MemberId)> {
    let mut out = BTreeSet::new();
    if let Some(pin) = program.builtins.pin
        && let Some(m) = program.def(pin).member_named("current")
    {
        out.insert((pin, m));
    }
    for def in &program.defs {
        for dc in &def.dc {
            for place in dc.operands.values() {
                // A pin operand (`enable: .en`) holds no value: whether it is given is the
                // design's (its pin table's).
                out.extend(
                    last_member(&place.steps)
                        .filter(|&(d, m)| !program.member(d, m).ty.holds_pins()),
                );
            }
        }
        if let Some(order) = &def.order {
            for col in &order.columns {
                out.extend(last_member(&col.steps));
            }
        }
        walk::def(
            def,
            &mut walk::EachStmt(|s: &Stmt| {
                if let Stmt::Relation(r) = s
                    && r.op == RelOp::Equate
                    && let TExprKind::Place(p) = &r.left.kind
                {
                    out.extend(last_member(&p.steps));
                }
            }),
        );
    }
    loop {
        let more: Vec<(DefId, MemberId)> = program
            .defs
            .iter()
            .enumerate()
            .flat_map(|(i, d)| {
                d.inherited
                    .iter()
                    .filter(|(from, _)| out.contains(from))
                    .map(move |(_, m)| (DefId::new(i), *m))
            })
            .filter(|k| !out.contains(k))
            .collect();
        if more.is_empty() {
            break;
        }
        out.extend(more);
    }
    out
}

fn last_member(steps: &[Step]) -> Option<(DefId, MemberId)> {
    match steps.last() {
        Some(Step::Member(d, m)) => Some((*d, *m)),
        _ => None,
    }
}

/// Whether `stmts` hold a join or a chain (`Some(true)`), else a declaration (`Some(false)`),
/// at any depth.
fn guarded(def: &Def, stmts: &[Stmt]) -> Option<bool> {
    let (mut join, mut decl) = (false, false);
    walk::stmts(
        def,
        stmts,
        &mut walk::EachStmt(|s: &Stmt| match s {
            Stmt::Join(_) | Stmt::Chain(_) => join = true,
            Stmt::Decl { .. } => decl = true,
            _ => {}
        }),
    );
    if join {
        Some(true)
    } else {
        decl.then_some(false)
    }
}

struct Walk<'a> {
    program: &'a Program,
    def: &'a Def,
    solved: &'a BTreeSet<(DefId, MemberId)>,
    /// The solver's read in each condition that guards a join (`true`) or a declaration.
    found: &'a mut Vec<(At, bool)>,
}

impl<'a> Visitor<'a> for Walk<'a> {
    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                if let Some(join) = guarded(self.def, then).max(guarded(self.def, otherwise)) {
                    self.condition(cond, join);
                }
            }
            Stmt::Match {
                scrutinee, arms, ..
            } => {
                if let Some(join) = arms
                    .iter()
                    .map(|(_, b)| guarded(self.def, b))
                    .max()
                    .flatten()
                {
                    self.condition(scrutinee, join);
                }
            }
            _ => {}
        }
    }
}

impl Walk<'_> {
    fn condition(&mut self, e: &TExpr, join: bool) {
        if let Some(at) = self.solver_read(e) {
            self.found.push((at, join));
        }
    }

    /// The first read of `e` that the solver decides.
    fn solver_read(&self, e: &TExpr) -> Option<At> {
        match &e.kind {
            TExprKind::Place(p) | TExprKind::Given(p) => self.place(p),
            TExprKind::Question(q, args) => {
                if matches!(
                    q,
                    Question::Voltage | Question::UpAt | Question::TimeAt | Question::Connected
                ) {
                    return Some(e.at);
                }
                args.iter().find_map(|a| match a {
                    QArg::Expr(x) => self.solver_read(x),
                    QArg::Type(_) => None,
                })
            }
            // An aggregate over a group whose count the solver picks reads the pick (11 4.3.6).
            TExprKind::Aggregate { set, .. } if self.solver_count(&set.ty) => Some(set.at),
            _ => children(e).into_iter().find_map(|c| self.solver_read(c)),
        }
    }

    /// Whether a group's count, or a count of a group inside it, is the solver's: a range,
    /// or a member the solver gives.
    fn solver_count(&self, ty: &Ty) -> bool {
        let Ty::Group { elem, count } = ty else {
            return false;
        };
        let picked = match count {
            Count::Fixed(_) => false,
            Count::Range { lo, hi } => *hi != Some(*lo),
            Count::Member(p) => self.place(p).is_some(),
        };
        picked || self.solver_count(elem)
    }

    fn place(&self, p: &crate::ir::Place) -> Option<At> {
        if let Base::Value(v) = &p.base
            && let Some(r) = self.solver_read(v)
        {
            return Some(r);
        }
        let n = p.steps.len();
        for (i, step) in p.steps.iter().enumerate() {
            match step {
                Step::Member(d, m) => {
                    if self.solved.contains(&(*d, *m)) {
                        return Some(p.at);
                    }
                    let ty = &self.program.member(*d, *m).ty;
                    if i + 1 < n && generic_typed(self.program, ty) {
                        return Some(p.at);
                    }
                }
                Step::Index(x) => {
                    if let Some(r) = self.solver_read(x) {
                        return Some(r);
                    }
                }
                Step::Field(..) => {}
            }
        }
        None
    }
}

/// Whether a member of this type is the solver's pick: a generic. A type parameter is not (11
/// 4.3.6): it is one known part in each instance of its definition.
fn generic_typed(program: &Program, ty: &Ty) -> bool {
    match ty {
        Ty::Inst { def, .. } => program.def(*def).kind == DefKind::Generic,
        Ty::Group { elem, .. } => generic_typed(program, elem),
        _ => false,
    }
}

/// The expressions directly inside `e` (a place's are its index expressions and its base).
pub(crate) fn children(e: &TExpr) -> Vec<&TExpr> {
    let mut out = Vec::new();
    match &e.kind {
        TExprKind::Const(_) | TExprKind::Error => {}
        TExprKind::Place(p) | TExprKind::Given(p) => place_children(p, &mut out),
        TExprKind::Neg(a) | TExprKind::Not(a) => out.push(&**a),
        TExprKind::Bin(_, a, b)
        | TExprKind::Tolerance(a, b)
        | TExprKind::Else(a, b)
        | TExprKind::CurveRead(a, b) => {
            out.push(&**a);
            out.push(&**b);
        }
        TExprKind::Range(a, b) => {
            out.extend(a.as_deref());
            out.extend(b.as_deref());
        }
        TExprKind::Math(_, args) | TExprKind::Set(args) | TExprKind::Call(_, args) => {
            out.extend(args.iter());
        }
        TExprKind::Question(_, args) => out.extend(args.iter().filter_map(|a| match a {
            QArg::Expr(x) => Some(x),
            QArg::Type(_) => None,
        })),
        TExprKind::Aggregate {
            set, filter, body, ..
        } => {
            out.push(&**set);
            out.extend(filter.as_deref());
            out.push(&**body);
        }
        TExprKind::Curve(_, points) => {
            for (x, y) in points {
                out.push(x);
                out.push(y);
            }
        }
        TExprKind::If(c, a, b) => {
            out.push(&**c);
            out.push(&**a);
            out.push(&**b);
        }
        TExprKind::Match(s, arms) => {
            out.push(&**s);
            out.extend(arms.iter().map(|(_, x)| x));
        }
        TExprKind::Template(t) => out.extend(t.pieces.iter().filter_map(|p| match p {
            TemplatePiece::Expr(x) => Some(x),
            _ => None,
        })),
    }
    out
}

/// A place's base value and index expressions.
pub(crate) fn place_children<'a>(p: &'a crate::ir::Place, out: &mut Vec<&'a TExpr>) {
    if let Base::Value(v) = &p.base {
        out.push(v);
    }
    for s in &p.steps {
        if let Step::Index(x) = s {
            out.push(x);
        }
    }
}
