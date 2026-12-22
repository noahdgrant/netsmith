//! The layout of a definition with its type arguments: each member's substituted type, its
//! shape, and whether a join pairs it (design 3.1). Memoised per `(definition, arguments)`;
//! each layout computed counts as one `Work::layouts`.
//!
//! An argument the choices leave open is `Ty::Param(p)` itself, so a member of type `Ic`
//! keeps `Ty::Param(p)` and the tree makes it a contract of the bound (`tree.rs`).
//!
//! This file belongs to EP1.

use std::collections::BTreeMap;
use std::rc::Rc;

use netsmith_semantics::ids::{DefId, MemberId};
use netsmith_semantics::ir::{Program, Ty};
use netsmith_semantics::query::{self, Shape};

use crate::Work;

/// A definition's members with its type arguments put in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layout {
    pub def: DefId,
    pub args: Vec<Ty>,
    /// By `MemberId`.
    pub members: Vec<MemberLayout>,
}

impl Layout {
    pub fn member(&self, m: MemberId) -> &MemberLayout {
        &self.members[m.index()]
    }
}

/// One member of a [`Layout`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MemberLayout {
    /// The member's type, its arguments substituted (`query::subst`).
    pub ty: Ty,
    /// What it is for a join (`query::shape`).
    pub shape: Shape,
    /// Whether a join pairs it (`query::is_port`).
    #[allow(dead_code)] // EP2 and EP5 read it (ports, `ends`)
    pub port: bool,
}

/// The layouts computed so far, kept by the `Elaborator` between runs.
#[derive(Debug, Default)]
pub(crate) struct Layouts {
    done: BTreeMap<DefId, Vec<Rc<Layout>>>,
}

impl Layouts {
    /// The layout of `def` with `args`, from the cache or computed (and counted in `work`).
    pub fn get(
        &mut self,
        program: &Program,
        def: DefId,
        args: &[Ty],
        work: &mut Work,
    ) -> Rc<Layout> {
        let list = self.done.entry(def).or_default();
        if let Some(l) = list.iter().find(|l| l.args == args) {
            return Rc::clone(l);
        }
        work.layouts += 1;
        let d = program.def(def);
        let members = (0..d.members.len())
            .map(|i| {
                let m = MemberId::new(i);
                let ty = query::subst(&d.member(m).ty, args);
                MemberLayout {
                    shape: query::shape(program, Some(def), &ty),
                    port: query::is_port(program, def, m),
                    ty,
                }
            })
            .collect();
        let layout = Rc::new(Layout {
            def,
            args: args.to_vec(),
            members,
        });
        list.push(Rc::clone(&layout));
        layout
    }
}
