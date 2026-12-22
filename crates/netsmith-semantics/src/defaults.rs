//! A pass over the program: at most one default (`?=`) per member within a definition
//! (page 04, 4.4.3).
//!
//! - A default is known by the member it is on, from the definition's block:
//!   `.supply.voltage ?= 5V` and `.supply: Rail { .voltage ?= 5V }` are on one member.
//! - Two defaults that give the same value (the same constant, or the same text) are one.
//! - Two defaults in arms of one `if` or `match` that exclude each other are never both
//!   stated.
//! - Defaults across definitions, at depth or across joins, are elaboration's (04 4.4.3);
//!   one inside a `for` is per element, and is not compared here.

use crate::check::Cx;
use crate::diag::{self, Diagnostic};
use crate::ids::{BinderId, DefId, EnumId, MemberId};
use crate::ir::walk::{self, Visitor};
use crate::ir::{Arm, Base, Program, RelOp, Relation, Step, Stmt, TExpr, TExprKind};

/// `.supply.voltage ?= 5V` twice in one definition.
pub const TWO_DEFAULTS: &str = "04-two-defaults";

/// A member as a default is on: each member or field step from the definition's block.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Member(DefId, MemberId),
    Field(EnumId, usize),
}

struct DefaultAt<'a> {
    key: Vec<Key>,
    arms: Vec<Arm>,
    rel: &'a Relation,
}

/// Checks every definition's defaults.
pub(crate) fn run(cx: &mut Cx) {
    let mut found = Vec::new();
    for (i, def) in cx.program.defs.iter().enumerate() {
        if def.module.is_none() {
            continue;
        }
        let mut c = Collect {
            def: DefId::new(i),
            prefix: Vec::new(),
            arms: Vec::new(),
            out: Vec::new(),
        };
        walk::def(def, &mut c);
        let all = c.out;
        for (j, b) in all.iter().enumerate() {
            let Some(a) = all[..j].iter().find(|a| {
                a.key == b.key && !exclusive(&a.arms, &b.arms) && !same_value(cx, a.rel, b.rel)
            }) else {
                continue;
            };
            found.push((name(&cx.program, &b.key), a.rel.at, b.rel.at));
        }
    }
    for (name, first, second) in found {
        let (l1, l2) = (
            diag::line_of(&cx.sources, first),
            diag::line_of(&cx.sources, second),
        );
        cx.report(
            Diagnostic::error(
                TWO_DEFAULTS,
                second,
                format!(
                    "{name} has two defaults, at line {l1} and line {l2}; keep one, and state the other with &="
                ),
            )
            .with_related(first, "the first default"),
        );
    }
}

/// Every default of a definition, with the declarations (`prefix`) and arms around it.
struct Collect<'a> {
    def: DefId,
    prefix: Vec<Key>,
    arms: Vec<Arm>,
    out: Vec<DefaultAt<'a>>,
}

impl<'a> Visitor<'a> for Collect<'a> {
    fn stmt(&mut self, s: &'a Stmt) {
        let Stmt::Relation(r) = s else { return };
        if r.op != RelOp::Default {
            return;
        }
        let TExprKind::Place(p) = &r.left.kind else {
            return;
        };
        let base = match p.base {
            Base::Block => Some(self.prefix.len()),
            Base::Outer(n) => self.prefix.len().checked_sub(n as usize),
            Base::Binder(_) | Base::Value(_) => None,
        };
        let Some(base) = base else { return };
        let mut key = self.prefix[..base].to_vec();
        for step in &p.steps {
            match step {
                Step::Member(d, m) => key.push(Key::Member(*d, *m)),
                Step::Field(e, i) => key.push(Key::Field(*e, *i)),
                Step::Index(_) => {}
            }
        }
        self.out.push(DefaultAt {
            key,
            arms: self.arms.clone(),
            rel: r,
        });
    }

    fn enter_decl(&mut self, member: MemberId) {
        self.prefix.push(Key::Member(self.def, member));
    }

    fn leave_decl(&mut self, _: MemberId) {
        self.prefix.pop();
    }

    fn enter_arm(&mut self, arm: Arm, _: &'a Stmt) {
        self.arms.push(arm);
    }

    fn leave_arm(&mut self, _: Arm) {
        self.arms.pop();
    }

    /// Skipped on purpose: a default inside a `for` is per element (see the module's doc).
    fn enter_for(&mut self, _: BinderId, _: &'a TExpr) -> bool {
        false
    }
}

/// Whether two places in the arms are never both taken: at the first arm where they part,
/// both are arms of one branch.
fn exclusive(a: &[Arm], b: &[Arm]) -> bool {
    a.iter()
        .zip(b)
        .find(|(x, y)| x != y)
        .is_some_and(|(x, y)| x.branch == y.branch)
}

fn same_value(cx: &Cx, a: &Relation, b: &Relation) -> bool {
    match (&a.right.kind, &b.right.kind) {
        (TExprKind::Const(x), TExprKind::Const(y)) => x == y,
        _ => cx.sources.snippet(a.right.at).trim() == cx.sources.snippet(b.right.at).trim(),
    }
}

/// `.supply.voltage`, as the source would write it from the definition's block.
fn name(program: &Program, key: &[Key]) -> String {
    let mut s = String::new();
    for k in key {
        s.push('.');
        match k {
            Key::Member(d, m) => s.push_str(&program.member(*d, *m).name),
            Key::Field(e, i) => s.push_str(&program.enum_(*e).fields[*i].name),
        }
    }
    s
}
