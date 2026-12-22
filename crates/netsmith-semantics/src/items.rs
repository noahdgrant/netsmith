//! The items of every module (page 13, 4.1.2; 06 2): its definitions, enums and functions,
//! into the program, with their names unique in the module. Also the walk over every name a
//! source writes ([`Visitor`]), which the imports and the naming case read.

use std::collections::BTreeMap;

use netsmith_syntax::ast::{
    self, Block, ChainLink, ElseBranch, EnumMemberKind, Expr, ExprKind, Ident, ItemKind,
    OfferPlacement, OrderBody, Path, PathSegment, PinFact, Stmt, StmtKind, Text, TextPart, Type,
    TypeKind,
};

use crate::check::{AstRef, Asts, Cx};
use crate::diag::{self, Diagnostic};
use crate::ids::{DefId, EnumId, FnId, ModuleId};
use crate::imports::Named;
use crate::ir::{Def, Enum, Function, Module, Ty};
use crate::source::{At, FileId, ModulePath};

/// A name defined twice in one module (13 4.1.2, 06 2).
pub const DEFINED_TWICE: &str = "13-defined-twice";

/// The names of every module, for the imports and the passes after them. A [`ModuleId`] is
/// the index of the module in `Asts::modules` and in `Program::modules` alike.
#[derive(Debug, Default)]
pub(crate) struct Items {
    modules: Vec<ModuleItems>,
    by_path: BTreeMap<ModulePath, ModuleId>,
    by_file: BTreeMap<FileId, ModuleId>,
}

/// The names one module defines, each with the place of its name.
#[derive(Debug, Default)]
pub(crate) struct ModuleItems {
    pub names: BTreeMap<String, (Named, At)>,
}

impl Items {
    pub fn module(&self, path: &ModulePath) -> Option<ModuleId> {
        self.by_path.get(path).copied()
    }

    pub fn module_of_file(&self, file: FileId) -> Option<ModuleId> {
        self.by_file.get(&file).copied()
    }

    /// What `name` is in `module`, when the module defines it.
    pub fn defined(&self, module: ModuleId, name: &str) -> Option<(Named, At)> {
        self.modules.get(module.index())?.names.get(name).copied()
    }

    /// The names `module` defines, in order.
    pub fn names(&self, module: ModuleId) -> impl Iterator<Item = &str> {
        self.modules
            .get(module.index())
            .into_iter()
            .flat_map(|m| m.names.keys().map(String::as_str))
    }

    /// Every module's path, in order.
    pub fn paths(&self) -> impl Iterator<Item = &ModulePath> {
        self.by_path.keys()
    }

    /// The modules that define `name`, in the order of their paths.
    pub fn defining(&self, name: &str) -> impl Iterator<Item = (&ModulePath, Named)> {
        self.by_path.iter().filter_map(move |(path, &m)| {
            self.modules[m.index()]
                .names
                .get(name)
                .map(|&(named, _)| (path, named))
        })
    }
}

/// Collects every module into `Program::modules` and every item into `Program::defs`, `enums`
/// and `fns`, filling `Cx::def_items`, `enum_items` and `fn_items` alongside.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    // The built-ins installed before this pass have no item.
    cx.def_items.resize(cx.program.defs.len(), None);
    cx.enum_items.resize(cx.program.enums.len(), None);
    for (index, parsed) in asts.modules.iter().enumerate() {
        let module = ModuleId::new(index);
        let file = parsed.file;
        let mut items = ModuleItems::default();
        let mut entry = Module {
            path: parsed.path.clone(),
            file,
            doc: parsed.ast.doc.as_ref().map(|d| d.text.clone()),
            defs: Vec::new(),
            enums: Vec::new(),
            fns: Vec::new(),
        };
        for (i, item) in parsed.ast.items.iter().enumerate() {
            let r = AstRef {
                module: index,
                item: i,
            };
            let doc = item.doc.as_ref().map(|d| d.text.clone());
            let (name, named) = match &item.kind {
                ItemKind::Definition(d) => {
                    let id = DefId::new(cx.program.defs.len());
                    let mut def = Def::new(
                        d.name.name.clone(),
                        d.kind,
                        Some(module),
                        At::new(file, d.name.span),
                    );
                    def.doc = doc;
                    cx.program.defs.push(def);
                    cx.def_items.push(Some(r));
                    entry.defs.push(id);
                    (&d.name, Named::Def(id))
                }
                ItemKind::Enum(e) => {
                    let id = EnumId::new(cx.program.enums.len());
                    cx.program.enums.push(Enum {
                        name: e.name.name.clone(),
                        module: Some(module),
                        at: At::new(file, e.name.span),
                        doc,
                        fields: Vec::new(),
                        variants: Vec::new(),
                    });
                    cx.enum_items.push(Some(r));
                    entry.enums.push(id);
                    (&e.name, Named::Enum(id))
                }
                ItemKind::Fn(f) => {
                    let id = FnId::new(cx.program.fns.len());
                    cx.program.fns.push(Function {
                        name: f.name.name.clone(),
                        module,
                        at: At::new(file, f.name.span),
                        doc,
                        binders: Vec::new(),
                        ret: Ty::Error,
                        body: None,
                    });
                    cx.fn_items.push(r);
                    entry.fns.push(id);
                    (&f.name, Named::Fn(id))
                }
                ItemKind::Import(_) | ItemKind::Error => continue,
            };
            if name.name.is_empty() {
                continue;
            }
            let at = At::new(file, name.span);
            if let Some(&(_, first)) = items.names.get(&name.name) {
                let line = diag::line_of(&cx.sources, first);
                cx.report(
                    Diagnostic::error(
                        DEFINED_TWICE,
                        at,
                        format!(
                            "`{}` is already defined in this file (line {line})",
                            name.name
                        ),
                    )
                    .with_related(first, "the first"),
                );
            } else {
                items.names.insert(name.name.clone(), (named, at));
            }
        }
        cx.items.modules.push(items);
        cx.items.by_path.insert(parsed.path.clone(), module);
        cx.items.by_file.insert(file, module);
        cx.program.modules.push(entry);
    }
}

// ---------------------------------------------------------------------------------------------
// The walk over every name written
// ---------------------------------------------------------------------------------------------

/// A name a source declares that is not a member: what the naming case reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Declared {
    /// A name bound by a `for` or an aggregate.
    Binder,
    /// `check name: ...`
    Check,
    /// `case name { }`
    Case,
}

/// What a walk over a source is told of. Every method does nothing unless it is written.
pub(crate) trait Visitor {
    /// A type's name, where a type is written: in a declaration, a type argument, `{E}`, an
    /// enum's name before `::`, a type given to a question.
    fn type_name(&mut self, _name: &Ident) {}
    /// A name declared that is not a member, a type or a function.
    fn declared(&mut self, _what: Declared, _name: &Ident) {}
}

/// Walks every item of a file but its imports and the heads of its definitions (their
/// parameters and `provides`, which the caller reads itself).
pub(crate) fn walk_item(v: &mut impl Visitor, item: &ast::Item) {
    match &item.kind {
        ItemKind::Definition(d) => walk_block(v, &d.body),
        ItemKind::Enum(e) => {
            for m in &e.members {
                match &m.kind {
                    EnumMemberKind::Field(d) => {
                        walk_type(v, &d.ty);
                        if let Some(b) = &d.block {
                            walk_block(v, b);
                        }
                    }
                    EnumMemberKind::Variant { block, .. } => {
                        if let Some(b) = block {
                            walk_block(v, b);
                        }
                    }
                    EnumMemberKind::Error => {}
                }
            }
        }
        ItemKind::Fn(f) => {
            for p in &f.params {
                walk_type(v, &p.ty);
            }
            walk_type(v, &f.ret);
            walk_expr(v, &f.body);
        }
        ItemKind::Import(_) | ItemKind::Error => {}
    }
}

pub(crate) fn walk_block(v: &mut impl Visitor, b: &Block) {
    for s in &b.stmts {
        walk_stmt(v, s);
    }
}

fn walk_stmt(v: &mut impl Visitor, s: &Stmt) {
    match &s.kind {
        StmtKind::Decl(d) => {
            walk_type(v, &d.ty);
            if let Some(b) = &d.block {
                walk_block(v, b);
            }
        }
        StmtKind::Relation(r) => {
            walk_expr(v, &r.left);
            walk_expr(v, &r.right);
        }
        StmtKind::Join(j) => {
            walk_expr(v, &j.left);
            walk_expr(v, &j.right);
            if let Some(m) = &j.map {
                for p in &m.pairs {
                    walk_path(v, &p.left);
                    walk_path(v, &p.right);
                }
            }
            if let Some(e) = &j.except {
                for p in &e.members {
                    walk_path(v, p);
                }
            }
        }
        StmtKind::Chain(c) => {
            for link in &c.links {
                match link {
                    ChainLink::Expr(e) => walk_expr(v, e),
                    ChainLink::Inline { ty, block, .. } => {
                        walk_type(v, ty);
                        if let Some(b) = block {
                            walk_block(v, b);
                        }
                    }
                }
            }
        }
        StmtKind::Check(c) => {
            if let Some(name) = &c.name {
                v.declared(Declared::Check, name);
            }
            walk_expr(v, &c.cond);
            walk_text(v, &c.message);
        }
        StmtKind::Accept(a) => {
            walk_path(v, &a.path);
            walk_text(v, &a.reason);
        }
        StmtKind::If(i) => walk_if(v, i),
        StmtKind::Match(m) => {
            walk_expr(v, &m.scrutinee);
            for arm in &m.arms {
                walk_expr(v, &arm.pattern);
                walk_block(v, &arm.block);
            }
        }
        StmtKind::For(f) => {
            v.declared(Declared::Binder, &f.binder);
            walk_expr(v, &f.set);
            walk_block(v, &f.body);
        }
        StmtKind::Case(c) => {
            v.declared(Declared::Case, &c.name);
            walk_block(v, &c.body);
        }
        StmtKind::Unused(u) => {
            for p in &u.paths {
                walk_path(v, p);
            }
        }
        StmtKind::Pins(t) => {
            for row in &t.rows {
                walk_path(v, &row.pin);
                walk_facts(v, &row.facts);
            }
        }
        StmtKind::Order(o) => {
            for c in &o.columns {
                walk_path(v, c);
            }
            if let OrderBody::Rows(rows) = &o.body {
                for row in rows {
                    for cell in &row.cells {
                        walk_expr(v, cell);
                    }
                }
            }
        }
        StmtKind::Offer(o) => {
            walk_type(v, &o.ty);
            if let Some(b) = &o.block {
                walk_block(v, b);
            }
            if let OfferPlacement::Lines(lines) = &o.placement {
                for line in lines {
                    walk_path(v, &line.line);
                    for p in &line.pins {
                        walk_path(v, p);
                    }
                }
            }
        }
        StmtKind::Dc(d) => {
            for op in &d.operands {
                walk_expr(v, &op.value);
            }
        }
        StmtKind::Support(s) => walk_block(v, &s.body),
        StmtKind::Expr(e) => walk_expr(v, e),
        StmtKind::Error => {}
    }
}

fn walk_if(v: &mut impl Visitor, i: &ast::IfStmt) {
    walk_expr(v, &i.cond);
    walk_block(v, &i.then_block);
    match &i.else_branch {
        Some(ElseBranch::If(next)) => walk_if(v, next),
        Some(ElseBranch::Block(b)) => walk_block(v, b),
        None => {}
    }
}

fn walk_facts(v: &mut impl Visitor, facts: &[PinFact]) {
    for f in facts {
        match f {
            PinFact::AbsMin(e) | PinFact::AbsMax(e) => walk_expr(v, e),
            PinFact::From(p) => walk_path(v, p),
            PinFact::MayFloat(_) | PinFact::MustJoin(_) => {}
        }
    }
}

pub(crate) fn walk_type(v: &mut impl Visitor, t: &Type) {
    match &t.kind {
        TypeKind::Named { name, args } => {
            v.type_name(name);
            for a in args {
                walk_type(v, a);
            }
        }
        TypeKind::Set(name) => v.type_name(name),
        TypeKind::Pin { facts, .. } => walk_facts(v, facts),
        TypeKind::Group { count, elem } => {
            walk_expr(v, count);
            walk_type(v, elem);
        }
        TypeKind::Curve { y, x } => {
            walk_type(v, y);
            walk_type(v, x);
        }
        TypeKind::Offer(p) => walk_path(v, p),
        TypeKind::Unit(_) | TypeKind::Error => {}
    }
}

fn walk_path(v: &mut impl Visitor, p: &Path) {
    for seg in &p.segments {
        if let PathSegment::Index(e) = seg {
            walk_expr(v, e);
        }
    }
}

fn walk_text(v: &mut impl Visitor, t: &Text) {
    for part in &t.parts {
        if let TextPart::Interp(e) = part {
            walk_expr(v, e);
        }
    }
}

fn walk_expr(v: &mut impl Visitor, e: &Expr) {
    match &e.kind {
        ExprKind::Quantity(_) | ExprKind::Bool(_) | ExprKind::Error => {}
        ExprKind::Text(t) => walk_text(v, t),
        ExprKind::Path(p) => walk_path(v, p),
        ExprKind::TypeName(name) => v.type_name(name),
        ExprKind::Variant { enum_name, .. } | ExprKind::VariantSet { enum_name, .. } => {
            v.type_name(enum_name)
        }
        ExprKind::Set(items) => {
            for i in items {
                walk_expr(v, i);
            }
        }
        ExprKind::Curve { points, .. } => {
            for p in points {
                walk_expr(v, &p.x);
                walk_expr(v, &p.y);
            }
        }
        ExprKind::Unary { operand, .. } => walk_expr(v, operand),
        ExprKind::Binary { left, right, .. } => {
            walk_expr(v, left);
            walk_expr(v, right);
        }
        ExprKind::Range { low, high } => {
            for end in [low, high].into_iter().flatten() {
                walk_expr(v, end);
            }
        }
        ExprKind::Tolerance { value, tolerance } => {
            walk_expr(v, value);
            walk_expr(v, tolerance);
        }
        ExprKind::Call { args, .. } => {
            for a in args {
                walk_expr(v, a);
            }
        }
        ExprKind::Aggregate(a) => {
            v.declared(Declared::Binder, &a.binder);
            walk_expr(v, &a.set);
            if let Some(f) = &a.filter {
                walk_expr(v, f);
            }
            walk_expr(v, &a.body);
        }
        ExprKind::Apply { callee, args } => {
            walk_expr(v, callee);
            for a in args {
                walk_expr(v, a);
            }
        }
        ExprKind::Field { base, .. } => walk_expr(v, base),
        ExprKind::Index { base, index } => {
            walk_expr(v, base);
            walk_expr(v, index);
        }
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => {
            walk_expr(v, cond);
            walk_expr(v, then);
            walk_expr(v, otherwise);
        }
        ExprKind::Match { scrutinee, arms } => {
            walk_expr(v, scrutinee);
            for arm in arms {
                walk_expr(v, &arm.pattern);
                walk_expr(v, &arm.value);
            }
        }
        ExprKind::Paren(inner) => walk_expr(v, inner),
    }
}
