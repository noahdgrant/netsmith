//! What a system may reach (page 06, 4.6.4 and 4.7): a board's ports, the interfaces the
//! board declares itself, and its connectors' `Mating` (`Program::builtins.mating`).
//!
//! Every join of a system is read from the lowered body, wherever it is written: in a
//! declaration's block, a place is the block's path followed by its own. A chain in a
//! system's body is refused: a system holds only boards, so it has no parts to chain (06 4.7;
//! its message awaits the owner's review).

use crate::check::Cx;
use crate::diag::Diagnostic;
use crate::display;
use crate::ids::{DefId, MemberId};
use crate::ir::walk::{self, Visitor};
use crate::ir::{Base, DefKind, Join, Origin, Place, Program, Step, Stmt, TExprKind, Ty};
use crate::kinds::head;
use crate::source::{At, Sources};

/// A system joining inside a board.
pub const SYSTEM_REACH: &str = "06-system-reach";
/// A chain in a system's body (awaiting the owner's review: no table row gives it).
pub const SYSTEM_CHAIN: &str = "06-system-chain";

const CHAIN_MESSAGE: &str = "a system holds no parts to chain; join its boards' ports with `~`";

/// Checks every join of every system, and refuses its chains.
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
    for (rule, at, message) in found {
        cx.report(Diagnostic::error(rule, at, message));
    }
}

fn inside_message(written: &str) -> String {
    format!(
        "a system joins a board's ports and its connectors' mating; `{written}` is inside the board"
    )
}

struct Walk<'a> {
    program: &'a Program,
    sources: &'a Sources,
    def: DefId,
    /// The declarations around the statement walked.
    prefix: Vec<Step>,
    /// Each join that reaches what a system may not, and each chain, with its message.
    found: &'a mut Vec<(&'static str, At, String)>,
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Join(j) => self.join(j),
            Stmt::Chain(c) => self
                .found
                .push((SYSTEM_CHAIN, c.at, CHAIN_MESSAGE.to_string())),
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
    /// The steps of a place from the system's block, and how many of them are the
    /// declarations' around it: `None` for a place from a binder or a value.
    fn steps_of(&self, place: &Place) -> Option<(Vec<Step>, usize)> {
        let base = match place.base {
            Base::Block => self.prefix.len(),
            Base::Outer(n) => self.prefix.len().checked_sub(usize::from(n))?,
            Base::Binder(_) | Base::Value(_) => return None,
        };
        let mut steps = self.prefix[..base].to_vec();
        steps.extend(place.steps.iter().cloned());
        Some((steps, base))
    }

    /// A join: each side, then the pins a by-name join pairs (4.7.2: `.a ~ .b` of two boards
    /// pairs their members, and each pair is held to what `~` of it would be), then whether
    /// the sides are on two boards.
    fn join(&mut self, j: &Join) {
        let before = self.found.len();
        self.place(&j.left);
        self.place(&j.right);
        if self.found.len() > before {
            return;
        }
        for (l, r) in &j.pairs {
            for side in [l, r] {
                let Some((steps, _)) = self.steps_of(side) else {
                    continue;
                };
                if let Some(k) = inside(self.program, &steps) {
                    let written = display::steps_text(self.program, &steps[..=k]);
                    self.found
                        .push((SYSTEM_REACH, j.at, inside_message(&written)));
                    return;
                }
            }
        }
        let (Some((l, _)), Some((r, _))) = (self.steps_of(&j.left), self.steps_of(&j.right)) else {
            return;
        };
        let (Some(lb), Some(rb)) = (board_steps(self.program, &l), board_steps(self.program, &r))
        else {
            return;
        };
        if same_steps(&l[..lb], &r[..rb]) {
            let board = display::steps_text(self.program, &l[..lb]);
            let (lw, rw) = (
                self.sources.snippet(j.left.at).trim().to_string(),
                self.sources.snippet(j.right.at).trim().to_string(),
            );
            self.found.push((
                SYSTEM_REACH,
                j.at,
                format!(
                    "a system joins ports on two boards; `{lw}` and `{rw}` are both on `{board}`"
                ),
            ));
        }
    }

    fn place(&mut self, place: &Place) {
        let Some((steps, base)) = self.steps_of(place) else {
            return;
        };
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
        self.found
            .push((SYSTEM_REACH, place.at, inside_message(&written)));
    }
}

/// How many steps of a place from the system's block name its board: the board member and
/// the index into a group of boards. `None` when the place is not on a board.
fn board_steps(program: &Program, steps: &[Step]) -> Option<usize> {
    let Some(Step::Member(sys, m)) = steps.first() else {
        return None;
    };
    let board = head(&program.member(*sys, *m).ty)?;
    if program.def(board).kind != DefKind::Board {
        return None;
    }
    Some(match steps.get(1) {
        Some(Step::Index(_)) => 2,
        _ => 1,
    })
}

/// Whether two runs of steps name one place: an index by what it is, wherever it is written.
fn same_steps(a: &[Step], b: &[Step]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| match (x, y) {
            (Step::Index(x), Step::Index(y)) => {
                matches!(x.kind, TExprKind::Const(_)) && x.kind == y.kind
            }
            _ => x == y,
        })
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
