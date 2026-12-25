//! Every definition's member table (page 02; 12 2; 07 4.1.1; 07b 2; 06 4.5.4): declared
//! members with their arms, pins declared by pin rows, members declared by offers, members
//! inherited from `provides`, the `Part` members of every part, the built-in members and a
//! parameter's bound members. Also the raw DC terminals of each definition.
//!
//! [`run`] builds every table before any body is lowered, in four steps:
//!
//! 1. **Own members**, for every definition: each declaration and offer of its body, with the
//!    arms of the statement `if`s and `match`es around it (which it numbers into
//!    `Def::branches`) and whether it is in `support` (open question 20). Declarations in a
//!    declaration's, an offer's or a chain group's block, a `for` or a `case` are not members:
//!    their areas refuse them. A name declared twice is an error, but one declared in two
//!    arms that exclude each other with one type is one member (open question 15).
//! 2. **What else it has**, generics before their providers: the built-in members of a part
//!    (and of a generic, open question 13); each generic's members it provides, as
//!    `Origin::Inherited` (a member it declares itself takes the generic's place, and
//!    `provides.rs` judges it); for a generic, `Part`'s members (open question 13); then a
//!    pin for each pin row that names one it does not have (07 4.1.1).
//! 3. **Places in types**: a group's count member, an offer type and a pin's `from`, now that
//!    every name exists.
//! 4. **Inherited types** copied again from their generics, and the raw DC terminals.
//!
//! A parameter's bound members are not copied: a path through `.ic: Ic` steps into the
//! bound's own table (`paths.rs`).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_syntax::ast::{self, Block, ElseBranch, PathSegment, StmtKind};

use crate::body::{self, Lower};
use crate::builtins::{self, BUILTIN_DECLARED};
use crate::check::{Asts, Cx};
use crate::diag::{self, Diagnostic};
use crate::display;
use crate::ids::{BranchId, DefId, MemberId};
use crate::ir::{Arm, Branch, DcTerminals, Def, DefKind, Member, Origin, Program, Stmt, Ty};
use crate::offers;
use crate::paths;
use crate::scope::Scope;
use crate::source::{At, FileId};
use crate::types::{self, MemberType};

/// A name declared twice in one block (02 4.1).
pub const DECLARED_TWICE: &str = "02-declared-twice";
/// A declaration in a use's block (02 4.2).
pub const USE_ADDS_MEMBER: &str = "02-use-adds-member";
/// `own` outside an interface (05 4.2.2; open question 22: awaiting the owner's wording).
pub const OWN_OUTSIDE_INTERFACE: &str = "05-own-outside-interface";

/// The member each declaration, offer and pin row declared, by the place of its name, and
/// each inline chain group (`chains.rs`), by the place of its type.
#[derive(Debug, Default)]
pub(crate) struct Decls {
    pub(crate) by_at: BTreeMap<(FileId, usize), MemberId>,
}

/// The member declared by the declaration, offer or pin row whose name is at `at`: `None` for
/// one that declared nothing (twice, or where no member is declared).
pub(crate) fn declared_at(cx: &Cx, at: At) -> Option<MemberId> {
    cx.members.by_at.get(&(at.file, at.span.start)).copied()
}

/// The branch of the statement `if` or `match` whose span is `at` (an `else if` is a branch
/// of its own, inside arm 1 of the one before it).
pub(crate) fn branch_at(def: &Def, at: At) -> Option<BranchId> {
    def.branches
        .iter()
        .position(|b| b.at == at)
        .map(BranchId::new)
}

/// What step 3 resolves for one member.
enum Pending<'a> {
    Type(MemberId, &'a ast::Type),
    Row(MemberId, &'a [ast::PinFact]),
}

/// Builds every definition's `members` (and `inherited`, `branches`, `dc_terminals`) from its
/// tree, before any body is lowered.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    let n = cx.program.defs.len();
    let mut pending: Vec<Vec<Pending<'_>>> = (0..n).map(|_| Vec::new()).collect();
    let mut rows: Vec<Vec<&ast::PinRow>> = vec![Vec::new(); n];
    for (i, (pending, rows)) in pending.iter_mut().zip(rows.iter_mut()).enumerate() {
        let def = DefId::new(i);
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        let Some(d) = asts.definition(item) else {
            continue;
        };
        let mut w = Walk {
            cx: &mut *cx,
            file: asts.file_of(item),
            def,
            arm: None,
            support: false,
            declares: true,
            pending,
            rows,
        };
        w.block(&d.body);
    }
    let mut state = vec![State::Todo; n];
    for i in 0..n {
        inherit(cx, DefId::new(i), &mut state, &rows, &mut pending);
    }
    for (i, pending) in pending.iter().enumerate() {
        let def = DefId::new(i);
        let Some(item) = cx.def_item(def) else {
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
        for p in pending {
            match p {
                Pending::Type(m, ast_ty) => {
                    let member = lw.cx.program.member(def, *m);
                    let mut mt = MemberType {
                        ty: member.ty.clone(),
                        own: None,
                        optional: None,
                        pin: member.pin.clone(),
                        takes: None,
                    };
                    types::resolve_places(&mut lw, ast_ty, &mut mt);
                    let member = &mut lw.cx.program.defs[i].members[m.index()];
                    member.ty = mt.ty;
                    member.pin = mt.pin;
                    member.takes = mt.takes;
                }
                Pending::Row(m, facts) => {
                    let from = types::pin_from(&mut lw, facts);
                    if let Some(pin) = &mut lw.cx.program.defs[i].members[m.index()].pin {
                        pin.from = from;
                    }
                }
            }
        }
    }
    let mut done = vec![false; n];
    for i in 0..n {
        refresh(cx, DefId::new(i), &mut done);
    }
    dc_terminals(asts, cx);
}

// ---------------------------------------------------------------------------------------------
// Step 1: own members
// ---------------------------------------------------------------------------------------------

struct Walk<'c, 'a> {
    cx: &'c mut Cx,
    file: FileId,
    def: DefId,
    /// The arm around the statements walked.
    arm: Option<Arm>,
    support: bool,
    /// Whether a declaration here is a member (the top of the body, an arm, `support`).
    declares: bool,
    pending: &'c mut Vec<Pending<'a>>,
    rows: &'c mut Vec<&'a ast::PinRow>,
}

impl<'a> Walk<'_, 'a> {
    fn block(&mut self, b: &'a Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    /// A block whose declarations are not members.
    fn nested(&mut self, b: &'a Block) {
        let declares = std::mem::replace(&mut self.declares, false);
        self.block(b);
        self.declares = declares;
    }

    fn in_arm(&mut self, arm: Arm, b: &'a Block) {
        let outer = self.arm.replace(arm);
        self.block(b);
        self.arm = outer;
    }

    fn stmt(&mut self, s: &'a ast::Stmt) {
        let doc = s.doc.as_ref().map(|d| d.text.clone());
        match &s.kind {
            StmtKind::Decl(d) => {
                if self.declares {
                    self.declare(&d.name, &d.ty, doc, false);
                }
                if let Some(b) = &d.block {
                    self.nested(b);
                }
            }
            StmtKind::Offer(o) => {
                if self.declares {
                    self.declare(&o.name, &o.ty, doc, true);
                }
                if let Some(b) = &o.block {
                    self.nested(b);
                }
            }
            StmtKind::Pins(t) => {
                if self.declares {
                    self.rows.extend(t.rows.iter());
                }
            }
            StmtKind::If(i) => self.if_stmt(i),
            StmtKind::Match(m) => {
                let branch = self.branch(m.span);
                for (k, arm) in m.arms.iter().enumerate() {
                    self.in_arm(
                        Arm {
                            branch,
                            arm: k as u32,
                        },
                        &arm.block,
                    );
                }
            }
            StmtKind::For(f) => self.nested(&f.body),
            StmtKind::Case(c) => self.nested(&c.body),
            StmtKind::Support(sup) => {
                let support = std::mem::replace(&mut self.support, true);
                self.block(&sup.body);
                self.support = support;
            }
            StmtKind::Chain(c) => {
                for link in &c.links {
                    if let ast::ChainLink::Inline { block: Some(b), .. } = link {
                        self.nested(b);
                    }
                }
            }
            _ => {}
        }
    }

    fn if_stmt(&mut self, i: &'a ast::IfStmt) {
        let branch = self.branch(i.span);
        self.in_arm(Arm { branch, arm: 0 }, &i.then_block);
        match &i.else_branch {
            Some(ElseBranch::Block(b)) => self.in_arm(Arm { branch, arm: 1 }, b),
            Some(ElseBranch::If(next)) => {
                let outer = self.arm.replace(Arm { branch, arm: 1 });
                self.if_stmt(next);
                self.arm = outer;
            }
            None => {}
        }
    }

    fn branch(&mut self, span: netsmith_syntax::Span) -> BranchId {
        let def = &mut self.cx.program.defs[self.def.index()];
        let id = BranchId::new(def.branches.len());
        def.branches.push(Branch {
            parent: self.arm,
            at: At::new(self.file, span),
        });
        id
    }

    fn declare(&mut self, name: &ast::Ident, ty: &'a ast::Type, doc: Option<String>, offer: bool) {
        if name.name.is_empty() {
            return;
        }
        let at = At::new(self.file, name.span);
        let mt = types::lower_member_type(self.cx, self.file, Some(self.def), ty);
        let kind = self.cx.program.def(self.def).kind;
        if let Some(b) = builtins::members(kind).iter().find(|b| b.name == name.name) {
            // A part fact (P3 3.1) is narrowed; the others may also take a default (12 4.1.1).
            let how = if b.is_part_fact() {
                "narrow it"
            } else {
                "narrow it or give it a default"
            };
            self.cx.report(Diagnostic::error(
                BUILTIN_DECLARED,
                at,
                format!("every part has `.{}`; {how}, do not declare it", name.name),
            ));
            return;
        }
        let mut own = mt.own.is_some();
        if let Some(own_at) = mt.own
            && kind != DefKind::Interface
        {
            self.cx.report(Diagnostic::error(
                OWN_OUTSIDE_INTERFACE,
                own_at,
                format!(
                    "only a member of an interface is `own`: a join shares an interface's values, and `.{}` is in {}",
                    name.name,
                    crate::display::kind_words(kind)
                ),
            ));
            own = false;
        }
        let optional = mt.optional.is_some();
        let def = self.cx.program.def(self.def);
        if let Some(first) = def.member_named(&name.name) {
            let m = def.member(first);
            let mergeable = match self.arm {
                Some(arm) => {
                    !m.arms.is_empty()
                        && m.ty == mt.ty
                        && m.own == own
                        && m.optional == optional
                        && m.arms.iter().all(|&a| !related(def, a, arm))
                }
                None => false,
            };
            if mergeable {
                let arm = self.arm.expect("a mergeable declaration is in an arm");
                self.cx.program.defs[self.def.index()].members[first.index()]
                    .arms
                    .push(arm);
                self.cx
                    .members
                    .by_at
                    .insert((at.file, at.span.start), first);
                return;
            }
            let first_at = match m.origin {
                Origin::Declared(a) | Origin::Offer(a) => Some(a),
                _ => None,
            };
            let mut d = Diagnostic::error(
                DECLARED_TWICE,
                at,
                format!("`{}` is already declared in this block", name.name),
            );
            if let Some(first_at) = first_at {
                let line = diag::line_of(&self.cx.sources, first_at);
                d = d.with_related(first_at, format!("first declared at line {line}"));
            }
            self.cx.report(d);
            return;
        }
        let origin = if offer {
            Origin::Offer(at)
        } else {
            Origin::Declared(at)
        };
        let mut member = Member::new(name.name.clone(), mt.ty, origin);
        member.own = own;
        member.optional = optional;
        member.arms = self.arm.into_iter().collect();
        member.support = self.support;
        member.pin = mt.pin;
        member.doc = doc;
        let defs = &mut self.cx.program.defs[self.def.index()];
        let id = MemberId::new(defs.members.len());
        defs.members.push(member);
        self.cx.members.by_at.insert((at.file, at.span.start), id);
        self.pending.push(Pending::Type(id, ty));
    }
}

/// Whether one of two arms is the other or inside it: a member in both is not in two
/// exclusive places.
pub(crate) fn related(def: &Def, a: Arm, b: Arm) -> bool {
    a == b || inside(def, a, b) || inside(def, b, a)
}

/// Whether the arm `inner` is inside the arm `outer`.
fn inside(def: &Def, inner: Arm, outer: Arm) -> bool {
    let mut at = def.branches[inner.branch.index()].parent;
    while let Some(arm) = at {
        if arm == outer {
            return true;
        }
        at = def.branches[arm.branch.index()].parent;
    }
    false
}

// ---------------------------------------------------------------------------------------------
// Step 2: built-in, inherited and pin-row members
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Todo,
    Visiting,
    Done,
}

fn inherit<'a>(
    cx: &mut Cx,
    def: DefId,
    state: &mut [State],
    rows: &[Vec<&'a ast::PinRow>],
    pending: &mut [Vec<Pending<'a>>],
) {
    if state[def.index()] != State::Todo {
        return;
    }
    state[def.index()] = State::Visiting;
    if cx.def_item(def).is_none() {
        state[def.index()] = State::Done;
        return;
    }
    let kind = cx.program.def(def).kind;
    let provides = cx.program.def(def).provides.clone();
    // Open question 13: a generic has `Part`'s members, but they are not what it provides.
    let part = cx
        .program
        .builtins
        .part
        .filter(|&p| kind == DefKind::Generic && p != def && !provides.contains(&p));
    for &g in provides.iter().chain(part.iter()) {
        inherit(cx, g, state, rows, pending);
    }

    for b in builtins::members(kind) {
        if cx.program.def(def).member_named(b.name).is_none() {
            let ty = builtins::ty(&cx.program, b.ty);
            let mut member = Member::new(b.name, ty, Origin::BuiltIn);
            member.optional = b.optional;
            cx.program.defs[def.index()].members.push(member);
        }
    }

    // A generic's built-in members, and those it has from `Part`, are taken only by a provider
    // that has them itself (a part): they are not what the generic asks of a module.
    let by_name_only = |cx: &Cx, g: DefId, m: &Member| match m.origin {
        Origin::BuiltIn => true,
        Origin::Inherited { from, .. } => {
            Some(from) == cx.program.builtins.part && !cx.program.def(g).provides.contains(&from)
        }
        _ => false,
    };
    for &g in &provides {
        for mi in 0..cx.program.def(g).members.len() {
            let gm = cx.program.def(g).members[mi].clone();
            if by_name_only(cx, g, &gm) {
                continue;
            }
            let key = (g, MemberId::new(mi));
            if let Some(existing) = cx.program.def(def).member_named(&gm.name) {
                cx.program.defs[def.index()].inherited.insert(key, existing);
                continue;
            }
            let copy = Member {
                origin: Origin::Inherited {
                    from: g,
                    member: MemberId::new(mi),
                },
                arms: Vec::new(),
                support: false,
                ..gm
            };
            let d = &mut cx.program.defs[def.index()];
            let id = MemberId::new(d.members.len());
            d.members.push(copy);
            d.inherited.insert(key, id);
        }
    }
    for &g in &provides {
        for mi in 0..cx.program.def(g).members.len() {
            let gm = &cx.program.def(g).members[mi];
            if !by_name_only(cx, g, gm) {
                continue;
            }
            if let Some(existing) = cx.program.def(def).member_named(&gm.name) {
                cx.program.defs[def.index()]
                    .inherited
                    .insert((g, MemberId::new(mi)), existing);
            }
        }
    }
    if let Some(part) = part {
        for mi in 0..cx.program.def(part).members.len() {
            let pm = cx.program.def(part).members[mi].clone();
            if pm.origin == Origin::BuiltIn || cx.program.def(def).member_named(&pm.name).is_some()
            {
                continue;
            }
            cx.program.defs[def.index()].members.push(Member {
                origin: Origin::Inherited {
                    from: part,
                    member: MemberId::new(mi),
                },
                arms: Vec::new(),
                support: false,
                ..pm
            });
        }
    }

    let file = cx.program.def(def).at.file;
    for &row in &rows[def.index()] {
        let [PathSegment::Member(name)] = row.pin.segments.as_slice() else {
            continue;
        };
        if !row.pin.dotted || name.name.is_empty() {
            continue;
        }
        if cx.program.def(def).member_named(&name.name).is_some() {
            continue;
        }
        let at = At::new(file, name.span);
        let facts = types::pin_facts(cx, file, Some(row.kind), &row.facts);
        let mut member = Member::new(name.name.clone(), Ty::Pin, Origin::PinRow(at));
        member.pin = Some(facts);
        let d = &mut cx.program.defs[def.index()];
        let id = MemberId::new(d.members.len());
        d.members.push(member);
        cx.members.by_at.insert((at.file, at.span.start), id);
        pending[def.index()].push(Pending::Row(id, &row.facts));
    }
    state[def.index()] = State::Done;
}

// ---------------------------------------------------------------------------------------------
// Step 4: inherited types, DC terminals
// ---------------------------------------------------------------------------------------------

/// Copies each inherited member's type and pin facts again from its generic, now that the
/// generic's places are resolved.
fn refresh(cx: &mut Cx, def: DefId, done: &mut [bool]) {
    if done[def.index()] {
        return;
    }
    done[def.index()] = true;
    for mi in 0..cx.program.def(def).members.len() {
        let Origin::Inherited { from, member } = cx.program.def(def).members[mi].origin else {
            continue;
        };
        refresh(cx, from, done);
        let src = cx.program.member(from, member);
        let (ty, pin) = (src.ty.clone(), src.pin.clone());
        let m = &mut cx.program.defs[def.index()].members[mi];
        m.ty = ty;
        m.pin = pin;
    }
}

/// Each definition's raw DC terminals: its own first `dc` statement's, else those of the
/// first generic it provides that has some.
fn dc_terminals(asts: &Asts, cx: &mut Cx) {
    for i in 0..cx.program.defs.len() {
        let def = DefId::new(i);
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        let Some(d) = asts.definition(item) else {
            continue;
        };
        let Some(dc) = d.body.stmts.iter().find_map(|s| match &s.kind {
            StmtKind::Dc(dc) => Some(dc),
            _ => None,
        }) else {
            continue;
        };
        let Some((element, _)) = builtins::dc_element(&dc.element.name) else {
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
        let mut terminals = Vec::new();
        for name in builtins::terminals(element) {
            let Some(op) = dc.operands.iter().find(|o| o.name.name == *name) else {
                continue;
            };
            let ast::ExprKind::Path(path) = &op.value.kind else {
                continue;
            };
            if let Some(place) = paths::resolve_quiet(&mut lw, path) {
                terminals.push(place);
            }
        }
        let at = lw.at(dc.span);
        cx.program.defs[i].dc_terminals = Some(DcTerminals {
            from: def,
            element,
            terminals,
            at,
        });
    }
    let found: Vec<Option<DcTerminals>> = (0..cx.program.defs.len())
        .map(|i| provided_dc(&cx.program, DefId::new(i), &mut BTreeSet::new()))
        .collect();
    for (d, t) in cx.program.defs.iter_mut().zip(found) {
        d.dc_terminals = t;
    }
}

/// A definition's own raw DC terminals, else the first of the generics it provides that has
/// some, depth first in the order written, however far up and wherever they are written.
fn provided_dc(program: &Program, def: DefId, seen: &mut BTreeSet<DefId>) -> Option<DcTerminals> {
    if !seen.insert(def) {
        return None;
    }
    let d = program.def(def);
    if let Some(t) = &d.dc_terminals {
        return Some(t.clone());
    }
    d.provides
        .iter()
        .find_map(|&g| provided_dc(program, g, seen))
}

// ---------------------------------------------------------------------------------------------
// Lowering a declaration
// ---------------------------------------------------------------------------------------------

/// `.name: Type { ... }`: a `Stmt::Decl` of the member `run` declared, with its block, whose
/// dotted paths start at the new member (a group's: at each member; open question 1). A
/// declaration in a use's block is an error (02 4.2); one `run` declared no member for
/// (twice, in a `for` or a `case`) lowers to nothing, its error reported by its area.
pub(crate) fn lower_decl(
    lw: &mut Lower<'_>,
    stmt: &ast::Decl,
    _doc: Option<&ast::Doc>,
    out: &mut Vec<Stmt>,
) {
    if lw.scope.depth() > 1 {
        if let (Some(owner), Some(ty)) = (lw.scope.block_name(), lw.scope.self_ty())
            && !matches!(ty, Ty::Error)
        {
            let shown = match lw.def {
                Some(d) => display::ty_in(&lw.cx.program, d, ty),
                None => display::ty(&lw.cx.program, ty),
            };
            let message = format!(
                "a use cannot add members to `{shown}`; declare `.{}` in this block, beside `{owner}`",
                stmt.name.name
            );
            lw.cx.report(Diagnostic::error(
                USE_ADDS_MEMBER,
                lw.at(stmt.name.span),
                message,
            ));
        }
        return;
    }
    let Some(def) = lw.def else {
        return;
    };
    let Some(member) = declared_at(lw.cx, lw.at(stmt.name.span)) else {
        return;
    };
    if let ast::TypeKind::Offer(path) = &stmt.ty.kind {
        offers::takes(lw, path);
    }
    let mut block = Vec::new();
    if let Some(b) = &stmt.block {
        let self_ty = match &lw.cx.program.member(def, member).ty {
            Ty::Group { elem, .. } => (**elem).clone(),
            t => t.clone(),
        };
        lw.scope.push_block(self_ty, format!(".{}", stmt.name.name));
        body::lower_block(lw, b, &mut block);
        lw.scope.pop_block();
    }
    out.push(Stmt::Decl { member, block });
}
