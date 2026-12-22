//! Chains (page 05, 4.4): links with DC terminals, groups alone, inline groups.
//!
//! - A part, a module or a generic in a chain needs DC terminals (4.4.1): its own DC
//!   statement's or its generic's (`Def::dc_terminals`). A generic member needs the generic's
//!   own, so the terminals are known before the pick (open question 11).
//! - A group stands alone between two pins (4.4.3).
//! - A group written in the chain with no name is a member, which [`declare_inline`] declares
//!   before any body is lowered (open question 19). Its name is its element type's in
//!   lower snake case, then the path of the link before it and of the link after it, each with
//!   its dots and brackets as `_`: `.v.pos ~> 2 x Capacitor ~> .v.neg` declares
//!   `.capacitor_v_pos_v_neg`.
//!
//! Awaiting the owner's review (no table row gives these messages): a value in a chain, and
//! an inline group whose name the block already has.

use netsmith_syntax::Span;
use netsmith_syntax::ast::{self, Block, ElseBranch, ExprKind, PathSegment, StmtKind};

use crate::body::{self, Lower};
use crate::check::{Asts, Cx};
use crate::diag::Diagnostic;
use crate::ids::{DefId, MemberId};
use crate::ir::{Arm, Chain, Link, Member, Origin, Stmt, Ty};
use crate::joins::{self, Shape};
use crate::members;
use crate::paths;
use crate::scope::Scope;
use crate::source::{At, FileId};
use crate::types;

/// A part in a chain with no DC statement (05 4.4.1).
pub const NO_DC: &str = "05-chain-no-dc";
/// A group in a chain that is not alone between two pins (05 4.4.3).
pub const GROUP_NOT_ALONE: &str = "05-group-not-alone";
/// A value in a chain (awaiting the owner's wording).
pub const CHAIN_VALUE: &str = "05-chain-value";
/// An inline group whose name the block already has (open question 19; awaiting the owner's
/// wording).
pub const INLINE_NAME_TAKEN: &str = "05-inline-name-taken";

/// What a link is, for the rule of a group alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pin,
    Part,
    Group,
    /// A link whose error is reported: it judges nothing.
    Unknown,
}

/// `.a ~> .x ~> .b`: a `Stmt::Chain`, declaring a member for each inline group.
pub(crate) fn lower_chain(lw: &mut Lower<'_>, stmt: &ast::Chain, out: &mut Vec<Stmt>) {
    let mut links = Vec::new();
    let mut kinds = Vec::new();
    let mut written = Vec::new();
    let mut ats = Vec::new();
    for link in &stmt.links {
        match link {
            ast::ChainLink::Expr(e) => {
                let text = lw.cx.sources.snippet(lw.at(e.span)).trim().to_string();
                ats.push(lw.at(e.span));
                let place = match &e.kind {
                    ExprKind::Path(p) => paths::lower_path(lw, p),
                    _ => None,
                };
                let Some(place) = place else {
                    written.push(text);
                    kinds.push(Kind::Unknown);
                    continue;
                };
                let kind = match joins::shape(&lw.cx.program, lw.def, &place.ty) {
                    Shape::Pin | Shape::PinGroup | Shape::Interface(_) => {
                        links.push(Link::Pin(place));
                        Kind::Pin
                    }
                    Shape::Thing(d) => {
                        let ty = place.ty.clone();
                        needs_dc(lw, d, &text, &ty, lw.at(e.span));
                        links.push(Link::Part(place));
                        Kind::Part
                    }
                    Shape::Group(elem) => {
                        if let Shape::Thing(d) = joins::shape(&lw.cx.program, lw.def, &elem) {
                            needs_dc(lw, d, &text, &elem, lw.at(e.span));
                        }
                        links.push(Link::Group(place));
                        Kind::Group
                    }
                    Shape::Value => {
                        lw.cx.report(Diagnostic::error(
                            CHAIN_VALUE,
                            lw.at(e.span),
                            format!("`{text}` is a value; a chain passes through parts and pins"),
                        ));
                        Kind::Unknown
                    }
                    Shape::Error => Kind::Unknown,
                };
                written.push(text);
                kinds.push(kind);
            }
            ast::ChainLink::Inline { block, span, .. } => {
                let at = lw.at(*span);
                ats.push(at);
                let Some(member) = inline_member(lw, at) else {
                    written.push(String::new());
                    kinds.push(Kind::Unknown);
                    continue;
                };
                let Some(def) = lw.def else {
                    continue;
                };
                let m = lw.cx.program.member(def, member);
                let text = format!(".{}", m.name);
                let elem = match &m.ty {
                    Ty::Group { elem, .. } => (**elem).clone(),
                    t => t.clone(),
                };
                if let Shape::Thing(d) = joins::shape(&lw.cx.program, lw.def, &elem) {
                    needs_dc(lw, d, &text, &elem, at);
                }
                let mut stmts = Vec::new();
                if let Some(b) = block {
                    lw.scope.push_block(elem, text.clone());
                    body::lower_block(lw, b, &mut stmts);
                    lw.scope.pop_block();
                }
                out.push(Stmt::Decl {
                    member,
                    block: stmts,
                });
                links.push(Link::Inline(member));
                written.push(text);
                kinds.push(Kind::Group);
            }
        }
    }
    for (i, kind) in kinds.iter().enumerate() {
        if *kind != Kind::Group {
            continue;
        }
        let pin = |k: Option<&Kind>| matches!(k, Some(Kind::Pin | Kind::Unknown));
        let before = i.checked_sub(1).and_then(|j| kinds.get(j));
        if pin(before) && pin(kinds.get(i + 1)) {
            continue;
        }
        lw.cx.report(Diagnostic::error(
            GROUP_NOT_ALONE,
            ats[i],
            format!(
                "`{}` is a group; in a chain it stands alone between two pins, each member in parallel",
                written[i]
            ),
        ));
    }
    out.push(Stmt::Chain(Chain {
        links,
        at: lw.at(stmt.span),
    }));
}

/// A part, a module or a generic in a chain must have DC terminals.
fn needs_dc(lw: &mut Lower<'_>, def: DefId, text: &str, ty: &Ty, at: At) {
    if lw.cx.program.def(def).dc_terminals.is_some() {
        return;
    }
    let shown = joins::ty_name(lw, ty);
    lw.cx.report(Diagnostic::error(
        NO_DC,
        at,
        format!(
            "`{text}` ({shown}) has no DC statement, so a chain cannot pass through it; join its pins with `~`"
        ),
    ));
}

/// The member [`declare_inline`] declared for the inline group at `at`.
fn inline_member(lw: &Lower<'_>, at: At) -> Option<MemberId> {
    lw.def?;
    members::declared_at(lw.cx, at)
}

// ---------------------------------------------------------------------------------------------
// Declaring inline groups
// ---------------------------------------------------------------------------------------------

/// Declares a member for every group written in a chain with no name (05 4.4.3), in every
/// definition, after `members::run` and before any body is lowered. Only where a declaration
/// is a member: the top of a body, an arm of an `if` or a `match`, and `support`.
pub(crate) fn declare_inline(asts: &Asts, cx: &mut Cx) {
    for i in 0..cx.program.defs.len() {
        let def = DefId::new(i);
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        let Some(d) = asts.definition(item) else {
            continue;
        };
        let file = asts.file_of(item);
        let mut found = Vec::new();
        let mut w = Find {
            cx: &*cx,
            file,
            def,
            arm: None,
            support: false,
            found: &mut found,
        };
        w.block(&d.body);
        if found.is_empty() {
            continue;
        }
        let mut lw = Lower {
            asts,
            cx: &mut *cx,
            def: Some(def),
            file,
            scope: Scope::new(Some(def)),
            misses: None,
        };
        for f in found {
            declare(&mut lw, f);
        }
    }
}

/// An inline group found in a body.
struct Found<'a> {
    ty: &'a ast::Type,
    span: Span,
    name: String,
    arm: Option<Arm>,
    support: bool,
}

struct Find<'c, 'a> {
    cx: &'c Cx,
    file: FileId,
    def: DefId,
    arm: Option<Arm>,
    support: bool,
    found: &'c mut Vec<Found<'a>>,
}

impl<'a> Find<'_, 'a> {
    fn block(&mut self, b: &'a Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn in_arm(&mut self, span: Span, arm: u32, b: &'a Block) {
        let def = self.cx.program.def(self.def);
        let Some(branch) = members::branch_at(def, At::new(self.file, span)) else {
            return;
        };
        let outer = self.arm.replace(Arm { branch, arm });
        self.block(b);
        self.arm = outer;
    }

    fn stmt(&mut self, s: &'a ast::Stmt) {
        match &s.kind {
            StmtKind::Chain(c) => self.chain(c),
            StmtKind::If(i) => self.if_stmt(i),
            StmtKind::Match(m) => {
                for (k, arm) in m.arms.iter().enumerate() {
                    self.in_arm(m.span, k as u32, &arm.block);
                }
            }
            StmtKind::Support(sup) => {
                let support = std::mem::replace(&mut self.support, true);
                self.block(&sup.body);
                self.support = support;
            }
            _ => {}
        }
    }

    fn if_stmt(&mut self, i: &'a ast::IfStmt) {
        self.in_arm(i.span, 0, &i.then_block);
        match &i.else_branch {
            Some(ElseBranch::Block(b)) => self.in_arm(i.span, 1, b),
            Some(ElseBranch::If(next)) => {
                let def = self.cx.program.def(self.def);
                let Some(branch) = members::branch_at(def, At::new(self.file, i.span)) else {
                    return;
                };
                let outer = self.arm.replace(Arm { branch, arm: 1 });
                self.if_stmt(next);
                self.arm = outer;
            }
            None => {}
        }
    }

    fn chain(&mut self, c: &'a ast::Chain) {
        for (i, link) in c.links.iter().enumerate() {
            let ast::ChainLink::Inline { ty, span, .. } = link else {
                continue;
            };
            let mut name = snake(elem_name(ty));
            for j in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                if let Some(ast::ChainLink::Expr(e)) = c.links.get(j)
                    && let ExprKind::Path(p) = &e.kind
                {
                    name.push('_');
                    name.push_str(&path_name(self.cx, self.file, p));
                }
            }
            self.found.push(Found {
                ty,
                span: *span,
                name,
                arm: self.arm,
                support: self.support,
            });
        }
    }
}

/// The name of an inline group's element type: `Capacitor` of `2 x Capacitor`.
fn elem_name(ty: &ast::Type) -> &str {
    match &ty.kind {
        ast::TypeKind::Group { elem, .. } => elem_name(elem),
        ast::TypeKind::Named { name, .. } => &name.name,
        ast::TypeKind::Pin { .. } => "Pin",
        _ => "Group",
    }
}

/// `BuckIc` as `buck_ic`.
fn snake(name: &str) -> String {
    let mut s = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            if prev_lower {
                s.push('_');
            }
            s.push(c.to_ascii_lowercase());
            prev_lower = false;
        } else {
            s.push(c);
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        }
    }
    s
}

/// A link's path as part of a name: `.v.pos` as `v_pos`, `.c[0].a` as `c_0_a`.
fn path_name(cx: &Cx, file: FileId, p: &ast::Path) -> String {
    let mut parts = Vec::new();
    for seg in &p.segments {
        match seg {
            PathSegment::Member(id) => parts.push(id.name.clone()),
            PathSegment::Index(e) => {
                let text = cx.sources.snippet(At::new(file, e.span));
                let clean: String = text
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                parts.push(clean.trim_matches('_').to_string());
            }
        }
    }
    parts.join("_")
}

/// Declares the member of an inline group. A name the block already has is taken, unless
/// both are in arms that exclude each other with one type: then they are one member, as two
/// declarations there are (open question 15).
fn declare(lw: &mut Lower<'_>, f: Found<'_>) {
    let Some(def) = lw.def else {
        return;
    };
    let at = lw.at(f.span);
    let mut mt = types::lower_member_type(lw.cx, lw.file, Some(def), f.ty);
    types::resolve_places(lw, f.ty, &mut mt);
    let d = lw.cx.program.def(def);
    if let Some(first) = d.member_named(&f.name) {
        let m = d.member(first);
        let one = f.arm.is_some_and(|arm| {
            !m.arms.is_empty()
                && m.ty == mt.ty
                && !m.own
                && !m.optional
                && m.arms.iter().all(|&a| !members::related(d, a, arm))
        });
        if let (true, Some(arm)) = (one, f.arm) {
            lw.cx.program.defs[def.index()].members[first.index()]
                .arms
                .push(arm);
            lw.cx
                .members
                .by_at
                .insert((at.file, at.span.start), first);
            return;
        }
        lw.cx.report(Diagnostic::error(
            INLINE_NAME_TAKEN,
            at,
            format!(
                "this chain's group is named `.{0}`, and this block already has a `.{0}`; declare the group by name and put the name in the chain",
                f.name
            ),
        ));
        return;
    }
    let mut member = Member::new(f.name, mt.ty, Origin::Declared(at));
    member.arms = f.arm.into_iter().collect();
    member.support = f.support;
    member.pin = mt.pin;
    let defs = &mut lw.cx.program.defs[def.index()];
    let id = MemberId::new(defs.members.len());
    defs.members.push(member);
    lw.cx.members.by_at.insert((at.file, at.span.start), id);
}
