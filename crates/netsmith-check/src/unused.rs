//! `unused .processor.usb`: a board states that nothing on it uses an interface or a pin of a
//! part or a module (ADR 0083, ADR 0149). What follows says "interface" for both.
//!
//! The statement is read like any other, and acts when the checker has read every statement and
//! joined every pair of pins, so that its place in the board never matters:
//!
//! - the board may not also use the interface: a pin of it on a net with a pin that is not a
//!   passive one (a test pad, a header) of another part, or a function stated on one of its pins,
//!   is an error that names both lines. A series `Resistor`, `Fuse` or `FerriteBead` that leads
//!   from the interface to such a net is a use too ([`series_use`], pull request #323, the
//!   owner's decision of 2026-11-09); an inductor, capacitor, diode or switch in series is not
//!   followed. A series part whose far end is the return `neg`, or the supply `pos` (a
//!   rail of the board that nothing on the board sources), is a pull and no use; a rail that a
//!   regulator, a `dc source` or an output pin of the board sources is not the supply, and a
//!   path to it is a use (the owner's decisions of 2026-11-10, U2 and U3); the owner kept
//!   the inductor, capacitor, diode and switch out on 2026-11-11 (not planned until a board
//!   needs it);
//! - the relations that read only values of the interface (`usb.vbus.voltage >= 4.35V`) are
//!   taken out of the model, so the solver neither checks them nor lists them as not
//!   evaluated;
//! - the currents of its rails are taken out of the balances, so the power view has no net that
//!   nothing supplies for it;
//! - the model keeps the list ([`Model::unused`]), for the checks of the later stages that
//!   skip the pins of the interface (the levels and absolute maximums, the pins that must be
//!   connected).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use netsmith_lang::Span;
use netsmith_lang::ast::{self, PinKind};

use crate::checker::{Checker, Res};
use crate::diag::SourceId;
use crate::model::{DcKind, InstId, InstKind, Member, Unused};

/// How a message says the board joined it, when it names the statement that did.
const HERE: &str = "connected here";

/// What a statement of the board touched: an operand of a `~` or a `~>`, and where.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Touch {
    pub inst: InstId,
    /// The module or board whose body states the connection.
    pub scope: InstId,
    pub source: SourceId,
    pub span: Span,
}

impl Checker<'_> {
    /// Read `unused .processor.usb`.
    pub(crate) fn unused(&mut self, u: &ast::Unused) {
        if !self.in_board() {
            self.error(
                u.span,
                "`unused` is a statement of a board, which is what knows what its parts are used for; a part or a module cannot say that a function of its own is unused, and the board states it for the instance it uses",
            );
            return;
        }
        // The path may enter a module, as a narrowing does (ADR 0149): only the board knows
        // what it leaves unused, and a module shows no port for every pin of its parts.
        self.narrowing = true;
        let target = self.resolve_path(&u.path);
        self.narrowing = false;
        let inst = match target {
            Res::Inst(i)
                if matches!(
                    self.model.instance(i).kind,
                    InstKind::Interface | InstKind::Pin
                ) =>
            {
                i
            }
            Res::Inst(i) => {
                let inst = self.model.instance(i);
                self.error(
                    u.path.span,
                    format!(
                        "`{}` is a `{}`, and `unused` names an interface or a pin of a part or a module (`unused .processor.usb`)",
                        u.path.to_source(),
                        inst.type_name
                    ),
                );
                return;
            }
            Res::Field(_) => {
                self.error(
                    u.path.span,
                    format!(
                        "`{}` is a value, and `unused` names an interface or a pin of a part or a module (`unused .processor.usb`)",
                        u.path.to_source()
                    ),
                );
                return;
            }
            Res::Poison | Res::Bad => return,
        };
        let source = self.cur_source();
        if let Some(first) = self.unused_stmts.iter().find(|s| s.inst == inst).copied() {
            let place = self.place_of(first.source, first.span);
            self.error(
                u.span,
                format!(
                    "`{}` is already stated `unused` at {place}",
                    self.model.path_of(inst)
                ),
            );
            return;
        }
        self.unused_stmts.push(Unused {
            inst,
            source,
            span: u.span,
        });
    }

    /// Act on every `unused` statement of the board, after all statements are read.
    pub(crate) fn apply_unused(&mut self) {
        if self.unused_stmts.is_empty() {
            return;
        }
        let mut unused = std::mem::take(&mut self.unused_stmts);
        unused.sort_by_key(|u| self.model.path_of(u.inst));
        self.model.unused = unused;
        self.refuse_used();

        let model = &self.model;
        let in_unused = |f: crate::model::FieldId| model.unused_by(model.field(f).owner).is_some();
        let keep: Vec<bool> = model
            .relations()
            .iter()
            .map(|r| {
                let mut fields = Vec::new();
                r.lhs.fields(&mut fields);
                r.rhs.fields(&mut fields);
                fields.is_empty() || !fields.into_iter().all(in_unused)
            })
            .collect();
        let mut index = 0;
        Arc::make_mut(&mut self.model.relations).retain(|_| {
            index += 1;
            keep[index - 1]
        });

        let model = &self.model;
        let mut balances = (*model.balances).clone();
        for b in &mut balances {
            b.draws
                .retain(|d| model.unused_by(model.field(d.field).owner).is_none());
            b.unmodelled.retain(|&p| model.unused_by(p).is_none());
        }
        balances.retain(|b| !b.draws.is_empty());
        self.model.balances = Arc::new(balances);
        let model = &self.model;
        let tests: Vec<_> = model
            .level_tests
            .iter()
            .filter(|t| model.unused_by(model.field(t.level).owner).is_none())
            .cloned()
            .collect();
        self.model.level_tests = tests;
    }

    /// An interface the board states unused and also uses: a pin of it that is on a net with a
    /// pin of another part (a passive pin only brings a net out: a test pad or a header does not
    /// use the function, and nor does a return to ground), or a function the board states for a
    /// pin. The two statements say opposite things, and the message shows both.
    fn refuse_used(&mut self) {
        let unused = self.model.unused.clone();
        let mut reports: Vec<(SourceId, Span, String)> = Vec::new();
        let mut said_at: HashSet<(SourceId, Span)> = HashSet::new();
        for u in &unused {
            let model = &self.model;
            let holder = model.owner_of(u.inst);
            let name = model.path_of(u.inst);
            let what = match model.instance(u.inst).kind {
                InstKind::Pin => "the pin",
                _ => "the interface",
            };
            let said = self.place_of(u.source, u.span);
            let inside: Vec<InstId> = model
                .instances()
                .filter(|(id, _)| model.is_inside(*id, u.inst))
                .map(|(id, _)| id)
                .collect();
            // The return of a supply is not a use: every part's ground is the same net. A pin
            // named on its own is the return when its rail says so.
            let returns: HashSet<InstId> = inside
                .iter()
                .copied()
                .chain(model.instance(u.inst).parent)
                .filter_map(|i| model.rail_of(i).map(|(_, _, neg)| neg))
                .collect();
            let rails = rail_pins(model);
            let mut pins: Vec<InstId> = inside
                .iter()
                .copied()
                .filter(|&i| model.instance(i).kind == InstKind::Pin)
                .collect();
            pins.sort_by_key(|&p| model.path_of(p));
            let mut pinned = false;
            for pin in pins {
                let path = model.path_of(pin);
                // Chosen on the pin, or on a port of a module that passes it to the pin.
                let chosen = model.function_chain(pin).into_iter().find_map(|p| {
                    match model.member(p, "function") {
                        Some(Member::Field(f)) => model.field(f).narrowed_at.last().copied(),
                        _ => None,
                    }
                });
                if let Some((source, span)) = chosen {
                    reports.push((
                        source,
                        span,
                        format!(
                            "`{path}` is given a function here, but `{name}` is stated `unused` at {said}: a function the board chooses on a pin is used; remove the choice, or remove `unused`"
                        ),
                    ));
                    continue;
                }
                if returns.contains(&pin) {
                    continue;
                }
                let Some(net) = model.net_of(pin) else {
                    continue;
                };
                let other = model.others_on_net(pin).into_iter().find(|&t| {
                    model.is_terminal(t)
                        && model.unused_by(t).is_none()
                        && !holder.is_some_and(|h| model.is_inside(t, h))
                        && !matches!(model.pin_kind(t), None | Some(PinKind::Passive))
                });
                // No pin of another part on the net: a series passive from it may lead to one.
                let (via, other, net) = match other {
                    Some(other) => (Vec::new(), other, net.name.clone()),
                    None => match series_use(model, pin, holder, &rails) {
                        Some(found) => found,
                        None => continue,
                    },
                };
                let with = model.path_of(other);
                let through = Self::through(model, &via);
                let (source, span, here) = self.where_joined(pin, holder, u);
                // One error for a statement that joins several pins: the first one says it.
                if here == HERE && !said_at.insert((source, span)) {
                    continue;
                }
                reports.push((
                    source,
                    span,
                    format!(
                        "`{path}` is {here}{through} to `{with}` (net `{net}`), but `{name}` is stated `unused` at {said}: {what} is either used or not; remove the connection, or remove `unused`"
                    ),
                ));
                pinned = true;
            }
            // An interface joined to another with `~` equates their values, with or without a
            // pin of a part on the other side: a rail of the board that supplies the port is one.
            if !pinned {
                let model = &self.model;
                let mut joined = joined_beyond(model, u.inst, holder);
                joined.sort_by_key(|&(a, b)| (model.path_of(a), model.path_of(b)));
                if let Some(&(mine, theirs)) = joined.first() {
                    let (source, span, here) = self.where_joined(mine, holder, u);
                    let (mine, theirs) = (model.path_of(mine), model.path_of(theirs));
                    reports.push((
                        source,
                        span,
                        format!(
                            "`{mine}` is {here} to `{theirs}`, but `{name}` is stated `unused` at {said}: {what} is either used or not; remove the connection, or remove `unused`"
                        ),
                    ));
                }
            }
        }
        for (source, span, message) in reports {
            self.report(source, span, message);
        }
    }

    /// ` through `f` (a `Fuse`) and `r` (a `Resistor`)` for the series passives a use goes
    /// through, empty for none.
    fn through(model: &crate::model::Model, via: &[InstId]) -> String {
        let named: Vec<String> = via
            .iter()
            .map(|&p| {
                let inst = model.instance(p);
                let kind = inst.placed_as.as_ref().unwrap_or(&inst.type_name);
                format!("`{}` (a `{kind}`)", model.path_of(p))
            })
            .collect();
        match named.as_slice() {
            [] => String::new(),
            [one] => format!(" through {one}"),
            [init @ .., last] => format!(" through {} and {last}", init.join(", ")),
        }
    }

    /// Where the board joins `inst`, which is in an interface stated unused: the `~` statement
    /// that names it or an interface around it, when one outside the part or module that holds
    /// the interface does; else the `unused` statement, for a net that the pins' names made.
    fn where_joined(
        &self,
        inst: InstId,
        holder: Option<InstId>,
        u: &Unused,
    ) -> (SourceId, Span, String) {
        let model = &self.model;
        let touch = self.touches.iter().find(|t| {
            model.is_inside(inst, t.inst) && !holder.is_some_and(|h| model.is_inside(t.scope, h))
        });
        match touch {
            Some(t) => (t.source, t.span, HERE.to_string()),
            None => (u.source, u.span, "connected".to_string()),
        }
    }
}

/// What an interface or a pin stated unused is joined to with `~`, as pairs of the member
/// inside it and the one outside the part or module that holds it. A port of a module is only
/// a way through (ADR 0149): the join is followed past it, so a port the board leaves open
/// joins nothing, and one it wires is judged by what is at the far end.
fn joined_beyond(
    model: &crate::model::Model,
    unused: InstId,
    holder: Option<InstId>,
) -> Vec<(InstId, InstId)> {
    let mut next: HashMap<InstId, Vec<InstId>> = HashMap::new();
    for &(a, b) in model.equalities() {
        let (a, b) = (model.field(a).owner, model.field(b).owner);
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let port = |x: InstId| {
        matches!(model.instance(x).kind, InstKind::Interface | InstKind::Pin)
            && model
                .owner_of(x)
                .is_some_and(|o| model.instance(o).kind == InstKind::Module)
    };
    let mut starts: Vec<InstId> = next
        .keys()
        .copied()
        .filter(|&x| model.is_inside(x, unused))
        .collect();
    starts.sort_by_key(|&x| model.path_of(x));
    let mut found = Vec::new();
    let mut seen: HashSet<InstId> = starts.iter().copied().collect();
    for start in starts {
        let mut todo = vec![start];
        while let Some(at) = todo.pop() {
            for &to in next.get(&at).into_iter().flatten() {
                if model.is_inside(to, unused) || !seen.insert(to) {
                    continue;
                }
                if port(to) {
                    todo.push(to);
                } else if model.unused_by(to).is_none()
                    && !holder.is_some_and(|h| model.is_inside(to, h))
                {
                    found.push((start, to));
                }
            }
        }
    }
    found
}

/// The pins that make a net a rail for a series part: the `neg` pin of every rail (a net that
/// holds one is a return, and every return is one net), and the `pos` pin of every rail the
/// board itself declares that nothing on the board sources (the supply, whose source is outside
/// the board; owner's decision of 2026-11-10, item U3). A rail with a source on the board is not
/// one: a regulator makes or feeds it, so a part or a module that leads from the interface to
/// it feeds the board, and that is a use.
fn rail_pins(model: &crate::model::Model) -> HashSet<InstId> {
    let sourced = sourced_pins(model);
    let mut pins = HashSet::new();
    for (id, _) in model.instances() {
        let Some((_, pos, neg)) = model.rail_of(id) else {
            continue;
        };
        pins.insert(neg);
        let on_board = model
            .owner_of(id)
            .is_some_and(|o| model.instance(o).kind == InstKind::Board);
        let has_source = model
            .net_of(pos)
            .is_some_and(|net| net.pins.iter().any(|p| sourced.contains(p)));
        if on_board && !has_source {
            pins.insert(pos);
        }
    }
    pins
}

/// The pins that put a voltage on a net on the board: the `pos` pin of the rail that a `dc
/// source` gives (also the `dc source .vbus` that a std connector states: a supply joined to a
/// connector has a source on the board) and of the output rail of a `dc linear_regulator` or `dc switching_regulator`,
/// or of a `dc load_switch` whose enable can turn it on (issue 1269), and every terminal whose table says it is an output (`output` or `tri_state`), such as a
/// charger's, unless it is in an interface stated `unused` (a pin that the board says nothing
/// uses sources nothing). A `power` pin with no `dc` statement is not told from a load's by the checker, so
/// it is not a source here.
fn sourced_pins(model: &crate::model::Model) -> HashSet<InstId> {
    let mut sourced = HashSet::new();
    for (part, dc) in model.dc_elements() {
        let rail = match dc.kind {
            DcKind::Source => dc.pins.first(),
            DcKind::LinearRegulator | DcKind::SwitchingRegulator => dc.pins.get(1),
            DcKind::LoadSwitch if model.load_switch_can_turn_on(part) => dc.pins.get(1),
            _ => None,
        };
        if let Some((_, pos, _)) = rail.and_then(|&r| model.rail_of(r))
            && model.unused_by(pos).is_none()
        {
            sourced.insert(pos);
        }
    }
    for (id, _) in model.instances() {
        if model.is_terminal(id)
            && model.unused_by(id).is_none()
            && matches!(
                model.pin_kind(id),
                Some(PinKind::Output) | Some(PinKind::TriState)
            )
        {
            sourced.insert(id);
        }
    }
    sourced
}

/// A use that goes through series passives (a fuse, a resistor, a ferrite bead): from `pin`,
/// of an interface stated unused, along nets and across the two ends of such parts, to a net
/// that has a non-passive pin of another part. Returns the parts crossed (in order), the pin
/// reached and the name of its net. A part inside the module that holds the interface is the
/// module's own wiring, and a net that is a rail for a pull ([`rail_pins`]: the return `neg`,
/// or the `pos` of a rail of the board that nothing on the board sources, the supply; a
/// pull-up or a pull-down, owner's decisions of 2026-11-10) is not a use; a series part that leads only to passive pins
/// (test pads), to a rail or to another interface stated unused finds none.
fn series_use(
    model: &crate::model::Model,
    pin: InstId,
    holder: Option<InstId>,
    rails: &HashSet<InstId>,
) -> Option<(Vec<InstId>, InstId, String)> {
    let outside = |t: InstId| {
        model.is_terminal(t)
            && model.unused_by(t).is_none()
            && !holder.is_some_and(|h| model.is_inside(t, h))
    };
    let mut crossed: HashSet<InstId> = HashSet::new();
    let mut queue = std::collections::VecDeque::from([(pin, Vec::<InstId>::new())]);
    while let Some((from, via)) = queue.pop_front() {
        if !via.is_empty() {
            match model.net_of(from) {
                Some(net) if !net.pins.iter().any(|p| rails.contains(p)) => {}
                _ => continue,
            }
        }
        let mut others: Vec<InstId> = model
            .others_on_net(from)
            .into_iter()
            .filter(|&t| outside(t))
            .collect();
        others.sort_by_key(|&t| model.path_of(t));
        for t in &others {
            if !via.is_empty() && !matches!(model.pin_kind(*t), None | Some(PinKind::Passive)) {
                let net = model.net_of(from)?.name.clone();
                return Some((via, *t, net));
            }
        }
        for &t in &others {
            let Some(part) = model.owner_of(t) else {
                continue;
            };
            let Some((a, b)) = model.series_ends(part) else {
                continue;
            };
            if (t != a && t != b) || !crossed.insert(part) {
                continue;
            }
            let mut next = via.clone();
            next.push(part);
            queue.push_back((if t == a { b } else { a }, next));
        }
    }
    None
}
