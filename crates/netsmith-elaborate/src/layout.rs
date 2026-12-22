//! The layout of a definition with its type arguments: each member's substituted type, its
//! shape, and whether a join pairs it (design 3.1). Memoised per `(definition, arguments)`;
//! each layout computed counts as one `Work::layouts`.
//!
//! This file belongs to EP1 (wave B). The stubs are its entry points, with their final
//! signatures.

use std::rc::Rc;

use netsmith_semantics::ids::DefId;
use netsmith_semantics::ir::{Program, Ty};
use netsmith_semantics::query::Shape;

use crate::Work;

/// A definition's members with its type arguments put in.
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)] // EP1 fills and reads it
pub(crate) struct Layout {
    pub def: DefId,
    pub args: Vec<Ty>,
    /// By `MemberId`.
    pub members: Vec<MemberLayout>,
}

/// One member of a [`Layout`].
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)] // EP1 fills and reads it
pub(crate) struct MemberLayout {
    /// The member's type, its arguments substituted (`query::subst`).
    pub ty: Ty,
    /// What it is for a join (`query::shape`).
    pub shape: Shape,
    /// Whether a join pairs it (`query::is_port`).
    pub port: bool,
}

/// The layouts computed so far, kept by the `Elaborator` between runs.
#[derive(Debug, Default)]
pub(crate) struct Layouts {
    #[allow(dead_code)] // EP1 fills and reads it
    done: Vec<Rc<Layout>>,
}

impl Layouts {
    /// The layout of `def` with `args`, from the cache or computed (and counted in `work`).
    #[allow(dead_code)] // EP1 calls it
    pub fn get(
        &mut self,
        _program: &Program,
        def: DefId,
        args: &[Ty],
        _work: &mut Work,
    ) -> Rc<Layout> {
        Rc::new(Layout {
            def,
            args: args.to_vec(),
            members: Vec::new(),
        })
    }
}
