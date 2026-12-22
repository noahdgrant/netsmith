//! How far a join reaches (page 05, 4.6), and the joins of a support section (06 4.1.2).
//!
//! - A join and a chain may name the members of their own definition at any depth, and inside
//!   a module or a generic its members through its own interfaces, and the pins of a part
//!   passed as a type argument (`.reg.ic.pg` of `Buck<Lt8641>`). A path that passes through a
//!   part, a module or a generic that a module or a generic declares inside itself is an error
//!   (4.6.2).
//! - The parts of a part's `support` section are joined only inside it (06 4.1.2; open
//!   question 20): a join outside the section, or from outside the part, that names one is an
//!   error.
//! - A system's joins are `system.rs`'s (06 4.7), and `unused` reaches any depth (4.6.3).
//!
//! Awaiting the owner's review (no table row gives this message): a support part joined from
//! outside its section.

use crate::check::Cx;
use crate::diag::Diagnostic;
use crate::display;
use crate::ids::DefId;
use crate::ir::{Base, DefKind, Link, Place, Program, Step, Stmt, TExprKind, Ty, Value};

/// A join that names a part inside a module (05 4.6.2).
pub const JOIN_INSIDE: &str = "05-join-inside";
/// A join that names a part of a support section from outside it (06 4.1.2; awaiting the
/// owner's wording).
pub const SUPPORT_JOIN: &str = "06-support-join";

/// Where the paths of a block start.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Frame {
    /// The definition's own body.
    Own,
    /// Inside an instance of this definition.
    Inside(DefId),
    /// A type with no members to judge.
    Unknown,
}

/// Checks the reach of every join and chain.
pub(crate) fn run(cx: &mut Cx) {
    let mut diags = Vec::new();
    for (i, def) in cx.program.defs.iter().enumerate() {
        if def.module.is_none() || def.kind == DefKind::System {
            continue;
        }
        let mut w = Walk {
            program: &cx.program,
            def: DefId::new(i),
            frames: vec![Frame::Own],
            support: false,
            diags: &mut diags,
        };
        w.stmts(&def.body);
        if let Some(support) = &def.support {
            w.support = true;
            w.stmts(support);
        }
    }
    for d in diags {
        cx.report(d);
    }
}

struct Walk<'a> {
    program: &'a Program,
    def: DefId,
    frames: Vec<Frame>,
    support: bool,
    diags: &'a mut Vec<Diagnostic>,
}

impl Walk<'_> {
    fn stmts(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Join(j) => {
                self.place(&j.left);
                self.place(&j.right);
            }
            Stmt::Chain(c) => {
                for link in &c.links {
                    match link {
                        Link::Pin(p) | Link::Part(p) | Link::Group(p) => self.place(p),
                        Link::Inline(_) => {}
                    }
                }
            }
            Stmt::Decl { member, block } => {
                let ty = &self.program.member(self.def, *member).ty;
                let frame = frame_of(self.program, self.def, ty);
                self.frames.push(frame);
                self.stmts(block);
                self.frames.pop();
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                self.stmts(then);
                self.stmts(otherwise);
            }
            Stmt::Match { arms, .. } => {
                for (_, body) in arms {
                    self.stmts(body);
                }
            }
            Stmt::For { body, .. } => self.stmts(body),
            _ => {}
        }
    }

    fn place(&mut self, place: &Place) {
        let (mut frame, mut written) = match &place.base {
            Base::Block => (*self.frames.last().unwrap_or(&Frame::Own), String::new()),
            Base::Outer(n) => {
                let i = self.frames.len().saturating_sub(1 + usize::from(*n));
                (
                    self.frames.get(i).copied().unwrap_or(Frame::Unknown),
                    String::new(),
                )
            }
            Base::Binder(_) | Base::Value(_) => return,
        };
        let bare = matches!(place.base, Base::Outer(_));
        for (i, step) in place.steps.iter().enumerate() {
            match step {
                Step::Member(d, m) => {
                    let member = self.program.member(*d, *m);
                    if i > 0 || !bare {
                        written.push('.');
                    }
                    written.push_str(&member.name);
                    match frame {
                        Frame::Own if member.support && !self.support => {
                            self.report(place, format!(
                                "`{written}` is in this part's support section; its parts are joined only inside it"
                            ));
                            return;
                        }
                        Frame::Inside(c) if member.support => {
                            self.report(place, format!(
                                "`{written}` is in the support section of {}; its parts are joined only inside it",
                                self.program.def(c).name
                            ));
                            return;
                        }
                        Frame::Inside(c)
                            if matches!(
                                self.program.def(c).kind,
                                DefKind::Module | DefKind::Generic
                            ) =>
                        {
                            if let Ty::Inst { def: k, .. } = elem(&member.ty) {
                                let kind = self.program.def(*k).kind;
                                if matches!(
                                    kind,
                                    DefKind::Part | DefKind::Module | DefKind::Generic
                                ) {
                                    let c = self.program.def(c);
                                    self.diags.push(Diagnostic::error(
                                        JOIN_INSIDE,
                                        place.at,
                                        format!(
                                            "`{written}` is a {} inside the {} `{}`; a join reaches only its ports",
                                            kind.word(),
                                            c.kind.word(),
                                            c.name
                                        ),
                                    ));
                                    return;
                                }
                            }
                        }
                        _ => {}
                    }
                    frame = frame_of(self.program, *d, &member.ty);
                }
                Step::Index(e) => match &e.kind {
                    TExprKind::Const(Value::Range(r)) if r.lo.is_some() => {
                        let n = r.lo.unwrap_or_default();
                        written.push_str(&format!("[{}]", display::number(n)));
                    }
                    _ => written.push_str("[_]"),
                },
                Step::Field(..) => return,
            }
        }
    }

    fn report(&mut self, place: &Place, message: String) {
        self.diags
            .push(Diagnostic::error(SUPPORT_JOIN, place.at, message));
    }
}

/// A group's element, or the type itself.
fn elem(ty: &Ty) -> &Ty {
    match ty {
        Ty::Group { elem, .. } => elem,
        Ty::Optional(inner) => elem(inner),
        t => t,
    }
}

/// The frame of a member's block or of the step after it: a member of `def` of type `ty`.
fn frame_of(program: &Program, def: DefId, ty: &Ty) -> Frame {
    match elem(ty) {
        Ty::Inst { def, .. } => Frame::Inside(*def),
        Ty::Param(p) => program
            .def(def)
            .params
            .get(p.index())
            .and_then(|p| p.bound)
            .map_or(Frame::Unknown, Frame::Inside),
        _ => Frame::Unknown,
    }
}
