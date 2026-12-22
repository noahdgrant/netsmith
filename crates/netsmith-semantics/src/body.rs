//! The statement dispatcher: every definition's body, each statement handed to its area's
//! `lower_*` function. An area's function pushes what the statement lowers to onto `out` (a
//! [`Stmt`]), or onto the definition's own tables (a pin table, a DC statement, a case), and
//! calls [`lower_block`] for a block it holds.

use netsmith_syntax::Span;
use netsmith_syntax::ast::{Block, Stmt as AstStmt, StmtKind};

use crate::check::{Asts, Cx};
use crate::ids::DefId;
use crate::ir::Stmt;
use crate::scope::Scope;
use crate::source::{At, FileId};
use crate::{
    aggregates, cases, chains, checks, conditions, dc, expr, joins, kinds, members, nets, offers,
    order, pins, relations,
};

/// What lowering a body needs: the trees, the program being built, where the statements are,
/// and the blocks around them.
pub(crate) struct Lower<'a> {
    #[allow(dead_code)] // read by the lower_* functions WP3 to WP13 fill
    pub asts: &'a Asts,
    #[allow(dead_code)] // read by the lower_* functions WP3 to WP13 fill
    pub cx: &'a mut Cx,
    /// The definition whose body this is; `None` in a function's body or an enum's variant.
    #[allow(dead_code)] // read by the lower_* functions WP3 to WP13 fill
    pub def: Option<DefId>,
    pub file: FileId,
    #[allow(dead_code)] // WP3 (scope.rs, paths.rs) reads it
    pub scope: Scope,
}

impl Lower<'_> {
    #[allow(dead_code)] // every lower_* function calls it from WP3 on
    pub fn at(&self, span: Span) -> At {
        At::new(self.file, span)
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
        };
        let mut out = Vec::new();
        lower_block(&mut lw, &definition.body, &mut out);
        cx.program.defs[index].body = out;
    }
}

/// Lowers the statements of a block, in order.
pub(crate) fn lower_block(lw: &mut Lower<'_>, block: &Block, out: &mut Vec<Stmt>) {
    for stmt in &block.stmts {
        lower_stmt(lw, stmt, out);
    }
}

/// Hands a statement to its area.
pub(crate) fn lower_stmt(lw: &mut Lower<'_>, stmt: &AstStmt, out: &mut Vec<Stmt>) {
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
        StmtKind::Support(s) => kinds::lower_support(lw, s, out),
        StmtKind::Expr(e) => expr::lower_expr_stmt(lw, e, out),
        StmtKind::Error => {}
    }
}
