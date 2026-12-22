//! The circuit questions (10 4.3; 14 4.2, the nodes only; design 3.5): `connected`,
//! `parts_on`, `ends`, `chain_start`, `upstream`, `board` and `used` over the tree and the
//! nets, and `voltage`, `up_at` and `time_at` as nodes for the engines.
//!
//! - **The asker** of a question is the instance whose definition's statement asks it
//!   (`Env::owner`): the part a `Capacitor`'s rule runs in, the module of `I2cPullups`.
//! - **`connected(.a, .b)`** is `true` on one net. A line is on no physical pin until the
//!   assignment puts it there (07b 4.2.2), so a line on one side and a pin it may go on on the
//!   other is `LineOn`, which waits for the assignment; anything else is `false`.
//! - **`parts_on(.a, T)`** is the part instances other than the asker with a pin on `.a`'s
//!   net whose definition is `T` or provides it, with their multiplicity; a line's part is the
//!   one that offers it. An open generic on the net that one of its providers would make a
//!   `T` makes the answer wait for its choice.
//! - **`ends(.x)`** is the class of `.x` in the graph of the interfaces joined whole
//!   (`Join::interfaces`), less `.x` and less every forwarding instance (open question 7): one
//!   that a whole join written in its own owner's body pairs with another instance, as a
//!   module's port or a board's hub `.bus: I2c` is. An offered or taken instance is always an
//!   end. An end that is a port of an open generic makes the answer wait for its choice.
//! - **`chain_start(T)`** of an asker in a chain is the first `T` among the start pin's owner
//!   and the instances above it, else the `T` on the start pin's net nearest the asker in the
//!   tree, else not given (open question 8). **`upstream(T)`** is the `T` parts before the
//!   asker in its chain.
//! - **`board(T)`** is the board's member whose definition is `T` or provides it; with none
//!   it is not given, and two are an error (open question 13).
//! - **`used(.o)`** is whether the offer is used ([`offers::used`]).
//! - **`voltage`, `up_at` and `time_at`** are `Voltage`, `UpAt` and `TimeAt` over the nets.
//!
//! What reads the nets (every question but `board`) waits, with no key, until they are built
//! (`Cx::nets_built`): the flow asks while the tree grows, before there are nets.
//!
//! Rules: two members found by `board(T)` (open question 13; wording awaiting the owner's
//! review). The flow resolves places every round, so a fault is reported once however often
//! it is asked.
//!
//! This file belongs to EP5.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ids::DefId;
use netsmith_semantics::ir::{BinOp, Program, QArg, Question, Stmt, TExpr, TExprKind, Ty, Value};
use netsmith_semantics::query;

use crate::choices::ChoiceKey;
use crate::elab::{Cx, Oracle};
use crate::groups;
use crate::lower;
use crate::messages;
use crate::model::{
    Answer, Board, ChainLink, IChain, IExpr, InstId, InstKind, Mult, NetId, OfferId, PinId,
    PinSource, Slotted,
};
use crate::nets;
use crate::offers;
use crate::places::{self, Env, Resolved};
use crate::system;
use crate::tree;

/// Two members of a board found by `board(T)` (open question 13; wording awaiting the
/// owner's review).
pub const BOARD_TWO: &str = "10-board-two";

/// What `question(args)`, written at `env`, answers on `cx.board`. An answer that needs the
/// inside of an open generic is `Pending`.
pub(crate) fn answer(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    env: &Env,
    question: Question,
    args: &[QArg],
) -> Answer {
    let got = match question {
        Question::Board => board_member(cx, env, args),
        // What reads the nets waits for them, with no key: never so in a finished run.
        _ if !cx.nets_built => Err(Answer::Pending(Vec::new())),
        Question::Connected => connected(cx, oracle, env, args),
        Question::Voltage => (|| {
            let a = net_arg(cx, oracle, env, args.first())?;
            let b = net_arg(cx, oracle, env, args.get(1))?;
            Ok(Answer::Expr(IExpr::Voltage(a, b)))
        })(),
        Question::UpAt => {
            net_arg(cx, oracle, env, args.first()).map(|n| Answer::Expr(IExpr::UpAt(n)))
        }
        Question::TimeAt => (|| {
            let n = net_arg(cx, oracle, env, args.first())?;
            let Some(QArg::Expr(v)) = args.get(1) else {
                return Err(Answer::Unknown);
            };
            let def = cx.board.inst(env.owner()).def;
            let v = lower::expr(cx, oracle, env, def, v);
            Ok(Answer::Expr(IExpr::TimeAt(n, Box::new(v))))
        })(),
        Question::PartsOn => parts_on(cx, oracle, env, args),
        Question::Ends => ends(cx, oracle, env, args),
        Question::ChainStart => chain_start(cx, env, args),
        Question::Upstream => upstream(cx, env, args),
        Question::Used => used(cx, oracle, env, args),
    };
    got.unwrap_or_else(|a| a)
}

/// An answer, or what the question gives at once when an argument stops it.
type Got<T> = Result<T, Answer>;

// ---------------------------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------------------------

/// What an argument names.
fn place_arg(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, arg: Option<&QArg>) -> Resolved {
    match arg {
        Some(QArg::Expr(TExpr {
            kind: TExprKind::Place(p),
            ..
        })) => places::resolve(cx, oracle, env, p),
        _ => Resolved::Unresolved,
    }
}

/// What a question whose argument is `r` gives when `r` is not what it asks about: waiting
/// for a choice, not given, or nothing to say (an error already reported).
fn stop(r: Resolved) -> Answer {
    match r {
        Resolved::Pending(keys) => Answer::Pending(keys),
        Resolved::NotGiven | Resolved::Absent { .. } | Resolved::Undecided { .. } => Answer::Absent,
        _ => Answer::Unknown,
    }
}

fn pin_arg(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, arg: Option<&QArg>) -> Got<PinId> {
    match place_arg(cx, oracle, env, arg) {
        Resolved::Pin(p) => Ok(p),
        r => Err(stop(r)),
    }
}

fn net_arg(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, arg: Option<&QArg>) -> Got<NetId> {
    pin_arg(cx, oracle, env, arg).map(|p| cx.board.pin(p).net)
}

fn inst_arg(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, arg: Option<&QArg>) -> Got<InstId> {
    match place_arg(cx, oracle, env, arg) {
        Resolved::Inst(i) | Resolved::Element(i, _) => Ok(i),
        r => Err(stop(r)),
    }
}

/// The definition a question looks for: a definition, or a type parameter of the asker put
/// in. A parameter the choices leave open waits for its choice.
fn type_arg(cx: &Cx<'_>, env: &Env, arg: Option<&QArg>) -> Got<DefId> {
    let Some(QArg::Type(ty)) = arg else {
        return Err(Answer::Unknown);
    };
    let mut ty = ty.clone();
    for _ in 0..8 {
        match ty {
            Ty::Inst { def, .. } => return Ok(def),
            Ty::Param(p) => {
                let owner = cx.board.inst(env.owner());
                match owner.args.get(p.index()) {
                    Some(t) => ty = t.clone(),
                    None => {
                        let key = ChoiceKey::arg(&owner.path.key().0, p);
                        return Err(Answer::Pending(vec![key]));
                    }
                }
            }
            _ => break,
        }
    }
    Err(Answer::Unknown)
}

/// Whether `def` is `t` or provides it.
fn is_a(program: &Program, def: DefId, t: DefId) -> bool {
    def == t || query::provides(program, def, t)
}

/// Whether an open generic `g` may turn out a `t`: one of its providers is one.
fn may_be(program: &Program, g: DefId, t: DefId) -> bool {
    program.providers.of(g).iter().any(|&p| is_a(program, p, t))
}

/// The instance and every instance above it, innermost first.
fn ancestors(board: &Board, inst: InstId) -> Vec<InstId> {
    let mut out = vec![inst];
    let mut cur = inst;
    while let Some((p, _)) = board.inst(cur).parent {
        out.push(p);
        cur = p;
    }
    out
}

/// The open generic an instance is inside, nearest first, before any part or module.
fn open_generic(board: &Board, inst: InstId) -> Option<InstId> {
    for i in ancestors(board, inst).into_iter().skip(1) {
        match board.inst(i).kind {
            InstKind::Contract => return Some(i),
            InstKind::Interface | InstKind::Offer | InstKind::Taker => {}
            _ => return None,
        }
    }
    None
}

/// Sorted by instance, each once.
/// How many instances `inst` stands for, as `asker` sees it: the tails of `inst` that are
/// not the asker's own.
fn seen_from(board: &Board, inst: InstId, asker: InstId) -> Mult {
    board.inst(inst).mult.within(&board.inst(asker).mult)
}

fn insts(mut found: Vec<(InstId, Mult)>) -> Answer {
    found.sort_by_key(|(i, _)| *i);
    found.dedup_by_key(|(i, _)| *i);
    Answer::Insts(found)
}

// ---------------------------------------------------------------------------------------------
// The questions
// ---------------------------------------------------------------------------------------------

/// `connected(.a, .b)`: one net, or a line and a pin it may be put on.
fn connected(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, args: &[QArg]) -> Got<Answer> {
    let a = pin_arg(cx, oracle, env, args.first())?;
    let b = pin_arg(cx, oracle, env, args.get(1))?;
    let board = &cx.board;
    let (na, nb) = (board.pin(a).net, board.pin(b).net);
    if na == nb {
        return Ok(Answer::Expr(IExpr::Const(Value::Bool(true))));
    }
    let mut terms = Vec::new();
    for (x, y) in [(na, nb), (nb, na)] {
        for &p in &board.net(x).pins {
            let PinSource::Line(line) = board.pin(p).source else {
                continue;
            };
            let candidates = offers::candidates(cx.program, board, line);
            for &q in &board.net(y).pins {
                if candidates.contains(&q) {
                    terms.push(IExpr::LineOn { line, pin: q });
                }
            }
        }
    }
    let e = terms
        .into_iter()
        .reduce(|x, y| IExpr::Bin(BinOp::Or, Box::new(x), Box::new(y)))
        .unwrap_or(IExpr::Const(Value::Bool(false)));
    Ok(Answer::Expr(e))
}

/// The part a pin belongs to: its owner's part, or for a line the part that offers it.
fn pin_part(board: &Board, pin: PinId) -> Option<InstId> {
    let p = board.pin(pin);
    match p.source {
        PinSource::Line(l) => Some(board.offers[board.lines[l.index()].offer.index()].part),
        _ => nets::part_of(board, p.owner),
    }
}

/// `parts_on(.a, T)`.
fn parts_on(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, args: &[QArg]) -> Got<Answer> {
    let a = pin_arg(cx, oracle, env, args.first())?;
    let t = type_arg(cx, env, args.get(1))?;
    let (program, board) = (cx.program, &cx.board);
    let asker = env.owner();
    let mut found = Vec::new();
    let mut keys = Vec::new();
    for &p in &board.net(board.pin(a).net).pins {
        let Some(part) = pin_part(board, p) else {
            continue;
        };
        if part == asker {
            continue;
        }
        let inst = board.inst(part);
        if is_a(program, inst.def, t) {
            found.push((part, seen_from(board, part, asker)));
        } else if inst.kind == InstKind::Contract
            && may_be(program, inst.def, t)
            && let Some(key) = places::contract_key(program, board, part)
            && !keys.contains(&key)
        {
            keys.push(key);
        }
    }
    if !keys.is_empty() {
        return Err(Answer::Pending(keys));
    }
    Ok(insts(found))
}

/// `ends(.x)`.
fn ends(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, args: &[QArg]) -> Got<Answer> {
    let x = inst_arg(cx, oracle, env, args.first())?;
    let edges = match &cx.edges {
        Some(e) => e.clone(),
        None => {
            let e = Rc::new(Edges::new(interface_joins(cx, oracle)));
            if cx.edges_final {
                cx.edges = Some(e.clone());
            }
            e
        }
    };
    let board = &cx.board;
    let mut seen = BTreeSet::from([x]);
    let mut todo = vec![x];
    while let Some(i) = todo.pop() {
        for e in edges.at(i) {
            cx.work.steps += 1;
            let other = if e.a == i { e.b } else { e.a };
            if seen.insert(other) {
                todo.push(other);
            }
        }
    }
    let forwarding = |i: InstId| {
        let inst = board.inst(i);
        if matches!(inst.kind, InstKind::Offer | InstKind::Taker) {
            return false;
        }
        let Some((owner, _)) = inst.parent else {
            return false;
        };
        edges.at(i).any(|e| e.written == owner)
    };
    let mut found = Vec::new();
    let mut keys = Vec::new();
    for &i in &seen {
        if i == x || forwarding(i) {
            continue;
        }
        if let Some(c) = open_generic(board, i)
            && let Some(key) = places::contract_key(cx.program, board, c)
        {
            if !keys.contains(&key) {
                keys.push(key);
            }
            continue;
        }
        found.push((i, seen_from(board, i, env.owner())));
    }
    if !keys.is_empty() {
        return Err(Answer::Pending(keys));
    }
    Ok(insts(found))
}

/// The edges `ends` follows, with each instance's edges listed: a search of every edge per
/// step made `ends` quadratic (finding 11 of the review).
pub(crate) struct Edges {
    list: Vec<Edge>,
    of: BTreeMap<InstId, Vec<usize>>,
}

impl Edges {
    fn new(list: Vec<Edge>) -> Edges {
        let mut of: BTreeMap<InstId, Vec<usize>> = BTreeMap::new();
        for (k, e) in list.iter().enumerate() {
            of.entry(e.a).or_default().push(k);
            if e.b != e.a {
                of.entry(e.b).or_default().push(k);
            }
        }
        Edges { list, of }
    }

    /// The edges with `i` at one end.
    fn at(&self, i: InstId) -> impl Iterator<Item = &Edge> + '_ {
        self.of
            .get(&i)
            .into_iter()
            .flatten()
            .map(|&k| &self.list[k])
    }
}

/// Two interface instances a whole join pairs, and the instance whose body (or block) the
/// join is written in.
struct Edge {
    a: InstId,
    b: InstId,
    written: InstId,
}

/// Every pair of interface instances the board's joins that hold join whole: each pair of
/// `Join::interfaces`, a group with a group member by member.
fn interface_joins(cx: &mut Cx<'_>, oracle: &dyn Oracle) -> Vec<Edge> {
    let stmts = tree::listed(cx);
    let mut out = Vec::new();
    for s in stmts.iter() {
        let Stmt::Join(j) = s.stmt else { continue };
        if j.interfaces.is_empty() || !nets::active(cx, s) {
            continue;
        }
        for (l, r) in &j.interfaces {
            let a = places::resolve(cx, oracle, &s.env, l);
            let b = places::resolve(cx, oracle, &s.env, r);
            let mut pairs = Vec::new();
            pair(&a, &b, &mut pairs);
            for (a, b) in pairs {
                out.push(Edge {
                    a,
                    b,
                    written: s.env.scope(),
                });
            }
        }
    }
    // The ports two mated connectors carry, as if the system had joined them (06 4.7.3).
    for (a, b) in system::edges(cx) {
        out.push(Edge {
            a,
            b,
            written: InstId::BOARD,
        });
    }
    out
}

fn pair(a: &Resolved, b: &Resolved, out: &mut Vec<(InstId, InstId)>) {
    match (a, b) {
        (
            Resolved::Inst(x) | Resolved::Element(x, _),
            Resolved::Inst(y) | Resolved::Element(y, _),
        ) => out.push((*x, *y)),
        (Resolved::Group(g), Resolved::Group(h)) => {
            for (x, y) in groups::pair(g, h).pairs {
                if let (Slotted::Inst(x), Slotted::Inst(y)) = (x, y) {
                    out.push((*x, *y));
                }
            }
        }
        _ => {}
    }
}

/// The first chain the asker is a link of, and the index of its link.
fn chain_of(board: &Board, asker: InstId) -> Option<(&IChain, usize)> {
    board.chains.iter().find_map(|c| {
        c.links
            .iter()
            .position(|l| match l {
                ChainLink::Part { inst, .. } => *inst == asker,
                ChainLink::Parallel(v) => v.contains(&asker),
                ChainLink::Node(_) => false,
            })
            .map(|k| (c, k))
    })
}

/// `chain_start(T)` (open question 8).
fn chain_start(cx: &mut Cx<'_>, env: &Env, args: &[QArg]) -> Got<Answer> {
    let t = type_arg(cx, env, args.first())?;
    let (program, board) = (cx.program, &cx.board);
    let asker = env.owner();
    let Some((chain, _)) = chain_of(board, asker) else {
        return Ok(Answer::Absent);
    };
    let start = match chain.links.first() {
        Some(ChainLink::Node(p)) => *p,
        Some(ChainLink::Part { enter, .. }) => *enter,
        _ => return Ok(Answer::Absent),
    };
    // The start pin's owner and what is above it.
    if let Some(i) = ancestors(board, board.pin(start).owner)
        .into_iter()
        .find(|&i| is_a(program, board.inst(i).def, t))
    {
        return Ok(Answer::Inst(i));
    }
    // The `T` on the start net, nearest the asker in the tree.
    let mine = ancestors(board, asker);
    // How deep the deepest instance above both is.
    let depth = |i: InstId| {
        let theirs = ancestors(board, i);
        mine.iter().filter(|a| theirs.contains(a)).count()
    };
    let mut best: Option<(usize, InstId)> = None;
    for &p in &board.net(board.pin(start).net).pins {
        let Some(i) = holder(program, board, board.pin(p).owner, t) else {
            continue;
        };
        let d = depth(i);
        if best.is_none_or(|(bd, _)| d > bd) {
            best = Some((d, i));
        }
    }
    Ok(best.map_or(Answer::Absent, |(_, i)| Answer::Inst(i)))
}

/// The `T` a pin owned by `owner` is a pin of: the owner, or an instance above it through
/// interfaces, up to the first part, module or open generic.
fn holder(program: &Program, board: &Board, owner: InstId, t: DefId) -> Option<InstId> {
    for i in ancestors(board, owner) {
        let inst = board.inst(i);
        if is_a(program, inst.def, t) {
            return Some(i);
        }
        if !matches!(
            inst.kind,
            InstKind::Interface | InstKind::Offer | InstKind::Taker
        ) {
            return None;
        }
    }
    None
}

/// `upstream(T)`: the `T` parts before the asker in its chain.
fn upstream(cx: &mut Cx<'_>, env: &Env, args: &[QArg]) -> Got<Answer> {
    let t = type_arg(cx, env, args.first())?;
    let (program, board) = (cx.program, &cx.board);
    let Some((chain, at)) = chain_of(board, env.owner()) else {
        return Ok(Answer::Insts(Vec::new()));
    };
    let mut found = Vec::new();
    for link in &chain.links[..at] {
        let parts: &[InstId] = match link {
            ChainLink::Part { inst, .. } => std::slice::from_ref(inst),
            ChainLink::Parallel(v) => v,
            ChainLink::Node(_) => &[],
        };
        for &i in parts {
            if is_a(program, board.inst(i).def, t) {
                found.push((i, seen_from(board, i, env.owner())));
            }
        }
    }
    Ok(insts(found))
}

/// `board(T)` (open question 13).
fn board_member(cx: &mut Cx<'_>, env: &Env, args: &[QArg]) -> Got<Answer> {
    let t = type_arg(cx, env, args.first())?;
    let (program, board) = (cx.program, &cx.board);
    if board.insts.is_empty() {
        return Ok(Answer::Absent);
    }
    // The board the asker is on: a system's member board, or the board elaborated alone.
    let root_id = system::board_root(board, env.owner());
    let found = match cx.board_members.get(&(root_id, t)) {
        Some((at, found)) if *at == cx.tree_changes => found.clone(),
        _ => {
            let root = board.inst(root_id);
            cx.work.steps += root.members.len() as u64;
            let found: Rc<Vec<InstId>> = Rc::new(
                root.members
                    .iter()
                    .filter_map(|s| match s {
                        Slotted::Inst(i) if is_a(program, board.inst(*i).def, t) => Some(*i),
                        _ => None,
                    })
                    .collect(),
            );
            cx.board_members
                .insert((root_id, t), (cx.tree_changes, found.clone()));
            found
        }
    };
    let board = &cx.board;
    let Some(&first) = found.first() else {
        return Ok(Answer::Absent);
    };
    if let Some(&second) = found.get(1) {
        let name = &program.def(t).name;
        let message = format!(
            "`{}` and `{}` are both {}; a board has one",
            messages::inst_path(board, first),
            messages::inst_path(board, second),
            with_article(name)
        );
        let d = Diagnostic::error(BOARD_TWO, board.inst(second).declared, message)
            .with_related(board.inst(first).declared, "the first");
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
    Ok(Answer::Inst(first))
}

/// `an Environment`, `a Process`.
fn with_article(name: &str) -> String {
    let vowel = name
        .chars()
        .next()
        .is_some_and(|c| "AEIOUaeiou".contains(c));
    format!("{} {name}", if vowel { "an" } else { "a" })
}

/// `used(.o)`.
fn used(cx: &mut Cx<'_>, oracle: &dyn Oracle, env: &Env, args: &[QArg]) -> Got<Answer> {
    let offer = match place_arg(cx, oracle, env, args.first()) {
        Resolved::Inst(i) | Resolved::Element(i, _) => offer_of(&cx.board, i, None),
        Resolved::Pin(p) => {
            let pin = cx.board.pin(p);
            offer_of(&cx.board, pin.owner, Some(pin.member))
        }
        r => return Err(stop(r)),
    };
    let Some(offer) = offer else {
        return Err(Answer::Unknown);
    };
    let used = offers::used(cx.program, &cx.board, offer);
    Ok(Answer::Expr(IExpr::Const(Value::Bool(used))))
}

/// The offer an instance is (`member` is `None`), or the offer the member `member` of the
/// part `inst` is (a `Pin` offer).
fn offer_of(
    board: &Board,
    inst: InstId,
    member: Option<netsmith_semantics::ids::MemberId>,
) -> Option<OfferId> {
    let key = match member {
        Some(m) => (inst, m),
        None => board.inst(inst).parent?,
    };
    board
        .offers
        .iter()
        .position(|o| (o.part, o.member) == key)
        .map(OfferId::new)
}
