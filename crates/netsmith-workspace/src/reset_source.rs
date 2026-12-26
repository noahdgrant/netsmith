//! Go to definition, the hover card and the outline on the reset road (switch plan E): the
//! name under the cursor is found in `netsmith-syntax`'s tree of the file, and what it means
//! is read from the program `netsmith-semantics` checks, so a type, a member, a variant or a
//! bound name goes where the checker says it is.
//!
//! - **One check** of the file's source set ([`Program::check`]): std, the project's `src/`,
//!   its dependencies, and the file with the text the editor holds. A check with errors still
//!   has a program, so a file that does not check yet still finds what resolves.
//! - **A type name** is looked for in the definition's type parameters, then in the file's
//!   own module, then in what it imports.
//! - **A path** starts at the block it is written in (`.a.b`), or at a bound name or a member
//!   of an enclosing block (`c.x`), and each step goes into the type of the member before it.
//!   The block of a declaration (`.r: Resistor { ... }`) is a block of its type.
//! - **A file name** in a place is the editor's: the checker's name of a file of the tree is
//!   the editor's path of it, or, for a file in no project, its folder and name.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use netsmith_editor::api::{Def as OutlineDef, DefChild, Location};
use netsmith_semantics::{
    At, Checked, FileId, ModulePath, SourceSet,
    ids::{DefId, EnumId, FnId, MemberId},
    ir::{DefKind, Origin, Program as Ir, Ty},
};
use netsmith_syntax::{
    Span,
    ast::{
        Block, ChainLink, Definition, ElseBranch, Expr, ExprKind, File, Ident, Item, ItemKind,
        OfferPlacement, OrderBody, Path, PathSegment, PinFact, Stmt, StmtKind, TextPart, Type,
        TypeKind,
    },
};

/// What go to definition found: where the definition is, its signature and its doc.
pub struct Found {
    pub at: Location,
    /// `module LdoStage { .vin: Rail .vout: Rail ... }`, or `.vin: Rail` for a member.
    pub signature: Option<String>,
    /// The `///` lines above it (the `//!` lines of a module's file for an imported
    /// module), joined with newlines.
    pub doc: Option<String>,
}

/// The most members a signature names before it says `...`.
const SIGNATURE_MEMBERS: usize = 6;

/// A checked source set, with the editor's name of each of its files.
pub struct Program {
    checked: Checked,
    /// The editor's path of each file, by [`FileId`]: `None` for one the tree does not list.
    names: Vec<Option<String>>,
    parsed: RefCell<HashMap<FileId, Rc<File>>>,
}

impl Program {
    /// Checks `set` with the reset road's options. `name` gives the editor's path of a file
    /// from the checker's name of it.
    pub fn check(set: &SourceSet, name: impl Fn(&str) -> Option<String>) -> Program {
        let checked = netsmith_semantics::check(set, &netsmith_pipeline::reset::options());
        let names = (0..checked.sources.len())
            .map(|i| name(checked.sources.name(FileId(i as u32))))
            .collect();
        Program {
            checked,
            names,
            parsed: RefCell::new(HashMap::new()),
        }
    }

    fn ir(&self) -> &Ir {
        &self.checked.program
    }

    /// The file the editor calls `path`.
    pub fn file_of(&self, path: &str) -> Option<FileId> {
        self.names
            .iter()
            .position(|n| n.as_deref() == Some(path))
            .map(|i| FileId(i as u32))
    }

    /// The module whose file is `file`.
    fn module_of(&self, file: FileId) -> Option<&netsmith_semantics::ir::Module> {
        self.ir().modules.iter().find(|m| m.file == file)
    }

    /// The tree of `file` as it was checked.
    fn tree(&self, file: FileId) -> Rc<File> {
        self.parsed
            .borrow_mut()
            .entry(file)
            .or_insert_with(|| {
                Rc::new(netsmith_syntax::parse_file(self.checked.sources.text(file)).0)
            })
            .clone()
    }

    fn location(&self, at: At) -> Option<Location> {
        if at.file == FileId::BUILTIN {
            return None;
        }
        let file = self
            .names
            .get(at.file.index())
            .cloned()
            .flatten()
            .unwrap_or_else(|| self.checked.sources.name(at.file).to_string());
        Some(location_in(
            file,
            self.checked.sources.text(at.file),
            at.span,
        ))
    }

    /// The definition `file` defines whose name is at `name`.
    fn def_at(&self, file: FileId, name: Span) -> Option<DefId> {
        (0..self.ir().defs.len())
            .map(DefId::new)
            .find(|&d| self.ir().def(d).at == At::new(file, name))
    }

    fn found_def(&self, id: DefId) -> Option<Found> {
        let def = self.ir().def(id);
        Some(Found {
            at: self.location(def.at)?,
            signature: Some(self.def_signature(id)),
            doc: doc_text(def.doc.as_deref()),
        })
    }

    fn found_member(&self, def: DefId, member: MemberId) -> Option<Found> {
        let (def, member) = declarer(self.ir(), def, member);
        let m = self.ir().member(def, member);
        let at = match m.origin {
            Origin::Declared(at) | Origin::PinRow(at) | Origin::Offer(at) => at,
            Origin::Inherited { .. } | Origin::BuiltIn => return None,
        };
        Some(Found {
            at: self.location(at)?,
            signature: Some(self.member_signature(def, member)),
            doc: doc_text(m.doc.as_deref()),
        })
    }

    fn found_enum(&self, id: EnumId, variant: Option<&str>) -> Option<Found> {
        let e = self.ir().enum_(id);
        if let Some(name) = variant {
            let v = e.variants.iter().find(|v| v.name == name)?;
            return Some(Found {
                at: self.location(v.at)?,
                signature: Some(format!("{}::{}", e.name, v.name)),
                doc: doc_text(v.doc.as_deref()),
            });
        }
        let names: Vec<&str> = e.variants.iter().map(|v| v.name.as_str()).collect();
        let mut signature = format!(
            "enum {} {{ {}",
            e.name,
            names[..names.len().min(SIGNATURE_MEMBERS)].join(", ")
        );
        if names.len() > SIGNATURE_MEMBERS {
            signature.push_str(", ...");
        }
        signature.push_str(" }");
        Some(Found {
            at: self.location(e.at)?,
            signature: Some(signature),
            doc: doc_text(e.doc.as_deref()),
        })
    }

    fn found_fn(&self, id: FnId) -> Option<Found> {
        let f = self.ir().function(id);
        let params: Vec<String> = f
            .binders
            .iter()
            .filter(|b| b.kind == netsmith_semantics::ir::BinderKind::Parameter)
            .map(|b| {
                format!(
                    "{}: {}",
                    b.name,
                    netsmith_semantics::display::ty(self.ir(), &b.ty)
                )
            })
            .collect();
        Some(Found {
            at: self.location(f.at)?,
            signature: Some(format!(
                "fn {}({}): {}",
                f.name,
                params.join(", "),
                netsmith_semantics::display::ty(self.ir(), &f.ret)
            )),
            doc: doc_text(f.doc.as_deref()),
        })
    }

    /// `.vin: Rail`, `.r: Resistor optional`.
    fn member_signature(&self, def: DefId, member: MemberId) -> String {
        let m = self.ir().member(def, member);
        format!(
            ".{}: {}{}",
            m.name,
            netsmith_semantics::display::ty_in(self.ir(), def, &m.ty),
            if m.optional { " optional" } else { "" }
        )
    }

    /// Whether the member is one of the definition's interface: a pin or an interface (a port),
    /// or of a generic that interfaces provide (a process).
    fn is_port(&self, def: DefId, member: MemberId) -> bool {
        if netsmith_semantics::query::is_port(self.ir(), def, member) {
            return true;
        }
        let Some(ty) = def_of(self.ir(), def, &self.ir().member(def, member).ty) else {
            return false;
        };
        let ty_def = self.ir().def(ty);
        ty_def.kind == DefKind::Generic
            && self
                .ir()
                .providers
                .of(ty)
                .iter()
                .any(|&p| self.ir().def(p).kind == DefKind::Interface)
    }

    /// `module LdoStage { .vin: Rail .vout: Rail ... }`: the definition's ports (or, for an
    /// interface, a part, or a definition with none, its members) in the order declared, six
    /// at most, then `...` if it says anything more.
    fn def_signature(&self, id: DefId) -> String {
        let def = self.ir().def(id);
        let members: Vec<MemberId> = (0..def.members.len())
            .map(MemberId::new)
            .filter(|&m| {
                let member = self.ir().member(id, m);
                member.origin != Origin::BuiltIn && !member.support
            })
            .collect();
        let ports: Vec<MemberId> = members
            .iter()
            .copied()
            .filter(|&m| self.is_port(id, m))
            .collect();
        let shown = if ports.is_empty() || matches!(def.kind, DefKind::Interface | DefKind::Part) {
            members.clone()
        } else {
            ports
        };
        let mut out = format!("{} {}", def.kind.word(), def.name);
        let says_more = !def.body.is_empty()
            || !def.pins.is_empty()
            || def.order.is_some()
            || !def.checks.is_empty()
            || !def.dc.is_empty()
            || !def.cases.is_empty()
            || def.support.is_some();
        if members.is_empty() && !says_more {
            out.push_str(" {}");
            return out;
        }
        out.push_str(" {");
        for &m in shown.iter().take(SIGNATURE_MEMBERS) {
            out.push(' ');
            out.push_str(&self.member_signature(id, m));
        }
        if says_more || members.len() > shown.len().min(SIGNATURE_MEMBERS) {
            out.push_str(" ...");
        }
        out.push_str(" }");
        out
    }

    /// What `name`, a type written in `module`'s file (inside the definition `inside`, if it
    /// is in one), means.
    fn resolve_type(&self, file: FileId, inside: Option<DefId>, name: &str) -> Option<Named> {
        if let Some(def) = inside
            && let Some(p) = self.ir().def(def).params.iter().find(|p| p.name == name)
        {
            return Some(Named::Param(p.at));
        }
        let module = self.module_of(file)?;
        if let Some(found) = self.named_in(&module.path, name) {
            return Some(found);
        }
        let tree = self.tree(file);
        for item in &tree.items {
            let ItemKind::Import(import) = &item.kind else {
                continue;
            };
            if import.names.iter().any(|n| n.name == name) {
                return self.named_in(&module_path(&import.module), name);
            }
        }
        None
    }

    /// The definition, enum or function `name` of the module `path`.
    fn named_in(&self, path: &ModulePath, name: &str) -> Option<Named> {
        let module = self.ir().modules.iter().find(|m| &m.path == path)?;
        let ir = self.ir();
        if let Some(&d) = module.defs.iter().find(|&&d| ir.def(d).name == name) {
            return Some(Named::Def(d));
        }
        if let Some(&e) = module.enums.iter().find(|&&e| ir.enum_(e).name == name) {
            return Some(Named::Enum(e));
        }
        module
            .fns
            .iter()
            .find(|&&f| ir.function(f).name == name)
            .map(|&f| Named::Fn(f))
    }

    fn found_named(&self, named: Named) -> Option<Found> {
        match named {
            Named::Def(d) => self.found_def(d),
            Named::Enum(e) => self.found_enum(e, None),
            Named::Fn(f) => self.found_fn(f),
            Named::Param(at) => Some(Found {
                at: self.location(at)?,
                signature: None,
                doc: None,
            }),
        }
    }

    /// The module of the file `file` at its first line, with its `//!` lines.
    fn found_module(&self, path: &ModulePath) -> Option<Found> {
        let module = self.ir().modules.iter().find(|m| &m.path == path)?;
        Some(Found {
            at: self.location(At::new(module.file, Span::new(0, 0)))?,
            signature: None,
            doc: doc_text(module.doc.as_deref()),
        })
    }
}

/// What a type name means.
#[derive(Debug, Clone, Copy)]
enum Named {
    Def(DefId),
    Enum(EnumId),
    Fn(FnId),
    /// A type parameter of the definition it is written in.
    Param(At),
}

/// The generic member a provider's member is inherited from, back to the one declared.
fn declarer(program: &Ir, def: DefId, member: MemberId) -> (DefId, MemberId) {
    match program.member(def, member).origin {
        Origin::Inherited { from, member } => declarer(program, from, member),
        _ => (def, member),
    }
}

/// The definition whose members a value of `ty`, written in `ctx`, has: through a group, an
/// optional or a set, and a type parameter's bound.
fn def_of(program: &Ir, ctx: DefId, ty: &Ty) -> Option<DefId> {
    match ty {
        Ty::Inst { def, .. } | Ty::PartPin(def) => Some(*def),
        Ty::Param(p) => program.def(ctx).params.get(p.index())?.bound,
        Ty::Group { elem, .. } | Ty::Optional(elem) | Ty::Set(elem) => def_of(program, ctx, elem),
        _ => None,
    }
}

/// The kind of definition (or `enum`) a member's type is, as the outline names it.
fn kind_of(program: &Ir, ctx: DefId, ty: &Ty) -> Option<String> {
    match ty {
        Ty::Enum(_) | Ty::EnumSet(_) => Some("enum".to_string()),
        Ty::Group { elem, .. } | Ty::Optional(elem) | Ty::Set(elem) => kind_of(program, ctx, elem),
        Ty::Curve { .. } => None,
        t => def_of(program, ctx, t).map(|d| program.def(d).kind.word().to_string()),
    }
}

fn module_path(segments: &[Ident]) -> ModulePath {
    ModulePath(segments.iter().map(|s| s.name.clone()).collect())
}

/// The doc comment's lines, each trimmed, or `None` for none.
fn doc_text(doc: Option<&str>) -> Option<String> {
    let text = doc?.lines().map(str::trim).collect::<Vec<_>>().join("\n");
    (!text.trim().is_empty()).then_some(text)
}

/// `span` of `text`, the file the editor calls `file`, as 1-based lines and columns in
/// characters.
fn location_in(file: String, text: &str, span: Span) -> Location {
    let position = |offset: usize| {
        let before = &text[..netsmith_lang::floor_boundary(text, offset.min(text.len()))];
        (
            before.matches('\n').count() as u32 + 1,
            before.rsplit('\n').next().map_or(0, |l| l.chars().count()) as u32 + 1,
        )
    };
    let (line, column) = position(span.start);
    let (end_line, end_column) = position(span.end);
    Location {
        file,
        line,
        column,
        end_line,
        end_column,
    }
}

// ---------------------------------------------------------------------------------------------
// Go to definition
// ---------------------------------------------------------------------------------------------

/// What the cursor is on.
enum Hit<'a> {
    /// A type, an enum or a function by its name, written in the definition `inside`.
    Type {
        name: &'a str,
        inside: Option<DefId>,
    },
    /// The variant of an enum named by its type: `Color::Red`.
    Variant {
        enum_name: &'a str,
        variant: &'a str,
        inside: Option<DefId>,
    },
    /// The member `names[segment]` of a path (a declaration's name is a dotted path of one),
    /// written in the blocks `scopes` (innermost last), with the names bound around it.
    Path {
        dotted: bool,
        names: Vec<&'a Ident>,
        segment: usize,
        scopes: Vec<Option<DefId>>,
        bound: Vec<&'a Ident>,
    },
    /// A name where it is bound: a `for`'s, an aggregate's.
    Binder(&'a Ident),
    /// A module of an import: its path up to the segment the cursor is on.
    Module(ModulePath),
    /// The name of a definition where it is defined.
    Def(DefId),
}

/// Walks one definition's body to the thing at `byte`.
struct Finder<'a> {
    program: &'a Program,
    byte: usize,
    def: Option<DefId>,
    scopes: Vec<Option<DefId>>,
    bound: Vec<&'a Ident>,
    hit: Option<Hit<'a>>,
}

fn contains(span: Span, byte: usize) -> bool {
    span.start <= byte && byte < span.end.max(span.start + 1)
}

impl<'a> Finder<'a> {
    fn found(&self) -> bool {
        self.hit.is_some()
    }

    /// The definition a member `name` of the innermost scope has as its type.
    fn member_type(&self, name: &str) -> Option<DefId> {
        let scope = (*self.scopes.last()?)?;
        let ir = self.program.ir();
        let m = ir.def(scope).member_named(name)?;
        def_of(ir, scope, &ir.member(scope, m).ty)
    }

    fn block(&mut self, block: &'a Block) {
        if !contains(block.span, self.byte) {
            return;
        }
        for stmt in &block.stmts {
            if self.found() {
                return;
            }
            if contains(stmt.span, self.byte) {
                self.stmt(stmt);
            }
        }
    }

    /// A block about a member of the innermost scope whose type is `ty`.
    fn block_of(&mut self, ty: Option<DefId>, block: &'a Block) {
        self.scopes.push(ty);
        self.block(block);
        self.scopes.pop();
    }

    fn stmt(&mut self, stmt: &'a Stmt) {
        match &stmt.kind {
            StmtKind::Decl(d) => {
                if contains(d.name.span, self.byte) {
                    self.name(&d.name);
                    return;
                }
                self.ty(&d.ty);
                if let Some(block) = &d.block {
                    let ty = self.member_type(&d.name.name);
                    self.block_of(ty, block);
                }
            }
            StmtKind::Relation(r) => {
                self.expr(&r.left);
                self.expr(&r.right);
            }
            StmtKind::Join(j) => {
                self.expr(&j.left);
                self.expr(&j.right);
                for pair in j.map.iter().flat_map(|m| &m.pairs) {
                    self.path(&pair.left);
                    self.path(&pair.right);
                }
                for p in j.except.iter().flat_map(|e| &e.members) {
                    self.path(p);
                }
            }
            StmtKind::Chain(c) => {
                for link in &c.links {
                    match link {
                        ChainLink::Expr(e) => self.expr(e),
                        ChainLink::Inline { ty, block, .. } => {
                            self.ty(ty);
                            if let Some(block) = block {
                                self.block_of(None, block);
                            }
                        }
                    }
                }
            }
            StmtKind::Check(c) => {
                self.expr(&c.cond);
                self.text(&c.message.parts);
            }
            StmtKind::Accept(a) => self.path(&a.path),
            StmtKind::If(i) => self.if_stmt(i),
            StmtKind::Match(m) => {
                self.expr(&m.scrutinee);
                for arm in &m.arms {
                    self.expr(&arm.pattern);
                    self.block(&arm.block);
                }
            }
            StmtKind::For(f) => {
                if contains(f.binder.span, self.byte) {
                    self.hit = Some(Hit::Binder(&f.binder));
                    return;
                }
                self.expr(&f.set);
                self.bound.push(&f.binder);
                self.block(&f.body);
                self.bound.pop();
            }
            StmtKind::Case(c) => self.block(&c.body),
            StmtKind::Unused(u) => {
                for p in &u.paths {
                    self.path(p);
                }
            }
            StmtKind::Pins(table) => {
                for row in &table.rows {
                    self.path(&row.pin);
                    for fact in &row.facts {
                        match fact {
                            PinFact::AbsMin(e) | PinFact::AbsMax(e) => self.expr(e),
                            PinFact::From(p) => self.path(p),
                            PinFact::MayFloat(_) | PinFact::MustJoin(_) => {}
                        }
                    }
                }
            }
            StmtKind::Order(o) => {
                for p in &o.columns {
                    self.path(p);
                }
                if let OrderBody::Rows(rows) = &o.body {
                    for row in rows {
                        for cell in &row.cells {
                            self.expr(cell);
                        }
                    }
                }
            }
            StmtKind::Offer(o) => {
                if contains(o.name.span, self.byte) {
                    self.name(&o.name);
                    return;
                }
                self.ty(&o.ty);
                if let Some(block) = &o.block {
                    let ty = self.member_type(&o.name.name);
                    self.block_of(ty, block);
                }
                if let OfferPlacement::Lines(lines) = &o.placement {
                    for line in lines {
                        self.path(&line.line);
                        for p in &line.pins {
                            self.path(p);
                        }
                    }
                }
            }
            StmtKind::Dc(d) => {
                for operand in &d.operands {
                    self.expr(&operand.value);
                }
            }
            StmtKind::Support(s) => self.block(&s.body),
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Error => {}
        }
    }

    fn if_stmt(&mut self, i: &'a netsmith_syntax::ast::IfStmt) {
        self.expr(&i.cond);
        self.block(&i.then_block);
        match &i.else_branch {
            Some(ElseBranch::If(next)) => self.if_stmt(next),
            Some(ElseBranch::Block(block)) => self.block(block),
            None => {}
        }
    }

    fn text(&mut self, parts: &'a [TextPart]) {
        for part in parts {
            if let TextPart::Interp(e) = part {
                self.expr(e);
            }
        }
    }

    /// The name of a member where it is declared: the dotted path of that one member.
    fn name(&mut self, name: &'a Ident) {
        self.hit = Some(Hit::Path {
            dotted: true,
            names: vec![name],
            segment: 0,
            scopes: self.scopes.clone(),
            bound: self.bound.clone(),
        });
    }

    fn path(&mut self, path: &'a Path) {
        if self.found() || !contains(path.span, self.byte) {
            return;
        }
        // An index is no step of its own: the member before it is a group, and its element
        // has the members that follow.
        let names: Vec<&'a Ident> = path
            .segments
            .iter()
            .filter_map(|s| match s {
                PathSegment::Member(id) => Some(id),
                PathSegment::Index(_) => None,
            })
            .collect();
        if let Some(segment) = names.iter().position(|id| contains(id.span, self.byte)) {
            self.hit = Some(Hit::Path {
                dotted: path.dotted,
                names,
                segment,
                scopes: self.scopes.clone(),
                bound: self.bound.clone(),
            });
            return;
        }
        for s in &path.segments {
            if let PathSegment::Index(e) = s {
                self.expr(e);
            }
        }
    }

    fn ty(&mut self, ty: &'a Type) {
        if self.found() || !contains(ty.span, self.byte) {
            return;
        }
        match &ty.kind {
            TypeKind::Named { name, args } => {
                if contains(name.span, self.byte) {
                    self.hit = Some(Hit::Type {
                        name: &name.name,
                        inside: self.def,
                    });
                    return;
                }
                for arg in args {
                    self.ty(arg);
                }
            }
            TypeKind::Set(name) => {
                if contains(name.span, self.byte) {
                    self.hit = Some(Hit::Type {
                        name: &name.name,
                        inside: self.def,
                    });
                }
            }
            TypeKind::Group { count, elem } => {
                self.expr(count);
                self.ty(elem);
            }
            TypeKind::Curve { y, x } => {
                self.ty(y);
                self.ty(x);
            }
            TypeKind::Offer(path) => self.path(path),
            TypeKind::Pin { facts, .. } => {
                for fact in facts {
                    match fact {
                        PinFact::AbsMin(e) | PinFact::AbsMax(e) => self.expr(e),
                        PinFact::From(p) => self.path(p),
                        PinFact::MayFloat(_) | PinFact::MustJoin(_) => {}
                    }
                }
            }
            TypeKind::Unit(_) | TypeKind::Error => {}
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        if self.found() || !contains(e.span, self.byte) {
            return;
        }
        match &e.kind {
            ExprKind::Path(p) => self.path(p),
            ExprKind::TypeName(name) => {
                if contains(name.span, self.byte) {
                    self.hit = Some(Hit::Type {
                        name: &name.name,
                        inside: self.def,
                    });
                }
            }
            ExprKind::Variant { enum_name, variant } => {
                if contains(enum_name.span, self.byte) {
                    self.hit = Some(Hit::Type {
                        name: &enum_name.name,
                        inside: self.def,
                    });
                } else if contains(variant.span, self.byte) {
                    self.hit = Some(Hit::Variant {
                        enum_name: &enum_name.name,
                        variant: &variant.name,
                        inside: self.def,
                    });
                }
            }
            ExprKind::VariantSet {
                enum_name,
                variants,
            } => {
                if contains(enum_name.span, self.byte) {
                    self.hit = Some(Hit::Type {
                        name: &enum_name.name,
                        inside: self.def,
                    });
                } else if let Some(v) = variants.iter().find(|v| contains(v.span, self.byte)) {
                    self.hit = Some(Hit::Variant {
                        enum_name: &enum_name.name,
                        variant: &v.name,
                        inside: self.def,
                    });
                }
            }
            ExprKind::Set(items) => items.iter().for_each(|i| self.expr(i)),
            ExprKind::Curve { points, .. } => {
                for p in points {
                    self.expr(&p.x);
                    self.expr(&p.y);
                }
            }
            ExprKind::Unary { operand, .. } => self.expr(operand),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Range { low, high } => {
                for end in [low, high].into_iter().flatten() {
                    self.expr(end);
                }
            }
            ExprKind::Tolerance { value, tolerance } => {
                self.expr(value);
                self.expr(tolerance);
            }
            ExprKind::Call { name, args } => {
                if contains(name.span, self.byte) {
                    self.hit = Some(Hit::Type {
                        name: &name.name,
                        inside: self.def,
                    });
                    return;
                }
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Aggregate(a) => {
                if contains(a.binder.span, self.byte) {
                    self.hit = Some(Hit::Binder(&a.binder));
                    return;
                }
                self.expr(&a.set);
                self.bound.push(&a.binder);
                if let Some(filter) = &a.filter {
                    self.expr(filter);
                }
                self.expr(&a.body);
                self.bound.pop();
            }
            ExprKind::Apply { callee, args } => {
                self.expr(callee);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                self.expr(then);
                self.expr(otherwise);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.expr(&arm.pattern);
                    self.expr(&arm.value);
                }
            }
            ExprKind::Paren(inner) => self.expr(inner),
            ExprKind::Text(t) => self.text(&t.parts),
            ExprKind::Quantity(_) | ExprKind::Bool(_) | ExprKind::Error => {}
        }
    }
}

/// Where the name at character `offset` (UTF-16 units, as the page counts) of `text`, the file
/// the editor calls `path`, is defined. `program` is the check of its source set with `text`.
pub fn find(program: &Program, path: &str, text: &str, offset: usize) -> Option<Found> {
    let file = program.file_of(path)?;
    let byte = byte_of(text, offset)?;
    let tree = program.tree(file);
    let hit = hit_in(program, file, &tree, byte)?;
    resolve(program, file, hit)
}

fn hit_in<'a>(program: &'a Program, file: FileId, tree: &'a File, byte: usize) -> Option<Hit<'a>> {
    let item = tree.items.iter().find(|i| contains(i.span, byte))?;
    match &item.kind {
        ItemKind::Import(import) => {
            if let Some(n) = import.module.iter().position(|s| contains(s.span, byte)) {
                return Some(Hit::Module(module_path(&import.module[..=n])));
            }
            let name = import.names.iter().find(|n| contains(n.span, byte))?;
            // A name of an import is looked for in its module, not in this file's scope.
            let path = module_path(&import.module);
            let named = program.named_in(&path, &name.name)?;
            match named {
                Named::Def(d) => Some(Hit::Def(d)),
                _ => {
                    // An enum or a function: resolved through the same scope as a use of it.
                    Some(Hit::Type {
                        name: &name.name,
                        inside: None,
                    })
                }
            }
        }
        ItemKind::Definition(d) => {
            let id = program.def_at(file, d.name.span);
            if contains(d.name.span, byte) {
                return id.map(Hit::Def);
            }
            let mut finder = Finder {
                program,
                byte,
                def: id,
                scopes: vec![id],
                bound: Vec::new(),
                hit: None,
            };
            if let Some(p) = d.params.iter().find(|p| contains(p.span, byte)) {
                if contains(p.bound.span, byte) {
                    return Some(Hit::Type {
                        name: &p.bound.name,
                        inside: None,
                    });
                }
                return None;
            }
            if let Some(name) = d.provides.iter().find(|n| contains(n.span, byte)) {
                return Some(Hit::Type {
                    name: &name.name,
                    inside: id,
                });
            }
            finder.block(&d.body);
            finder.hit
        }
        ItemKind::Enum(e) => {
            let mut finder = Finder {
                program,
                byte,
                def: None,
                scopes: vec![None],
                bound: Vec::new(),
                hit: None,
            };
            for member in &e.members {
                if let netsmith_syntax::ast::EnumMemberKind::Field(decl) = &member.kind {
                    finder.ty(&decl.ty);
                }
            }
            finder.hit
        }
        ItemKind::Fn(f) => {
            let mut finder = Finder {
                program,
                byte,
                def: None,
                scopes: vec![None],
                bound: Vec::new(),
                hit: None,
            };
            for p in &f.params {
                finder.ty(&p.ty);
            }
            finder.ty(&f.ret);
            finder.hit
        }
        ItemKind::Error => None,
    }
}

fn resolve(program: &Program, file: FileId, hit: Hit<'_>) -> Option<Found> {
    let ir = program.ir();
    match hit {
        Hit::Def(d) => program.found_def(d),
        Hit::Module(path) => program.found_module(&path),
        Hit::Type { name, inside } => {
            program.found_named(program.resolve_type(file, inside, name)?)
        }
        Hit::Variant {
            enum_name,
            variant,
            inside,
        } => match program.resolve_type(file, inside, enum_name)? {
            Named::Enum(e) => program.found_enum(e, Some(variant)),
            _ => None,
        },
        Hit::Binder(name) => binder_at(program, file, name.span),
        Hit::Path {
            dotted,
            names,
            segment,
            scopes,
            bound,
        } => {
            let first = names.first()?;
            if dotted {
                return walk(program, *scopes.last()?, &names, segment);
            }
            if let Some(binder) = bound.iter().rev().find(|b| b.name == first.name) {
                if segment == 0 {
                    return binder_at(program, file, binder.span);
                }
                let (ctx, ty) = binder_type(program, file, binder.span)?;
                return walk(program, def_of(ir, ctx, &ty), &names[1..], segment - 1);
            }
            // A bare name is a member of an enclosing block, innermost first.
            let at = scopes
                .iter()
                .rev()
                .flatten()
                .copied()
                .find(|&s| ir.def(s).member_named(&first.name).is_some());
            walk(program, at, &names, segment)
        }
    }
}

/// Follows `names` from the members of `at`, and finds the member of segment `segment`.
fn walk(
    program: &Program,
    mut at: Option<DefId>,
    names: &[&Ident],
    segment: usize,
) -> Option<Found> {
    let ir = program.ir();
    for (n, name) in names.iter().enumerate().take(segment + 1) {
        let def = at?;
        let member = ir.def(def).member_named(&name.name)?;
        if n == segment {
            return program.found_member(def, member);
        }
        at = def_of(ir, def, &ir.member(def, member).ty);
    }
    None
}

/// The binder whose name is at `span` of `file`, with the definition it is bound in.
fn binder_type(program: &Program, file: FileId, span: Span) -> Option<(DefId, Ty)> {
    let ir = program.ir();
    let at = At::new(file, span);
    (0..ir.defs.len()).map(DefId::new).find_map(|d| {
        ir.def(d)
            .binders
            .iter()
            .find(|b| b.at == at)
            .map(|b| (d, b.ty.clone()))
    })
}

fn binder_at(program: &Program, file: FileId, span: Span) -> Option<Found> {
    let (def, ty) = binder_type(program, file, span)?;
    let name = span.text(program.checked.sources.text(file));
    Some(Found {
        at: program.location(At::new(file, span))?,
        signature: Some(format!(
            "{name}: {}",
            netsmith_semantics::display::ty_in(program.ir(), def, &ty)
        )),
        doc: None,
    })
}

fn byte_of(text: &str, utf16: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        if units >= utf16 {
            return Some(byte);
        }
        units += c.len_utf16();
    }
    (units >= utf16).then_some(text.len())
}

// ---------------------------------------------------------------------------------------------
// The outline
// ---------------------------------------------------------------------------------------------

/// The 1-based line of the byte `offset` of `text`.
fn line_at(text: &str, offset: usize) -> u32 {
    text.as_bytes()[..netsmith_lang::floor_boundary(text, offset)]
        .iter()
        .filter(|&&b| b == b'\n')
        .count() as u32
        + 1
}

/// The line the last character of `span` is on (`span.end` is one past it).
fn last_line(text: &str, span: Span) -> u32 {
    line_at(text, span.end.saturating_sub(1).max(span.start))
}

/// The definitions, enums and functions of `text`, each with the lines it spans, and a
/// definition's declarations written directly in its body. The kind of a declaration's type
/// is the checker's when `checked` is the file in a check of its source set, else that of a
/// definition of the file itself. A text that does not parse shows what its tree recovered.
pub fn definitions(text: &str, checked: Option<(&Program, FileId)>) -> Vec<OutlineDef> {
    let tree = netsmith_syntax::parse_file(text).0;
    let local = |name: &str| {
        tree.items.iter().find_map(|i| match &i.kind {
            ItemKind::Definition(d) if d.name.name == name => Some(d.kind.word().to_string()),
            ItemKind::Enum(e) if e.name.name == name => Some("enum".to_string()),
            _ => None,
        })
    };
    tree.items
        .iter()
        .filter_map(|item: &Item| {
            let (kind, name, span, def) = match &item.kind {
                ItemKind::Definition(d) => (d.kind.word(), &d.name, d.span, Some(d)),
                ItemKind::Enum(e) => ("enum", &e.name, e.span, None),
                ItemKind::Fn(f) => ("fn", &f.name, f.span, None),
                ItemKind::Import(_) | ItemKind::Error => return None,
            };
            let children: Vec<DefChild> = def
                .map(|d| children(text, d, checked, &local))
                .unwrap_or_default();
            Some(OutlineDef {
                kind: kind.to_string(),
                name: name.name.clone(),
                line: line_at(text, span.start),
                end_line: Some(last_line(text, span)),
                children: (!children.is_empty()).then_some(children),
            })
        })
        .collect()
}

fn children(
    text: &str,
    d: &Definition,
    checked: Option<(&Program, FileId)>,
    local: &dyn Fn(&str) -> Option<String>,
) -> Vec<DefChild> {
    let id =
        checked.and_then(|(program, file)| Some((program, program.def_at(file, d.name.span)?)));
    d.body
        .stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Decl(decl) => Some(decl),
            _ => None,
        })
        .map(|decl| {
            let type_name = type_word(&decl.ty);
            let checked_kind = id.and_then(|(program, def)| {
                let ir = program.ir();
                let m = ir.def(def).member_named(&decl.name.name)?;
                kind_of(ir, def, &ir.member(def, m).ty)
            });
            DefChild {
                name: decl.name.name.clone(),
                kind: checked_kind.or_else(|| local(&type_name)),
                line: line_at(text, decl.span.start),
                end_line: last_line(text, decl.span),
                type_name,
            }
        })
        .collect()
}

/// The name a declaration's type is shown by: `Resistor`, the element of a group, the values
/// of a curve, `Pin`.
fn type_word(ty: &Type) -> String {
    match &ty.kind {
        TypeKind::Named { name, .. } | TypeKind::Set(name) => name.name.clone(),
        TypeKind::Group { elem, .. } => type_word(elem),
        TypeKind::Curve { y, .. } => type_word(y),
        TypeKind::Pin { .. } => "Pin".to_string(),
        TypeKind::Offer(path) => path
            .segments
            .iter()
            .rev()
            .find_map(|s| match s {
                PathSegment::Member(id) => Some(id.name.clone()),
                PathSegment::Index(_) => None,
            })
            .unwrap_or_default(),
        TypeKind::Unit(u) => u
            .factors
            .iter()
            .map(|f| f.unit.name.as_str())
            .collect::<Vec<_>>()
            .join("/"),
        TypeKind::Error => String::new(),
    }
}
