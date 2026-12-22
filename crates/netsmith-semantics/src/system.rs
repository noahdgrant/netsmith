//! What a system may reach (page 06, 4.6.4 and 4.7): a board's ports, the interfaces the
//! board declares itself, and its connectors' `Mating` (`Program::builtins.mating`).
//!
//! Every join and chain of a system is read from the lowered body, wherever it is written:
//! in a declaration's block, a place is the block's path followed by its own.

use crate::check::Cx;
use crate::diag::Diagnostic;
use crate::display;
use crate::ids::{DefId, MemberId};
use crate::ir::walk::{self, Visitor};
use crate::ir::{Base, DefKind, Link, Origin, Place, Program, Step, Stmt, Ty};
use crate::kinds::head;
use crate::source::{At, Sources};

/// A system joining inside a board.
pub const SYSTEM_REACH: &str = "06-system-reach";

/// Checks every join and chain of every system.
pub(crate) fn run(cx: &mut Cx) {
    let mut found = Vec::new();
    for (i, d) in cx.program.defs.iter().enumerate() {
        if d.kind != DefKind::System || d.module.is_none() {
            continue;
        }
        let mut w = Walk {
            program: &cx.program,
            sources: &cx.sources,
            def: DefId::new(i),
            prefix: Vec::new(),
            found: &mut found,
        };
        walk::def(d, &mut w);
    }
    for (at, written) in found {
        cx.report(Diagnostic::error(
            SYSTEM_REACH,
            at,
            format!(
                "a system joins a board's ports and its connectors' mating; `{written}` is inside the board"
            ),
        ));
    }
}

struct Walk<'a> {
    program: &'a Program,
    sources: &'a Sources,
    def: DefId,
    /// The declarations around the statement walked.
    prefix: Vec<Step>,
    /// Each place inside a board, with its path as written through the step inside.
    found: &'a mut Vec<(At, String)>,
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn stmt(&mut self, s: &'a Stmt) {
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
            _ => {}
        }
    }

    fn enter_decl(&mut self, member: MemberId) {
        self.prefix.push(Step::Member(self.def, member));
    }

    fn leave_decl(&mut self, _: MemberId) {
        self.prefix.pop();
    }
}

impl Walk<'_> {
    fn place(&mut self, place: &Place) {
        // The steps from the system's block.
        let base = match place.base {
            Base::Block => self.prefix.len(),
            Base::Outer(n) => match self.prefix.len().checked_sub(usize::from(n)) {
                Some(b) => b,
                None => return,
            },
            Base::Binder(_) | Base::Value(_) => return,
        };
        let mut steps = self.prefix[..base].to_vec();
        steps.extend(place.steps.iter().cloned());
        let Some(k) = inside(self.program, &steps) else {
            return;
        };
        let written = match k.checked_sub(base) {
            // Through the step inside, as the source writes it.
            Some(k) => {
                let named = |s: &&Step| !matches!(s, Step::Index(_));
                let cut = place.steps[..k].iter().filter(named).count();
                let total = place.steps.iter().filter(named).count();
                display::cut_path(self.sources.snippet(place.at), cut, total)
            }
            // The step inside is the declaration's: the whole path from the system.
            None => display::steps_text(self.program, &steps[..=k]),
        };
        self.found.push((place.at, written));
    }
}

/// The step of a place from the system's block that is inside a board and is not a port or
/// a mating: `None` when the place is a board, a port, or a connector's mating (or what is
/// inside one of them).
fn inside(program: &Program, steps: &[Step]) -> Option<usize> {
    let mating = program.builtins.mating;
    let is_mating = |ty: &Ty| mating.is_some() && head(ty) == mating;
    let mut steps = steps.iter().enumerate();
    // The board.
    let (_, Step::Member(sys, m)) = steps.next()? else {
        return None;
    };
    let board = head(&program.member(*sys, *m).ty)?;
    if program.def(board).kind != DefKind::Board {
        return None;
    }
    let mut first: Option<(usize, DefId, MemberId)> = None;
    let mut rest = Vec::new();
    for (k, step) in steps {
        let Step::Member(d, id) = step else {
            continue;
        };
        if first.is_none() {
            first = Some((k, *d, *id));
        } else {
            rest.push((*d, *id));
        }
    }
    let (k, d, id) = first?;
    let member = program.member(d, id);
    if is_mating(&member.ty) {
        return None;
    }
    let port = d == board
        && matches!(
            member.origin,
            Origin::Declared(_) | Origin::Inherited { .. }
        )
        && head(&member.ty).is_some_and(|h| program.def(h).kind == DefKind::Interface);
    if port {
        return None;
    }
    if rest
        .iter()
        .any(|&(d, id)| is_mating(&program.member(d, id).ty))
    {
        return None;
    }
    Some(k)
}
