//! Pins left open and pins that must stay open (05 4.6; 07 4.1.5; 12 2.2; design 3.2):
//! a part or contract pin whose effective kind must be joined, and that is not joined, not
//! `may_float` and not `unused`; and a `no_connect` pin that is joined.
//!
//! - **The effective kind** (12 2.2) is the pin's `.kind` once the design gives it one
//!   variant: the flow's value of the slot, or else a constant `&=` on it in a statement that
//!   holds (an interface's role, `.scl.kind &= PinKind::Input`); otherwise the row's kind.
//! - **Must be joined** (07's table, its owner's choice 2): `power` and `input` must, the
//!   other kinds need not, `no_connect` never; `must_join` makes a pin that may float by its
//!   kind one that must, and `may_float` the other way.
//! - **Joined** (07 4.1.5, open question 2): the pin's net holds a pin of another part (or of
//!   an open generic), a line of another part's offer, a port of a bundle the board
//!   declares, or an area's copper (P9 4.8). A part's own pins count only through such a net, which is how page 07's
//!   `.u.en ~ .u.vin.pos` is joined.
//! - **`unused .x`** (05 4.6.3) names a pin, or an instance whose every pin, at any depth, is
//!   meant to stay open.
//! - **Which message** (open question 3): 07's, which names the row's datasheet name and the
//!   kind, for a part's pin with a row; 05's for a pin of an open generic when every candidate
//!   provider is a part whose row for the pin must be joined. A generic with a module among its
//!   providers waits for the choice. A pin a package lacks is not reported: it becomes a
//!   constraint on the row (design 1.4), unless the design states the part's `.package` and
//!   the pin is in it (page 07's `Probe`, `.package &= "DFN-8-EP"`). An alias is its target's
//!   pin and is not reported.
//!
//! Each pin is reported once per board, at the declaration of its part.
//!
//! Rules: rows 4, 5 and 6 of design 1.2.
//!
//! This file belongs to EP2.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ids::{DefId, MemberId};
use netsmith_semantics::ir::{
    DefKind, PinFacts, PinKind, PinRow, Program, RelOp, Step, Stmt, TExprKind, Value,
};

use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::messages;
use crate::model::{Board, Design, InstId, InstKind, PinId, PinSource, Slotted};
use crate::nets::{self, part_of};
use crate::places::{self, Resolved};

/// A pin of an open generic that every candidate leaves unjoined (05 4.6.3; row 4).
pub const UNJOINED_CONTRACT: &str = "05-pin-unjoined";

/// A part's pin that must be joined and is not (07 4.1.5; row 5).
pub const UNJOINED: &str = "07-pin-unjoined";

/// A `no_connect` pin that is joined (07 4.1.5; row 6).
pub const NO_CONNECT: &str = "07-no-connect-joined";

/// `PinKind`'s variants, in the built-in enum's order.
const KINDS: [PinKind; 8] = [
    PinKind::Power,
    PinKind::Input,
    PinKind::Output,
    PinKind::Bidirectional,
    PinKind::TriState,
    PinKind::OpenDrain,
    PinKind::Passive,
    PinKind::NoConnect,
];

/// Reports every pin left open that must be joined, and every joined `no_connect` pin, once
/// per board.
pub(crate) fn check(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    let (unused_pins, unused_insts) = unused(cx, stmts, oracle);
    let narrowed = narrowed_kinds(cx, stmts, oracle);
    // A net a system's join or mate links to another board's is joined (06 4.7).
    let linked: BTreeSet<_> = cx
        .system
        .iter()
        .flat_map(|s| &s.links)
        .flat_map(|l| [l.left, l.right])
        .map(|p| cx.board.pin(p).net)
        .collect();
    let program = cx.program;
    let nets = summarise(&mut cx.work.steps, &cx.board);
    let mut found = Vec::new();
    for p in 0..cx.board.pins.len() {
        let id = PinId::new(p);
        let board = &cx.board;
        let pin = board.pin(id);
        let Some(part) = part_of(board, pin.owner) else {
            continue;
        };
        let stated = stated_kind(program, board, oracle, id).or(narrowed.get(&id).copied());
        let open = || {
            !joined(board, &nets, id, part)
                && !linked.contains(&pin.net)
                && !under(board, id, &unused_pins, &unused_insts)
        };
        let path = || messages::pin_path(program, board, id);
        let at = board.inst(part).declared;
        // A pin some packages lack exists once the design states the part's package (07
        // 4.1.3): a narrowing to one it is in makes it a pin like any other.
        let present = match &pin.source {
            PinSource::Row {
                packages: Some(set),
                ..
            } => package(program, board, oracle, part).is_some_and(|p| set.contains(&p)),
            _ => true,
        };
        match &pin.source {
            PinSource::Row { table, row, .. } if present => {
                let r = &program.def(board.inst(part).def).pins[*table].rows[*row];
                let kind = stated.or(r.facts.kind);
                if kind == Some(PinKind::NoConnect) {
                    if joined(board, &nets, id, part) {
                        let message =
                            format!("`{}` is a no-connect pin and must stay open", path());
                        found.push(Diagnostic::error(NO_CONNECT, at, message));
                    }
                } else if must_join(kind, &r.facts) && open() {
                    let word = kind.map_or("pin", PinKind::word);
                    let message = format!(
                        "`{}` ({}, {word}) is joined to nothing; join it, or mark it unused",
                        path(),
                        r.name
                    );
                    found.push(Diagnostic::error(UNJOINED, at, message));
                }
            }
            PinSource::Contract if board.inst(part).kind == InstKind::Contract => {
                if pin.elem.is_some() {
                    continue;
                }
                let generic = board.inst(part).def;
                let route = route(board, id, part);
                if every_candidate_must_join(program, generic, &route, stated) && open() {
                    let message = format!(
                        "`{}` is joined to nothing; join it, mark it unused, or its pin table says whether it may float",
                        path()
                    );
                    found.push(Diagnostic::error(UNJOINED_CONTRACT, at, message));
                }
            }
            _ => {}
        }
    }
    for d in found {
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
}

/// The package the design states for the part `part` before the solve: its `.package`, when
/// the flow knows it.
fn package(program: &Program, board: &Board, oracle: &dyn Oracle, part: InstId) -> Option<String> {
    let inst = board.inst(part);
    let m = program.def(inst.def).member_named("package")?;
    let Slotted::Value(slot) = inst.member(m) else {
        return None;
    };
    match oracle.value(board, *slot) {
        Design::Known(Value::Text(p)) => Some(p),
        _ => None,
    }
}

/// Whether a pin of `kind` with `facts` must be joined (07's table and its choice 2).
fn must_join(kind: Option<PinKind>, facts: &PinFacts) -> bool {
    let by_kind = matches!(kind, Some(PinKind::Power | PinKind::Input));
    kind != Some(PinKind::NoConnect) && (by_kind || facts.must_join) && !facts.may_float
}

/// What a pin node counts for in its net when another pin of it asks whether it is joined.
#[derive(Clone, Copy, PartialEq)]
enum Counts {
    /// Joins any other pin: a port of a bundle the board declares, or an area's copper.
    Always,
    /// Joins a pin of any part but this one: a pin of the part, or a line of its offer.
    Part(InstId),
    /// Joins nothing.
    Never,
}

/// What a net holds that may join one of its pins: how many pin nodes count for every pin,
/// and how many for every pin but those of each part. Built once per check, so the question
/// `joined` asks of a large net costs a lookup, not a walk of the net per pin.
#[derive(Default)]
struct NetSummary {
    always: usize,
    parts: usize,
    by_part: BTreeMap<InstId, usize>,
}

/// What the pin node `q` counts for in its net.
fn counts(board: &Board, q: PinId) -> Counts {
    let other = board.pin(q);
    match other.source {
        PinSource::Line(l) => Counts::Part(board.offers[board.lines[l.index()].offer.index()].part),
        PinSource::Port if nets::board_bundle(board, other.owner) => Counts::Always,
        // An area's copper joins every pad of its net (P9 4.8).
        PinSource::Area => Counts::Always,
        _ => part_of(board, other.owner).map_or(Counts::Never, Counts::Part),
    }
}

/// Every net's summary, by `NetId` index, one step per pin node.
fn summarise(steps: &mut u64, board: &Board) -> Vec<NetSummary> {
    let mut out: Vec<NetSummary> = board.nets.iter().map(|_| NetSummary::default()).collect();
    for (n, net) in board.nets.iter().enumerate() {
        let sum = &mut out[n];
        for &q in &net.pins {
            *steps += 1;
            match counts(board, q) {
                Counts::Always => sum.always += 1,
                Counts::Part(o) => {
                    sum.parts += 1;
                    *sum.by_part.entry(o).or_default() += 1;
                }
                Counts::Never => {}
            }
        }
    }
    out
}

/// Whether the pin `pin` of the part `part` is joined (open question 2): its net holds,
/// besides `pin` itself (every pin node is on its net once), a pin node that counts for
/// `part`'s pins.
fn joined(board: &Board, nets: &[NetSummary], pin: PinId, part: InstId) -> bool {
    let sum = &nets[board.pin(pin).net.index()];
    let own = counts(board, pin);
    let always = sum.always - usize::from(own == Counts::Always);
    let parts = sum.parts - usize::from(matches!(own, Counts::Part(_)));
    let same =
        sum.by_part.get(&part).copied().unwrap_or(0) - usize::from(own == Counts::Part(part));
    always > 0 || parts > same
}

/// Whether `unused` names the pin or an instance it is in.
fn under(board: &Board, pin: PinId, pins: &BTreeSet<PinId>, insts: &BTreeSet<InstId>) -> bool {
    if pins.contains(&pin) {
        return true;
    }
    let mut cur = Some(board.pin(pin).owner);
    while let Some(i) = cur {
        if insts.contains(&i) {
            return true;
        }
        cur = board.inst(i).parent.map(|(p, _)| p);
    }
    false
}

/// The pins and the instances `unused` names, in the statements that hold.
fn unused(
    cx: &mut Cx<'_>,
    stmts: &[Placed<'_>],
    oracle: &dyn Oracle,
) -> (BTreeSet<PinId>, BTreeSet<InstId>) {
    let mut pins = BTreeSet::new();
    let mut insts = BTreeSet::new();
    for s in stmts {
        let Stmt::Unused(list) = s.stmt else { continue };
        if !nets::active(cx, s) {
            continue;
        }
        for place in list {
            let mut todo = vec![places::resolve(cx, oracle, &s.env, place)];
            while let Some(r) = todo.pop() {
                match r {
                    Resolved::Pin(p) => {
                        pins.insert(p);
                    }
                    Resolved::Inst(i) | Resolved::Element(i, _) => {
                        insts.insert(i);
                    }
                    Resolved::Group(g) => {
                        for (m, _) in groups::elements(&g) {
                            match m {
                                Slotted::Pin(p) => todo.push(Resolved::Pin(p)),
                                Slotted::Inst(i) => todo.push(Resolved::Inst(i)),
                                Slotted::Group(h) => todo.push(Resolved::Group(h)),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    (pins, insts)
}

/// The kind the flow gives the pin's `.kind`, when it is one variant.
fn stated_kind(
    program: &Program,
    board: &Board,
    oracle: &dyn Oracle,
    pin: PinId,
) -> Option<PinKind> {
    match oracle.value(board, board.pin(pin).kind) {
        Design::Known(v) => kind_of(program, &v),
        _ => None,
    }
}

/// A constant `PinKind` value as a kind: one variant, or a set of one.
fn kind_of(program: &Program, v: &Value) -> Option<PinKind> {
    let pin_kind = program.builtins.pin_kind?;
    match v {
        Value::Variant(e, x) if *e == pin_kind => KINDS.get(x.index()).copied(),
        Value::Variants(e, set) if *e == pin_kind && set.len() == 1 => {
            KINDS.get(set.first()?.index()).copied()
        }
        _ => None,
    }
}

/// Each pin's `.kind` that a constant `&=` in a statement that holds narrows to one variant:
/// what the flow will give, read from the statements until it does.
fn narrowed_kinds(
    cx: &mut Cx<'_>,
    stmts: &[Placed<'_>],
    oracle: &dyn Oracle,
) -> BTreeMap<PinId, PinKind> {
    let mut out = BTreeMap::new();
    let Some(pin_def) = cx.program.builtins.pin else {
        return out;
    };
    for s in stmts {
        let Stmt::Relation(r) = s.stmt else { continue };
        if r.op != RelOp::Narrow || !nets::active(cx, s) {
            continue;
        }
        let (TExprKind::Place(place), TExprKind::Const(v)) = (&r.left.kind, &r.right.kind) else {
            continue;
        };
        let Some(kind) = kind_of(cx.program, v) else {
            continue;
        };
        let Resolved::Slot(slot) = places::resolve(cx, oracle, &s.env, place) else {
            continue;
        };
        let slot = cx.board.slot(slot);
        if let Some(pin) = slot.pin
            && cx.program.member(pin_def, slot.member).name == "kind"
        {
            out.insert(pin, kind);
        }
    }
    out
}

/// The members from the open generic `part` down to the pin `pin`: the generic's member,
/// then each interface's.
fn route(board: &Board, pin: PinId, part: InstId) -> Vec<MemberId> {
    let p = board.pin(pin);
    let mut out = vec![p.member];
    let mut cur = p.owner;
    while cur != part {
        let Some((parent, m)) = board.inst(cur).parent else {
            break;
        };
        out.push(m);
        cur = parent;
    }
    out.reverse();
    out
}

/// Whether the generic has candidates, every one a part whose row for the pin at `route`
/// must be joined in every package (open question 3). `stated` is the kind the design gives
/// the pin, which every candidate's pin takes.
fn every_candidate_must_join(
    program: &Program,
    generic: DefId,
    route: &[MemberId],
    stated: Option<PinKind>,
) -> bool {
    let candidates = program.providers.of(generic);
    !candidates.is_empty()
        && candidates.iter().all(|&d| {
            let def = program.def(d);
            def.kind == DefKind::Part
                && !def.pins.is_empty()
                && def.pins.iter().all(|table| {
                    table
                        .rows
                        .iter()
                        .find(|r| names(program, d, generic, route, r))
                        .is_some_and(|r| must_join(stated.or(r.facts.kind), &r.facts))
                })
        })
}

/// Whether the row `row` of the provider `def` is the pin at `route` of the generic.
fn names(program: &Program, def: DefId, generic: DefId, route: &[MemberId], row: &PinRow) -> bool {
    let steps = &row.pin.steps;
    if steps.len() != route.len() || route.is_empty() {
        return false;
    }
    let Some(Step::Member(d0, m0)) = steps.first() else {
        return false;
    };
    let mine = places::map_member(program, def, *d0, *m0);
    if mine.is_none() || mine != places::map_member(program, def, generic, route[0]) {
        return false;
    }
    steps[1..]
        .iter()
        .zip(&route[1..])
        .all(|(s, m)| matches!(s, Step::Member(_, x) if x == m))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use netsmith_semantics::ids::BranchId;
    use netsmith_semantics::source::{ModulePath, SourceFile};
    use netsmith_semantics::{CatalogOrigin, LangItems, Options, SourceSet, check as check_src};

    use super::*;
    use crate::Work;
    use crate::choices::Choices;
    use crate::elab::NoFlow;
    use crate::layout::Layouts;
    use crate::model::BranchState;
    use crate::{nets, tree};

    const SRC: &str = "\
import proof::bus::{I2c, I2cRole}

part Target {
    .i2c: I2c { .role &= I2cRole::Target }
    pins {
        .i2c.sda  passive  \"SDA\"  \"1\"
        .i2c.scl  passive  \"SCL\"  \"2\"
    }
    order (.mpn, .package) {
        \"T-1\" \"SOT-23\"  source \"invented for netsmith's elaboration tests\"
    }
}

board Bus {
    .u: Target
}
";

    /// The flow as it will decide `I2c`'s role: `given(.role)` is true, and the role is
    /// `Target`, the `match`'s second arm.
    struct Role(DefId);

    impl Oracle for Role {
        fn branch(&self, _: &Board, _: InstId, def: DefId, branch: BranchId) -> BranchState {
            match (def == self.0, branch.index()) {
                (true, 0) => BranchState::Taken(0),
                (true, 1) => BranchState::Taken(1),
                _ => BranchState::Undecided,
            }
        }

        fn value(&self, _: &Board, _: crate::model::SlotId) -> Design {
            Design::Either
        }
    }

    /// The messages of `SRC`'s board, its branches decided by `Role` when `role`, else by
    /// nothing.
    fn found(role: bool) -> Vec<String> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut set = SourceSet::from_dir(&dir.join("../../docs/spec/proof"), "proof").unwrap();
        set.add_catalogs(
            &dir.join("../netsmith-semantics/tests/fixtures/proof/catalogs"),
            CatalogOrigin::Std,
        )
        .unwrap();
        set.modules.insert(
            ModulePath::parse("src::t"),
            SourceFile {
                name: "src/t.nsm".to_string(),
                text: SRC.to_string(),
            },
        );
        let checked = check_src(
            &set,
            &Options {
                lang: LangItems::proof(),
            },
        );
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        let program = &checked.program;
        let unit = program
            .def_named(&ModulePath::parse("src::t"), "Bus")
            .unwrap();
        let i2c = program
            .def_named(&ModulePath::parse("proof::bus"), "I2c")
            .unwrap();
        let oracle: &dyn Oracle = if role { &Role(i2c) } else { &NoFlow };
        let choices = Choices::none();
        let mut cx = Cx::new(
            program,
            &checked.sources,
            unit,
            &choices,
            Layouts::default(),
            Work::default(),
        );
        tree::build(&mut cx, oracle);
        while tree::decide(&mut cx, oracle) {}
        let stmts = tree::statements(&mut cx);
        nets::build(&mut cx, &stmts, oracle);
        check(&mut cx, &stmts, oracle);
        cx.diagnostics.iter().map(|d| d.message.clone()).collect()
    }

    /// The I2C role narrows `.scl.kind` to `Input` (12 2.2), so the effective kind of a
    /// passive row must be joined; `.sda`'s `OpenDrain` need not be. Until the role's branch
    /// is decided, the row's `passive` stands.
    #[test]
    fn a_role_makes_a_pin_one_that_must_be_joined() {
        assert_eq!(
            found(true),
            ["`.u.i2c.scl` (SCL, input) is joined to nothing; join it, or mark it unused"]
        );
        assert_eq!(found(false), Vec::<String>::new());
    }
}
