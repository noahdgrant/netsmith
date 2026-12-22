//! The statement dispatcher: every definition's body, each statement handed to its area's
//! `lower_*` function. An area's function pushes what the statement lowers to onto `out` (a
//! [`Stmt`]), or onto the definition's own tables (a pin table, a DC statement, a case), and
//! calls [`lower_block`] for a block it holds.

use netsmith_syntax::Span;
use netsmith_syntax::ast::{Block, Stmt as AstStmt, StmtKind};

use crate::check::{Asts, Cx};
use crate::ids::{BinderId, DefId};
use crate::ir::{Binder, BinderKind, Stmt};
use crate::scope::Scope;
use crate::source::{At, FileId};
use crate::{
    aggregates, cases, chains, checks, conditions, dc, expr, joins, kinds, members, nets, offers,
    order, paths, pins, relations,
};

/// What lowering a body needs: the trees, the program being built, where the statements are,
/// and the blocks around them.
pub(crate) struct Lower<'a> {
    pub asts: &'a Asts,
    pub cx: &'a mut Cx,
    /// The definition whose body this is; `None` in a function's body or an enum's variant.
    pub def: Option<DefId>,
    pub file: FileId,
    pub scope: Scope,
    /// While `Some`, a name that is not a member is collected here instead of reported, for
    /// the caller to report in its own words (a template's braces, `text.rs`).
    pub misses: Option<Vec<paths::NotAMember>>,
}

impl Lower<'_> {
    pub fn at(&self, span: Span) -> At {
        At::new(self.file, span)
    }

    /// Records a name bound in this body (by a `for` or an aggregate) with the definition or
    /// the function it is in. An enum variant's block binds nothing: page 03 gives its fields
    /// constants only, and `enums.rs` refuses anything else before it is lowered.
    pub fn add_binder(&mut self, binder: Binder) -> BinderId {
        let binders = match (self.def, self.scope.function()) {
            (Some(def), _) => &mut self.cx.program.defs[def.index()].binders,
            (None, Some(f)) => &mut self.cx.program.fns[f.index()].binders,
            (None, None) => {
                debug_assert!(false, "a binder outside a definition and a function");
                return BinderId::new(0);
            }
        };
        binders.push(binder);
        BinderId::new(binders.len() - 1)
    }

    /// Whether the statements lowered are inside a `for`'s body.
    pub fn in_for(&self) -> bool {
        self.scope
            .binders()
            .any(|id| self.binder(id).is_some_and(|b| b.kind == BinderKind::For))
    }

    /// A binder [`add_binder`](Self::add_binder) recorded.
    pub fn binder(&self, id: BinderId) -> Option<&Binder> {
        let binders = match (self.def, self.scope.function()) {
            (Some(def), _) => &self.cx.program.def(def).binders,
            (None, Some(f)) => &self.cx.program.function(f).binders,
            (None, None) => return None,
        };
        binders.get(id.index())
    }
}

/// Lowers the body of every definition into its `Def::body`.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for index in 0..cx.program.defs.len() {
        let def = DefId::new(index);
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        let Some(definition) = asts.definition(item) else {
            continue;
        };
        let mut lw = Lower {
            asts,
            cx: &mut *cx,
            def: Some(def),
            file: asts.file_of(item),
            scope: Scope::new(Some(def)),
            misses: None,
        };
        let mut out = Vec::new();
        for stmt in &definition.body.stmts {
            match &stmt.kind {
                StmtKind::Support(s) => kinds::lower_support(&mut lw, s),
                _ => lower_stmt(&mut lw, stmt, &mut out),
            }
        }
        cx.program.defs[index].body = out;
    }
}

/// Lowers the statements of a block, in order.
pub(crate) fn lower_block(lw: &mut Lower<'_>, block: &Block, out: &mut Vec<Stmt>) {
    for stmt in &block.stmts {
        lower_stmt(lw, stmt, out);
    }
}

/// Hands a statement to its area. A `support` section here is not at the top of a body
/// (`run` lowers those). Inside a `for`, a statement it does not hold is left out: the `for`
/// reports it (`aggregates::lower_for`).
pub(crate) fn lower_stmt(lw: &mut Lower<'_>, stmt: &AstStmt, out: &mut Vec<Stmt>) {
    if !aggregates::allowed(&stmt.kind) && lw.in_for() {
        return;
    }
    let doc = stmt.doc.as_ref();
    match &stmt.kind {
        StmtKind::Decl(d) => members::lower_decl(lw, d, doc, out),
        StmtKind::Relation(r) => relations::lower_relation(lw, r, out),
        StmtKind::Join(j) => joins::lower_join(lw, j, out),
        StmtKind::Chain(c) => chains::lower_chain(lw, c, out),
        StmtKind::Check(c) => checks::lower_check(lw, c, out),
        StmtKind::Accept(a) => checks::lower_accept(lw, a, out),
        StmtKind::If(i) => conditions::lower_if(lw, i, out),
        StmtKind::Match(m) => conditions::lower_match(lw, m, out),
        StmtKind::For(f) => aggregates::lower_for(lw, f, out),
        StmtKind::Case(c) => cases::lower_case(lw, c, out),
        StmtKind::Unused(u) => nets::lower_unused(lw, u, out),
        StmtKind::Pins(p) => pins::lower_pins(lw, p, out),
        StmtKind::Order(o) => order::lower_order(lw, o, out),
        StmtKind::Offer(o) => offers::lower_offer(lw, o, doc, out),
        StmtKind::Dc(d) => dc::lower_dc(lw, d, out),
        StmtKind::Support(s) => kinds::lower_nested_support(lw, s, out),
        StmtKind::Expr(e) => expr::lower_expr_stmt(lw, e, out),
        StmtKind::Error => {}
    }
}
