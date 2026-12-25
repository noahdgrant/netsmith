//! What the board's graph says of its pins and nets (design 4.5): the power flow of each
//! `power` pin, from the DC elements' operands and the sign of its current; the rail nets, the
//! nets of the pairs the board holds at a voltage ([`rail_nets`]); and the interface and module instances with their members on nets.
//! This file belongs to W2.
//!
//! **Power flow** (open question 9), for a pin `PartPin::kind` says is a power pin:
//! 1. the first pin of an `output` or `rail` operand of one of the part's DC elements gives;
//! 2. the first pin of an `input` operand takes;
//! 3. any other power pin goes by the sign of its `.current` (`DcResult::pin_currents`, into
//!    the part positive) when its net is known to be above the part's lowest power net: into
//!    the part it takes, out of it it gives;
//! 4. a pin on the part's lowest power net (a ground) has none, and so has one whose current
//!    may take either sign, or whose net is not known to be above the lowest.
//!
//! The lowest power net is the net of the part's power pins that every other one is known to
//! be at or above (`DcResult::voltages`); a part with none known has no lowest, and its pins
//! go by rules 1 and 2 alone.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_core::designators::natural_path_order;
use netsmith_core::{InterfaceInstance, InterfaceMember, ModuleInstance, Part, PinKind, PowerFlow};
use netsmith_elaborate::model::{InstId, InstKind, NetId, Operand, PinId, PinSource};
use netsmith_resolve::model::Bounds;
use netsmith_semantics::display;
use netsmith_semantics::ir::{DcElement, Ty};

use crate::Cx;
use crate::model::{PartTable, fill_path};
use crate::nets::NetMap;

/// Sets `PartPin::power_flow` of the power pins of `parts`, which are the rows of `table`.
pub(crate) fn power_flow(cx: &mut Cx<'_>, table: &PartTable, parts: &mut [Part]) {
    let board = cx.board();
    let dc = &cx.resolved.dc;
    for (row, part) in table.rows.iter().zip(parts.iter_mut()) {
        // The first pins of the part's DC elements' operands that give and take.
        let mut gives = BTreeSet::new();
        let mut takes = BTreeSet::new();
        for d in board.dc.iter().filter(|d| d.inst == row.part.inst) {
            for (&name, operand) in &d.operands {
                let first = match operand {
                    Operand::Pin(p) => *p,
                    Operand::Rail { pos, .. } => *pos,
                    _ => continue,
                };
                let first = with_row(cx, first);
                match name {
                    "output" | "rail" => gives.insert(first),
                    "input" => takes.insert(first),
                    _ => false,
                };
            }
        }
        // Each power pin's node and net.
        let power: Vec<(usize, PinId, NetId)> = part
            .pins
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == PinKind::Power)
            .filter_map(|(j, p)| {
                let r = row
                    .pins
                    .get(j)
                    .filter(|r| r.name == p.name)
                    .or_else(|| row.pins.iter().find(|r| r.name == p.name))?;
                Some((j, r.pin, board.pin(r.pin).net))
            })
            .collect();
        let nets: Vec<NetId> = {
            let mut n: Vec<NetId> = power.iter().map(|&(_, _, n)| n).collect();
            n.sort();
            n.dedup();
            n
        };
        let lowest = nets.iter().copied().find(|&g| {
            nets.iter()
                .all(|&n| n == g || voltage(cx, n, g).is_some_and(|v| v.outer.lo >= 0.0))
        });
        for (j, pin, net) in power {
            let flow = if gives.contains(&pin) {
                Some(PowerFlow::Gives)
            } else if takes.contains(&pin) {
                Some(PowerFlow::Takes)
            } else {
                match lowest {
                    Some(g)
                        if net != g && voltage(cx, net, g).is_some_and(|v| v.outer.lo > 0.0) =>
                    {
                        dc.pin_currents.get(&pin).and_then(|c| sign(*c))
                    }
                    _ => None,
                }
            };
            part.pins[j].power_flow = flow;
        }
    }
}

/// The pin with a row that `pin` is: itself, or the pin an alias with no row is joined to
/// inside its part (07 4.1.4).
fn with_row(cx: &Cx<'_>, pin: PinId) -> PinId {
    match cx.board().pin(pin).source {
        PinSource::Alias(target) => target,
        _ => pin,
    }
}

/// `voltage(a, b)` in the base state, when the board reads it either way round.
fn voltage(cx: &Cx<'_>, a: NetId, b: NetId) -> Option<Bounds> {
    let v = &cx.resolved.dc.voltages;
    if let Some(b) = v.get(&(a, b)) {
        return Some(*b);
    }
    v.get(&(b, a)).map(|x| Bounds {
        outer: netsmith_resolve::model::Iv {
            lo: -x.outer.hi,
            hi: -x.outer.lo,
        },
        inner: x.inner.map(|i| netsmith_resolve::model::Iv {
            lo: -i.hi,
            hi: -i.lo,
        }),
    })
}

/// The flow a pin's current settles: into the part over its whole range takes, out of it
/// gives; a range that may be either, or is zero, settles none.
fn sign(current: Bounds) -> Option<PowerFlow> {
    let (lo, hi) = (current.outer.lo, current.outer.hi);
    if lo >= 0.0 && hi > 0.0 {
        Some(PowerFlow::Takes)
    } else if hi <= 0.0 && lo < 0.0 {
        Some(PowerFlow::Gives)
    } else {
        None
    }
}

/// The nets of the board's rails, by name, sorted and deduplicated: every copy's, for a net a
/// tail makes several. A rail is a pair the board holds at a voltage:
/// 1. a held pair of the DC analysis (`DcResult::held`): a source's `rail`, a regulator's
///    `output`, a pair held from outside (07 4.2.7);
/// 2. a pair whose voltage is one value with a held pair's (`DcResult::held_alike`): a
///    module's own rail on the far side of an inductor, which the module equates to its IC's;
/// 3. but a switching regulator's `output` with a pair of 2 is its switch node, held on the
///    average only, and is no rail: the pair the board equates to it is;
/// 4. a board's rail that a chain feeds from a held pair (`DcResult::fed`, 07 4.2.7): a rail
///    behind a fuse, a shunt, an input filter's inductor or a switch, which the board holds
///    through it;
/// 5. in a system, a pair of nets a mate's contacts (or a join of the system's) link to a
///    pair of 1, 2 or 4 on the other board (`System::links`, 06 4.7.3): a card's rail is held
///    where the carrier holds it.
pub(crate) fn rail_nets(cx: &mut Cx<'_>, table: &PartTable) -> Vec<String> {
    let map = NetMap::new(cx, table);
    let board = cx.board();
    let dc = &cx.resolved.dc;
    let alike: BTreeSet<(NetId, NetId)> = dc.held_alike.iter().map(|&(_, held)| held).collect();
    // The switching regulators' outputs that another pair is one value with.
    let switch: BTreeSet<(NetId, NetId)> = board
        .dc
        .iter()
        .filter(|d| d.element == DcElement::SwitchingRegulator)
        .filter_map(|d| match d.operands.get("output") {
            Some(Operand::Rail { pos, neg }) => Some((board.pin(*pos).net, board.pin(*neg).net)),
            _ => None,
        })
        .filter(|pair| alike.contains(pair))
        .collect();
    let held: BTreeSet<(NetId, NetId)> = dc
        .held
        .iter()
        .filter(|pair| !switch.contains(pair))
        .chain(dc.held_alike.iter().map(|(pair, _)| pair))
        .chain(&dc.fed)
        .copied()
        .collect();
    let linked = linked_pairs(cx, &held);
    let mut out: Vec<String> = Vec::new();
    for &(pos, neg) in held.iter().chain(&linked) {
        for net in [pos, neg] {
            out.extend(map.names_of(net).into_iter().map(str::to_string));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The pairs of nets a system links (`System::links`: a mate's contacts, a join of the
/// system's) to a pair in `held` on the other board, each link's own end: the nets of the
/// pins of two links whose other pins' nets `held` holds. None for a board.
fn linked_pairs(cx: &Cx<'_>, held: &BTreeSet<(NetId, NetId)>) -> BTreeSet<(NetId, NetId)> {
    let Some(system) = &cx.resolved.elaborated.system else {
        return BTreeSet::new();
    };
    let board = cx.board();
    let net = |p: PinId| board.pin(p).net;
    let ends: Vec<(NetId, NetId)> = system
        .links
        .iter()
        .flat_map(|l| [(net(l.left), net(l.right)), (net(l.right), net(l.left))])
        .collect();
    let mut out = BTreeSet::new();
    for &(pos, far_pos) in &ends {
        for &(neg, far_neg) in &ends {
            if held.contains(&(far_pos, far_neg)) {
                out.insert((pos, neg));
            }
        }
    }
    out
}

/// The interface instances, and the offers whose lines are on nets, by path, each with its own
/// pins that are on a net with a pad, in the order the interface declares them. What an offer
/// nothing uses offers is left out, its interfaces too: it is not on the board.
pub(crate) fn interfaces(cx: &mut Cx<'_>, table: &PartTable) -> Vec<InterfaceInstance> {
    let map = NetMap::new(cx, table);
    let board = cx.board();
    let program = cx.program();
    let own = own_pins(cx);
    let unused: BTreeSet<(InstId, _)> = board
        .offers
        .iter()
        .filter(|o| !o.used)
        .map(|o| (o.part, o.member))
        .collect();
    // Whether `inst` is an offer nothing uses, or inside one: what it offers is not on the
    // board.
    let not_used = |mut inst: InstId| loop {
        let i = board.inst(inst);
        let Some(parent) = i.parent else {
            return false;
        };
        if i.kind == InstKind::Offer && unused.contains(&parent) {
            return true;
        }
        inst = parent.0;
    };
    let mut out = Vec::new();
    for (i, inst) in board.insts.iter().enumerate() {
        let id = InstId::new(i);
        if !matches!(inst.kind, InstKind::Interface | InstKind::Offer)
            || !cx.on_board(id)
            || not_used(id)
        {
            continue;
        }
        let type_name = type_name(cx, id);
        for index in crate::expand::indexes(cx, &inst.mult) {
            let members: Vec<InterfaceMember> = own
                .get(&id)
                .into_iter()
                .flatten()
                .filter_map(|&pin| {
                    let net = map.net_of_pin(cx, pin, &index)?;
                    let p = board.pin(pin);
                    let mut name = program.member(inst.def, p.member).name.clone();
                    if let Some(e) = p.elem {
                        name += &e.suffix();
                    }
                    Some(InterfaceMember {
                        name,
                        net: net.to_string(),
                    })
                })
                .collect();
            if members.is_empty() {
                continue;
            }
            out.push(InterfaceInstance {
                path: cx.design_path(&fill_path(&inst.path.0, &index)),
                type_name: type_name.clone(),
                members,
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The module instances, by path in natural order (as the old path lists them, issue #634),
/// each with its own pins and the pins of the interfaces it declares itself, through
/// interfaces inside interfaces, that are on nets, named by their path inside the module
/// (`vin.pos`), in natural order too.
pub(crate) fn modules(cx: &mut Cx<'_>, table: &PartTable) -> Vec<ModuleInstance> {
    let map = NetMap::new(cx, table);
    let board = cx.board();
    let program = cx.program();
    let own = own_pins(cx);
    // Each instance's interfaces, the instances it owns directly.
    let mut children: BTreeMap<InstId, Vec<InstId>> = BTreeMap::new();
    for (i, inst) in board.insts.iter().enumerate() {
        if let Some((parent, _)) = inst.parent
            && inst.kind == InstKind::Interface
        {
            children.entry(parent).or_default().push(InstId::new(i));
        }
    }
    let mut out = Vec::new();
    for (i, inst) in board.insts.iter().enumerate() {
        let id = InstId::new(i);
        if inst.kind != InstKind::Module || !cx.on_board(id) {
            continue;
        }
        // The module's pins and its interfaces' pins, each with its path inside the module.
        let mut pins: Vec<PinId> = Vec::new();
        let mut stack = vec![id];
        // A bound on the walk: each instance is visited once.
        let mut seen = BTreeSet::new();
        while let Some(at) = stack.pop() {
            if !seen.insert(at) {
                continue;
            }
            pins.extend(own.get(&at).into_iter().flatten().copied());
            stack.extend(children.get(&at).into_iter().flatten().copied());
        }
        let type_name = type_name(cx, id);
        let prefix = format!("{}.", inst.path.dotted());
        for index in crate::expand::indexes(cx, &inst.mult) {
            let mut ports: Vec<InterfaceMember> = pins
                .iter()
                .filter_map(|&pin| {
                    let net = map.net_of_pin(cx, pin, &index)?;
                    let path = netsmith_elaborate::messages::pin_path(program, board, pin);
                    let name = path.strip_prefix(&prefix).unwrap_or(&path);
                    Some(InterfaceMember {
                        name: name.to_string(),
                        net: net.to_string(),
                    })
                })
                .collect();
            ports.sort_by(|a, b| natural_path_order(&a.name, &b.name));
            out.push(ModuleInstance {
                path: cx.design_path(&fill_path(&inst.path.0, &index)),
                type_name: type_name.clone(),
                ports,
            });
        }
    }
    out.sort_by(|a, b| natural_path_order(&a.path, &b.path));
    out
}

/// Each instance's own pin nodes, those of its members (`Slotted::Pin` and the pins of a group
/// of pins), outside every tail its instance is not in, in the order of its definition's
/// members.
fn own_pins(cx: &Cx<'_>) -> BTreeMap<InstId, Vec<PinId>> {
    let board = cx.board();
    let mut out: BTreeMap<InstId, Vec<PinId>> = BTreeMap::new();
    for (k, p) in board.pins.iter().enumerate() {
        if p.mult.within(&board.inst(p.owner).mult).is_one() {
            out.entry(p.owner).or_default().push(PinId::new(k));
        }
    }
    for pins in out.values_mut() {
        pins.sort_by_key(|&p| {
            let p = board.pin(p);
            (p.member, p.elem)
        });
    }
    out
}

/// The definition's name with its type arguments, as the checker prints them
/// (`Buck<Lmr16006y>`).
fn type_name(cx: &Cx<'_>, inst: InstId) -> String {
    let i = cx.board().inst(inst);
    display::ty(
        cx.program(),
        &Ty::Inst {
            def: i.def,
            args: i.args.clone(),
        },
    )
}
