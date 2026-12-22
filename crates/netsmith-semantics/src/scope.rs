//! The block stack (page 02, 2 and 4.1–4.3): where a dotted path starts, the enclosing
//! blocks a bare name is looked up in, and binders.
//!
//! - A **frame** is a block that starts a new dotted scope: a definition's body, a
//!   declaration's block (its self is the new member, or a group's element; open question 1),
//!   an offer's block and an inline chain group's block. `if`, `match`, `for`, `case` and
//!   `support` bodies push no frame. An enum variant's block is not a frame here: its fields
//!   are the enum's (`enums.rs`).
//! - A dotted path starts at the innermost frame ([`Base::Block`](crate::ir::Base)).
//! - A bare name is a binder (innermost first), or a member of an enclosing frame, innermost
//!   first ([`Base::Outer`](crate::ir::Base)): never of the frame it is written in, and never
//!   outside the definition (02 4.3).
//!
//! The area that opens a frame or binds a name pushes it and pops it around the statements
//! it lowers: `push_block`/`pop_block`, `push_binder`/`pop_binder`.

use crate::ids::{BinderId, DefId, FnId};
use crate::ir::Ty;

/// The blocks around a statement, innermost last.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    frames: Vec<Frame>,
    /// The function whose body this is, which holds its binders.
    function: Option<FnId>,
}

/// A block that starts a dotted scope.
#[derive(Debug, Clone)]
struct Frame {
    /// What a dotted path starts at; `None` in a function, which reads no member.
    self_ty: Option<Ty>,
    /// The member the block is about, as written (`.r`); `None` at the top of a body.
    name: Option<String>,
    /// The names bound inside this block, in the order bound.
    binders: Vec<(String, BinderId, Ty)>,
}

/// What a bare name is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Bare {
    Binder(BinderId, Ty),
    /// A member of the frame this many out (1 is the one around the current block), whose
    /// self is `ty`.
    Outer(u8, Ty),
}

impl Scope {
    /// The scope at the top of a definition's body (or of a function's, with `None`). The self
    /// of a definition is `Ty::Inst { def, args: [] }`: with no arguments, its own type
    /// parameters stand for themselves.
    pub fn new(def: Option<DefId>) -> Scope {
        Scope {
            frames: vec![Frame {
                self_ty: def.map(|def| Ty::Inst {
                    def,
                    args: Vec::new(),
                }),
                name: None,
                binders: Vec::new(),
            }],
            function: None,
        }
    }

    /// The scope at the top of the body of the function `f`.
    pub fn of_function(f: FnId) -> Scope {
        Scope {
            function: Some(f),
            ..Scope::new(None)
        }
    }

    /// The function whose body this is.
    pub fn function(&self) -> Option<FnId> {
        self.function
    }

    /// Opens a block whose self is `ty`, about the member written `name` (`.r`).
    pub fn push_block(&mut self, ty: Ty, name: impl Into<String>) {
        self.frames.push(Frame {
            self_ty: Some(ty),
            name: Some(name.into()),
            binders: Vec::new(),
        });
    }

    /// Closes the block `push_block` opened.
    pub fn pop_block(&mut self) {
        debug_assert!(self.frames.len() > 1, "the top frame is never popped");
        if self.frames.len() > 1 {
            self.frames.pop();
        }
    }

    /// Binds `name` in the current block, until `pop_binder`.
    pub fn push_binder(&mut self, name: impl Into<String>, id: BinderId, ty: Ty) {
        if let Some(f) = self.frames.last_mut() {
            f.binders.push((name.into(), id, ty));
        }
    }

    /// Unbinds the name bound last in the current block.
    pub fn pop_binder(&mut self) {
        if let Some(f) = self.frames.last_mut() {
            f.binders.pop();
        }
    }

    /// Every name bound, outermost first.
    pub fn binders(&self) -> impl Iterator<Item = BinderId> + '_ {
        self.frames
            .iter()
            .flat_map(|f| f.binders.iter().map(|(_, id, _)| *id))
    }

    /// How many frames are open: 1 at the top of a body.
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Whether this is a function's scope, where no dotted path starts.
    pub fn in_function(&self) -> bool {
        self.frames.first().is_some_and(|f| f.self_ty.is_none())
    }

    /// What a dotted path starts at: the innermost frame's self.
    pub fn self_ty(&self) -> Option<&Ty> {
        self.frames.last().and_then(|f| f.self_ty.as_ref())
    }

    /// The member the innermost block is about (`.r`), when it is not the top of a body.
    pub fn block_name(&self) -> Option<&str> {
        self.frames.last().and_then(|f| f.name.as_deref())
    }

    /// The bare name `name`: a binder, innermost first, or a member of an enclosing frame, for
    /// which `has_member(self_ty)` says whether that frame's self has a member of the name.
    pub fn lookup(&self, name: &str, mut has_member: impl FnMut(&Ty) -> bool) -> Option<Bare> {
        let last = self.frames.len().checked_sub(1)?;
        for (i, frame) in self.frames.iter().enumerate().rev() {
            if let Some((_, id, ty)) = frame.binders.iter().rev().find(|(n, ..)| n == name) {
                return Some(Bare::Binder(*id, ty.clone()));
            }
            if i < last
                && let Some(ty) = &frame.self_ty
                && has_member(ty)
            {
                return Some(Bare::Outer((last - i) as u8, ty.clone()));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Ty;

    fn def(i: usize) -> Ty {
        Ty::Inst {
            def: DefId::new(i),
            args: Vec::new(),
        }
    }

    #[test]
    fn a_bare_name_is_not_a_member_of_its_own_block() {
        let s = Scope::new(Some(DefId::new(0)));
        assert_eq!(s.lookup("r1", |_| true), None);
    }

    #[test]
    fn a_bare_name_finds_the_innermost_enclosing_block() {
        let mut s = Scope::new(Some(DefId::new(0)));
        s.push_block(def(1), ".bulk");
        assert_eq!(s.lookup("supply", |_| true), Some(Bare::Outer(1, def(0))));
        s.push_block(def(2), ".x");
        assert_eq!(s.lookup("supply", |_| true), Some(Bare::Outer(1, def(1))));
        assert_eq!(
            s.lookup("supply", |t| *t == def(0)),
            Some(Bare::Outer(2, def(0)))
        );
        s.pop_block();
        s.pop_block();
        assert_eq!(s.depth(), 1);
    }

    #[test]
    fn a_binder_comes_before_a_member_and_the_latest_first() {
        let mut s = Scope::new(Some(DefId::new(0)));
        s.push_binder("c", BinderId::new(0), Ty::Bool);
        s.push_block(def(1), ".x");
        s.push_binder("c", BinderId::new(1), Ty::Text);
        assert_eq!(
            s.lookup("c", |_| true),
            Some(Bare::Binder(BinderId::new(1), Ty::Text))
        );
        s.pop_binder();
        assert_eq!(
            s.lookup("c", |_| true),
            Some(Bare::Binder(BinderId::new(0), Ty::Bool))
        );
    }

    #[test]
    fn a_function_has_no_self() {
        let mut s = Scope::new(None);
        assert!(s.in_function());
        assert_eq!(s.self_ty(), None);
        s.push_binder("a", BinderId::new(0), Ty::Bool);
        assert_eq!(
            s.lookup("a", |_| true),
            Some(Bare::Binder(BinderId::new(0), Ty::Bool))
        );
    }
}
