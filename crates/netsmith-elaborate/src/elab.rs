//! The driver (design 3.4): build the tree, then loop over the flow and the branches it
//! decides until no arm changes, then nets, statements, offers and the final pass.
//!
//! - [`Cx`] is one run's state: the program, the choices, the board being built and the
//!   diagnostics. Every area's entry point takes it.
//! - [`Oracle`] is what the tree asks while it grows: which arm of a branch is taken, and what
//!   the design says of a value. The flow (`flow::Flow`, EP3) is the real one; [`NoFlow`]
//!   decides nothing, and a test may give a fixed one (`Elaborator::tree_with`).
//! - [`Placed`] is one statement of one instance, as `tree::statements` hands it to the areas.
//!
//! This file belongs to EP0.

use std::collections::BTreeMap;
use std::rc::Rc;

use netsmith_semantics::ids::{BranchId, DefId};
use netsmith_semantics::ir::walk::Section;
use netsmith_semantics::ir::{Arm, Program, Stmt};
use netsmith_semantics::{Diagnostic, Sources};

use crate::choices::{ChoicePoint, Choices};
use crate::layout::Layouts;
use crate::model::choices::ChoicesRead;
use crate::model::{Board, BranchState, Design, InstId, SlotId};
use crate::places::Env;
use crate::{
    Work, branches, cases, checks, classes, dc, flow, nets, offers, orders, pins, relations,
    system, tree,
};

/// What `board(T)` found on one board root, and the `Cx::tree_changes` it was found at.
pub(crate) type BoardMembers = (u64, Rc<Vec<InstId>>);

/// One run's state.
pub(crate) struct Cx<'p> {
    pub program: &'p Program,
    pub sources: &'p Sources,
    pub unit: DefId,
    pub choices: &'p Choices,
    pub board: Board,
    pub system: Option<crate::model::system::System>,
    pub diagnostics: Vec<Diagnostic>,
    /// The choice points reached that `choices` leaves open, in the order reached.
    pub open: Vec<ChoicePoint>,
    /// The keys looked up in `choices`, which the cache keys the finished run by.
    pub read: ChoicesRead,
    pub layouts: Layouts,
    pub work: Work,
    /// The statements of the final tree, kept by the driver once no arm changes, so a question
    /// asked after it (`ends`) does not list them again.
    pub statements: Option<Rc<Vec<Placed<'p>>>>,
    /// Whether `nets::build` has run: until then every pin is alone on a net of its own, and
    /// the questions that read the nets wait.
    pub nets_built: bool,
    /// How many times the tree has changed (an instance made, a member set): what a lookup
    /// kept across calls (`board_members`) is good for while it stays the same.
    pub tree_changes: u64,
    /// `board(T)`'s members of each board root, by `(root, T)`, with the `tree_changes` they
    /// were found at: every part asks it (finding 11 of the review).
    pub board_members: BTreeMap<(InstId, DefId), BoardMembers>,
    /// The interface edges `ends` follows, once the tree, the nets and the system are final.
    pub edges: Option<Rc<crate::questions::Edges>>,
    /// Whether the tree, the nets and the system's links are final, so `edges` may be kept.
    pub edges_final: bool,
}

impl<'p> Cx<'p> {
    pub fn new(
        program: &'p Program,
        sources: &'p Sources,
        unit: DefId,
        choices: &'p Choices,
        layouts: Layouts,
        work: Work,
    ) -> Cx<'p> {
        Cx {
            program,
            sources,
            unit,
            choices,
            board: Board::new(unit),
            system: None,
            diagnostics: Vec::new(),
            open: Vec::new(),
            read: ChoicesRead::default(),
            layouts,
            work,
            statements: None,
            nets_built: false,
            tree_changes: 0,
            board_members: BTreeMap::new(),
            edges: None,
            edges_final: false,
        }
    }

    pub fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }
}

/// What the tree asks while it grows. The flow answers with what the design states before
/// the solve (11 4.1).
pub trait Oracle {
    /// The state of the branch `branch` of `def` (its `Def::branches` index) at `inst`.
    fn branch(&self, board: &Board, inst: InstId, def: DefId, branch: BranchId) -> BranchState;

    /// What the design says of a value slot: a group's count member, an index.
    fn value(&self, board: &Board, slot: SlotId) -> Design;

    /// What the design says of a group's count member (02 rule 7): [`Oracle::value`], or what
    /// an equation on it gives from values known before the solve (`Flow::count`).
    fn count(&self, board: &Board, slot: SlotId) -> Design {
        self.value(board, slot)
    }
}

/// The oracle of the first build: nothing is decided and no value is known.
pub struct NoFlow;

impl Oracle for NoFlow {
    fn branch(&self, _: &Board, _: InstId, _: DefId, _: BranchId) -> BranchState {
        BranchState::Undecided
    }

    fn value(&self, _: &Board, _: SlotId) -> Design {
        Design::Either
    }
}

/// One statement of one instance.
#[derive(Debug, Clone)]
pub(crate) struct Placed<'p> {
    /// Where its places start: its block's instance, the enclosing ones, its binders.
    pub env: Env,
    pub stmt: &'p Stmt,
    /// The definition whose statement it is: a provider runs its generics' bodies too (06
    /// 4.4.1), so this may be a generic of `env`'s instance.
    pub def: DefId,
    pub section: Section,
    /// The arms it is inside, each at the instance of its branch (`IBranch::inst`: the block
    /// the branch is written in), outermost first. An arm whose branch is not `Taken` makes
    /// the statement guarded (11 4.1.4).
    pub arms: Vec<(InstId, Arm)>,
}

/// The most rounds of the loop of 3.4: each round takes at least one arm, so a board takes
/// fewer rounds than it has branches. This is a guard against a bug, not a limit a board meets.
const MAX_ROUNDS: usize = 10_000;

/// Elaborates `cx.unit` with `cx.choices` into `cx.board`; a system as one tree, with its
/// links in `cx.system` (`system.rs`).
pub(crate) fn run(cx: &mut Cx<'_>) {
    tree::build(cx, &NoFlow);
    let mut stmts = tree::statements(cx);
    classes::build(cx, &stmts);
    let mut flow = flow::run(cx, &stmts);
    let mut rounds = 0;
    while tree::decide(cx, &flow) {
        rounds += 1;
        assert!(rounds < MAX_ROUNDS, "elaboration's loop of branches hung");
        stmts = tree::statements(cx);
        classes::build(cx, &stmts);
        flow = flow::run(cx, &stmts);
    }
    cx.work.statements += stmts.len() as u64;
    let stmts = Rc::new(stmts);
    cx.statements = Some(stmts.clone());
    nets::build(cx, &stmts, &flow);
    system::build(cx, &stmts, &flow);
    cx.edges_final = true;
    pins::check(cx, &stmts, &flow);
    relations::build(cx, &stmts, &flow);
    cases::build(cx, &stmts, &flow);
    checks::build(cx, &stmts, &flow);
    dc::build(cx, &flow);
    orders::build(cx, &flow);
    offers::build(cx, &stmts, &flow);
    flow::record(cx, &flow);
    branches::finish(cx, &stmts, &flow);
}

/// Builds the tree only, deciding branches by `oracle` until nothing changes, then resolves
/// every place of its statements, so that what does not resolve is reported (for EP1's tests).
pub(crate) fn tree_only(cx: &mut Cx<'_>, oracle: &dyn Oracle) {
    tree::build(cx, oracle);
    let mut rounds = 0;
    while tree::decide(cx, oracle) {
        rounds += 1;
        assert!(rounds < MAX_ROUNDS, "elaboration's tree hung");
    }
    let stmts = tree::statements(cx);
    crate::places::resolve_all(cx, oracle, &stmts);
}

/// Builds the tree as [`tree_only`] does, then the nets and the instantiated statements with
/// `oracle` in place of the flow (for EP4's tests).
pub(crate) fn statements_only(cx: &mut Cx<'_>, oracle: &dyn Oracle) {
    tree::build(cx, oracle);
    let mut rounds = 0;
    while tree::decide(cx, oracle) {
        rounds += 1;
        assert!(rounds < MAX_ROUNDS, "elaboration's tree hung");
    }
    let stmts = Rc::new(tree::statements(cx));
    cx.work.statements += stmts.len() as u64;
    cx.statements = Some(stmts.clone());
    nets::build(cx, &stmts, oracle);
    relations::build(cx, &stmts, oracle);
    cases::build(cx, &stmts, oracle);
    checks::build(cx, &stmts, oracle);
    dc::build(cx, oracle);
    orders::build(cx, oracle);
}
