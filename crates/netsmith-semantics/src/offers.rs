//! Pin functions (page 07b; 10 4.4): pools against offers, every line with pins, `.pin`
//! narrowings to pins that are offered, a line joined to its own part's pin, a declaration
//! that takes a fixed offer.
//!
//! - [`lower_offer`] lowers an offer into `Def::offers` and its block into a `Stmt::Decl` of
//!   the offered member. A pool an offer names before any row does is made then, so the rows
//!   after it join it; [`run`] says when no row names it.
//! - [`line_part`] is how a path types `.pin`: on a line of an offer of part `P` it is a
//!   [`Ty::PartPin`] of `P` (12 2.2).
//! - [`takes`] is the check of a declaration whose type is an offer (07b 2).
//! - [`run`] checks pools against offers, the lines of offers with a block, every `.pin`
//!   narrowing, and every join of a line to its own part's pin.
//!
//! A line's pins are the part's plain pins (`.pa5`), as a pool's are (`Def::pools`).

use netsmith_syntax::ast;

use crate::body::{self, Lower};
use crate::check::Cx;
use crate::diag::{self, Diagnostic};
use crate::display;
use crate::enums::words;
use crate::ids::{DefId, MemberId, PoolId};
use crate::ir::walk::{self, Section, Visitor};
use crate::ir::{
    Base, DefKind, Join, Offer, OfferPlacement, Origin, PinKind, Place, Pool, Program, RelOp,
    Relation, Step, Stmt, TExprKind, Ty,
};
use crate::members;
use crate::paths;
use crate::source::At;
use crate::suggest::did_you_mean;

/// A pool no row names, or one no offer uses (07b 4.1.1).
pub const POOL: &str = "07b-pool";
/// A line of an offer with a block that no pin is offered for (07b 4.1.3).
pub const LINE_NO_PIN: &str = "07b-line-no-pin";
/// A `.pin` narrowed to a pin its line is not offered on (07b 4.2.2; 10 4.4).
pub const NOT_OFFERED: &str = "07b-not-offered";
/// A line joined to a pin of its own part (07b 2).
pub const LINE_JOINED: &str = "07b-line-joined";
/// A declaration that takes an instance of an offer that is one instance (07b 2).
pub const FIXED_OFFER: &str = "07b-fixed-offer";
/// A line of an offer's block that is not a pin of its type, or a pin there that is not a
/// plain pin of the part (no table row: awaiting the owner's wording).
pub const LINE_PLACE: &str = "07b-line-place";

/// An offer whose type is not `Pin` with a kind or an interface (07b 2, 4.1.2; no table row:
/// awaiting the owner's wording).
pub const OFFER_TYPE: &str = "07b-offer-type";
/// An offer in a module, an interface, a generic, a board or a system (owner, 2026-12-22).
pub const OFFER_OUTSIDE_PART: &str = "07b-offer-outside-part";
/// A line of an offer that may go on a `no_connect` pin (07b 4.1.4; no table row: awaiting
/// the owner's wording).
pub const NO_CONNECT_LINE: &str = "07b-no-connect-line";

/// `offer .name: Type { } on Pool`: an offer in `Def::offers` of the member `members::run`
/// declared.
pub(crate) fn lower_offer(
    lw: &mut Lower<'_>,
    stmt: &ast::Offer,
    _doc: Option<&ast::Doc>,
    out: &mut Vec<Stmt>,
) {
    let Some(def) = lw.def else {
        return;
    };
    if lw.scope.depth() > 1 {
        return;
    }
    // Only a part offers pins (owner, 2026-12-22): a module joins a part's offer to a port.
    if lw.cx.program.def(def).kind != DefKind::Part {
        let at = lw.at(stmt.span);
        lw.cx.report(Diagnostic::error(
            OFFER_OUTSIDE_PART,
            at,
            "only a part offers pins",
        ));
        return;
    }
    let Some(member) = members::declared_at(lw.cx, lw.at(stmt.name.span)) else {
        return;
    };
    let elem = match &lw.cx.program.member(def, member).ty {
        Ty::Group { elem, .. } => (**elem).clone(),
        t => t.clone(),
    };
    let name = format!(".{}", stmt.name.name);
    offer_type(lw, def, &stmt.ty, &elem, &name);
    let mut block = Vec::new();
    if let Some(b) = &stmt.block {
        lw.scope.push_block(elem.clone(), name.clone());
        body::lower_block(lw, b, &mut block);
        lw.scope.pop_block();
    }
    let placement = match &stmt.placement {
        ast::OfferPlacement::Pool(pool) => OfferPlacement::Pool(pool_named(lw, def, pool)),
        ast::OfferPlacement::Lines(lines) => OfferPlacement::Lines(
            lines
                .iter()
                .filter_map(|l| line(lw, def, &elem, &name, l))
                .collect(),
        ),
    };
    let at = lw.at(stmt.span);
    lw.cx.program.defs[def.index()].offers.push(Offer {
        member,
        placement,
        at,
    });
    out.push(Stmt::Decl { member, block });
}

/// The type of an offer: `Pin` with a kind, or an interface; a group of either (07b 2, 4.1.2).
fn offer_type(lw: &mut Lower<'_>, def: DefId, ast_ty: &ast::Type, elem: &Ty, name: &str) {
    let mut written = ast_ty;
    while let ast::TypeKind::Group { elem, .. } = &written.kind {
        written = elem;
    }
    let at = lw.at(written.span);
    let program = &lw.cx.program;
    let message = match elem {
        Ty::Error => return,
        Ty::Pin => match &written.kind {
            ast::TypeKind::Pin { kind: None, .. } => {
                format!("a `Pin` offer states its kind: `offer {name}: Pin bidirectional on ...`")
            }
            _ => return,
        },
        Ty::Inst { def: d, .. } if program.def(*d).kind == DefKind::Interface => return,
        t => {
            let shown = display::ty_in(program, def, t);
            format!(
                "an offer is of `Pin` with a kind, or of an interface, and `{shown}` is neither"
            )
        }
    };
    lw.cx.report(Diagnostic::error(OFFER_TYPE, at, message));
}

/// The pool an offer names; made, with no pins, when no row has named it yet.
fn pool_named(lw: &mut Lower<'_>, def: DefId, pool: &ast::Ident) -> PoolId {
    let at = lw.at(pool.span);
    let d = &mut lw.cx.program.defs[def.index()];
    match d.pools.iter().position(|p| p.name == pool.name) {
        Some(i) => PoolId::new(i),
        None => {
            d.pools.push(Pool {
                name: pool.name.clone(),
                pins: Vec::new(),
                at,
            });
            PoolId::new(d.pools.len() - 1)
        }
    }
}

/// `.sclk on .pa5, .pb3`: the line, a pin (or a group of pins) of the offered type, and the
/// part's pins it may go on.
fn line(
    lw: &mut Lower<'_>,
    def: DefId,
    elem: &Ty,
    offer: &str,
    l: &ast::OfferLine,
) -> Option<(Place, Vec<MemberId>)> {
    lw.scope.push_block(elem.clone(), offer.to_string());
    let place = paths::lower_path(lw, &l.line);
    lw.scope.pop_block();
    let place = place?;
    // A group of pins is lines too; its pins are the ones its elements may go on (the spec is
    // silent: awaiting the owner's review).
    let is_line = match &place.ty {
        Ty::Group { elem, .. } => matches!(**elem, Ty::Pin),
        t => matches!(t, Ty::Pin | Ty::Error),
    };
    if !is_line {
        let written = lw.cx.sources.snippet(place.at).trim().to_string();
        let ty = display::ty_in(&lw.cx.program, def, elem);
        lw.cx.report(Diagnostic::error(
            LINE_PLACE,
            place.at,
            format!("`{written}` is not a line of the {ty} of `{offer}`; a line is a pin"),
        ));
        return None;
    }
    let mut pins = Vec::new();
    for p in &l.pins {
        let Some(pin) = paths::lower_path(lw, p) else {
            continue;
        };
        match (pin.steps.as_slice(), &pin.ty) {
            (_, Ty::Error) => {}
            ([Step::Member(d, m)], Ty::Pin)
                if *d == def
                    && !matches!(lw.cx.program.member(*d, *m).origin, Origin::Offer(_)) =>
            {
                pins.push(*m)
            }
            _ => {
                let written = lw.cx.sources.snippet(pin.at).trim().to_string();
                let part = lw.cx.program.def(def).name.clone();
                lw.cx.report(Diagnostic::error(
                    LINE_PLACE,
                    pin.at,
                    format!(
                        "a line goes on a pin of {part}'s pin table, and `{written}` is not one"
                    ),
                ));
            }
        }
    }
    Some((place, pins))
}

/// The part whose offer a path to a pin's `.pin` passes through (`steps` without the `.pin`
/// step): `.u.uart1.tx` is a line of `Zmcu`'s offer `.uart1`, and so is `.dbg.tx` after
/// `.dbg: .u.uart1`.
pub(crate) fn line_part(program: &Program, steps: &[Step]) -> Option<DefId> {
    through(program, steps).map(|t| t.part)
}

/// How a line's steps pass through an offer.
struct Through {
    /// The steps to the instance of the part that offers it, from the line's base.
    instance: Vec<Step>,
    part: DefId,
    /// The offered member.
    offer: MemberId,
    /// How many of the line's steps come before its steps inside the offered type.
    after: usize,
}

/// The last offer `steps` pass through: an offered member, or a member declared to take an
/// instance of one (`.status: .u.gpio`, [`Member::takes`](crate::ir::Member)).
fn through(program: &Program, steps: &[Step]) -> Option<Through> {
    steps.iter().enumerate().rev().find_map(|(i, s)| {
        let Step::Member(d, m) = s else {
            return None;
        };
        let member = program.member(*d, *m);
        if matches!(member.origin, Origin::Offer(_)) {
            return Some(Through {
                instance: steps[..i].to_vec(),
                part: *d,
                offer: *m,
                after: i + 1,
            });
        }
        let taken = member.takes.as_ref().filter(|t| t.base == Base::Block)?;
        let inner = through(program, &taken.steps).filter(|t| t.after == taken.steps.len())?;
        let mut instance = steps[..i].to_vec();
        instance.extend(inner.instance);
        Some(Through {
            instance,
            after: i + 1,
            ..inner
        })
    })
}

/// The last step of `steps` that is an offered member: its index, the part and the member. A
/// member that takes an instance of an offer is not one: it is joined as any pin is
/// (`.status ~ .led_r.a`, 07b 2).
fn offer_step(program: &Program, steps: &[Step]) -> Option<(usize, DefId, MemberId)> {
    steps.iter().enumerate().rev().find_map(|(i, s)| match s {
        Step::Member(d, m) if matches!(program.member(*d, *m).origin, Origin::Offer(_)) => {
            Some((i, *d, *m))
        }
        _ => None,
    })
}

/// `.dbg: .u.uart0`, a declaration whose type is the offer at `path`: refused when the offer
/// is one instance, not a `Pin` on a pool or a group (07b 2).
pub(crate) fn takes(lw: &mut Lower<'_>, path: &ast::Path) {
    let Some(place) = paths::resolve_quiet(lw, path) else {
        return;
    };
    let Some(Step::Member(d, m)) = place.steps.last() else {
        return;
    };
    let member = lw.cx.program.member(*d, *m);
    if !matches!(member.origin, Origin::Offer(_))
        || matches!(member.ty, Ty::Pin | Ty::Group { .. } | Ty::Error)
    {
        return;
    }
    let ty = display::ty_in(&lw.cx.program, *d, &member.ty);
    let name = member.name.clone();
    let written = lw.cx.sources.snippet(lw.at(path.span)).trim().to_string();
    lw.cx.report(Diagnostic::error(
        FIXED_OFFER,
        lw.at(path.span),
        format!("`.{name}` is one {ty}: join it (`{written} ~ ...`)"),
    ));
}

/// Checks pools against offers, and every `.pin` narrowing.
pub(crate) fn run(cx: &mut Cx) {
    for index in 0..cx.program.defs.len() {
        let def = DefId::new(index);
        if cx.program.def(def).module.is_none() {
            continue;
        }
        pools(cx, def);
        lines(cx, def);
        no_connect(cx, def);
        let d = cx.program.def(def);
        let mut found = Vec::new();
        let mut walk = Each(walk::EachStmt(|s: &Stmt| match s {
            Stmt::Relation(r) => narrowing(cx, r, &mut found),
            Stmt::Join(j) => joined(&cx.program, j, &mut found),
            _ => {}
        }));
        walk::def(d, &mut walk);
        for diag in found {
            cx.report(diag);
        }
    }
}

/// Every statement of a definition but its cases'.
struct Each<F>(walk::EachStmt<F>);

impl<'a, F: FnMut(&'a Stmt)> Visitor<'a> for Each<F> {
    /// A case is skipped on purpose: it holds narrowings only, and whether a case may narrow
    /// a line's `.pin` at all is `cases.rs`'s (14 4.1.2).
    fn section(&mut self, section: Section) -> bool {
        !matches!(section, Section::Case(_))
    }

    fn stmt(&mut self, s: &'a Stmt) {
        self.0.stmt(s);
    }
}

/// A pool no row names (from an offer), and a pool that no offer uses (07b 4.1.1).
fn pools(cx: &mut Cx, def: DefId) {
    let d = cx.program.def(def);
    let named = |id: PoolId| -> Option<At> {
        d.pins
            .iter()
            .flat_map(|t| &t.rows)
            .find(|r| r.pools.iter().any(|(p, _)| *p == id))
            .map(|r| r.at)
    };
    let used = |id: PoolId| {
        d.offers
            .iter()
            .any(|o| o.placement == OfferPlacement::Pool(id))
    };
    let rows: Vec<&str> = (0..d.pools.len())
        .filter(|&i| named(PoolId::new(i)).is_some())
        .map(|i| d.pools[i].name.as_str())
        .collect();
    let mut found = Vec::new();
    // A pool an offer misspells is not also reported unused.
    let mut meant = Vec::new();
    for (i, pool) in d.pools.iter().enumerate() {
        if named(PoolId::new(i)).is_none() {
            let mut message = format!("no row of {} is in a pool {}", d.name, pool.name);
            if let Some(near) = did_you_mean(&pool.name, rows.iter().copied()) {
                message.push_str(&format!("; did you mean {near}?"));
                meant.push(near);
            }
            found.push(Diagnostic::error(POOL, pool.at, message));
        }
    }
    for (i, pool) in d.pools.iter().enumerate() {
        let id = PoolId::new(i);
        if named(id).is_some() && !used(id) && !meant.contains(&pool.name.as_str()) {
            found.push(Diagnostic::error(
                POOL,
                pool.at,
                format!(
                    "no offer of {} is on the pool {}; offer one `on {}`, or take the pool off its rows",
                    d.name, pool.name, pool.name
                ),
            ));
        }
    }
    for diag in found {
        cx.report(diag);
    }
}

/// A line of an offer that may go on a `no_connect` pin: a line is checked as a pin (07b
/// 4.1.4), and that pin must stay open (07 2). Said at the row for a pool an offer uses, and
/// at the offer for a line given the pin.
fn no_connect(cx: &mut Cx, def: DefId) {
    let d = cx.program.def(def);
    let open = |m: MemberId| {
        d.pins.iter().flat_map(|t| &t.rows).find(|r| {
            r.facts.kind == Some(PinKind::NoConnect)
                && matches!(r.pin.steps.as_slice(), [Step::Member(o, p)] if *o == def && *p == m)
        })
    };
    let mut found = Vec::new();
    let mut said = Vec::new();
    for offer in &d.offers {
        let offered = &d.member(offer.member).name;
        match &offer.placement {
            OfferPlacement::Pool(p) => {
                let pool = &d.pools[p.index()];
                for &m in &pool.pins {
                    let Some(row) = open(m) else {
                        continue;
                    };
                    if said.contains(&(m, *p)) {
                        continue;
                    }
                    said.push((m, *p));
                    found.push(Diagnostic::error(
                        NO_CONNECT_LINE,
                        row.at,
                        format!(
                            "`.{}` is a no-connect pin and must stay open, and `.{offered}` is offered on its pool {}; take it out of the pool",
                            d.member(m).name,
                            pool.name
                        ),
                    ));
                }
            }
            OfferPlacement::Lines(lines) => {
                for (line, pins) in lines {
                    for &m in pins {
                        if open(m).is_none() {
                            continue;
                        }
                        found.push(Diagnostic::error(
                            NO_CONNECT_LINE,
                            line.at,
                            format!(
                                "`.{}` is a no-connect pin and must stay open; `.{offered}{}` may not go on it",
                                d.member(m).name,
                                display::steps_text(&cx.program, &line.steps)
                            ),
                        ));
                    }
                }
            }
        }
    }
    for diag in found {
        cx.report(diag);
    }
}

/// Every line of an offer with a block has pins (07b 4.1.3).
fn lines(cx: &mut Cx, def: DefId) {
    let d = cx.program.def(def);
    let mut found = Vec::new();
    for offer in &d.offers {
        let OfferPlacement::Lines(given) = &offer.placement else {
            continue;
        };
        // A line the parser refused is missing here, and was reported there.
        if diag::syntax_within(&cx.diags, offer.at) {
            continue;
        }
        let m = d.member(offer.member);
        let elem = match &m.ty {
            Ty::Group { elem, .. } => &**elem,
            t => t,
        };
        let Ty::Inst { def: ty_def, .. } = elem else {
            continue;
        };
        let mut needed = Vec::new();
        pins_of(&cx.program, *ty_def, &mut Vec::new(), &mut needed);
        for (steps, name) in needed {
            let has = given
                .iter()
                .any(|(p, pins)| !pins.is_empty() && p.base == Base::Block && p.steps == steps);
            if !has {
                let ty = display::ty_in(&cx.program, def, elem);
                found.push(Diagnostic::error(
                    LINE_NO_PIN,
                    offer.at,
                    format!(
                        "the {ty} of `.{}` has a line `{name}` that no pin is offered for",
                        m.name
                    ),
                ));
            }
        }
    }
    for diag in found {
        cx.report(diag);
    }
}

/// The lines of an interface that are not optional: its pins and groups of pins, through the
/// interfaces it holds, each with its path from the interface (`.miso`). An `own` member and
/// all in it is no line: a whole join leaves it out, and the offering part joins it inside
/// itself or not at all (elaboration's open question 1).
fn pins_of(
    program: &Program,
    def: DefId,
    prefix: &mut Vec<Step>,
    out: &mut Vec<(Vec<Step>, String)>,
) {
    for (i, m) in program.def(def).members.iter().enumerate() {
        if m.optional || m.own || matches!(m.origin, Origin::BuiltIn) {
            continue;
        }
        prefix.push(Step::Member(def, MemberId::new(i)));
        let line = match &m.ty {
            Ty::Group { elem, .. } => elem.is_pin(),
            t => t.is_pin(),
        };
        match &m.ty {
            _ if line => out.push((prefix.clone(), display::steps_text(program, prefix))),
            Ty::Inst { def: inner, .. }
                if program.def(*inner).kind == DefKind::Interface && prefix.len() < 8 =>
            {
                pins_of(program, *inner, prefix, out);
            }
            _ => {}
        }
        prefix.pop();
    }
}

/// `.u.spi1.sclk.pin &= .u.p00`: each pin on the right is one the line is offered on, of the
/// same part (10 4.4; 07b 4.2.2).
fn narrowing(cx: &Cx, r: &Relation, found: &mut Vec<Diagnostic>) {
    let program = &cx.program;
    if !matches!(r.op, RelOp::Narrow | RelOp::Equate | RelOp::Default) {
        return;
    }
    let TExprKind::Place(left) = &r.left.kind else {
        return;
    };
    let Ty::PartPin(_) = left.ty else {
        return;
    };
    let Some((_, line)) = left.steps.split_last() else {
        return;
    };
    let Some(Through {
        instance,
        part,
        offer,
        after,
    }) = through(program, line)
    else {
        return;
    };
    let instance = &instance[..];
    let allowed = allowed(program, part, offer, &line[after..]);
    if allowed.is_empty() {
        return;
    }
    let pins: Vec<&Place> = match &r.right.kind {
        TExprKind::Place(p) => vec![p],
        TExprKind::Set(items) => items
            .iter()
            .filter_map(|e| match &e.kind {
                TExprKind::Place(p) => Some(p),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    for pin in pins {
        if !matches!(pin.ty, Ty::Pin) || same_base(&pin.base, &left.base).is_none() {
            continue;
        }
        let ok = match pin.steps.split_last() {
            Some((Step::Member(d, m), before)) => {
                *d == part && allowed.contains(m) && same_steps(before, instance)
            }
            _ => false,
        };
        if ok {
            continue;
        }
        let shown = display::place_text(program, &left.base, instance);
        let list: Vec<String> = allowed
            .iter()
            .map(|m| format!("`{shown}.{}`", program.member(part, *m).name))
            .collect();
        let list: Vec<&str> = list.iter().map(String::as_str).collect();
        let written = cx.sources.snippet(pin.at).trim();
        let name = format!(
            "{}{}",
            program.member(part, offer).name,
            display::steps_text(program, &line[after..])
        );
        found.push(Diagnostic::error(
            NOT_OFFERED,
            pin.at,
            format!(
                "`{written}` does not offer {name}; it is offered on {}",
                words(&list)
            ),
        ));
    }
}

/// The part's pins that the line at `line` (its steps after the offer) of `offer` may go on.
fn allowed(program: &Program, part: DefId, offer: MemberId, line: &[Step]) -> Vec<MemberId> {
    let d = program.def(part);
    let Some(o) = d.offers.iter().find(|o| o.member == offer) else {
        return Vec::new();
    };
    match &o.placement {
        OfferPlacement::Pool(p) => d.pools[p.index()].pins.clone(),
        OfferPlacement::Lines(lines) => {
            // A group offer's line is written from its element: drop the index.
            let line = match line.first() {
                Some(Step::Index(_)) => &line[1..],
                _ => line,
            };
            lines
                .iter()
                .find(|(p, _)| same_steps(&p.steps, line))
                .map(|(_, pins)| pins.clone())
                .unwrap_or_default()
        }
    }
}

/// `.u.spi1.sclk ~ .u.pa5`: a line joined to a pin of the part that offers it (07b 2).
fn joined(program: &Program, j: &Join, found: &mut Vec<Diagnostic>) {
    let whole = [(j.left.clone(), j.right.clone())];
    let pairs = if j.pairs.is_empty() {
        &whole[..]
    } else {
        &j.pairs[..]
    };
    for (a, b) in pairs {
        for (line, pin) in [(a, b), (b, a)] {
            if taker_joined(program, line, pin) {
                let (l, p) = (
                    display::place_text(program, &line.base, &line.steps),
                    display::place_text(program, &pin.base, &pin.steps),
                );
                found.push(Diagnostic::error(
                    LINE_JOINED,
                    j.at,
                    format!("a line is put on a pin by narrowing its `.pin`: `{l}.pin &= {p}`"),
                ));
                return;
            }
            let Some((i, part, _)) = offer_step(program, &line.steps) else {
                continue;
            };
            if same_base(&line.base, &pin.base).is_none() || !matches!(pin.ty, Ty::Pin) {
                continue;
            }
            let instance = &line.steps[..i];
            let own = match pin.steps.split_last() {
                Some((Step::Member(d, m), before)) => {
                    *d == part
                        && !matches!(program.member(*d, *m).origin, Origin::Offer(_))
                        && same_steps(before, instance)
                }
                _ => false,
            };
            if own {
                let (l, p) = (
                    display::place_text(program, &line.base, &line.steps),
                    display::place_text(program, &pin.base, &pin.steps),
                );
                found.push(Diagnostic::error(
                    LINE_JOINED,
                    j.at,
                    format!("a line is put on a pin by narrowing its `.pin`: `{l}.pin &= {p}`"),
                ));
                return;
            }
        }
    }
}

/// `.status: .u.gpio` and then `.status ~ .u.pa0`: a member that takes an offer, joined to
/// a plain pin of the part whose offer it takes (owner, 2026-12-22).
fn taker_joined(program: &Program, line: &Place, pin: &Place) -> bool {
    if !matches!(pin.ty, Ty::Pin) || same_base(&line.base, &pin.base).is_none() {
        return false;
    }
    let Some((Step::Member(d, m), prefix)) = line.steps.split_last() else {
        return false;
    };
    let Some(taken) = &program.member(*d, *m).takes else {
        return false;
    };
    if !matches!(taken.base, Base::Block) {
        return false;
    }
    let Some((i, part, _)) = offer_step(program, &taken.steps) else {
        return false;
    };
    let Some((Step::Member(pd, pm), before)) = pin.steps.split_last() else {
        return false;
    };
    let instance: Vec<Step> = prefix.iter().chain(&taken.steps[..i]).cloned().collect();
    *pd == part
        && !matches!(program.member(*pd, *pm).origin, Origin::Offer(_))
        && same_steps(before, &instance)
}

/// Whether two bases are the same block; `None` when they cannot be compared.
fn same_base(a: &Base, b: &Base) -> Option<()> {
    match (a, b) {
        (Base::Block, Base::Block) => Some(()),
        (Base::Outer(x), Base::Outer(y)) if x == y => Some(()),
        (Base::Binder(x), Base::Binder(y)) if x == y => Some(()),
        _ => None,
    }
}

/// Whether two paths of steps name the same place: members alike, constant indices alike (an
/// index that is not a constant is taken to match).
fn same_steps(a: &[Step], b: &[Step]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| match (x, y) {
            (Step::Index(i), Step::Index(j)) => match (&i.kind, &j.kind) {
                (TExprKind::Const(u), TExprKind::Const(v)) => u == v,
                _ => true,
            },
            (Step::Index(_), _) | (_, Step::Index(_)) => false,
            _ => x == y,
        })
}
