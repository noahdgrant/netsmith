//! The instance tree (06 4; 02; 07b 2; the contract view of design 1.3): one instance per
//! part, module, interface, offer, taker and `support` part, at every depth, with type
//! arguments put in and inherited members mapped (3.1). It also walks the statements of every
//! instance for the other areas ([`statements`]).
//!
//! What each member of an instance is (`Inst::members`, by the definition's `MemberId`):
//!
//! - **A value** (a quantity, `Bool`, text, variant, set of variants, curve) is a slot, in a
//!   class of its own until `classes::build` joins them.
//! - **A pin** is a pin node with four slots of its own, its built-in `.net`, `.current`,
//!   `.pin` and `.kind` (12 2.2), and a net of its own until `nets::build` joins them. Its
//!   source is `Row` for a part's pin its tables list (`packages` when only some tables do),
//!   `Line` for a pin of an offer or a taker (less those inside `own` members, open question
//!   1), `Contract` inside an open generic, and `Port` otherwise; a part's pin with no row
//!   stays `Port` here and `nets::build` makes it an `Alias` (07 4.1.4). An optional pin a
//!   part's tables leave out, and that the part joins to nothing, is `Slotted::NotGiven`, the
//!   part's own or one of an interface in it (`.uart.rts`).
//! - **An interface, part or module** is an instance. A member whose type is a generic is its
//!   provider when `Choices` has one (`ChoiceKey::provider(path)`), else a `Contract`, an
//!   instance of the generic itself; a provider's type parameters left out are choices too
//!   (`ChoiceKey::arg(path, p)`, open question 12), and a member of an open parameter's type
//!   is a contract of its bound. A key's path leaves out every element's index
//!   (`InstPath::key`): a group's members are one part (02 rule 5), so a group of generics,
//!   its members' type arguments and the generics inside its members share one choice each.
//! - **A group** has its explicit members and its tail (`groups.rs`). Every instance, pin and
//!   slot inside a tail has the tail's `Mult::Tail`.
//! - **An offer** of a part is an `Offer` instance (or, for a `Pin` offer, a pin node) whose
//!   pins are lines, with an `IOffer` and an `ILine` each; **a taker** (`.status: .u.gpio`)
//!   is a `Taker` instance or a pin with lines of its own, listed in the offer's `lines` too.
//!   EP5 fills `used` and the lines' candidates.
//! - **A member declared only in arms** is built once one of them is taken
//!   (`Slotted::Undecided` until then, `Slotted::Absent` once every one is not).
//!
//! Instances are made depth first in the order of declaration, and [`decide`] appends what a
//! newly taken arm declares: an id, once made, never changes, so an oracle's answers about a
//! round's board hold in the next.
//!
//! This file belongs to EP1.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ids::{BranchId, DefId, MemberId, ParamId};
use netsmith_semantics::ir::walk::Section;
use netsmith_semantics::ir::{Arm, Count, DefKind, Origin, Place, Program, Step, Stmt, Ty, Value};
use netsmith_semantics::source::At;

use crate::choices::{self, ChoiceKey};
use crate::elab::{Cx, NoFlow, Oracle, Placed};
use crate::groups::{self, Plan};
use crate::layout::Layout;
use crate::model::{
    Board, BranchState, CountRef, CountVar, Design, Elem, Group, IBranch, ILine, IOffer, Inst,
    InstId, InstKind, InstPath, LineId, Mult, Net, NetId, NetName, NotEvaluated, OfferId, PinId,
    PinNode, PinSource, Slot, SlotId, Slotted, ValueClass, Why,
};
use crate::places::{self, Env, Resolved};

/// Whether the member `m` of `def` is a generic's `optional` part member (06 4.3.1) that no
/// part fills here: the generic's own (in a contract), or a copy a provider has from it.
pub(crate) fn unfilled_part_member(program: &Program, def: DefId, m: MemberId) -> bool {
    let member = program.member(def, m);
    if !member.optional {
        return false;
    }
    match member.origin {
        Origin::Inherited { from, member: gm } => {
            netsmith_semantics::query::is_part_member(program, from, program.member(from, gm))
        }
        _ => netsmith_semantics::query::is_part_member(program, def, member),
    }
}

/// A group's count that is not a whole number of at least 1 (02 4.6): the checker's rule, for
/// a count that is a member, which only elaboration knows.
pub const GROUP_COUNT: &str = "02-group-count";

/// Builds the tree of `cx.unit`: `insts[0]` for the board, and every member under it that is
/// declared in no arm or in an arm `oracle` says is taken. A generic member becomes its
/// chosen provider (`choices::provider`), or else its contract; a member in an arm that is not
/// decided is `Slotted::Undecided`. Every branch reached is listed in `Board::branches`.
pub(crate) fn build(cx: &mut Cx<'_>, oracle: &dyn Oracle) {
    cx.board = Board::new(cx.unit);
    cx.tree_changes += 1;
    let def = cx.unit;
    let declared = cx.program.def(def).at;
    let mut b = Builder { cx, oracle };
    b.instance(Spec {
        path: InstPath::root(),
        def,
        args: Vec::new(),
        kind: InstKind::Board,
        parent: None,
        declared,
        stands_for: None,
        support: false,
        ctx: Ctx::default(),
    });
}

/// Instantiates the members and branches of every arm `oracle` now decides that was
/// undecided, and marks the members of the arms not taken `Slotted::Absent`. A group waiting
/// on its count member is built once the oracle gives the count. Whether any branch or member
/// changed.
pub(crate) fn decide(cx: &mut Cx<'_>, oracle: &dyn Oracle) -> bool {
    let mut changed = false;
    for i in 0..cx.board.branches.len() {
        let b = &cx.board.branches[i];
        if matches!(b.state, BranchState::Taken(_)) {
            continue;
        }
        let state = oracle.branch(&cx.board, b.inst, b.def, b.branch);
        if state != b.state {
            cx.board.branches[i].state = state;
            changed = true;
        }
    }
    let mut b = Builder { cx, oracle };
    let mut i = 0;
    while i < b.cx.board.insts.len() {
        let inst = InstId::new(i);
        changed |= b.register_branches(inst);
        for m in 0..b.cx.board.inst(inst).members.len() {
            changed |= b.revisit(inst, MemberId::new(m));
        }
        i += 1;
    }
    changed
}

/// Every statement of every instance, in the board's depth-first order of declaration: each
/// instance's own definition's body, the bodies of the generics it provides (06 4.4.1), its
/// `support` section and its cases, and in them each declaration's block (against the new
/// member, with the enclosing instance as `Outer(1)`), each arm that is taken or undecided
/// (with its arms), and each `for` once per element of its set and once for a tail (with its
/// binder bound). A statement in an arm decided not taken is not listed.
///
/// Each statement that holds others (a declaration, an `if`, a `match`, a `for`) is listed
/// too, before what it holds, with the env and arms it is written at. A `for` over a set
/// that waits lists nothing inside it; one over a question's answer lists its body once with
/// its binder bound to `Resolved::Each` (EP5 expands it). A group's block is listed once per
/// explicit member and once for the tail.
///
/// Each call builds the list anew, and counts it in `Work::lists`; once the tree is final,
/// [`listed`] gives the list the driver kept.
pub(crate) fn statements<'p>(cx: &mut Cx<'p>) -> Vec<Placed<'p>> {
    cx.work.lists += 1;
    let mut w = Statements {
        program: cx.program,
        board: &cx.board,
        out: Vec::new(),
    };
    w.instance(InstId::BOARD);
    w.out
}

/// The statements of the final tree, as the driver kept them once no arm changes
/// (`Cx::statements`); built anew while the tree still grows.
pub(crate) fn listed<'p>(cx: &mut Cx<'p>) -> std::rc::Rc<Vec<Placed<'p>>> {
    match &cx.statements {
        Some(s) => s.clone(),
        None => std::rc::Rc::new(statements(cx)),
    }
}

/// Another instance of the `Pin` offer whose own line node is `base`, for a join that takes
/// one as a declaration would (open question 15): a line node of the same owner and member,
/// with its own four built-in slots, a line of the same offer and a net of its own.
pub(crate) fn another_line(cx: &mut Cx<'_>, base: PinId) -> PinId {
    let node = cx.board.pin(base).clone();
    let PinSource::Line(line) = node.source else {
        return base;
    };
    let offer = cx.board.lines[line.index()].offer;
    let owner = cx.board.inst(node.owner);
    let path = owner
        .path
        .member(&cx.program.member(owner.def, node.member).name);
    let decl = Decl {
        owner: node.owner,
        member: node.member,
        key_path: path.clone(),
        path,
        declared: member_at(cx.program, owner.def, node.member),
        support: false,
        elem: node.elem,
        ctx: Ctx {
            mult: node.mult,
            line: Some(offer),
            contract: false,
        },
    };
    Builder {
        cx,
        oracle: &NoFlow,
    }
    .pin(&decl)
}

/// The definitions whose bodies an instance of `def` runs: `def`, then each generic it
/// provides, directly or through another, once each (06 4.4.1). A part runs `Part`'s too.
pub(crate) fn run_defs(program: &Program, def: DefId) -> Vec<DefId> {
    let mut out = vec![def];
    let mut i = 0;
    while i < out.len() {
        for &g in &program.def(out[i]).provides {
            if !out.contains(&g) {
                out.push(g);
            }
        }
        i += 1;
    }
    out
}

/// Whether an arm is taken at an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArmState {
    Taken,
    NotTaken,
    /// Not decided yet, either way, or waiting on a choice.
    Open,
}

/// The state of the arm `arm` of a branch of `def` at `inst`, by `Board::branches`: an arm
/// inside an arm not taken is not taken. `inst` is the instance of the block the branch is
/// written in (`IBranch::inst`); a parent branch outside that block is at the instance the
/// block is in.
pub(crate) fn arm_state(
    program: &Program,
    board: &Board,
    inst: InstId,
    def: DefId,
    arm: Arm,
) -> ArmState {
    let parent = program
        .def(def)
        .branches
        .get(arm.branch.index())
        .and_then(|b| b.parent);
    if let Some(p) = parent {
        let chains = chains_of(program, board, def);
        let depth = |b: BranchId| chains.get(b.index()).map_or(0, Vec::len);
        let mut at = inst;
        for _ in depth(p.branch)..depth(arm.branch) {
            match board.inst(at).parent {
                Some((up, _)) => at = up,
                None => break,
            }
        }
        if arm_state(program, board, at, def, p) == ArmState::NotTaken {
            return ArmState::NotTaken;
        }
    }
    match board.branch(inst, def, arm.branch).map(|b| &b.state) {
        Some(BranchState::Taken(k)) if *k == arm.arm => ArmState::Taken,
        Some(BranchState::Taken(_)) => ArmState::NotTaken,
        _ => ArmState::Open,
    }
}

/// `block_chains` of `def`, computed once per board.
pub(crate) fn chains_of(
    program: &Program,
    board: &Board,
    def: DefId,
) -> std::sync::Arc<Vec<Vec<MemberId>>> {
    board
        .lookups
        .chains
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(def)
        .or_insert_with(|| std::sync::Arc::new(block_chains(program, def)))
        .clone()
}

/// For each branch of `def` (by `BranchId`), the members whose declaration blocks it is
/// written in, the outermost first: empty for a branch of the body, `[.r]` for one in
/// `.r: 2 x Rail { if ... }`. Such a branch is decided at each instance of the block's member
/// (each member of a group alone), not at the instance whose definition it is.
pub(crate) fn block_chains(program: &Program, def: DefId) -> Vec<Vec<MemberId>> {
    fn walk(list: &[Stmt], chain: &mut Vec<MemberId>, out: &mut [Vec<MemberId>]) {
        for s in list {
            match s {
                Stmt::Decl { member, block } => {
                    chain.push(*member);
                    walk(block, chain, out);
                    chain.pop();
                }
                Stmt::If {
                    then,
                    otherwise,
                    branch,
                    ..
                } => {
                    if let Some(x) = out.get_mut(branch.index()) {
                        *x = chain.clone();
                    }
                    walk(then, chain, out);
                    walk(otherwise, chain, out);
                }
                Stmt::Match { arms, branch, .. } => {
                    if let Some(x) = out.get_mut(branch.index()) {
                        *x = chain.clone();
                    }
                    for (_, body) in arms {
                        walk(body, chain, out);
                    }
                }
                Stmt::For { body, .. } => walk(body, chain, out),
                _ => {}
            }
        }
    }
    let d = program.def(def);
    let mut out = vec![Vec::new(); d.branches.len()];
    let mut chain = Vec::new();
    walk(&d.body, &mut chain, &mut out);
    if let Some(support) = &d.support {
        walk(support, &mut chain, &mut out);
    }
    for case in &d.cases {
        walk(&case.body, &mut chain, &mut out);
    }
    out
}

/// The instances of the blocks `chain` (members of `def`, as `block_chains` gives them) at
/// `inst`: `inst` itself for an empty chain, each instance of the member for one block (a
/// group's explicit members and its tail), and so on. None while a member is not built.
fn block_scopes(
    program: &Program,
    board: &Board,
    inst: InstId,
    def: DefId,
    chain: &[MemberId],
) -> Vec<InstId> {
    let Some((first, rest)) = chain.split_first() else {
        return vec![inst];
    };
    let i = board.inst(inst);
    let Some(m) = places::map_member(program, i.def, def, *first) else {
        return Vec::new();
    };
    children(i.member(m))
        .into_iter()
        // An inner block's member is still named by `def`'s statement, mapped at the child's
        // definition, as `Statements::list` maps it.
        .flat_map(|child| block_scopes(program, board, child, def, rest))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Building
// ---------------------------------------------------------------------------------------------

/// What an instance's subtree inherits from where it is.
#[derive(Debug, Clone, Default)]
struct Ctx {
    mult: Mult,
    /// Its pins are lines of this offer.
    line: Option<OfferId>,
    /// It is inside an open generic: its pins are `Contract`.
    contract: bool,
}

/// An instance to make.
struct Spec {
    path: InstPath,
    def: DefId,
    args: Vec<Ty>,
    kind: InstKind,
    parent: Option<(InstId, MemberId)>,
    declared: At,
    stands_for: Option<DefId>,
    support: bool,
    ctx: Ctx,
}

/// One member to make: where it is declared, and as which element.
#[derive(Clone)]
struct Decl {
    owner: InstId,
    member: MemberId,
    /// The path of what is made: the member's, or an element's (`.caps[0]`, `.caps[1..]`).
    path: InstPath,
    /// The path a choice for it is keyed at: its path with every element's index left out
    /// (`InstPath::key`), so the members of a group share their choices (02 rule 5).
    key_path: InstPath,
    declared: At,
    support: bool,
    elem: Option<Elem>,
    ctx: Ctx,
}

struct Builder<'c, 'p> {
    cx: &'c mut Cx<'p>,
    oracle: &'c dyn Oracle,
}

impl Builder<'_, '_> {
    fn program(&self) -> &Program {
        self.cx.program
    }

    fn instance(&mut self, spec: Spec) -> InstId {
        let program = self.cx.program;
        let id = InstId::new(self.cx.board.insts.len());
        let n = program.def(spec.def).members.len();
        self.cx.work.instances += 1;
        self.cx.tree_changes += 1;
        self.cx.board.insts.push(Inst {
            path: spec.path,
            def: spec.def,
            args: spec.args.clone(),
            kind: spec.kind,
            parent: spec.parent,
            declared: spec.declared,
            stands_for: spec.stands_for,
            support: spec.support,
            members: vec![Slotted::NotGiven; n],
            mult: spec.ctx.mult.clone(),
        });
        let layout = self
            .cx
            .layouts
            .get(program, spec.def, &spec.args, &mut self.cx.work);
        self.register_branches(id);
        let d = program.def(spec.def);
        // Takers wait for the offers they take from, and a group whose count is a member for
        // its member: so values, pins and other things first, then those groups, then takers.
        let counted = |m: &netsmith_semantics::ir::Member| {
            matches!(
                m.ty,
                Ty::Group {
                    count: Count::Member(_),
                    ..
                }
            )
        };
        let order: Vec<MemberId> = (0..n)
            .map(MemberId::new)
            .filter(|&m| d.member(m).takes.is_none() && !counted(d.member(m)))
            .chain(
                (0..n)
                    .map(MemberId::new)
                    .filter(|&m| d.member(m).takes.is_none() && counted(d.member(m))),
            )
            .chain(
                (0..n)
                    .map(MemberId::new)
                    .filter(|&m| d.member(m).takes.is_some()),
            )
            .collect();
        for m in order {
            let s = self.member(id, m, &layout, spec.ctx.clone());
            self.cx.tree_changes += 1;
            self.cx.board.insts[id.index()].members[m.index()] = s;
        }
        if d.kind == DefKind::Part {
            self.rows(id);
        }
        id
    }

    /// Lists the branches of every definition `inst` runs that are now reached (no parent, or
    /// a parent arm taken) and not listed yet, each with the oracle's state: a branch of the
    /// body at `inst`, one in a declaration's block at each instance of the block's member
    /// once it is built (`block_chains`). Whether any was.
    fn register_branches(&mut self, inst: InstId) -> bool {
        let program = self.cx.program;
        let mut added = false;
        for d in run_defs(program, self.cx.board.inst(inst).def) {
            let chains = chains_of(program, &self.cx.board, d);
            for (bi, br) in program.def(d).branches.iter().enumerate() {
                let branch = BranchId::new(bi);
                for at in block_scopes(program, &self.cx.board, inst, d, &chains[bi]) {
                    if self.cx.board.branch(at, d, branch).is_some() {
                        continue;
                    }
                    let reached = match br.parent {
                        None => true,
                        Some(p) => arm_state(program, &self.cx.board, at, d, p) == ArmState::Taken,
                    };
                    if reached {
                        let state = self.oracle.branch(&self.cx.board, at, d, branch);
                        self.cx.board.add_branch(IBranch {
                            inst: at,
                            def: d,
                            branch,
                            state,
                        });
                        added = true;
                    }
                }
            }
        }
        added
    }

    /// The state of a member declared in arms: taken when any arm is.
    fn arms(&self, inst: InstId, m: MemberId) -> Option<Slotted> {
        let program = self.cx.program;
        let def = self.cx.board.inst(inst).def;
        let arms = &program.member(def, m).arms;
        if arms.is_empty() {
            return None;
        }
        let states: Vec<ArmState> = arms
            .iter()
            .map(|a| arm_state(program, &self.cx.board, inst, def, *a))
            .collect();
        if states.contains(&ArmState::Taken) {
            return None;
        }
        Some(match states.iter().position(|s| *s == ArmState::Open) {
            Some(k) => Slotted::Undecided(arms[k]),
            None => Slotted::Absent(arms[0]),
        })
    }

    /// Looks again at a member that waits: an arm now decided, a count now given.
    fn revisit(&mut self, inst: InstId, m: MemberId) -> bool {
        let before = self.cx.board.inst(inst).member(m).clone();
        if !matches!(before, Slotted::Undecided(_) | Slotted::Waiting(_)) {
            return false;
        }
        let program = self.cx.program;
        let (def, args, mult) = {
            let i = self.cx.board.inst(inst);
            (i.def, i.args.clone(), i.mult.clone())
        };
        let layout = self.cx.layouts.get(program, def, &args, &mut self.cx.work);
        let ctx = Ctx {
            mult,
            line: None,
            contract: self.in_contract(inst),
        };
        let s = self.member(inst, m, &layout, ctx);
        if s == before {
            return false;
        }
        if let Slotted::Waiting(_) = &before {
            // The group's count is given now: it waits no more.
            let at = member_at(program, def, m);
            self.cx
                .board
                .not_evaluated
                .retain(|n| !(n.scope == inst && matches!(n.why, Why::Count(_)) && n.at == at));
        }
        self.cx.tree_changes += 1;
        self.cx.board.insts[inst.index()].members[m.index()] = s;
        // A part's rows may name the pins just made (`.mating.contacts[0]`, a group whose count
        // is a member): they get their rows now.
        if let Some(part) = crate::nets::part_of(&self.cx.board, inst)
            && self.cx.board.inst(part).kind == InstKind::Part
        {
            self.rows(part);
        }
        true
    }

    fn in_contract(&self, mut inst: InstId) -> bool {
        loop {
            let i = self.cx.board.inst(inst);
            if i.kind == InstKind::Contract {
                return true;
            }
            match i.parent {
                Some((p, _)) => inst = p,
                None => return false,
            }
        }
    }

    /// What the member `m` of `owner` is, made now.
    fn member(&mut self, owner: InstId, m: MemberId, layout: &Rc<Layout>, ctx: Ctx) -> Slotted {
        if let Some(s) = self.arms(owner, m) {
            return s;
        }
        let program = self.cx.program;
        let o = self.cx.board.inst(owner);
        let def = o.def;
        let member = program.member(def, m);
        let path = o.path.member(&member.name);
        let mut ctx = ctx;
        if member.own {
            ctx.line = None;
        }
        // An offer of a part: its pins are its lines.
        let is_part = program.def(def).kind == DefKind::Part;
        let mut offer = false;
        if is_part && program.def(def).offers.iter().any(|x| x.member == m) {
            let id = OfferId::new(self.cx.board.offers.len());
            self.cx.board.offers.push(IOffer {
                part: owner,
                member: m,
                used: false,
                lines: Vec::new(),
            });
            ctx.line = Some(id);
            offer = true;
        }
        let mut taker = false;
        if let Some(takes) = &member.takes {
            ctx.line = self.offer_of(owner, takes);
            taker = ctx.line.is_some();
        }
        let ty = layout.member(m).ty.clone();
        if is_part && member.optional && ty.is_pin() && !self.listed(def, m) {
            return Slotted::NotGiven;
        }
        if member.optional && ty.is_pin() && self.unlisted_in_part(owner, m) {
            return Slotted::NotGiven;
        }
        // A generic's optional part member (06 4.3.1) that a part leaves empty is not given;
        // one it fills is its own support part, which is not optional. In an open generic (a
        // contract) it waits for the provider (`places`).
        if unfilled_part_member(program, def, m) {
            return Slotted::NotGiven;
        }
        let decl = Decl {
            owner,
            member: m,
            key_path: path.key(),
            path,
            declared: member_at(program, def, m),
            support: member.support,
            elem: None,
            ctx,
        };
        let declared_ty = member.ty.clone();
        let s = match &ty {
            Ty::Group { elem, count } => {
                let elem_decl = match &declared_ty {
                    Ty::Group { elem, .. } => (**elem).clone(),
                    t => t.clone(),
                };
                self.group(decl, elem, count, &elem_decl)
            }
            _ => self.make(decl, &ty, &declared_ty),
        };
        if let Slotted::Inst(i) = s {
            let kind = &mut self.cx.board.insts[i.index()].kind;
            if offer && *kind == InstKind::Interface {
                *kind = InstKind::Offer;
            }
            if taker && *kind == InstKind::Interface {
                *kind = InstKind::Taker;
            }
        }
        s
    }

    /// Whether a part's pin tables list the pin `m`, or the part joins it inside itself
    /// (07 4.1.4).
    fn listed(&self, def: DefId, m: MemberId) -> bool {
        let program = self.program();
        let d = program.def(def);
        let names = |p: &Place| {
            matches!(p.steps.first(), Some(Step::Member(from, x)) if p.steps.len() == 1
                && places::map_member(program, def, *from, *x) == Some(m))
        };
        let in_rows = d.pins.iter().any(|t| t.rows.iter().any(|r| names(&r.pin)));
        let joined = d
            .body
            .iter()
            .chain(d.support.iter().flatten())
            .any(|s| match s {
                Stmt::Join(j) => names(&j.left) || names(&j.right),
                _ => false,
            });
        in_rows || joined
    }

    /// Whether the pin `m` of the interface `owner` is inside a part, through interfaces only,
    /// whose tables do not list it and whose body joins neither it nor an interface it is in
    /// (04 4.2.2: an end may lack an `optional` pin). An offer's or a taker's pins are lines,
    /// and are not asked.
    fn unlisted_in_part(&self, owner: InstId, m: MemberId) -> bool {
        let program = self.program();
        let b = &self.cx.board;
        let mut path = vec![(b.inst(owner).def, m)];
        let mut cur = owner;
        while b.inst(cur).kind == InstKind::Interface {
            let Some((parent, pm)) = b.inst(cur).parent else {
                return false;
            };
            path.insert(0, (b.inst(parent).def, pm));
            cur = parent;
        }
        if b.inst(cur).kind != InstKind::Part || path.len() < 2 {
            return false;
        }
        let part = b.inst(cur).def;
        let d = program.def(part);
        // The place names the steps of `path` it has, from the part.
        let prefix = |p: &Place| {
            p.steps.len() <= path.len()
                && p.steps.iter().zip(&path).all(|(step, &(def, want))| {
                    matches!(step, Step::Member(from, x)
                        if places::map_member(program, def, *from, *x) == Some(want))
                })
        };
        let in_rows = d.pins.iter().any(|t| {
            t.rows
                .iter()
                .any(|r| r.pin.steps.len() == path.len() && prefix(&r.pin))
        });
        let joined = d
            .body
            .iter()
            .chain(d.support.iter().flatten())
            .any(|s| match s {
                Stmt::Join(j) => prefix(&j.left) || prefix(&j.right),
                _ => false,
            });
        !in_rows && !joined
    }

    /// The offer a taker's place names: an offer's pin (a line) or its instance.
    fn offer_of(&self, owner: InstId, takes: &Place) -> Option<OfferId> {
        let b = &self.cx.board;
        match places::lookup(self.program(), b, self.oracle, &Env::at(owner), takes) {
            Resolved::Pin(p) => match b.pin(p).source {
                PinSource::Line(l) => Some(b.lines[l.index()].offer),
                _ => None,
            },
            Resolved::Inst(i) => {
                let parent = b.inst(i).parent?;
                b.offers
                    .iter()
                    .position(|o| (o.part, o.member) == parent)
                    .map(OfferId::new)
            }
            _ => None,
        }
    }

    /// One thing of type `ty` (not a group): a pin, an instance or a value.
    fn make(&mut self, decl: Decl, ty: &Ty, declared_ty: &Ty) -> Slotted {
        match ty {
            Ty::Pin | Ty::PartPin(_) => Slotted::Pin(self.pin(&decl)),
            Ty::Optional(inner) => self.make(decl, inner, declared_ty),
            Ty::Inst { def, args } => Slotted::Inst(self.thing(decl, *def, args, declared_ty)),
            Ty::Param(p) => {
                // A parameter the choices leave open: a contract of its bound.
                let program = self.cx.program;
                let owner_def = self.cx.board.inst(decl.owner).def;
                match program
                    .def(owner_def)
                    .params
                    .get(p.index())
                    .and_then(|x| x.bound)
                {
                    Some(bound) => Slotted::Inst(self.contract(decl, bound)),
                    None => Slotted::Value(self.slot(&decl, Ty::Error)),
                }
            }
            Ty::Group { .. } => Slotted::Value(self.slot(&decl, Ty::Error)),
            t => Slotted::Value(self.slot(&decl, t.clone())),
        }
    }

    /// An instance of `def` with `args`: its provider or contract for a generic.
    fn thing(&mut self, decl: Decl, def: DefId, args: &[Ty], declared_ty: &Ty) -> InstId {
        let program = self.cx.program;
        let d = program.def(def);
        // A member of a parameter's type stands for the parameter's bound.
        let owner_def = self.cx.board.inst(decl.owner).def;
        let bound = match declared_ty {
            Ty::Param(p) => program
                .def(owner_def)
                .params
                .get(p.index())
                .and_then(|x| x.bound),
            _ => None,
        };
        if d.kind == DefKind::Generic {
            let key = ChoiceKey::provider(&decl.key_path.0);
            return match choices::provider(self.cx, key, def, decl.declared) {
                Some(p) => {
                    let args = self.fill_args(&decl.key_path, p, &[], decl.declared);
                    self.instance(self.spec(decl, p, args, Some(def)))
                }
                None => self.contract(decl, def),
            };
        }
        let args = self.fill_args(&decl.key_path, def, args, decl.declared);
        self.instance(self.spec(decl, def, args, bound))
    }

    /// The spec of an instance of `def` for `decl`.
    fn spec(&self, decl: Decl, def: DefId, args: Vec<Ty>, stands_for: Option<DefId>) -> Spec {
        let kind = match self.program().def(def).kind {
            DefKind::Interface => InstKind::Interface,
            DefKind::Part => InstKind::Part,
            DefKind::Module => InstKind::Module,
            DefKind::Generic => InstKind::Contract,
            _ => InstKind::Board,
        };
        Spec {
            path: decl.path,
            def,
            args,
            kind,
            parent: Some((decl.owner, decl.member)),
            declared: decl.declared,
            stands_for,
            support: decl.support,
            ctx: decl.ctx,
        }
    }

    /// An open generic member: an instance of the generic itself.
    fn contract(&mut self, decl: Decl, generic: DefId) -> InstId {
        let mut spec = self.spec(decl, generic, Vec::new(), Some(generic));
        spec.kind = InstKind::Contract;
        spec.ctx.contract = true;
        self.instance(spec)
    }

    /// The type arguments of an instance of `def` keyed at `path` (`InstPath::key`): those
    /// given, and for each one left out (or left open by an open parameter of the owner) the
    /// provider chosen at `(path, Arg(p))` among the bound's, or `Ty::Param(p)` when none is
    /// (open question 12).
    fn fill_args(&mut self, path: &InstPath, def: DefId, given: &[Ty], at: At) -> Vec<Ty> {
        let program = self.cx.program;
        let params = &program.def(def).params;
        let mut out = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() {
            match given.get(i) {
                Some(t) if !matches!(t, Ty::Param(_)) => out.push(t.clone()),
                _ => {
                    let param = ParamId::new(i);
                    let Some(bound) = p.bound else {
                        out.push(Ty::Error);
                        continue;
                    };
                    let key = ChoiceKey::arg(&path.0, param);
                    out.push(match choices::provider(self.cx, key, bound, at) {
                        Some(d) => Ty::Inst {
                            def: d,
                            args: Vec::new(),
                        },
                        None => Ty::Param(param),
                    });
                }
            }
        }
        out
    }

    /// A group of `elem`s (02).
    fn group(&mut self, decl: Decl, elem: &Ty, count: &Count, elem_decl: &Ty) -> Slotted {
        let program = self.cx.program;
        let mut slot = None;
        let member = match count {
            Count::Member(place) => {
                match places::lookup(
                    program,
                    &self.cx.board,
                    self.oracle,
                    &Env::at(decl.owner),
                    place,
                ) {
                    Resolved::Slot(s) => {
                        slot = Some(s);
                        match self.oracle.count(&self.cx.board, s) {
                            Design::Known(Value::Range(r)) if r.lo == r.hi => r.lo,
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let (explicit, tail) = match groups::plan(count, member) {
            Plan::Members { explicit, tail } => (explicit, tail),
            Plan::Waiting => {
                let Count::Member(place) = count else {
                    unreachable!("only a member count waits")
                };
                if let Some(s) = slot {
                    let n = NotEvaluated {
                        scope: decl.owner,
                        at: decl.declared,
                        why: Why::Count(s),
                    };
                    if !self.cx.board.not_evaluated.contains(&n) {
                        self.cx.board.not_evaluated.push(n);
                    }
                }
                return Slotted::Waiting((**place).clone());
            }
            Plan::Invalid => {
                let at = match count {
                    Count::Member(p) => p.at,
                    _ => decl.declared,
                };
                let d = Diagnostic::error(
                    GROUP_COUNT,
                    at,
                    "a group's count is a whole number of at least 1",
                );
                if !self.cx.diagnostics.contains(&d) {
                    self.cx.report(d);
                }
                return Slotted::Group(Group {
                    explicit: Vec::new(),
                    tail: None,
                    count: CountRef::Member(slot.expect("a member count has a slot")),
                });
            }
        };
        let count_ref = match (count, tail) {
            (Count::Member(_), _) => CountRef::Member(slot.expect("a member count has a slot")),
            (_, None) => CountRef::Fixed(explicit),
            (_, Some(hi)) => {
                let c = crate::model::CountId::new(self.cx.board.counts.len());
                self.cx.board.counts.push(CountVar {
                    owner: decl.owner,
                    member: decl.member,
                    lo: explicit,
                    hi,
                    same_as: None,
                });
                CountRef::Var(c)
            }
        };
        let mut members = Vec::with_capacity(explicit as usize);
        for i in 0..explicit {
            let d = Decl {
                path: decl.path.index(i),
                key_path: decl.key_path.clone(),
                elem: Some(Elem::Nth(i)),
                ..decl.clone()
            };
            members.push(self.make(d, elem, elem_decl));
        }
        let tail = match count_ref {
            CountRef::Var(c) => {
                let mut ctx = decl.ctx.clone();
                // Inside a tail already, it is a tail of each of those members.
                ctx.mult = decl.ctx.mult.times(c, explicit);
                let d = Decl {
                    path: decl.path.tail(explicit),
                    key_path: decl.key_path.clone(),
                    elem: Some(Elem::Tail(explicit)),
                    ctx,
                    ..decl.clone()
                };
                Some((Box::new(self.make(d, elem, elem_decl)), c))
            }
            _ => None,
        };
        Slotted::Group(Group {
            explicit: members,
            tail,
            count: count_ref,
        })
    }

    /// A pin node, with its four built-in slots and a net of its own.
    fn pin(&mut self, decl: &Decl) -> PinId {
        let program = self.cx.program;
        let pin_def = program
            .builtins
            .pin
            .expect("the program has the built-in Pin");
        let id = PinId::new(self.cx.board.pins.len());
        let mut slots = BTreeMap::new();
        for (i, b) in program.def(pin_def).members.iter().enumerate() {
            let s = self.push_slot(Slot {
                owner: decl.owner,
                member: MemberId::new(i),
                pin: Some(id),
                elem: None,
                ty: b.ty.clone(),
                optional: false,
                class: crate::model::ClassId::new(0),
                mult: decl.ctx.mult.clone(),
            });
            slots.insert(b.name.as_str(), s);
        }
        let source = match (decl.ctx.line, decl.ctx.contract) {
            (Some(offer), _) => {
                let l = LineId::new(self.cx.board.lines.len());
                self.cx.board.lines.push(ILine {
                    offer,
                    node: id,
                    pin_slot: slots["pin"],
                    candidates: Vec::new(),
                    narrowed: None,
                });
                self.cx.board.offers[offer.index()].lines.push(l);
                PinSource::Line(l)
            }
            (None, true) => PinSource::Contract,
            (None, false)
                if netsmith_semantics::query::area_of(
                    program,
                    self.cx.board.inst(decl.owner).def,
                )
                .is_some() =>
            {
                PinSource::Area
            }
            (None, false) => PinSource::Port,
        };
        let net = NetId::new(self.cx.board.nets.len());
        self.cx.board.nets.push(Net {
            pins: vec![id],
            name: NetName::Derived(String::new()),
            boundary: false,
            mult: decl.ctx.mult.clone(),
        });
        self.cx.board.pins.push(PinNode {
            owner: decl.owner,
            member: decl.member,
            source,
            net,
            current: slots["current"],
            kind: slots["kind"],
            net_name: slots["net"],
            part_pin: slots["pin"],
            elem: decl.elem,
            mult: decl.ctx.mult.clone(),
        });
        id
    }

    /// A value slot, in a class of its own.
    fn slot(&mut self, decl: &Decl, ty: Ty) -> SlotId {
        let optional = self
            .program()
            .member(self.cx.board.inst(decl.owner).def, decl.member)
            .optional;
        self.push_slot(Slot {
            owner: decl.owner,
            member: decl.member,
            pin: None,
            elem: decl.elem,
            ty,
            optional,
            class: crate::model::ClassId::new(0),
            mult: decl.ctx.mult.clone(),
        })
    }

    fn push_slot(&mut self, mut slot: Slot) -> SlotId {
        let id = SlotId::new(self.cx.board.slots.len());
        slot.class = crate::model::ClassId::new(self.cx.board.classes.len());
        self.cx.board.classes.push(ValueClass::new(vec![id]));
        self.cx.board.slots.push(slot);
        id
    }

    /// Gives each pin a part's tables list its row, and the packages it is in when not every
    /// table lists it (07 4.1.3).
    fn rows(&mut self, part: InstId) {
        let program = self.cx.program;
        let d = program.def(self.cx.board.inst(part).def);
        let all: BTreeSet<String> = d.pins.iter().flat_map(|t| t.packages.clone()).collect();
        let mut found: BTreeMap<PinId, (usize, usize, BTreeSet<String>, usize)> = BTreeMap::new();
        for (t, table) in d.pins.iter().enumerate() {
            for (r, row) in table.rows.iter().enumerate() {
                let Resolved::Pin(p) =
                    places::lookup(program, &self.cx.board, &NoFlow, &Env::at(part), &row.pin)
                else {
                    continue;
                };
                let e = found.entry(p).or_insert((t, r, BTreeSet::new(), 0));
                e.2.extend(table.packages.iter().cloned());
                e.3 += 1;
            }
        }
        for (p, (table, row, packages, tables)) in found {
            let every = tables >= d.pins.len() || packages == all;
            let pin = &mut self.cx.board.pins[p.index()];
            if matches!(pin.source, PinSource::Port | PinSource::Contract) {
                pin.source = PinSource::Row {
                    table,
                    row,
                    packages: (!every).then_some(packages),
                };
            }
        }
    }
}

/// Where the member `m` of `def` is declared: a pin row's, an offer's, or the generic's
/// member it is inherited from; a built-in member is at its definition.
pub(crate) fn member_at(program: &Program, def: DefId, m: MemberId) -> At {
    let mut def = def;
    let mut m = m;
    for _ in 0..32 {
        match &program.member(def, m).origin {
            Origin::Declared(a) | Origin::PinRow(a) | Origin::Offer(a) => return *a,
            Origin::Inherited { from, member } => {
                def = *from;
                m = *member;
            }
            Origin::BuiltIn => break,
        }
    }
    program.def(def).at
}

// ---------------------------------------------------------------------------------------------
// Statements
// ---------------------------------------------------------------------------------------------

struct Statements<'a, 'p> {
    program: &'p Program,
    board: &'a Board,
    out: Vec<Placed<'p>>,
}

impl<'p> Statements<'_, 'p> {
    fn instance(&mut self, inst: InstId) {
        let program = self.program;
        let i = self.board.inst(inst);
        for d in run_defs(program, i.def) {
            let def = program.def(d);
            let env = Env::at(inst);
            self.list(d, Section::Body, &def.body, &env, &[]);
            if let Some(support) = &def.support {
                self.list(d, Section::Support, support, &env, &[]);
            }
            for (k, case) in def.cases.iter().enumerate() {
                self.list(d, Section::Case(k), &case.body, &env, &[]);
            }
        }
        for s in &i.members {
            for child in children(s) {
                self.instance(child);
            }
        }
    }

    fn list(
        &mut self,
        def: DefId,
        section: Section,
        list: &'p [Stmt],
        env: &Env,
        arms: &[(InstId, Arm)],
    ) {
        let program = self.program;
        for s in list {
            self.out.push(Placed {
                env: env.clone(),
                stmt: s,
                def,
                section,
                arms: arms.to_vec(),
            });
            match s {
                Stmt::Decl { member, block } => {
                    if block.is_empty() {
                        continue;
                    }
                    let at = self.board.inst(env.scope());
                    let Some(m) = places::map_member(program, at.def, def, *member) else {
                        continue;
                    };
                    for child in children(at.member(m)) {
                        self.list(def, section, block, &env.enter(child), arms);
                    }
                }
                Stmt::If {
                    then,
                    otherwise,
                    branch,
                    ..
                } => {
                    for (k, body) in [then, otherwise].into_iter().enumerate() {
                        self.arm(def, section, *branch, k, body, env, arms, env.scope());
                    }
                }
                Stmt::Match {
                    arms: list, branch, ..
                } => {
                    for (k, (_, body)) in list.iter().enumerate() {
                        self.arm(def, section, *branch, k, body, env, arms, env.scope());
                    }
                }
                Stmt::For { binder, set, body } => {
                    match places::elements(program, self.board, &NoFlow, env, set) {
                        Some(items) => {
                            for (item, _) in items {
                                self.list(def, section, body, &env.bind(*binder, item), arms);
                            }
                        }
                        None => {
                            let each = Resolved::Each(Box::new(set.clone()));
                            self.list(def, section, body, &env.bind(*binder, each), arms);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn arm(
        &mut self,
        def: DefId,
        section: Section,
        branch: BranchId,
        k: usize,
        body: &'p [Stmt],
        env: &Env,
        arms: &[(InstId, Arm)],
        scope: InstId,
    ) {
        let arm = Arm::new(branch, k);
        if arm_state(self.program, self.board, scope, def, arm) == ArmState::NotTaken {
            return;
        }
        let mut inner = arms.to_vec();
        inner.push((scope, arm));
        self.list(def, section, body, env, &inner);
    }
}

/// The instances a member holds: itself, or a group's explicit members and its tail.
pub(crate) fn children(s: &Slotted) -> Vec<InstId> {
    match s {
        Slotted::Inst(i) => vec![*i],
        Slotted::Group(g) => groups::elements(g)
            .into_iter()
            .filter_map(|(s, _)| match s {
                Slotted::Inst(i) => Some(i),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use netsmith_semantics::ir::{TExprKind, walk::Section};
    use netsmith_semantics::source::ModulePath;
    use netsmith_semantics::{CatalogOrigin, Checked, LangItems, Options, SourceSet, check};

    use super::*;
    use crate::Work;
    use crate::choices::Choices;
    use crate::layout::Layouts;
    use crate::messages;

    /// The proof and the fixtures, checked (as `tests/common` loads them).
    fn checked() -> Checked {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut set = SourceSet::from_dir(&dir.join("../../docs/spec/proof"), "proof").unwrap();
        let src = SourceSet::from_dir(&dir.join("tests/fixtures/src"), "src").unwrap();
        set.modules.extend(src.modules);
        set.add_catalogs(
            &dir.join("../netsmith-semantics/tests/fixtures/proof/catalogs"),
            CatalogOrigin::Std,
        )
        .unwrap();
        let checked = check(
            &set,
            &Options {
                lang: LangItems {
                    mating: Some(netsmith_semantics::ItemPath::new("src::mating", "Mating")),
                    ..LangItems::proof()
                },
            },
        );
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        checked
    }

    fn unit(checked: &Checked, module: &str, name: &str) -> DefId {
        checked
            .program
            .def_named(&ModulePath::parse(module), name)
            .unwrap()
    }

    /// What `r` names, as a test reads it.
    fn text(cx: &Cx<'_>, r: &Resolved) -> String {
        let (p, b) = (cx.program, &cx.board);
        match r {
            Resolved::Slot(s) => messages::slot_path(p, b, *s),
            Resolved::Pin(x) => messages::pin_path(p, b, *x),
            Resolved::Inst(i) => messages::inst_path(b, *i),
            Resolved::Element(i, m) => {
                let factors: Vec<String> = m
                    .factors
                    .iter()
                    .map(|f| format!(" #{} {}", f.count.index(), f.lo))
                    .collect();
                format!("{}{}", messages::inst_path(b, *i), factors.concat())
            }
            other => format!("{other:?}"),
        }
    }

    fn first_place(e: &netsmith_semantics::ir::TExpr) -> Option<&Place> {
        match &e.kind {
            TExprKind::Place(p) | TExprKind::Given(p) => Some(p),
            TExprKind::Bin(_, a, b) => first_place(a).or_else(|| first_place(b)),
            TExprKind::Not(a) | TExprKind::Neg(a) => first_place(a),
            _ => None,
        }
    }

    #[test]
    fn a_providers_statements_reach_its_members_through_the_generic() {
        let checked = checked();
        let p = &checked.program;
        let choices = Choices::none();
        let u = unit(&checked, "src::boards::buck", "BuckSupply");
        let mut cx = Cx::new(
            p,
            &checked.sources,
            u,
            &choices,
            Layouts::default(),
            Work::default(),
        );
        build(&mut cx, &NoFlow);
        let stmts = statements(&mut cx);
        let name = |d: DefId| p.def(d).name.as_str();
        let at = |s: &Placed<'_>| cx.board.inst(s.env.owner()).path.dotted();

        // `Part`'s checks run at every part, and `.temp_min` is the part's own member (06
        // 4.4.1): `Inductor` provides `Part`.
        let part_checks: Vec<&Placed<'_>> = stmts
            .iter()
            .filter(|s| name(s.def) == "Part" && at(s) == ".reg.inductor")
            .filter(|s| matches!(s.stmt, Stmt::Check(_)))
            .collect();
        assert_eq!(part_checks.len(), 5);
        // `Board`'s check runs once, at the board itself (06 4.6.5).
        let board_checks: Vec<String> = stmts
            .iter()
            .filter(|s| name(s.def) == "Board" && matches!(s.stmt, Stmt::Check(_)))
            .map(at)
            .collect();
        assert_eq!(board_checks, vec!["."]);
        let Stmt::Check(i) = part_checks[0].stmt else {
            unreachable!()
        };
        let cond = &p.def(part_checks[0].def).checks[*i].cond;
        let place = first_place(cond).expect("a check that reads a member");
        let r = lookup_test(&cx, &part_checks[0].env, place);
        assert_eq!(r, ".reg.inductor.temp_max");
        // The first check is in an arm of `Part`'s first branch, at the part.
        assert_eq!(part_checks[0].arms.len(), 1);
        assert_eq!(
            cx.board.inst(part_checks[0].arms[0].0).path.dotted(),
            ".reg.inductor"
        );

        // `Buck`'s `.ic.vin ~ .vin`: `.ic: Ic` is `Zbuck`, whose `.vin` is `BuckIc`'s.
        let join = stmts
            .iter()
            .find(|s| name(s.def) == "Buck" && matches!(s.stmt, Stmt::Join(_)))
            .unwrap();
        let Stmt::Join(j) = join.stmt else {
            unreachable!()
        };
        assert_eq!(lookup_test(&cx, &join.env, &j.left), ".reg.ic.vin");
        assert_eq!(lookup_test(&cx, &join.env, &j.right), ".reg.vin");
        // Its pairs reach `Zbuck`'s pins.
        let pairs: Vec<(String, String)> = j
            .pairs
            .iter()
            .map(|(l, r)| {
                (
                    lookup_test(&cx, &join.env, l),
                    lookup_test(&cx, &join.env, r),
                )
            })
            .collect();
        assert_eq!(
            pairs,
            [
                (".reg.ic.vin.pos".to_string(), ".reg.vin.pos".to_string()),
                (".reg.ic.vin.neg".to_string(), ".reg.vin.neg".to_string()),
            ]
        );

        // `BuckIc`'s own join runs at `.reg.ic` (06 4.3.1).
        let ic_join = stmts
            .iter()
            .find(|s| name(s.def) == "BuckIc" && matches!(s.stmt, Stmt::Join(_)))
            .unwrap();
        assert_eq!(at(ic_join), ".reg.ic");
        let Stmt::Join(j) = ic_join.stmt else {
            unreachable!()
        };
        assert_eq!(lookup_test(&cx, &ic_join.env, &j.left), ".reg.ic.sw.neg");

        // `Zbuck`'s support section is listed as such, at the part.
        assert!(
            stmts
                .iter()
                .any(|s| s.section == Section::Support && at(s) == ".reg.ic")
        );

        // A declaration's block runs at the new member, the enclosing instance one out.
        let block = stmts
            .iter()
            .find(|s| s.env.blocks.len() == 2 && name(s.def) == "BuckSupply")
            .unwrap();
        // The first is `.input: Rail { .voltage &= 12V +/- 10%; ... }`.
        assert_eq!(cx.board.inst(block.env.scope()).path.dotted(), ".input");
    }

    #[test]
    fn a_for_runs_once_per_element_and_once_for_the_tail() {
        let checked = checked();
        let p = &checked.program;
        let choices = Choices::none();
        let u = unit(&checked, "src::boards::buck", "BuckSupply");
        let mut cx = Cx::new(
            p,
            &checked.sources,
            u,
            &choices,
            Layouts::default(),
            Work::default(),
        );
        build(&mut cx, &NoFlow);
        let stmts = statements(&mut cx);
        let bound: Vec<String> = stmts
            .iter()
            .filter(|s| p.def(s.def).name == "Buck" && matches!(s.stmt, Stmt::Relation(_)))
            .filter_map(|s| s.env.binders.first().map(|(_, r)| text(&cx, r)))
            .collect();
        assert_eq!(
            bound,
            [
                ".reg.input_cap[0]",
                ".reg.input_cap[1..] #0 1",
                ".reg.output_cap[0]",
                ".reg.output_cap[1..] #1 1",
            ]
        );
        // A group's block runs at each member: `Zbuck`'s `.cboot` block once, and none of
        // `Buck`'s groups has one.
        let in_tail = stmts
            .iter()
            .filter(|s| cx.board.inst(s.env.owner()).path.0 == "reg.output_cap[1..]")
            .count();
        assert!(in_tail > 0, "a tail's own statements are listed");
    }

    #[test]
    fn an_arm_not_taken_is_not_listed() {
        let checked = checked();
        let p = &checked.program;
        let choices = Choices::none();
        let u = unit(&checked, "src::boards::buck", "BuckSupply");
        let mut cx = Cx::new(
            p,
            &checked.sources,
            u,
            &choices,
            Layouts::default(),
            Work::default(),
        );
        build(&mut cx, &NoFlow);
        let count = |cx: &mut Cx<'_>| {
            statements(cx)
                .iter()
                .filter(|s| p.def(s.def).name == "BuckIc" && !s.arms.is_empty())
                .count()
        };
        assert_eq!(count(&mut cx), 1, "`.reverse_drop ?= ...`, undecided");
        let ic = cx.board.inst_at("reg.ic").unwrap();
        let b = cx
            .board
            .branches
            .iter_mut()
            .find(|b| b.inst == ic && p.def(b.def).name == "BuckIc")
            .unwrap();
        b.state = BranchState::Taken(1);
        assert_eq!(count(&mut cx), 0);
    }

    fn lookup_test(cx: &Cx<'_>, env: &Env, place: &Place) -> String {
        text(
            cx,
            &places::lookup(cx.program, &cx.board, &NoFlow, env, place),
        )
    }
}
