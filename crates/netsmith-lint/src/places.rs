//! The members the statements of a program name: every member a step of a place passes
//! through, anywhere ([`Refs::read`]), and the members a join, a chain, an `unused` or an
//! offer's taking names ([`Refs::joined`]). A path names each member it passes through:
//! `.hold.input.pos` names `.hold`, its `.input` and that one's `.pos`.

use std::collections::HashSet;

use netsmith_semantics::ids::{DefId, MemberId};
use netsmith_semantics::ir::{
    Base, Count, Def, Link, Place, Program, QArg, Step, Stmt, TExpr, TExprKind, Template,
    TemplatePiece, Ty,
};

/// A member of a definition.
pub(crate) type MemberRef = (DefId, MemberId);

#[derive(Default)]
pub(crate) struct Refs {
    /// Named by a path anywhere: a relation, a check, a condition, a count, a join.
    pub read: HashSet<MemberRef>,
    /// Named by a join, a chain, an `unused` or an offer's taking.
    pub joined: HashSet<MemberRef>,
}

impl Refs {
    pub fn of(program: &Program) -> Refs {
        let mut refs = Refs::default();
        for (i, def) in program.defs.iter().enumerate() {
            let id = DefId::new(i);
            refs.def(id, def);
        }
        refs
    }

    fn def(&mut self, id: DefId, def: &Def) {
        for m in &def.members {
            self.ty(&m.ty);
            if let Some(from) = m.pin.as_ref().and_then(|p| p.from.as_ref()) {
                self.place(from);
            }
            if let Some(takes) = &m.takes {
                self.joined_place(takes);
            }
        }
        self.stmts(id, def, &def.body);
        if let Some(support) = &def.support {
            self.stmts(id, def, support);
        }
        for case in &def.cases {
            self.stmts(id, def, &case.body);
        }
        for table in &def.pins {
            for row in &table.rows {
                self.place(&row.pin);
                if let Some(from) = &row.facts.from {
                    self.place(from);
                }
            }
        }
        for dc in &def.dc {
            for p in dc.operands.values() {
                self.place(p);
            }
        }
        if let Some(order) = &def.order {
            for p in &order.columns {
                self.place(p);
            }
        }
        if let Some(t) = &def.dc_terminals {
            for p in &t.terminals {
                self.place(p);
            }
        }
    }

    fn stmts(&mut self, id: DefId, def: &Def, list: &[Stmt]) {
        for s in list {
            self.stmt(id, def, s);
        }
    }

    fn stmt(&mut self, id: DefId, def: &Def, s: &Stmt) {
        match s {
            Stmt::Decl { block, .. } => self.stmts(id, def, block),
            Stmt::Relation(r) => {
                self.expr(&r.left);
                self.expr(&r.right);
            }
            Stmt::Join(j) => {
                self.joined_place(&j.left);
                self.joined_place(&j.right);
                for (a, b) in j.pairs.iter().chain(&j.interfaces) {
                    self.joined_place(a);
                    self.joined_place(b);
                }
            }
            Stmt::Chain(c) => {
                for l in &c.links {
                    match l {
                        Link::Pin(p) | Link::Part(p) | Link::Group(p) => self.joined_place(p),
                        Link::Inline(m) => {
                            self.joined.insert((id, *m));
                            self.read.insert((id, *m));
                        }
                    }
                }
            }
            Stmt::Check(i) => {
                if let Some(c) = def.checks.get(*i) {
                    self.expr(&c.cond);
                    self.template(&c.message);
                }
            }
            Stmt::Accept(a) => self.place(&a.target),
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.expr(cond);
                self.stmts(id, def, then);
                self.stmts(id, def, otherwise);
            }
            Stmt::Match {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                for (_, body) in arms {
                    self.stmts(id, def, body);
                }
            }
            Stmt::For { set, body, .. } => {
                self.expr(set);
                self.stmts(id, def, body);
            }
            Stmt::Unused(list) => {
                for p in list {
                    self.joined_place(p);
                }
            }
        }
    }

    fn joined_place(&mut self, p: &Place) {
        for step in &p.steps {
            if let Step::Member(d, m) = step {
                self.joined.insert((*d, *m));
            }
        }
        self.place(p);
    }

    fn place(&mut self, p: &Place) {
        if let Base::Value(e) = &p.base {
            self.expr(e);
        }
        for step in &p.steps {
            match step {
                Step::Member(d, m) => {
                    self.read.insert((*d, *m));
                }
                Step::Index(e) => self.expr(e),
                Step::Field(..) => {}
            }
        }
        self.ty(&p.ty);
    }

    fn ty(&mut self, ty: &Ty) {
        match ty {
            Ty::Group { elem, count } => {
                self.ty(elem);
                if let Count::Member(p) = count {
                    self.place(p);
                }
            }
            Ty::Set(e) | Ty::Optional(e) => self.ty(e),
            Ty::Curve { y, .. } => self.ty(y),
            Ty::Inst { args, .. } => args.iter().for_each(|a| self.ty(a)),
            _ => {}
        }
    }

    fn template(&mut self, t: &Template) {
        for piece in &t.pieces {
            if let TemplatePiece::Expr(e) = piece {
                self.expr(e);
            }
        }
    }

    fn expr(&mut self, e: &TExpr) {
        match &e.kind {
            TExprKind::Place(p) | TExprKind::Given(p) => self.place(p),
            TExprKind::Neg(a) | TExprKind::Not(a) => self.expr(a),
            TExprKind::Bin(_, a, b)
            | TExprKind::Tolerance(a, b)
            | TExprKind::Else(a, b)
            | TExprKind::CurveRead(a, b) => {
                self.expr(a);
                self.expr(b);
            }
            TExprKind::Range(a, b) => {
                for x in [a, b].into_iter().flatten() {
                    self.expr(x);
                }
            }
            TExprKind::Math(_, list) | TExprKind::Set(list) | TExprKind::Call(_, list) => {
                list.iter().for_each(|x| self.expr(x))
            }
            TExprKind::Question(_, args) => {
                for a in args {
                    match a {
                        QArg::Expr(x) => self.expr(x),
                        QArg::Type(t) => self.ty(t),
                    }
                }
            }
            TExprKind::Aggregate {
                set, filter, body, ..
            } => {
                self.expr(set);
                if let Some(f) = filter {
                    self.expr(f);
                }
                self.expr(body);
            }
            TExprKind::Curve(_, points) => {
                for (x, y) in points {
                    self.expr(x);
                    self.expr(y);
                }
            }
            TExprKind::If(a, b, c) => {
                self.expr(a);
                self.expr(b);
                self.expr(c);
            }
            TExprKind::Match(a, arms) => {
                self.expr(a);
                for (_, x) in arms {
                    self.expr(x);
                }
            }
            TExprKind::Template(t) => self.template(t),
            TExprKind::Const(_) | TExprKind::Error => {}
        }
    }
}
