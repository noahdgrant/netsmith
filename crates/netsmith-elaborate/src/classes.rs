//! Value classes (05 4.2.2; design 3.3): a slot of an interface's shared value member unions
//! with the same member of each interface it is joined whole to (`Join::interfaces`), at
//! every depth, less `own`. Nothing else unions: `==` does not state (04 4.4.2).
//!
//! - A join counts once it is unconditional or in arms that are all taken: one in an arm not
//!   decided yet waits for a later round of the driver's loop, and one in an arm left to the
//!   solver is `branches.rs`'s error (11 4.3.6).
//! - A group of interfaces joined to a group (`Join::pairs`) unions member by member.
//! - Classes are rebuilt from scratch each round, numbered by their first slot, so the class
//!   of a slot made in a later round is stable once the joins are.
//! - A pin's built-in slots are not unioned here. **`.pin` slots** stay one per line.
//!   **`.net` slots** take their net as their class (05 4.5), which only the nets know:
//!   `nets::build` calls [`merge`] with the `.net` slots of each net once the union-find is
//!   done; `flow::record` then reads the merged classes, and leaves the net's naming rules
//!   (row 3 and two `.net` defaults on one net) to `nets.rs`, so each is reported once.
//!
//! This file belongs to EP3.

use netsmith_semantics::ir::{Program, Stmt};

use crate::elab::{Cx, Placed};
use crate::flow::{self, Guard};
use crate::groups;
use crate::model::{Board, ClassId, InstId, InstKind, SlotId, Slotted, ValueClass};
use crate::places::{self, Resolved};

/// Builds `cx.board.classes` and sets every slot's `class`, from the joins of `stmts`.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>]) {
    let program = cx.program;
    let mut sets = Sets::new(cx.board.slots.len());
    let oracle = crate::NoFlow;
    for p in stmts {
        let Stmt::Join(j) = p.stmt else { continue };
        if flow::guard(program, &cx.board, p) != Guard::Taken {
            continue;
        }
        for (l, r) in j.interfaces.iter().chain(&j.pairs) {
            let a = places::lookup(program, &cx.board, &oracle, &p.env, l);
            let b = places::lookup(program, &cx.board, &oracle, &p.env, r);
            same(program, &cx.board, &mut sets, &a, &b, 0);
        }
    }
    assign(&mut cx.board, &mut sets);
}

/// Puts each list of `groups` in one class, keeping the classes there are, and renumbers the
/// classes by their first slot. The seam for the nets: `nets::build` gives the `.net` slots
/// of each net, so a net's name is one class (05 4.5).
pub(crate) fn merge(board: &mut Board, groups: &[Vec<SlotId>]) {
    let mut sets = Sets::new(board.slots.len());
    for class in &board.classes {
        for w in class.slots.windows(2) {
            sets.union(w[0].index(), w[1].index());
        }
    }
    for slots in groups {
        for w in slots.windows(2) {
            sets.union(w[0].index(), w[1].index());
        }
    }
    assign(board, &mut sets);
}

/// Unions the shared values of each pair of interface instances in `pairs`, as a join of the
/// two would, keeping the classes there are: the seam for a system's carried ports
/// (`system::build`, 06 4.7.3), which only the nets show.
pub(crate) fn join(program: &Program, board: &mut Board, pairs: &[(InstId, InstId)]) {
    if pairs.is_empty() {
        return;
    }
    let mut sets = Sets::new(board.slots.len());
    for class in &board.classes {
        for w in class.slots.windows(2) {
            sets.union(w[0].index(), w[1].index());
        }
    }
    for &(a, b) in pairs {
        insts(program, board, &mut sets, a, b, 0);
    }
    assign(board, &mut sets);
}

/// How deep interfaces nest inside one another: a guard against a cycle, which a tree cannot
/// have.
const MAX_DEPTH: u32 = 64;

/// Unions what two places name, when they are interfaces (or groups of them) joined whole.
fn same(program: &Program, board: &Board, sets: &mut Sets, a: &Resolved, b: &Resolved, depth: u32) {
    match (a, b) {
        (
            Resolved::Inst(x) | Resolved::Element(x, _),
            Resolved::Inst(y) | Resolved::Element(y, _),
        ) => insts(program, board, sets, *x, *y, depth),
        (Resolved::Group(g), Resolved::Group(h)) => {
            let (ga, gb) = (groups::elements(g), groups::elements(h));
            if ga.len() == gb.len() {
                for ((sa, _), (sb, _)) in ga.iter().zip(&gb) {
                    slotted(program, board, sets, sa, sb, depth);
                }
            }
        }
        _ => {}
    }
}

/// Unions the shared value members of two interface instances, and of the interfaces in
/// them, less `own` members and all in them (05 4.2.2).
fn insts(program: &Program, board: &Board, sets: &mut Sets, a: InstId, b: InstId, depth: u32) {
    if a == b || depth > MAX_DEPTH {
        return;
    }
    let (ia, ib) = (board.inst(a), board.inst(b));
    let (da, db) = (program.def(ia.def), program.def(ib.def));
    for (m, member) in da.members.iter().enumerate() {
        if member.own {
            continue;
        }
        let Some(mb) = db.member_named(&member.name) else {
            continue;
        };
        if db.member(mb).own {
            continue;
        }
        let (sa, sb) = (&ia.members[m], ib.member(mb));
        slotted(program, board, sets, sa, sb, depth + 1);
    }
}

fn slotted(
    program: &Program,
    board: &Board,
    sets: &mut Sets,
    a: &Slotted,
    b: &Slotted,
    depth: u32,
) {
    match (a, b) {
        (Slotted::Value(x), Slotted::Value(y)) => sets.union(x.index(), y.index()),
        (Slotted::Inst(x), Slotted::Inst(y))
            if is_interface(board, *x) && is_interface(board, *y) =>
        {
            insts(program, board, sets, *x, *y, depth)
        }
        (Slotted::Group(g), Slotted::Group(h)) => {
            let (ga, gb) = (groups::elements(g), groups::elements(h));
            if ga.len() == gb.len() {
                for ((sa, _), (sb, _)) in ga.iter().zip(&gb) {
                    slotted(program, board, sets, sa, sb, depth + 1);
                }
            }
        }
        _ => {}
    }
}

fn is_interface(board: &Board, i: InstId) -> bool {
    matches!(
        board.inst(i).kind,
        InstKind::Interface | InstKind::Offer | InstKind::Taker
    )
}

/// Writes the sets as `board.classes`, numbered by their first slot.
fn assign(board: &mut Board, sets: &mut Sets) {
    let n = board.slots.len();
    let mut class_of_root: Vec<Option<ClassId>> = vec![None; n];
    let mut classes: Vec<ValueClass> = Vec::new();
    for (s, slot) in board.slots.iter_mut().enumerate() {
        let root = sets.find(s);
        let c = *class_of_root[root].get_or_insert_with(|| {
            classes.push(ValueClass::new(Vec::new()));
            ClassId::new(classes.len() - 1)
        });
        classes[c.index()].slots.push(SlotId::new(s));
        slot.class = c;
    }
    board.classes = classes;
}

/// Disjoint sets of slots, by index.
struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    fn new(n: usize) -> Sets {
        Sets {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.parent[r] != r {
            r = self.parent[r];
        }
        let mut x = x;
        while self.parent[x] != r {
            let next = self.parent[x];
            self.parent[x] = r;
            x = next;
        }
        r
    }

    /// Unions two sets; the smaller index stays the root, so a class keeps its first slot.
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            self.parent[hi] = lo;
        }
    }
}
