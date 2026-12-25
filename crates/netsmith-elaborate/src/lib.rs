//! The elaboration stage of the reset language (`docs/spec`): one board of a checked program,
//! with its type arguments and chosen providers put in, to the tables the solver reads. Its
//! design is `docs/research/elaborate-design.md`.
//!
//! - [`elaborate`] runs once; an [`Elaborator`] keeps the layouts and the finished runs
//!   between runs with other [`Choices`].
//! - [`model`] is what a run gives: a [`Board`](model::Board) of instances, pin nodes, nets,
//!   value slots and classes, and the instantiated statements. [`print`] prints it.
//! - Elaboration reads no catalog row, no lock and no manifest, and never picks a row, a count
//!   or a line's pin (design 1.1).
//!
//! The driver is `elab.rs`. Each area of the design has its files, filled by its work package
//! (section 4): the tree and places (`tree`, `layout`, `places`, `groups`; EP1), nets (`uf`,
//! `nets`, `chains`, `pins`; EP2), the flow and branches (`flow`, `classes`, `branches`; EP3),
//! statements (`lower`, `relations`, `checks`, `dc`, `orders`, `cases`; EP4), questions and
//! offers (`questions`, `offers`; EP5), choices and the cache (`choices`, `cache`; EP6) and
//! systems (`system`; EP7).

mod branches;
mod cache;
mod cases;
mod chains;
mod checks;
pub mod choices;
mod classes;
mod dc;
mod elab;
mod flow;
mod groups;
mod layout;
mod lower;
pub mod messages;
pub mod model;
mod nets;
mod offers;
mod orders;
mod pins;
mod places;
pub mod print;
mod questions;
mod relations;
mod system;
mod tree;
mod uf;

use netsmith_semantics::ids::DefId;
use netsmith_semantics::{Checked, Diagnostic, Program, Sources};

pub use choices::{ChoiceKey, ChoicePoint, ChoiceSlot, Choices};
pub use elab::{NoFlow, Oracle};
pub use nets::naming_pin;

use cache::Cache;
use elab::Cx;
use layout::Layouts;
use model::Board;
use model::system::System;

/// Elaborates the board or system `unit` of `checked` with `choices`.
pub fn elaborate(checked: &Checked, unit: DefId, choices: &Choices) -> Elaborated {
    Elaborator::new(&checked.program, &checked.sources, unit).run(choices)
}

/// What elaboration counts: never timed (AGENTS.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Work {
    /// Instances made.
    pub instances: u64,
    /// Statements instantiated.
    pub statements: u64,
    /// Layouts computed (not those the cache gave).
    pub layouts: u64,
    /// Lists of the board's statements built (`tree::statements`): one per round of the
    /// driver's loop, and none per question.
    pub lists: u64,
    /// Steps of the inner loops that walk a board's parts, pins, nets, classes, relations or
    /// branches (an index probe, an edge followed, a member of a net summarised): what grows
    /// with the board's size inside a round. A test of scaling compares it between sizes.
    pub steps: u64,
}

/// One unit's elaborations: it keeps the layouts of each `(definition, arguments)` and each
/// finished run by its choices, so a run with other choices redoes only what they change.
pub struct Elaborator<'p> {
    program: &'p Program,
    sources: &'p Sources,
    unit: DefId,
    layouts: Layouts,
    cache: Cache,
    work: Work,
}

impl<'p> Elaborator<'p> {
    pub fn new(program: &'p Program, sources: &'p Sources, unit: DefId) -> Self {
        Elaborator {
            program,
            sources,
            unit,
            layouts: Layouts::default(),
            cache: Cache::default(),
            work: Work::default(),
        }
    }

    /// Elaborates the unit with `choices`. A run whose choices give what an earlier run read
    /// at every key it reached is that run, handed back with no work.
    pub fn run(&mut self, choices: &Choices) -> Elaborated {
        if let Some(done) = self.cache.get(choices) {
            return done.clone();
        }
        let mut cx = self.cx(choices);
        elab::run(&mut cx);
        let read = std::mem::take(&mut cx.read);
        let done = self.finish(cx);
        self.cache.put(read, &done);
        done
    }

    /// Builds the instance tree only, deciding every branch by `oracle`: no nets, flow or
    /// statements. For tests of the tree with a fixed oracle.
    pub fn tree_with(&mut self, choices: &Choices, oracle: &dyn Oracle) -> Elaborated {
        let mut cx = self.cx(choices);
        elab::tree_only(&mut cx, oracle);
        self.finish(cx)
    }

    /// Builds the tree and the instantiated statements (relations, cases, checks, DC
    /// elements, orders), deciding every branch by `oracle`: no flow. For tests of the
    /// statements with a fixed oracle.
    pub fn statements_with(&mut self, choices: &Choices, oracle: &dyn Oracle) -> Elaborated {
        let mut cx = self.cx(choices);
        elab::statements_only(&mut cx, oracle);
        self.finish(cx)
    }

    /// What the runs so far have done.
    pub fn work(&self) -> Work {
        self.work
    }

    fn cx<'c>(&mut self, choices: &'c Choices) -> Cx<'c>
    where
        'p: 'c,
    {
        Cx::new(
            self.program,
            self.sources,
            self.unit,
            choices,
            std::mem::take(&mut self.layouts),
            self.work,
        )
    }

    fn finish(&mut self, cx: Cx<'_>) -> Elaborated {
        self.layouts = cx.layouts;
        self.work = cx.work;
        let mut diagnostics = cx.diagnostics;
        netsmith_semantics::diag::sort(&mut diagnostics);
        Elaborated {
            board: cx.board,
            system: cx.system,
            diagnostics,
            open: cx.open,
        }
    }
}

/// One elaboration of a unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Elaborated {
    /// The board; for a system, one tree whose root is the system and whose member boards
    /// are instances of kind `Board` under it ([`Elaborated::system`] says which, and what
    /// joins them; no net crosses two).
    pub board: Board,
    /// A system's boards and what joins them; `None` for a board.
    pub system: Option<System>,
    pub diagnostics: Vec<Diagnostic>,
    /// The choice points reached that the choices left open, in the order reached.
    pub open: Vec<ChoicePoint>,
}

impl Elaborated {
    /// Whether no diagnostic is an error.
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == netsmith_semantics::Severity::Error)
    }
}
