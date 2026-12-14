//! The netlist of the picked parts, cut into islands (ADR 0076, sections 2 and 3).
//!
//! What is read from the model:
//!
//! - **The nets** the checker made (the pins that `~`, `~>` and each `bridge` join). A net is a
//!   node. In a system, the nets that mated contacts join are one node (issue #1427,
//!   `crate::mated`): the analysis solves the circuit of both boards at once. A mated contact is a
//!   wire and draws nothing, and a board's port on such a node is not an outside that may draw or
//!   drive: the outside is the other board, which the analysis has.
//! - **Sources.** A `Rail` that the board itself declares (its supply from outside), with a
//!   voltage that the design states and that is finite, is an ideal source between its `pos`
//!   and `neg` nets. Its nets are *held*: the `neg` net at zero, the `pos` net over the range of
//!   the voltage. A rail of a part or of a module is no source: a part's rail is what the part
//!   draws, and a module's is a port whose range the design may have written as a seed or a
//!   promise. Treating such a range as a source would let the voltage of a node move
//!   independently of the current that makes it, which is not a circuit.
//! - **What leaves through a connector.** A `Rail` of the board that states its `.current`, one
//!   never negative, is a current from its `pos` to its `neg`, and so is a rail of a module's port
//!   when all the module has on the net is connector pins (`.io.port.supply`): what goes into such
//!   a port goes out of the board (`module_outflows`).
//! - **Elements.** A part with a `dc resistor` or a `dc diode` (stage 1 of the ADR) whose value
//!   has a range: a resistor between its two terminals, a diode between its anode and cathode.
//!   A part that has a `bridge` and no element the pass models (a boundary: an LED, an inductor
//!   with no `dc`, a MOSFET whose gate nothing sets) with a stated or worked-out
//!   `.current`: a current source over that range between the terminals of its `bridge`. So is
//!   a diode between two held nets whose `.current` has a range (the current an ideal diode
//!   moves between two ideal sources is not a number), unless one of the nets is a regulator's
//!   output, whose load is then what the regulator states; one with no range is noted. A
//!   rail of a part with a `.current` that is never negative (a load): a current source from its
//!   `pos` to its `neg`. A rail of a part that can give current is an output, which holds its
//!   net's voltage and is not modelled in this stage.
//! - **Regulators** (`dc linear_regulator`, `dc switching_regulator`, ADR 0076 amendment 3). The
//!   output rail is an ideal source over the range of its voltage: its positive net is held over
//!   that range and its negative net at zero, so the output side is an island of its own (a board
//!   rail on that net is then a load, not a source). The input rail is an element, a current
//!   that the regulator's output sets: it joins the island of the input net, and the order in
//!   which islands are solved (`super::analyze`) is the order of the power tree, the output
//!   side first.
//! - **Load switches** (`dc load_switch`, issue 1269). A switch whose enable can turn it on
//!   (`Model::load_switch_can_turn_on`) is its on resistance between the positive nets of its
//!   input and output rails, so the output's net is a free node behind the input's: its voltage
//!   is the input's less the drop, and what its loads draw is drawn through the input, from
//!   whatever holds it (a regulator's output, a board's supply). One whose enable cannot is
//!   open. Its rails are no loads of their own, and its quiescent current, when the statement
//!   names one, is a current from the input's positive net to its ground.
//! - **Logic pins that drive** (ADR 0076, amendment 4): a pin with `voh` and `vol` stated at
//!   their test currents, on a supply that a source holds, alone on its net, is an element with
//!   its states. **MOSFETs** (`dc nmos`, `dc pmos`) are switches when what sets their gate is
//!   known (see `extract`); otherwise they are boundaries, as before.
//! - **What draws nothing.** A pin that the checker says draws nothing (ADR 0027) and is not
//!   on a connector, and a pin that connects to nothing.
//!
//! A net that no source holds is *complete* when every part pin on it is one of the above.
//! Anything else (a pin that drives, a pin with no kind, a part whose element has no value yet)
//! may set the net's voltage or draw from it, so the net is open and so is the island it is in:
//! it is left to the cheap bound. Nothing is guessed.
//!
//! An island is the free nets that elements join, cut at the held nets: a held net is a source's
//! node, so what is on its two sides is solved on its own, with the source's range as one of the
//! island's values (a cut at a node whose voltage a source holds loses nothing). An island that
//! touches nets measured from different grounds, that touches a net that two rails hold as a
//! positive and as a ground, or that touches no held net is left alone.
//!
//! An island that has a net which cannot be solved is not left whole (`parts_solved`): what only
//! a current couples to that net, or a diode behind a series resistor that feeds it, is solved on
//! its own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use netsmith_check::{DcKind, Domain, FieldId, InstId, InstKind, Member, Model, PinKind, RExpr};
use netsmith_lang::ast::BinOp;
use netsmith_quantity::Dimension;

use super::net::{Draw, Element, Group, Held, Island, Kind, MIN_RESISTANCE, Range};

/// A part of an island that the pass writes the results of.
#[derive(Debug, Clone)]
pub(crate) struct Modelled {
    /// The index of its element in the island.
    pub element: usize,
    pub part: InstId,
    /// Whether the part's `bridge` runs against the element's own direction (a resistor's
    /// first terminal to its second, a diode's anode to cathode): the current and the drop
    /// change sign.
    pub flipped: bool,
    pub current: Option<FieldId>,
    pub drop: Option<FieldId>,
    /// A diode: its current is never below zero in its own direction.
    pub diode: bool,
    /// The other elements whose current is drawn through `current` too, and added to the
    /// element's own: the other regulators of the part on the same input rail (issue 1271).
    pub with: Vec<usize>,
}

/// A regulator of the model: the part, the net its output holds, and what it says of itself.
#[derive(Debug, Clone)]
pub(crate) struct Reg {
    pub part: InstId,
    /// The path of the output rail, for the held node's name.
    pub name: String,
    /// The net the output holds, and the range of its voltage.
    pub out_net: usize,
    pub vout: Range,
    /// `Some` for a switching regulator.
    pub eff: Option<Range>,
    /// A regulator's quiescent current, when its statement names one: drawn at the input
    /// besides what the output supplies (ADR 0076, amendment 9; for a switching regulator,
    /// ADR 0096).
    pub quiescent: Option<Range>,
    /// The current its output rail supplies (a negative `current`), to fall back to when the
    /// loads on the output net are not all modelled.
    pub out_current: Option<FieldId>,
    /// Whether every pin on the output net is one the pass accounts for.
    pub out_complete: bool,
}

/// What the island's regulator inputs are: the element, and which regulator it is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sink {
    pub element: usize,
    pub reg: usize,
    /// Whether the input is behind a part still to be picked, with no supply of its own: its
    /// voltage would be the hull of that part's candidates, not something a pick can lean on.
    pub behind_hull: bool,
}

/// A held node of the island that a regulator's output holds: its index in `Island::held`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OutputNode {
    pub held: usize,
    pub reg: usize,
}

/// A rail whose `pos` net is a free node of an island and whose `neg` net is the island's
/// ground: its voltage is the node's (ADR 0076, amendment 5: a chain carries the voltage).
#[derive(Debug, Clone, Copy)]
pub(crate) struct RailNode {
    /// The rail's `.voltage` field.
    pub field: FieldId,
    /// The rail itself, for where an error points.
    pub rail: InstId,
    /// The free node of the island its `pos` is on.
    pub node: usize,
    /// Whether a regulator's output holds a node of the island: the rail is past an output, and
    /// the part holds what the board states for it (amendment 17).
    pub past_regulator: bool,
}

/// A source rail of the board that states its own `.current` (ADR 0076, amendment 13): the held
/// node of the island it holds (its index in `Island::held`), the rail and its `.current` field.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Supply {
    pub held: usize,
    pub rail: InstId,
    pub current: FieldId,
}

#[derive(Debug, Clone)]
pub(crate) struct Planned {
    pub island: Island,
    pub parts: Vec<Modelled>,
    pub sinks: Vec<Sink>,
    pub outputs: Vec<OutputNode>,
    /// The rails on the island's free nodes, measured from its ground.
    pub rails: Vec<RailNode>,
    /// The net (the place in `Model::nets`) of each free node, in the order of the node numbers,
    /// and the net of the ground the island is measured from.
    pub free_nets: Vec<usize>,
    /// The source rails on the held nodes that state their `.current`, one rail to a net.
    pub supplies: Vec<Supply>,
    /// The held nodes that a board's own rail holds with no `.current` stated: its index in
    /// `Island::held` and the rail's path, for what a failed check says when such a supply takes
    /// current in.
    pub unbudgeted: Vec<(usize, String)>,
    pub ground: Option<usize>,
    /// The elements that are pins taken to be open drain by ADR 0075's inference (a `vol` and
    /// no `voh`): they are low or high impedance and never high. The island's own words (a
    /// current written for a part, a voltage written for a rail) are not made from them, since
    /// the inference may call a push-pull pin that left its high out open drain.
    pub open_drain: Vec<usize>,
    /// The logic pins that drive (each pin's terminal and its element), for the state a `~>`
    /// chain's window is judged in (ADR 0127).
    pub pins: Vec<(InstId, usize)>,
    /// The fields the island's numbers are read from (a resistance, a current), and whether some
    /// of them are not listed (a pin's levels, a switch's gate): the picks that the island's
    /// result depends on are the ones that those fields are worked out from.
    pub reads: Vec<FieldId>,
    pub opaque: bool,
}

/// What `extract` found: the islands, the regulators, and the regulator outputs that an island
/// was left out of (so their load is not the sum of the islands).
pub(crate) struct Extracted {
    pub islands: Vec<Planned>,
    pub regs: Vec<Reg>,
    pub unsolved_outputs: BTreeSet<usize>,
    /// What the extraction could not model, each with the note that says so.
    pub left: Vec<Left>,
}

/// Something the analysis did not do, and the note that says so: the part it is at, the parts
/// it involves, why, and what to change.
pub(crate) struct Left {
    pub at: InstId,
    pub involves: Vec<InstId>,
    pub cause: netsmith_core::Cause,
    pub message: String,
}

/// What the held nets are measured from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// The `neg` of a source: zero.
    Ground,
    /// The `pos` of a source, measured from this ground net.
    Pos(usize),
    /// Held two ways: a net that is a ground and a positive, or a positive over two grounds.
    Conflict,
}

struct Held_ {
    hold: Hold,
    range: Range,
    name: String,
}

fn hull(a: Range, b: Range) -> Range {
    Range {
        lo: a.lo.min(b.lo),
        hi: a.hi.max(b.hi),
    }
}

/// An element before it is placed in an island, with the nets it touches.
struct Item {
    kind: Kind,
    name: String,
    part: Option<InstId>,
    flipped: bool,
    current: Option<FieldId>,
    drop: Option<FieldId>,
    /// The nets at its ends, in the order of the kind's fields.
    nets: Vec<usize>,
    /// A regulator's input: which regulator.
    reg: Option<usize>,
    /// The fields the element's numbers are read from.
    reads: Vec<FieldId>,
}

/// What `extract` reads of the model that the picks do not change: which net each pin is on,
/// and which instances can make an element on each net. The picks narrow domains and add
/// relations; the instances, the nets and the root stay as the checker made them, so one index
/// serves every pick of a solve (issue #568).
pub(crate) struct Index {
    /// The nets that mated contacts join, read as one node (issue #1427, `crate::mated`): `None`
    /// where no mate joins two nets, and the nets are the model's.
    joined: Option<crate::mated::Joined>,
    net_of: HashMap<InstId, usize>,
    /// The part pins of each net, as a set.
    terminals: Vec<HashSet<InstId>>,
    /// For each net, the instances with a pin on it that an element is made from: a part's
    /// `dc` pins and its `bridge`, and a rail's `pos` and `neg`. In the order of their ids.
    by_net: Vec<Vec<InstId>>,
    /// The regulators, each a part and the index of its element in the part's `dc` (a part may
    /// state a regulator for each rail it gives, issue 1271), and the parts that state a source.
    regulators: Vec<(InstId, usize)>,
    sources: Vec<InstId>,
    /// The rails that can be a source: a board's own, and a part's that it says it gives.
    supplies: Vec<InstId>,
    /// The interfaces that a board owns (its ports).
    board_ports: Vec<InstId>,
    /// The rails under the root, with their `.voltage`.
    rails: Vec<(InstId, FieldId)>,
}

impl Index {
    pub(crate) fn new(model: &Model) -> Self {
        let joined = crate::mated::Joined::of(model);
        let nets = crate::mated::wired_nets(model, joined.as_ref());
        let mut net_of: HashMap<InstId, usize> = HashMap::new();
        for (i, n) in nets.iter().enumerate() {
            for &p in &n.pins {
                net_of.insert(p, i);
            }
        }
        let terminals = nets
            .iter()
            .map(|n| n.terminals.iter().copied().collect())
            .collect();
        let mut by_net: Vec<Vec<InstId>> = vec![Vec::new(); nets.len()];
        let mut add = |i: InstId, pins: &[InstId]| {
            let mut on: Vec<usize> = pins.iter().filter_map(|p| net_of.get(p).copied()).collect();
            on.sort_unstable();
            on.dedup();
            for n in on {
                by_net[n].push(i);
            }
        };
        // The elements of `dc` statements are looked at for every instance of the model, the
        // others for those under the root, as `extract` does.
        let (mut regulators, mut sources) = (Vec::new(), Vec::new());
        let mut supplies: BTreeSet<InstId> = BTreeSet::new();
        for (i, inst) in model.instances() {
            for (k, dc) in inst.dc.iter().enumerate() {
                add(i, &dc.pins);
                // A load switch is made from the pins of its rails, besides its enable.
                if dc.kind == DcKind::LoadSwitch {
                    let pins: Vec<InstId> = dc.pins[..2]
                        .iter()
                        .filter_map(|&r| model.rail_of(r))
                        .flat_map(|(_, pos, neg)| [pos, neg])
                        .collect();
                    add(i, &pins);
                }
                match dc.kind {
                    DcKind::LinearRegulator | DcKind::SwitchingRegulator => {
                        regulators.push((i, k));
                    }
                    DcKind::Source => {
                        sources.push(i);
                        supplies.extend(dc.pins.first().copied());
                    }
                    _ => {}
                }
            }
        }
        sources.dedup();
        let (mut board_ports, mut rails) = (Vec::new(), Vec::new());
        for (i, inst) in model.instances() {
            if let Some((a, b)) = inst.bridge {
                add(i, &[a, b]);
            }
            if let Some((voltage, pos, neg)) = model.rail_of(i) {
                add(i, &[pos, neg]);
                rails.push((i, voltage));
                if inst
                    .parent
                    .is_some_and(|p| model.instance(p).kind == InstKind::Board)
                {
                    supplies.insert(i);
                }
            }
            if inst.kind == InstKind::Interface
                && model
                    .owner_of(i)
                    .is_some_and(|o| model.instance(o).kind == InstKind::Board)
            {
                board_ports.push(i);
            }
        }
        for list in &mut by_net {
            list.sort_unstable();
            list.dedup();
        }
        Self {
            joined,
            net_of,
            terminals,
            by_net,
            regulators,
            sources,
            supplies: supplies.into_iter().collect(),
            board_ports,
            rails,
        }
    }

    /// The rails under the root, with their `.voltage`, in the order of their ids.
    pub(crate) fn rails(&self) -> &[(InstId, FieldId)] {
        &self.rails
    }

    /// Whether a pin is a contact that a mate joins to the other board: a wire, which draws
    /// nothing from its node (issue #1427).
    fn mated_contact(&self, pin: InstId) -> bool {
        self.joined
            .as_ref()
            .is_some_and(|j| j.contacts.contains(&pin))
    }

    /// Whether a node is nets of more than one board that mates join: what is outside each
    /// board on it is the other boards, which the analysis models (issue #1427).
    fn mated_node(&self, net: usize) -> bool {
        self.joined
            .as_ref()
            .is_some_and(|j| j.groups.contains(&net))
    }
}

/// What a scoped extraction looks at: the nets whose every element it makes, and the parts
/// whose islands it returns.
struct Scope<'a> {
    nets: &'a BTreeSet<usize>,
    parts: &'a [InstId],
}

/// The islands of a model, in the order of their lowest net. A rail in `cuts` is held at the
/// range its voltage has, as a source is: the network is cut there, and what is on its two
/// sides is solved on its own (the pick-time analysis of ADR 0076, amendment 10, cuts at the
/// rails that an earlier pass worked out).
///
/// With `into_open` (the pass after the picks) a resistor from a free net into a net that
/// nothing here models is a load of the current it carries, the range `into_open` gives it or
/// else the one its `.current` has (see `loads_into_open`).
pub(crate) fn extract(
    model: &Model,
    enclosed: &HashMap<InstId, Range>,
    hulled: &HashSet<InstId>,
    cuts: &HashSet<InstId>,
    into_open: Option<&HashMap<InstId, Range>>,
) -> Extracted {
    extract_in(
        model,
        &Index::new(model),
        enclosed,
        hulled,
        cuts,
        None,
        into_open,
    )
    .0
}

/// The islands of `extract(model, {}, {}, cuts)` that have one of `parts`, the same and in the
/// same order, made from the nets around the parts only (issue #568: the picks asked for them
/// once per candidate, and the whole board's extraction grew with the board).
///
/// Every element of a net is made from what is on that net, except a MOSFET, which is modelled
/// as a switch by what is on its gate's net. So when the scope holds every free net of the
/// islands of `parts` and the gate of every switch it made (a held gate is never open, and
/// sets the gate, unless a regulator's output holds it), the elements on those nets are the
/// whole extraction's, and so are the islands. The scope starts empty and grows to that.
pub(crate) fn extract_around(
    model: &Model,
    index: &Index,
    cuts: &HashSet<InstId>,
    parts: &[InstId],
) -> Vec<Planned> {
    let (enclosed, hulled) = (HashMap::new(), HashSet::new());
    let mut nets: BTreeSet<usize> = BTreeSet::new();
    loop {
        let scope = Scope { nets: &nets, parts };
        let (extracted, needs) =
            extract_in(model, index, &enclosed, &hulled, cuts, Some(&scope), None);
        if needs.is_subset(&nets) {
            return extracted.islands;
        }
        nets.extend(needs);
    }
}

/// `extract`, or with a scope, the islands of the scope's parts and the nets the scope needs
/// for them to be the whole extraction's (see `extract_around`).
fn extract_in(
    model: &Model,
    ix: &Index,
    enclosed: &HashMap<InstId, Range>,
    hulled: &HashSet<InstId>,
    cuts: &HashSet<InstId>,
    scope: Option<&Scope<'_>>,
    into_open: Option<&HashMap<InstId, Range>>,
) -> (Extracted, BTreeSet<usize>) {
    let nets = crate::mated::wired_nets(model, ix.joined.as_ref());
    let net_of = &ix.net_of;
    // With a scope: the instances that make an element on its nets, and its parts, in the
    // order of their ids (the order the whole model's are looked at in).
    let pool: Option<Vec<InstId>> = scope.map(|s| {
        let mut pool: Vec<InstId> = s
            .nets
            .iter()
            .flat_map(|&n| ix.by_net[n].iter().copied())
            .chain(s.parts.iter().copied())
            .collect();
        pool.sort_unstable();
        pool.dedup();
        pool
    });
    let dc_elements = || -> Box<dyn Iterator<Item = (InstId, &netsmith_check::DcElement)> + '_> {
        match &pool {
            Some(pool) => Box::new(
                pool.iter()
                    .flat_map(|&i| model.instance(i).dc.iter().map(move |d| (i, d))),
            ),
            None => Box::new(model.dc_elements()),
        }
    };
    let instances = || -> Box<dyn Iterator<Item = (InstId, &netsmith_check::Instance)> + '_> {
        match &pool {
            Some(pool) => Box::new(
                pool.iter()
                    .copied()
                    .filter(|&i| model.is_inside(i, model.root))
                    .map(|i| (i, model.instance(i))),
            ),
            None => Box::new(model.instances()),
        }
    };
    // The nets whose pins are looked at one by one: the scope's, or all.
    let scoped_nets = || -> Box<dyn Iterator<Item = (usize, &netsmith_check::Net)> + '_> {
        match scope {
            Some(s) => Box::new(s.nets.iter().map(|&n| (n, &nets[n]))),
            None => Box::new(nets.iter().enumerate()),
        }
    };
    let mut needs: BTreeSet<usize> = BTreeSet::new();

    // The regulators: what each holds on its output net, and what its input is.
    let mut regs: Vec<Reg> = Vec::new();
    // For each regulator: its part, the nets and fields of its input, and its pins.
    struct RegInput {
        net_pos: usize,
        net_neg: usize,
        current: Option<FieldId>,
        voltage: FieldId,
    }
    let mut reg_inputs: Vec<RegInput> = Vec::new();
    let mut reg_rails: HashSet<InstId> = HashSet::new();
    let mut reg_pins: Vec<[InstId; 4]> = Vec::new();
    let mut out_nets: Vec<(usize, usize)> = Vec::new();
    let mut reg_own_rails: Vec<[InstId; 2]> = Vec::new();
    for &(part, k) in &ix.regulators {
        let Some(dc) = model.instance(part).dc.get(k) else {
            continue;
        };
        let switching = match dc.kind {
            DcKind::LinearRegulator => false,
            DcKind::SwitchingRegulator => true,
            _ => continue,
        };
        if model.instance(part).kind != InstKind::Part {
            continue;
        }
        let (Some((v_in, in_pos, in_neg)), Some((v_out, out_pos, out_neg))) =
            (model.rail_of(dc.pins[0]), model.rail_of(dc.pins[1]))
        else {
            continue;
        };
        let nets_of = [in_pos, in_neg, out_pos, out_neg].map(|p| net_of.get(&p).copied());
        let [Some(ip), Some(ineg), Some(op), Some(oneg)] = nets_of else {
            continue;
        };
        // One ground for the input and the output, and an output net of its own.
        if ineg != oneg || ip == op || ip == ineg || op == oneg {
            continue;
        }
        let range = |f: FieldId, dim: Dimension| match &model.field(f).domain {
            Domain::Quantity(q) if q.dim() == dim && q.lo().is_finite() && q.hi().is_finite() => {
                Some(Range::new(q.lo(), q.hi()))
            }
            _ => None,
        };
        let Some(vout) = range(v_out, Dimension::VOLTAGE).filter(|r| r.lo > 0.0) else {
            continue;
        };
        let eff = if switching {
            match range(dc.values[0], Dimension::NONE).filter(|r| r.lo > 0.0 && r.hi <= 1.0) {
                Some(e) => Some(e),
                None => continue,
            }
        } else {
            None
        };
        // A regulator's quiescent current, when the statement names it (the first value of a
        // linear regulator's, the one after the efficiency for a switching one): a range of
        // currents that are not negative. One the part leaves open, or one below zero, is not
        // a number to model with: the regulator is not modelled (nothing is guessed).
        let quiescent = match dc.values.get(usize::from(switching)) {
            Some(&f) => match range(f, Dimension::CURRENT).filter(|r| r.lo >= 0.0) {
                Some(q) => Some(q),
                None => continue,
            },
            None => None,
        };
        // The input's `voltage` and `current`: the fields the pass writes.
        if model.field(v_in).kind != netsmith_check::FieldKind::Quantity(Dimension::VOLTAGE) {
            continue;
        }
        let current = model.draw_of(dc.pins[0]).map(|(f, _)| f);
        let out_current = model.draw_of(dc.pins[1]).map(|(f, _)| f);
        regs.push(Reg {
            part,
            name: model.path_of(dc.pins[1]),
            out_net: op,
            vout,
            eff,
            quiescent,
            out_current,
            out_complete: false,
        });
        reg_inputs.push(RegInput {
            net_pos: ip,
            net_neg: ineg,
            current,
            voltage: v_in,
        });
        reg_own_rails.push([dc.pins[0], dc.pins[1]]);
        reg_pins.push([in_pos, in_neg, out_pos, out_neg]);
        out_nets.push((op, oneg));
    }
    // Two regulators on one output net share a load that no sum can tell apart: neither is
    // modelled.
    let claimed: Vec<usize> = regs.iter().map(|r| r.out_net).collect();
    let keep: Vec<bool> = claimed
        .iter()
        .map(|n| claimed.iter().filter(|m| *m == n).count() == 1)
        .collect();
    let mut k = 0;
    regs.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    let mut k = 0;
    reg_inputs.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    let mut k = 0;
    reg_pins.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    let mut k = 0;
    out_nets.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    // The rails of the regulators that are modelled (a part's other regulator may not be).
    for (rails, keep) in reg_own_rails.iter().zip(&keep) {
        if *keep {
            reg_rails.extend(rails);
        }
    }
    let reg_out_nets: BTreeSet<usize> = regs.iter().map(|r| r.out_net).collect();

    // The sources and the nets they hold: the supply rails a board declares, and the rails a part
    // says it gives from outside (`dc source`: a connector's supply).
    let mut held: BTreeMap<usize, Held_> = BTreeMap::new();
    let mut left: Vec<Left> = Vec::new();
    let mut source_pins: HashSet<InstId> = HashSet::new();
    let mut budgeted: BTreeMap<usize, Vec<(InstId, FieldId)>> = BTreeMap::new();
    let mut unbudgeted: BTreeMap<usize, String> = BTreeMap::new();
    let supply_rails: HashSet<InstId> = ix
        .sources
        .iter()
        .flat_map(|&part| model.instance(part).dc.iter().map(move |dc| (part, dc)))
        .filter(|(part, dc)| {
            dc.kind == DcKind::Source && model.instance(*part).kind == InstKind::Part
        })
        .map(|(_, dc)| dc.pins[0])
        .collect();
    // The rails that can hold a net: a board's, a part's supply, and the cuts.
    let mut can_hold: Vec<InstId> = ix.supplies.iter().chain(cuts).copied().collect();
    can_hold.sort_unstable();
    can_hold.dedup();
    for iface in can_hold {
        if !model.is_inside(iface, model.root) {
            continue;
        }
        let inst = model.instance(iface);
        if inst.kind != InstKind::Interface {
            continue;
        }
        let Some((voltage, pos, neg)) = model.rail_of(iface) else {
            continue;
        };
        let Some(parent) = inst.parent else { continue };
        let cut = cuts.contains(&iface);
        if model.instance(parent).kind != InstKind::Board && !supply_rails.contains(&iface) && !cut
        {
            continue;
        }
        let field = model.field(voltage);
        let Domain::Quantity(q) = &field.domain else {
            continue;
        };
        // A voltage the design states: not one the solver worked out from a relation, which
        // can be a node that a circuit sets (unless the network is cut at it).
        if (field.narrowed_at.is_empty() && !cut) || !q.lo().is_finite() || !q.hi().is_finite() {
            continue;
        }
        let (Some(&p), Some(&n)) = (net_of.get(&pos), net_of.get(&neg)) else {
            continue;
        };
        // A rail on a net that a regulator holds is what the regulator supplies, whatever
        // voltage the design asks of it: a load, not a second source.
        if reg_out_nets.contains(&p) {
            continue;
        }
        source_pins.insert(pos);
        source_pins.insert(neg);
        // A source that states its own `.current` has a budget (amendment 13); a rail the
        // network is cut at is a worked-out voltage, not a supply.
        if !cut
            && p != n
            && let Some(Member::Field(current)) = model.member(iface, "current")
            && !model.field(current).narrowed_at.is_empty()
        {
            budgeted.entry(p).or_default().push((iface, current));
        }
        let name = model.path_of(iface);
        let range = Range::new(q.lo(), q.hi());
        if !cut
            && model.instance(parent).kind == InstKind::Board
            && stated_draw(model, iface).is_none()
        {
            unbudgeted.entry(p).or_insert_with(|| name.clone());
        }
        hold_net(&mut held, n, Hold::Ground, Range::point(0.0), &name);
        if p == n {
            hold_net(&mut held, p, Hold::Conflict, range, &name);
        } else {
            hold_net(&mut held, p, Hold::Pos(n), range, &name);
        }
    }

    let mut items: Vec<Item> = Vec::new();
    // The pins the elements and sources account for.
    let mut accounted: HashSet<InstId> = HashSet::new();

    // The regulators: the output holds its net, the input is an element.
    for (idx, reg) in regs.iter().enumerate() {
        let (_, neg) = out_nets[idx];
        hold_net(&mut held, neg, Hold::Ground, Range::point(0.0), &reg.name);
        hold_net(&mut held, reg.out_net, Hold::Pos(neg), reg.vout, &reg.name);
        accounted.extend(reg_pins[idx]);
        // The other pins of the regulator on the nets of its input are its input too (an IC
        // with two input pins, an enable tied to the input): what they draw is the input's.
        let input = &reg_inputs[idx];
        for net in [input.net_pos, input.net_neg] {
            accounted.extend(
                nets[net]
                    .terminals
                    .iter()
                    .copied()
                    .filter(|&t| model.owner_of(t) == Some(reg.part)),
            );
        }
        items.push(Item {
            kind: Kind::Regulator {
                from: 0,
                to: 0,
                draw: match reg.eff {
                    Some(eff) => Draw::Switching {
                        p: Range::EMPTY,
                        eff,
                        iq: reg.quiescent.unwrap_or(Range::point(0.0)),
                    },
                    None => Draw::Linear { i: Range::EMPTY },
                },
            },
            name: model.path_of(reg.part),
            part: Some(reg.part),
            flipped: false,
            current: input.current,
            drop: Some(input.voltage),
            nets: vec![input.net_pos, input.net_neg],
            reg: Some(idx),
            reads: Vec::new(),
        });
    }

    // Resistors and diodes.
    let mut modelled_parts: HashSet<InstId> = HashSet::new();
    // The loads that stand for parts still to be picked: their name, the nets of their two
    // terminals and the range of their current. Each goes into the island that has the nets.
    let mut enclosed_loads: Vec<(String, usize, usize, Range)> = Vec::new();
    // The MOSFETs are decided after everything else is known (below).
    let mut switches: Vec<(InstId, &netsmith_check::DcElement)> = Vec::new();
    // The rails of the load switches that are modelled: the element stands for what they draw
    // and give, so they are no loads of their own.
    let mut switch_rails: HashSet<InstId> = HashSet::new();
    for (part, dc) in dc_elements() {
        if model.instance(part).kind != InstKind::Part {
            continue;
        }
        let value = |f: FieldId, dim: Dimension| match &model.field(f).domain {
            Domain::Quantity(q) if q.dim() == dim && q.lo().is_finite() && q.hi().is_finite() => {
                Some(Range::new(q.lo(), q.hi()))
            }
            _ => None,
        };
        let net = |pin: InstId| net_of.get(&pin).copied();
        let (kind, nets, own) = match dc.kind {
            DcKind::Resistor => {
                // A part still to be picked whose current the design limits is a load of at
                // most that: a current source between its terminals (ADR 0076, amendment 7).
                // Either way round, since which terminal is the higher is the circuit's.
                if let Some(&i) = enclosed.get(&part) {
                    let (Some(a), Some(b)) = (net(dc.pins[0]), net(dc.pins[1])) else {
                        continue;
                    };
                    accounted.extend([dc.pins[0], dc.pins[1]]);
                    modelled_parts.insert(part);
                    enclosed_loads.push((model.path_of(part), a, b, i));
                    continue;
                }
                let Some(r) = value(dc.values[0], Dimension::RESISTANCE) else {
                    continue;
                };
                // A resistance that cannot be above zero is no resistor. One that reaches zero
                // (a bead's `0 ohm..70 mohm`) is solved down to a short (amendment 16).
                if r.hi <= 0.0 {
                    continue;
                }
                let r = Range::new(r.lo.max(0.0), r.hi);
                let (Some(a), Some(b)) = (net(dc.pins[0]), net(dc.pins[1])) else {
                    continue;
                };
                (
                    Kind::Resistor { a: 0, b: 0, r },
                    vec![a, b],
                    [dc.pins[0], dc.pins[1]],
                )
            }
            DcKind::Diode => {
                let Some(vf) = value(dc.values[0], Dimension::VOLTAGE) else {
                    continue;
                };
                let (Some(a), Some(k)) = (net(dc.pins[0]), net(dc.pins[1])) else {
                    continue;
                };
                (
                    Kind::Diode {
                        anode: 0,
                        cathode: 0,
                        vf,
                    },
                    vec![a, k],
                    [dc.pins[0], dc.pins[1]],
                )
            }
            // A load switch (issue 1269): its on resistance between the positive nets of its
            // two rails when its enable can turn it on, open when it cannot, and the quiescent
            // current its statement names drawn from the input either way.
            DcKind::LoadSwitch => {
                let rails = (model.rail_of(dc.pins[0]), model.rail_of(dc.pins[1]));
                let (Some((_, in_pos, in_neg)), Some((_, out_pos, out_neg))) = rails else {
                    continue;
                };
                let (Some(ip), Some(ineg), Some(op), Some(oneg)) =
                    (net(in_pos), net(in_neg), net(out_pos), net(out_neg))
                else {
                    continue;
                };
                if ineg != oneg || ip == ineg || op == oneg {
                    continue;
                }
                let off = match model.load_switch_enable(part) {
                    Some((enable, Some(why))) => Some((enable, why)),
                    _ => None,
                };
                let on = off.is_none();
                let ron = value(dc.values[0], Dimension::RESISTANCE).filter(|r| r.hi > 0.0);
                let quiescent = match dc.values.get(1) {
                    Some(&f) => match value(f, Dimension::CURRENT).filter(|r| r.lo >= 0.0) {
                        Some(q) => Some((f, q)),
                        // A quiescent current the part leaves open is not guessed.
                        None => continue,
                    },
                    None => None,
                };
                // An on resistance the part leaves open is not guessed either: the switch stays
                // unmodelled, and so do the nets it is on.
                let element = match (on, ron) {
                    (true, Some(r)) if ip != op => Some(Range::new(
                        r.lo.max(MIN_RESISTANCE),
                        r.hi.max(MIN_RESISTANCE),
                    )),
                    (true, Some(_)) | (false, _) => None,
                    (true, None) => continue,
                };
                // A switch that is never on supplies nothing, and its part's relations (the
                // output is the input less the drop) are a switch that is on: the output's net
                // is left open, so nothing behind it is worked out against them, and a note says
                // why.
                if let Some((enable, why)) = off {
                    accounted.extend([in_pos, in_neg, out_neg, dc.pins[2]]);
                    left.push(Left {
                        at: part,
                        involves: vec![part],
                        cause: netsmith_core::Cause::Unjudged,
                        message: format!(
                            "the DC analysis does not work out what is behind the load switch `{}`: its enable `{}` {}, so the switch is never on and its output has no source; join the enable to what turns the switch on (a host's pin, a pull-up, or the input for a switch that is always on)",
                            model.path_of(part),
                            model.path_of(enable),
                            why.text()
                        ),
                    });
                } else {
                    accounted.extend([in_pos, in_neg, out_pos, out_neg, dc.pins[2]]);
                }
                modelled_parts.insert(part);
                switch_rails.extend([dc.pins[0], dc.pins[1]]);
                if let Some(r) = element {
                    items.push(Item {
                        kind: Kind::Resistor { a: 0, b: 0, r },
                        name: model.path_of(part),
                        part: Some(part),
                        flipped: false,
                        current: None,
                        drop: None,
                        nets: vec![ip, op],
                        reg: None,
                        reads: vec![dc.values[0]],
                    });
                }
                if let Some((field, i)) = quiescent {
                    items.push(Item {
                        kind: Kind::Current { from: 0, to: 0, i },
                        name: model.path_of(dc.pins[0]),
                        part: None,
                        flipped: false,
                        current: None,
                        drop: None,
                        nets: vec![ip, ineg],
                        reg: None,
                        reads: vec![field],
                    });
                }
                continue;
            }
            // A MOSFET as a switch is decided below, when the nets its gate can be on are known.
            DcKind::Nmos | DcKind::Pmos => {
                switches.push((part, dc));
                continue;
            }
            // Regulators are taken above, and a source is a rail that holds its nets.
            DcKind::LinearRegulator | DcKind::SwitchingRegulator | DcKind::Source => continue,
        };
        // A diode between two held nets has no current the network can say (two ideal
        // sources and an ideal diode): it is left out, and so is nothing it touches that is
        // free. Only a resistor's or a switch's current between two such nets is Ohm's law;
        // a diode's alone is not a number.
        if matches!(kind, Kind::Diode { .. }) && nets.iter().all(|n| held.contains_key(n)) {
            // The current it moves is in no island, so a regulator's output that it touches is
            // not a net whose loads are all summed: its pins stay open there, and the
            // regulator's load is what its own `.current` states (issue #289, item 4).
            let on_output = nets.iter().any(|n| reg_out_nets.contains(n));
            // A diode whose `.current` has a range is judged with it (issue #710): off a
            // regulator's output it is a boundary, a current source over that range (below),
            // as the note asks; on one, the regulator's load stays what it states, since the
            // current a buck's catch diode moves into its switch node is the load's and not
            // a load of its own. Either way there is nothing left to note.
            if stated_current(model, part).is_some() {
                if on_output {
                    modelled_parts.insert(part);
                }
                continue;
            }
            if !on_output {
                accounted.extend(own);
            }
            modelled_parts.insert(part);
            let (a, k) = (
                &model.wired_nets()[nets[0]].name,
                &model.wired_nets()[nets[1]].name,
            );
            left.push(Left {
                at: part,
                involves: vec![part],
                cause: netsmith_core::Cause::Unjudged,
                message: format!(
                    "the DC analysis does not model the current of `{}`: it joins `{a}` and `{k}`, which sources hold, and the current an ideal diode moves between two ideal sources is not a number; {}state the current it carries (`{}.current &= 0A..100mA`) or put a resistance in series with it",
                    model.path_of(part),
                    if on_output {
                        "the load of the regulator on that net is what its own `.current` states, not a sum; "
                    } else {
                        ""
                    },
                    model.path_of(part),
                ),
            });
            continue;
        }
        let bridge = model.instance(part).bridge;
        let flipped = bridge.is_some_and(|(first, _)| first == own[1] && first != own[0]);
        accounted.extend(own);
        modelled_parts.insert(part);
        items.push(Item {
            kind,
            name: model.path_of(part),
            part: Some(part),
            flipped,
            current: model.through_of(part),
            drop: match model.member(part, "drop") {
                Some(Member::Field(f))
                    if model.field(f).kind
                        == netsmith_check::FieldKind::Quantity(Dimension::VOLTAGE) =>
                {
                    Some(f)
                }
                _ => None,
            },
            nets,
            reg: None,
            reads: vec![dc.values[0]],
        });
    }

    // The logic pins that drive: each is one of its states (high, low, high impedance) through
    // its output resistance, which the level and the current it is measured at give (ADR 0076,
    // amendment 4).
    let reader = crate::levels::joined_reader(model, ix.joined.as_ref());
    let mut drivers: Vec<Driver> = Vec::new();
    let mut leaky_open: BTreeSet<usize> = BTreeSet::new();
    for (index, net) in scoped_nets() {
        if held.contains_key(&index) {
            continue;
        }
        for &t in &net.terminals {
            if accounted.contains(&t) || source_pins.contains(&t) {
                continue;
            }
            if let Some(d) = driver_of(model, &reader, t, index, net_of, &held) {
                drivers.push(d);
            } else {
                // An input that states its leakage draws it, and a net with such a pin that
                // cannot be modelled is not one that nothing is drawn from.
                match receiver_of(model, &reader, t, index, net_of, &held) {
                    Some(Some(d)) => drivers.push(d),
                    Some(None) => {
                        leaky_open.insert(index);
                    }
                    None => {}
                }
            }
        }
    }
    // Two pins that can drive one net may drive it apart: the states that fight are no circuit
    // anyone designs, and which pairs are never driven together is not stated, so none of them
    // is modelled and the net stays open.
    // Pins that are open drain never drive high, so any number of them on a net is a wired AND
    // and no fight: they are modelled together when no pin that can drive high is on the net.
    // A receiver that states its leakage (no high, no low) drives nothing, so it fights with
    // no one: it is modelled with the drivers of its net, and not at all where they are not.
    let mut per_net: HashMap<usize, usize> = HashMap::new();
    let mut pushing: HashMap<usize, usize> = HashMap::new();
    for d in &drivers {
        if d.high.is_some() || d.low.is_some() {
            *per_net.entry(d.net).or_default() += 1;
        }
        if d.high.is_some() {
            *pushing.entry(d.net).or_default() += 1;
        }
    }
    let mut open_drain_names: HashSet<String> = HashSet::new();
    let mut driver_names: HashMap<String, InstId> = HashMap::new();
    for d in drivers
        .into_iter()
        .filter(|d| pushing.get(&d.net).is_none_or(|&p| p == 0) || per_net[&d.net] == 1)
    {
        if d.open_drain {
            open_drain_names.insert(model.path_of(d.terminal));
        }
        driver_names.insert(model.path_of(d.terminal), d.terminal);
        accounted.insert(d.terminal);
        items.push(Item {
            kind: Kind::Pin {
                node: 0,
                high: d.high.map(|r| (0, r)),
                low: d.low.map(|r| (0, r)),
                z: d.z,
                leak: d.leak.map(|r| (0, 0, r)),
            },
            name: model.path_of(d.terminal),
            part: None,
            flipped: false,
            current: None,
            drop: None,
            nets: vec![d.net, d.pos, d.neg],
            reg: None,
            reads: Vec::new(),
        });
    }

    // A part with a `bridge` and no element: a current source over its `.current`.
    let switch_parts: HashSet<InstId> = switches.iter().map(|(p, _)| *p).collect();
    let boundary = |part: InstId| -> Option<(Item, InstId, InstId)> {
        let (a, b) = model.instance(part).bridge?;
        let (current, i) = stated_current(model, part)?;
        let (Some(&na), Some(&nb)) = (net_of.get(&a), net_of.get(&b)) else {
            return None;
        };
        Some((
            Item {
                kind: Kind::Current { from: 0, to: 0, i },
                name: model.path_of(part),
                part: None,
                flipped: false,
                current: None,
                drop: None,
                nets: vec![na, nb],
                reg: None,
                reads: vec![current],
            },
            a,
            b,
        ))
    };
    for (part, inst) in instances() {
        if inst.kind != InstKind::Part
            || modelled_parts.contains(&part)
            || switch_parts.contains(&part)
        {
            continue;
        }
        if let Some((item, a, b)) = boundary(part) {
            accounted.insert(a);
            accounted.insert(b);
            items.push(item);
        }
    }

    // The pins of nets that a board's ports put on them and no source holds: what the outside
    // draws from a rail of the board (a load when it never gives current), and any other port,
    // which something outside may drive. A module's port adds nothing: what is inside it is
    // part pins, which are looked at themselves.
    let mut outside_open: BTreeSet<usize> = BTreeSet::new();
    // The nets on which a rail of the board states what the outside draws.
    let mut outside_load: BTreeSet<usize> = BTreeSet::new();
    outside_open.extend(leaky_open.iter().copied());
    for &iface in &ix.board_ports {
        if !model.is_inside(iface, model.root) {
            continue;
        }
        let inst = model.instance(iface);
        if inst.kind != InstKind::Interface {
            continue;
        }
        let Some(owner) = model.owner_of(iface) else {
            continue;
        };
        if model.instance(owner).kind != InstKind::Board {
            continue;
        }
        let is_rail = model.rail_of(iface);
        let current = model
            .draw_of(iface)
            .and_then(|(f, _)| match &model.field(f).domain {
                Domain::Quantity(q)
                    if q.dim() == Dimension::CURRENT
                        && q.lo().is_finite()
                        && q.hi().is_finite()
                        && q.lo() >= 0.0 =>
                {
                    Some(Range::new(q.lo(), q.hi()))
                }
                _ => None,
            });
        // A rail of a board whose nets mates join to other boards: what is outside the board
        // on them is those boards, which the analysis models (issue #1427).
        let mated = |pin: InstId| net_of.get(&pin).is_some_and(|&n| ix.mated_node(n));
        match (is_rail, current) {
            (Some((_, pos, neg)), _)
                if source_pins.contains(&pos) && source_pins.contains(&neg) => {}
            (Some((_, pos, neg)), _) if mated(pos) && mated(neg) => {}
            (Some((_, pos, neg)), Some(i)) => {
                if let (Some(&np), Some(&nn)) = (net_of.get(&pos), net_of.get(&neg)) {
                    items.push(Item {
                        kind: Kind::Current { from: 0, to: 0, i },
                        name: model.path_of(iface),
                        part: None,
                        flipped: false,
                        current: None,
                        drop: None,
                        nets: vec![np, nn],
                        reg: None,
                        reads: model.draw_of(iface).map(|(f, _)| f).into_iter().collect(),
                    });
                    accounted.insert(pos);
                    accounted.insert(neg);
                    // Stated, not only worked out from a balance that took the pins to
                    // draw nothing.
                    if model
                        .draw_of(iface)
                        .is_some_and(|(f, _)| !model.field(f).narrowed_at.is_empty())
                    {
                        outside_load.insert(np);
                    }
                } else {
                    outside_open.extend(net_of.get(&pos).copied());
                }
            }
            _ => {}
        }
    }
    // What goes into a module's port that only connector pins are behind: it leaves the board.
    let rails: Vec<InstId> = ix.rails.iter().map(|&(rail, _)| rail).collect();
    for out in module_outflows(model, nets, net_of, &rails) {
        if source_pins.contains(&out.pos)
            || out.pins.iter().any(|&p| ix.mated_contact(p))
            || ix.mated_node(out.np)
        {
            continue;
        }
        items.push(Item {
            kind: Kind::Current {
                from: 0,
                to: 0,
                i: out.i,
            },
            name: model.path_of(out.rail),
            part: None,
            flipped: false,
            current: None,
            drop: None,
            nets: vec![out.np, out.nn],
            reg: None,
            reads: vec![out.current],
        });
        accounted.extend([out.pos, out.neg]);
        outside_load.insert(out.np);
    }
    // Every pin of a board's own ports that is not one of those above, on a node that no mate
    // joins to another board (on one that a mate does, the outside is the other board).
    for (index, net) in scoped_nets() {
        if ix.mated_node(index) {
            continue;
        }
        for &p in &net.pins {
            if ix.terminals[index].contains(&p)
                || accounted.contains(&p)
                || source_pins.contains(&p)
            {
                continue;
            }
            let Some(owner) = model.owner_of(p) else {
                continue;
            };
            if model.instance(owner).kind == InstKind::Board {
                outside_open.insert(index);
            }
        }
    }

    // The rails of the parts: what the part draws from `pos`, which comes back at `neg`.
    for (iface, inst) in instances() {
        if inst.kind != InstKind::Interface {
            continue;
        }
        let Some((_, pos, neg)) = model.rail_of(iface) else {
            continue;
        };
        if reg_rails.contains(&iface)
            || supply_rails.contains(&iface)
            || switch_rails.contains(&iface)
        {
            continue;
        }
        let Some(owner) = model.owner_of(iface) else {
            continue;
        };
        if model.instance(owner).kind != InstKind::Part {
            continue;
        }
        let Some((current, _)) = model.draw_of(iface) else {
            continue;
        };
        let Domain::Quantity(q) = &model.field(current).domain else {
            continue;
        };
        // A part's rail is a load only when it draws: a range that has the part giving current
        // is an output (a regulator's), which holds its net's voltage and is no current
        // source, so the net stays open.
        if q.dim() != Dimension::CURRENT
            || !q.lo().is_finite()
            || !q.hi().is_finite()
            || q.lo() < 0.0
        {
            continue;
        }
        let (Some(&np), Some(&nn)) = (net_of.get(&pos), net_of.get(&neg)) else {
            continue;
        };
        accounted.insert(pos);
        accounted.insert(neg);
        items.push(Item {
            kind: Kind::Current {
                from: 0,
                to: 0,
                i: Range::new(q.lo(), q.hi()),
            },
            name: model.path_of(iface),
            part: None,
            flipped: false,
            current: None,
            drop: None,
            nets: vec![np, nn],
            reg: None,
            reads: vec![current],
        });
    }

    // The nets some pin on them may set or draw from, that nothing here models.
    let open_nets = |accounted: &HashSet<InstId>| -> BTreeSet<usize> {
        let mut open: BTreeSet<usize> = outside_open.clone();
        for (index, net) in scoped_nets() {
            if held.contains_key(&index) && !reg_out_nets.contains(&index) {
                continue;
            }
            for &t in &net.terminals {
                if accounted.contains(&t) || source_pins.contains(&t) {
                    continue;
                }
                let Some(part) = model.owner_of(t) else {
                    open.insert(index);
                    break;
                };
                // A connector is where the outside joins the board, so its pin may draw or
                // drive whatever it is. Where a rail of the board states the load on the net,
                // that is the outside's draw, and a pin that draws nothing of its own is only
                // where it joins (a header to probe a supply rail).
                let connector = model.member(part, "mating").is_some();
                let draws_nothing = ix.mated_contact(t)
                    || ((!connector || outside_load.contains(&index))
                        && model.pin_draws_nothing(t));
                let unused = model.pin_kind(t) == Some(PinKind::NoConnect);
                if !(draws_nothing || unused) {
                    open.insert(index);
                    break;
                }
            }
        }
        open
    };

    // The MOSFETs as switches. One is modelled when what sets its gate is known: the gate's net
    // is held, or a resistor, a diode or a pin that drives is on it, and nothing else on that
    // net may set it. A switch whose gate is left to something unmodelled stays a boundary (a
    // current source over its `.current` when that has a value), so that the island of its drain
    // and source is solved as it was.
    // A switch is decided by what is on its gate's net, which a scope has to hold, unless the
    // net is held and no regulator's output: such a gate is set, and never open.
    if scope.is_some() {
        for (_, dc) in &switches {
            if let Some(&g) = net_of.get(&dc.pins[0])
                && !(held.contains_key(&g) && !reg_out_nets.contains(&g))
            {
                needs.insert(g);
            }
        }
    }
    let open: BTreeSet<usize> = {
        let mut tentative = accounted.clone();
        for (_, dc) in &switches {
            tentative.extend(dc.pins.iter().copied());
        }
        let open_if_all = open_nets(&tentative);
        let sets_gate = |net: usize, items: &[Item]| {
            held.contains_key(&net)
                || items.iter().any(|i| {
                    matches!(
                        i.kind,
                        Kind::Resistor { .. } | Kind::Diode { .. } | Kind::Pin { .. }
                    ) && i.nets.contains(&net)
                })
        };
        let mut chosen: Vec<Item> = Vec::new();
        let mut taken: Vec<[InstId; 3]> = Vec::new();
        let mut fallback: Vec<InstId> = Vec::new();
        for &(part, dc) in &switches {
            let value = |f: FieldId, dim: Dimension| match &model.field(f).domain {
                Domain::Quantity(q)
                    if q.dim() == dim && q.lo().is_finite() && q.hi().is_finite() =>
                {
                    Some(Range::new(q.lo(), q.hi()))
                }
                _ => None,
            };
            let net = |pin: InstId| net_of.get(&pin).copied();
            let modelled = (|| {
                let vth = value(dc.values[0], Dimension::VOLTAGE)?;
                let ron = value(dc.values[1], Dimension::RESISTANCE).filter(|r| r.hi > 0.0)?;
                let ron = Range::new(ron.lo.max(MIN_RESISTANCE), ron.hi.max(MIN_RESISTANCE));
                let (g, d, s) = (net(dc.pins[0])?, net(dc.pins[1])?, net(dc.pins[2])?);
                if d == s || open_if_all.contains(&g) || !sets_gate(g, &items) {
                    return None;
                }
                let bridge = model.instance(part).bridge;
                let flipped =
                    bridge.is_some_and(|(first, _)| first == dc.pins[2] && first != dc.pins[1]);
                Some(Item {
                    kind: Kind::Mosfet {
                        gate: 0,
                        drain: 0,
                        source: 0,
                        p_channel: dc.kind == DcKind::Pmos,
                        vth,
                        ron,
                    },
                    name: model.path_of(part),
                    part: Some(part),
                    flipped,
                    current: model.through_of(part),
                    drop: match model.member(part, "drop") {
                        Some(Member::Field(f))
                            if model.field(f).kind
                                == netsmith_check::FieldKind::Quantity(Dimension::VOLTAGE) =>
                        {
                            Some(f)
                        }
                        _ => None,
                    },
                    nets: vec![g, d, s],
                    reg: None,
                    reads: Vec::new(),
                })
            })();
            match modelled {
                Some(item) => {
                    chosen.push(item);
                    taken.push([dc.pins[0], dc.pins[1], dc.pins[2]]);
                }
                None => fallback.push(part),
            }
        }
        for (item, pins) in chosen.into_iter().zip(taken) {
            accounted.extend(pins);
            if let Some(part) = item.part {
                modelled_parts.insert(part);
            }
            items.push(item);
        }
        for part in fallback {
            if let Some((item, a, b)) = boundary(part) {
                accounted.insert(a);
                accounted.insert(b);
                items.push(item);
            }
        }
        open_nets(&accounted)
    };
    if let Some(given) = into_open {
        loads_into_open(model, given, &open, &held, &mut items, &mut enclosed_loads);
    }

    for reg in regs.iter_mut() {
        reg.out_complete = !open.contains(&reg.out_net);
    }

    // The rails whose voltage a node of the circuit gives: any rail but the two of a regulator,
    // whose input the pass writes as an element's drop and whose output is held.
    let mut rail_candidates: Vec<(FieldId, InstId, usize, usize)> = Vec::new();
    for (iface, inst) in instances() {
        if inst.kind != InstKind::Interface || reg_rails.contains(&iface) {
            continue;
        }
        let Some((voltage, pos, neg)) = model.rail_of(iface) else {
            continue;
        };
        if model.field(voltage).kind != netsmith_check::FieldKind::Quantity(Dimension::VOLTAGE) {
            continue;
        }
        let (Some(&np), Some(&nn)) = (net_of.get(&pos), net_of.get(&neg)) else {
            continue;
        };
        if np != nn {
            rail_candidates.push((voltage, iface, np, nn));
        }
    }

    // The islands: free nets that elements join. A held net is not merged into anything.
    let mut parent: Vec<usize> = (0..nets.len()).collect();
    fn find(parent: &mut [usize], x: usize) -> usize {
        if parent[x] != x {
            let root = find(parent, parent[x]);
            parent[x] = root;
        }
        parent[x]
    }
    for item in &items {
        let free: Vec<usize> = item
            .nets
            .iter()
            .copied()
            .filter(|n| !held.contains_key(n))
            .collect();
        for w in free.windows(2) {
            let (ra, rb) = (find(&mut parent, w[0]), find(&mut parent, w[1]));
            if ra != rb {
                parent[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    // Each item belongs to the island of its first free net, or stands alone when all its
    // nets are held.
    let mut groups: BTreeMap<(u8, usize), Vec<usize>> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        let key = match item.nets.iter().find(|n| !held.contains_key(n)) {
            Some(&n) => (0, find(&mut parent, n)),
            None => (1, i),
        };
        groups.entry(key).or_default().push(i);
    }

    // The islands to solve: each group, and after those with a net that nothing here models,
    // the parts of them that do not depend on it.
    let mut work: Vec<(Vec<usize>, Option<BTreeSet<usize>>)> =
        groups.into_values().map(|m| (m, None)).collect();
    let mut parts_of_open = Vec::new();
    for (members, _) in &work {
        parts_of_open.extend(
            parts_solved(members, &mut items, &open, &held)
                .into_iter()
                .map(|(m, own)| (m, Some(own))),
        );
    }
    work.extend(parts_of_open);
    let mut out = Vec::new();
    let mut unsolved_outputs: BTreeSet<usize> = BTreeSet::new();
    for (members, own) in &work {
        netsmith_core::job::checkpoint();
        // A scope returns the islands of its parts only, and needs their free nets.
        if let Some(s) = scope
            && !members
                .iter()
                .any(|&i| items[i].part.is_some_and(|p| s.parts.contains(&p)))
        {
            continue;
        }
        let mut touched: BTreeSet<usize> = members
            .iter()
            .flat_map(|&i| items[i].nets.iter().copied())
            .collect();
        if scope.is_some() {
            needs.extend(touched.iter().filter(|n| !held.contains_key(n)));
        }
        // The ground a load that waits on a pick returns to is a node of the island, though no
        // element of it is on that net: the load is drawn to it, not to some other held net
        // (issue #289, item 3).
        for (_, a, b, _) in &enclosed_loads {
            for (here, there) in [(a, b), (b, a)] {
                if touched.contains(here)
                    && !held.contains_key(here)
                    && held.get(there).is_some_and(|h| h.hold == Hold::Ground)
                {
                    touched.insert(*there);
                }
            }
        }
        let touches_output = touched.iter().any(|n| reg_out_nets.contains(n));
        // Only an island with something to write, or that a regulator's output draws from, is
        // worth a solve.
        let touches_supply = touched
            .iter()
            .any(|n| budgeted.get(n).is_some_and(|v| v.len() == 1));
        if members.iter().all(|&i| items[i].part.is_none()) && !touches_output && !touches_supply {
            continue;
        }
        // A part of an island measures what leaves it for a net outside it from its own
        // ground.
        let mine = |n: &usize| own.as_ref().is_none_or(|own| own.contains(n));
        if own.is_some() {
            let ground = touched.iter().find_map(|n| match held.get(n)?.hold {
                Hold::Ground => Some(*n),
                Hold::Pos(g) => Some(g),
                Hold::Conflict => None,
            });
            touched.extend(ground);
        }
        let free_nets: Vec<usize> = touched
            .iter()
            .copied()
            .filter(|n| !held.contains_key(n) && mine(n))
            .collect();
        let held_nets: Vec<usize> = touched
            .iter()
            .copied()
            .filter(|n| held.contains_key(n))
            .collect();
        // An island left out is a load on a regulator's output that no sum has.
        let mut left_out =
            || unsolved_outputs.extend(touched.iter().filter(|n| reg_out_nets.contains(n)));
        if held_nets.is_empty() || free_nets.iter().any(|n| open.contains(n)) {
            left_out();
            continue;
        }
        // One ground for everything the island is measured from.
        let mut ground: Option<usize> = None;
        let mut consistent = true;
        for n in &held_nets {
            let g = match held[n].hold {
                Hold::Ground => *n,
                Hold::Pos(g) => g,
                Hold::Conflict => {
                    consistent = false;
                    break;
                }
            };
            match ground {
                None => ground = Some(g),
                Some(prev) if prev != g => {
                    consistent = false;
                    break;
                }
                _ => {}
            }
        }
        if !consistent {
            left_out();
            continue;
        }
        let node_of = |net: usize| -> usize {
            match free_nets.iter().position(|&n| n == net) {
                Some(i) => i,
                None => {
                    // A net of the island that this part of it leaves out is its ground.
                    let at = held_nets
                        .iter()
                        .position(|&n| n == net)
                        .or_else(|| held_nets.iter().position(|&n| Some(n) == ground));
                    free_nets.len() + at.unwrap_or_default()
                }
            }
        };
        let mut island = Island {
            free: free_nets.len(),
            held: held_nets
                .iter()
                .map(|n| Held {
                    name: held[n].name.clone(),
                    v: held[n].range,
                })
                .collect(),
            elements: Vec::new(),
        };
        // The nets that only a part still to be picked, at the hull of its candidates, joins to
        // the supplies: past it, in a branch that nothing else holds up, a voltage would be that
        // hull's (a series resistor from 25 mohm to 10 Mohm in front of a load: kilovolts).
        let behind_hull: BTreeSet<usize> = {
            let defining = |i: usize| {
                matches!(
                    items[i].kind,
                    Kind::Resistor { .. }
                        | Kind::Diode { .. }
                        | Kind::Mosfet { .. }
                        | Kind::Pin { .. }
                )
            };
            let mut tainted = BTreeSet::new();
            for &h in members {
                let hulled_part = items[h].part.is_some_and(|p| hulled.contains(&p));
                if !hulled_part
                    || !matches!(items[h].kind, Kind::Resistor { .. } | Kind::Diode { .. })
                {
                    continue;
                }
                for &end in &items[h].nets[..2] {
                    if held.contains_key(&end) {
                        continue;
                    }
                    let mut seen: BTreeSet<usize> = BTreeSet::from([end]);
                    let mut todo = vec![end];
                    let mut reaches_supply = false;
                    while let Some(net) = todo.pop() {
                        for &i in members {
                            if i == h || !defining(i) || !items[i].nets.contains(&net) {
                                continue;
                            }
                            for &next in &items[i].nets {
                                if held.contains_key(&next) {
                                    reaches_supply = true;
                                } else if seen.insert(next) {
                                    todo.push(next);
                                }
                            }
                        }
                    }
                    if !reaches_supply {
                        tainted.extend(seen);
                    }
                }
            }
            tainted
        };
        let mut parts = Vec::new();
        let mut sinks = Vec::new();
        let mut reads: Vec<FieldId> = Vec::new();
        let mut opaque = false;
        for &i in members {
            let item = &items[i];
            reads.extend(item.reads.iter().copied());
            opaque |= matches!(
                item.kind,
                Kind::Pin { .. } | Kind::Mosfet { .. } | Kind::Regulator { .. }
            );
            let n: Vec<usize> = item.nets.iter().map(|&x| node_of(x)).collect();
            let kind = match &item.kind {
                Kind::Resistor { r, .. } => Kind::Resistor {
                    a: n[0],
                    b: n[1],
                    r: *r,
                },
                Kind::Diode { vf, .. } => Kind::Diode {
                    anode: n[0],
                    cathode: n[1],
                    vf: *vf,
                },
                Kind::Current { i, .. } => Kind::Current {
                    from: n[0],
                    to: n[1],
                    i: *i,
                },
                Kind::Regulator { draw, .. } => Kind::Regulator {
                    from: n[0],
                    to: n[1],
                    draw: *draw,
                },
                Kind::Mosfet {
                    p_channel,
                    vth,
                    ron,
                    ..
                } => Kind::Mosfet {
                    gate: n[0],
                    drain: n[1],
                    source: n[2],
                    p_channel: *p_channel,
                    vth: *vth,
                    ron: *ron,
                },
                Kind::Pin {
                    high, low, z, leak, ..
                } => Kind::Pin {
                    node: n[0],
                    high: high.map(|(_, r)| (n[1], r)),
                    low: low.map(|(_, r)| (n[2], r)),
                    z: *z,
                    leak: leak.map(|(_, _, r)| (n[1], n[2], r)),
                },
            };
            if let Some(reg) = item.reg {
                sinks.push(Sink {
                    element: island.elements.len(),
                    reg,
                    behind_hull: item.nets.iter().any(|n| behind_hull.contains(n)),
                });
            }
            if let Some(part) = item.part {
                // Two regulators of one part that take the same input rail (a part that states
                // a regulator for each rail it gives, issue 1271) draw through one `.current`:
                // the first writes the sum of both.
                let shared = item.current.and_then(|f| {
                    matches!(item.kind, Kind::Regulator { .. })
                        .then(|| {
                            parts
                                .iter_mut()
                                .find(|m: &&mut Modelled| m.current == Some(f))
                        })
                        .flatten()
                });
                let current = match shared {
                    Some(first) => {
                        first.with.push(island.elements.len());
                        None
                    }
                    None => item.current,
                };
                parts.push(Modelled {
                    element: island.elements.len(),
                    part,
                    flipped: item.flipped,
                    current,
                    drop: item.drop,
                    diode: matches!(item.kind, Kind::Diode { .. }),
                    with: Vec::new(),
                });
            }
            // A load of a group of loads (issue #806): a rail's current, or a part's that a
            // module's port in the group stands for.
            let group = match item.kind {
                Kind::Current { .. } => item
                    .part
                    .or_else(|| item.reads.first().map(|&f| model.field(f).owner))
                    .and_then(|inst| model.load_member_of(inst))
                    .map(|(id, member)| Group {
                        id,
                        member,
                        limit: model.load_groups()[id].limit,
                    }),
                _ => None,
            };
            island.elements.push(Element {
                group,
                name: item.name.clone(),
                kind,
            });
        }
        // The loads of the parts still to be picked: a current between the terminals when both
        // are nets that something holds up, and from the one that is when the other is a node
        // nothing else is on (the middle of a divider whose two resistors are both to be picked,
        // which no current source can leave floating).
        let supported: BTreeSet<usize> = members
            .iter()
            .filter(|&&i| {
                matches!(
                    items[i].kind,
                    Kind::Resistor { .. }
                        | Kind::Diode { .. }
                        | Kind::Mosfet { .. }
                        | Kind::Pin { .. }
                )
            })
            .flat_map(|&i| items[i].nets.iter().copied())
            .collect();
        // The other end of a load that draws from a net held up: the held net it is on, or when
        // it is on a node nothing holds, the island's ground (not the lowest-numbered held net,
        // which can be a regulator's output: the load would be drawn into it).
        let other_end = |n: usize| -> usize {
            if held_nets.contains(&n) {
                node_of(n)
            } else {
                node_of(
                    ground
                        .filter(|g| held_nets.contains(g))
                        .unwrap_or(held_nets[0]),
                )
            }
        };
        for (name, a, b, i) in &enclosed_loads {
            let up = |n: &usize| free_nets.contains(n) && supported.contains(n);
            // A load draws from the net that is held up. Between two such nets it may go either
            // way, which is the circuit's to say.
            let (from, to, i) = match (up(a), up(b)) {
                (true, true) => (node_of(*a), node_of(*b), Range::new(-i.hi, i.hi)),
                (true, false) => (node_of(*a), other_end(*b), *i),
                (false, true) => (node_of(*b), other_end(*a), *i),
                (false, false) => continue,
            };
            island.elements.push(Element {
                group: None,
                name: name.clone(),
                kind: Kind::Current { from, to, i },
            });
        }
        let outputs: Vec<OutputNode> = held_nets
            .iter()
            .enumerate()
            .filter_map(|(h, n)| {
                regs.iter()
                    .position(|r| r.out_net == *n)
                    .map(|reg| OutputNode { held: h, reg })
            })
            .collect();
        // The nets a positive source reaches through resistors, diodes, switches and driving
        // pins (not through the ground, and not through a current source): a node that none
        // reaches has only the loads on it to set its voltage, which is no voltage.
        let supplied: BTreeSet<usize> = {
            let index: BTreeMap<usize, usize> =
                touched.iter().enumerate().map(|(i, &n)| (n, i)).collect();
            let mut group: Vec<usize> = (0..touched.len()).collect();
            let is_ground = |n: usize| held.get(&n).is_some_and(|h| h.hold == Hold::Ground);
            let mut join = |a: usize, b: usize| {
                if is_ground(a) || is_ground(b) {
                    return;
                }
                let (ra, rb) = (find(&mut group, index[&a]), find(&mut group, index[&b]));
                if ra != rb {
                    group[ra.max(rb)] = ra.min(rb);
                }
            };
            for &i in members {
                let n = &items[i].nets;
                match items[i].kind {
                    Kind::Resistor { .. } | Kind::Diode { .. } => join(n[0], n[1]),
                    Kind::Mosfet { .. } => join(n[1], n[2]),
                    Kind::Pin { .. } => join(n[0], n[1]),
                    Kind::Current { .. } | Kind::Regulator { .. } => {}
                }
            }
            let seeds: Vec<usize> = held_nets
                .iter()
                .filter(|n| matches!(held[n].hold, Hold::Pos(_)))
                .map(|n| find(&mut group, index[n]))
                .collect();
            free_nets
                .iter()
                .copied()
                .filter(|n| seeds.contains(&find(&mut group, index[n])))
                .collect()
        };
        let rails = match ground {
            Some(g) => rail_candidates
                .iter()
                .filter(|&&(_, _, np, nn)| {
                    nn == g && supplied.contains(&np) && !behind_hull.contains(&np)
                })
                .map(|&(field, rail, np, _)| RailNode {
                    field,
                    rail,
                    node: node_of(np),
                    past_regulator: !outputs.is_empty(),
                })
                .collect(),
            None => Vec::new(),
        };
        let open_drain = island
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                matches!(e.kind, Kind::Pin { .. }) && open_drain_names.contains(&e.name)
            })
            .map(|(i, _)| i)
            .collect();
        let pins = island
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.kind, Kind::Pin { .. }))
            .filter_map(|(i, e)| Some((*driver_names.get(&e.name)?, i)))
            .collect();
        let supplies = held_nets
            .iter()
            .enumerate()
            .filter_map(|(h, n)| match budgeted.get(n)?.as_slice() {
                [(rail, current)] => Some(Supply {
                    held: h,
                    rail: *rail,
                    current: *current,
                }),
                _ => None,
            })
            .collect();
        let unbudgeted = held_nets
            .iter()
            .enumerate()
            .filter_map(|(h, n)| Some((h, unbudgeted.get(n)?.clone())))
            .collect();
        out.push(Planned {
            unbudgeted,
            island,
            parts,
            sinks,
            outputs,
            rails,
            free_nets: free_nets.clone(),
            supplies,
            ground,
            open_drain,
            pins,
            reads,
            opaque,
        });
    }
    (
        Extracted {
            islands: out,
            regs,
            unsolved_outputs,
            left,
        },
        needs,
    )
}

/// The `.current` a rail states, when a statement gave it one with finite ends: the field and the
/// range. A current the solver worked out is not stated.
fn stated_draw(model: &Model, iface: InstId) -> Option<(FieldId, Range)> {
    let (current, _) = model.draw_of(iface)?;
    let field = model.field(current);
    let Domain::Quantity(q) = &field.domain else {
        return None;
    };
    (!field.narrowed_at.is_empty()
        && q.dim() == Dimension::CURRENT
        && q.lo().is_finite()
        && q.hi().is_finite())
    .then(|| (current, Range::new(q.lo(), q.hi())))
}

/// A module's port whose stated current leaves the board (see `module_outflows`).
struct Outflow {
    rail: InstId,
    pos: InstId,
    neg: InstId,
    np: usize,
    nn: usize,
    current: FieldId,
    i: Range,
    /// The connector pins behind the port.
    pins: Vec<InstId>,
}

/// The rails of modules' ports that state a `.current`, never negative, where all the module has
/// on the rail's net is connector pins: the module draws nothing of its own there, so the current
/// is what goes out through its connectors. Of two such ports over the same pins (a module in a
/// module) the outer one is taken. `rails` is every rail under the root, outer before inner.
fn module_outflows(
    model: &Model,
    nets: &[netsmith_check::Net],
    net_of: &HashMap<InstId, usize>,
    rails: &[InstId],
) -> Vec<Outflow> {
    let mut covered: HashSet<InstId> = HashSet::new();
    let mut out = Vec::new();
    for &rail in rails {
        if !model.is_inside(rail, model.root) || model.instance(rail).kind != InstKind::Interface {
            continue;
        }
        let Some(module) = model.owner_of(rail) else {
            continue;
        };
        if model.instance(module).kind != InstKind::Module {
            continue;
        }
        let Some((current, i)) = stated_draw(model, rail).filter(|(_, i)| i.lo >= 0.0) else {
            continue;
        };
        let Some((_, pos, neg)) = model.rail_of(rail) else {
            continue;
        };
        let (Some(&np), Some(&nn)) = (net_of.get(&pos), net_of.get(&neg)) else {
            continue;
        };
        let inside: Vec<(InstId, InstId)> = nets[np]
            .terminals
            .iter()
            .filter_map(|&t| Some((t, model.owner_of(t)?)))
            .filter(|&(_, part)| model.is_inside(part, module))
            .collect();
        if inside.is_empty()
            || !inside.iter().all(|&(t, part)| {
                model.member(part, "mating").is_some() && model.pin_draws_nothing(t)
            })
            || inside.iter().any(|(t, _)| covered.contains(t))
        {
            continue;
        }
        let pins: Vec<InstId> = inside.into_iter().map(|(t, _)| t).collect();
        covered.extend(pins.iter().copied());
        out.push(Outflow {
            rail,
            pos,
            neg,
            np,
            nn,
            current,
            i,
            pins,
        });
    }
    out
}

/// A net where the design does not say what is drawn, and the rail on it to say it on.
pub(crate) struct Unstated {
    pub net: String,
    /// The path of the rail to state, when there is one on the net.
    pub rail: Option<String>,
}

/// Why the DC analysis may give no voltage at `part`: the nearest net, going from the part through
/// resistors and diodes towards what supplies it, on which a port of the board states no current,
/// or a connector stands with no rail stating what leaves through it. Such a net may be drawn from
/// or driven from outside, so nothing is solved on it (for the message of a pick that waits on
/// that voltage).
pub(crate) fn unstated_outside(model: &Model, part: InstId) -> Option<Unstated> {
    let joined = crate::mated::Joined::of(model);
    let nets = crate::mated::wired_nets(model, joined.as_ref());
    let mut net_of: HashMap<InstId, usize> = HashMap::new();
    for (i, n) in nets.iter().enumerate() {
        for &p in &n.pins {
            net_of.insert(p, i);
        }
    }
    let net = |pin: InstId| net_of.get(&pin).copied();
    let kind_of_owner = |i: InstId| model.owner_of(i).map(|o| model.instance(o).kind);
    let rails: Vec<InstId> = model
        .instances()
        .map(|(i, _)| i)
        .filter(|&i| model.is_inside(i, model.root) && model.rail_of(i).is_some())
        .collect();
    // The nets that something holds, and the grounds: the walk stops at both.
    let mut held: HashSet<usize> = HashSet::new();
    for &rail in &rails {
        let Some((voltage, pos, neg)) = model.rail_of(rail) else {
            continue;
        };
        held.extend(net(neg));
        if kind_of_owner(rail) == Some(InstKind::Board)
            && !model.field(voltage).narrowed_at.is_empty()
        {
            held.extend(net(pos));
        }
    }
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (_, dc) in model.dc_elements() {
        match dc.kind {
            DcKind::Resistor => {
                if let (Some(a), Some(b)) = (net(dc.pins[0]), net(dc.pins[1])) {
                    edges.extend([(a, b), (b, a)]);
                }
            }
            // Towards the supply only: from a diode's cathode back to its anode.
            DcKind::Diode => {
                if let (Some(a), Some(k)) = (net(dc.pins[0]), net(dc.pins[1])) {
                    edges.push((k, a));
                }
            }
            DcKind::Source | DcKind::LinearRegulator | DcKind::SwitchingRegulator => {
                let out = usize::from(dc.kind != DcKind::Source);
                if let Some((_, pos, _)) = model.rail_of(dc.pins[out]) {
                    held.extend(net(pos));
                }
            }
            _ => {}
        }
    }
    let leaves: HashSet<usize> = module_outflows(model, nets, &net_of, &rails)
        .iter()
        .map(|o| o.np)
        .collect();
    let mut todo: std::collections::VecDeque<usize> = nets
        .iter()
        .enumerate()
        .filter(|(i, n)| {
            !held.contains(i)
                && n.terminals
                    .iter()
                    .any(|&t| model.owner_of(t).is_some_and(|o| model.is_inside(o, part)))
        })
        .map(|(i, _)| i)
        .collect();
    let mut seen: HashSet<usize> = todo.iter().copied().collect();
    while let Some(at) = todo.pop_front() {
        let on: Vec<InstId> = rails
            .iter()
            .copied()
            .filter(|&r| {
                kind_of_owner(r) != Some(InstKind::Part)
                    && model.rail_of(r).and_then(|(_, pos, _)| net(pos)) == Some(at)
            })
            .collect();
        let board = |r: &InstId| kind_of_owner(*r) == Some(InstKind::Board);
        let bare = on
            .iter()
            .copied()
            .find(|r| board(r) && stated_draw(model, *r).is_none());
        let stated = leaves.contains(&at)
            || on
                .iter()
                .any(|r| board(r) && stated_draw(model, *r).is_some_and(|(_, i)| i.lo >= 0.0));
        let connector = nets[at].terminals.iter().any(|&t| {
            model
                .owner_of(t)
                .is_some_and(|p| model.member(p, "mating").is_some())
                && !joined.as_ref().is_some_and(|j| j.contacts.contains(&t))
        });
        if bare.is_some() || (connector && !stated) {
            return Some(Unstated {
                net: nets[at].name.clone(),
                rail: bare
                    .or_else(|| on.first().copied())
                    .map(|r| model.path_of(r)),
            });
        }
        for &(from, to) in &edges {
            if from == at && !held.contains(&to) && seen.insert(to) {
                todo.push_back(to);
            }
        }
    }
    None
}

/// The most a series resistor may let through, with the cathode of the diode behind it at
/// ground, for the two to be taken as a load: an indicator LED's branch, and not a series diode
/// behind a fuse or a bead, whose bound would be no bound of use.
const MAX_BRANCH: f64 = 0.1;

/// A diode behind a series resistor: the pair, as places in the items.
struct Branch {
    resistor: usize,
    diode: usize,
    /// The resistor's far end, the net between the two, and the diode's cathode.
    from: usize,
    anode: usize,
    cathode: usize,
    /// The most it draws: the supply less the drop, over the resistance.
    most: f64,
}

/// The parts of an island with a net that nothing here models which can be solved all the same,
/// each with its free nets (`own`). Empty for an island with no such net, which is solved whole.
///
/// Nets are coupled by what has a voltage across it: a resistor, a diode, a switch, a driving
/// pin. A current (a load, a regulator's input) couples nothing: it is the same current whatever
/// the voltage at its far end. A diode behind a series resistor whose cathode is on a part that
/// cannot be solved passes current only that way, so the pair draws from its supply between
/// nothing and what the resistor lets through with the cathode at ground; it is added to
/// `items` as such a load. A part that has no unmodelled net, and whose every net a source
/// reaches, is solved; each current with an end in it is one of its elements, measured from its
/// ground where the other end is outside it.
fn parts_solved(
    members: &[usize],
    items: &mut Vec<Item>,
    open: &BTreeSet<usize>,
    held: &BTreeMap<usize, Held_>,
) -> Vec<(Vec<usize>, BTreeSet<usize>)> {
    let free: BTreeSet<usize> = members
        .iter()
        .flat_map(|&i| items[i].nets.iter().copied())
        .filter(|n| !held.contains_key(n))
        .collect();
    if !free.iter().any(|n| open.contains(n)) {
        return Vec::new();
    }
    let couples = |item: &Item| !matches!(item.kind, Kind::Current { .. } | Kind::Regulator { .. });
    let reached = supplied_nets(members.iter().map(|&i| &items[i]), held);
    let mut branches: Vec<Branch> = Vec::new();
    for &diode in members {
        let Kind::Diode { vf, .. } = items[diode].kind else {
            continue;
        };
        let (anode, cathode) = (items[diode].nets[0], items[diode].nets[1]);
        if !free.contains(&anode) || open.contains(&anode) {
            continue;
        }
        let others: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&i| i != diode && items[i].nets.contains(&anode))
            .collect();
        let &[resistor] = others.as_slice() else {
            continue;
        };
        let Kind::Resistor { r, .. } = items[resistor].kind else {
            continue;
        };
        let ends = &items[resistor].nets;
        let from = if ends[0] == anode { ends[1] } else { ends[0] };
        let supply = reached.get(&from).copied().unwrap_or(0.0);
        let most = (supply - vf.lo).max(0.0) / r.lo;
        if from == anode || from == cathode || most.is_nan() || most > MAX_BRANCH {
            continue;
        }
        branches.push(Branch {
            resistor,
            diode,
            from,
            anode,
            cathode,
            most,
        });
    }
    let in_branch: HashSet<usize> = branches
        .iter()
        .flat_map(|b| [b.resistor, b.diode])
        .collect();

    // What the other elements join, and then each branch whose two sides can both be solved.
    let mut group: BTreeMap<usize, usize> = free.iter().map(|&n| (n, n)).collect();
    fn find(group: &mut BTreeMap<usize, usize>, x: usize) -> usize {
        let parent = group[&x];
        if parent == x {
            return x;
        }
        let root = find(group, parent);
        group.insert(x, root);
        root
    }
    fn join(group: &mut BTreeMap<usize, usize>, nets: &[usize]) {
        let free: Vec<usize> = nets
            .iter()
            .copied()
            .filter(|n| group.contains_key(n))
            .collect();
        for w in free.windows(2) {
            let (a, b) = (find(group, w[0]), find(group, w[1]));
            if a != b {
                group.insert(a.max(b), a.min(b));
            }
        }
    }
    for &i in members {
        if couples(&items[i]) && !in_branch.contains(&i) {
            join(&mut group, &items[i].nets);
        }
    }
    let mut unsolved: BTreeSet<usize> = BTreeSet::new();
    for &n in free.iter().filter(|n| open.contains(n)) {
        unsolved.insert(find(&mut group, n));
    }
    // A branch from a part that cannot be solved, or that no source reaches, sends it on: what
    // comes through is not known.
    let mut anodes_left: BTreeSet<usize> = BTreeSet::new();
    loop {
        let before = (unsolved.len(), anodes_left.len());
        for b in &branches {
            if free.contains(&b.from)
                && (!reached.contains_key(&b.from) || unsolved.contains(&find(&mut group, b.from)))
            {
                anodes_left.insert(b.anode);
                if free.contains(&b.cathode) {
                    let c = find(&mut group, b.cathode);
                    unsolved.insert(c);
                }
            }
        }
        if before == (unsolved.len(), anodes_left.len()) {
            break;
        }
    }
    let mut left: HashSet<usize> = HashSet::new();
    let mut loads: Vec<usize> = Vec::new();
    for b in &branches {
        let from_solved = !anodes_left.contains(&b.anode);
        let cathode_solved =
            !free.contains(&b.cathode) || !unsolved.contains(&find(&mut group, b.cathode));
        if from_solved && cathode_solved {
            join(&mut group, &[b.from, b.anode, b.cathode]);
            continue;
        }
        left.extend([b.resistor, b.diode]);
        if from_solved && free.contains(&b.from) {
            // The nets are the supply side's and, for the other end, the cathode's, which is
            // outside the part and so its ground.
            loads.push(items.len());
            items.push(Item {
                kind: Kind::Current {
                    from: 0,
                    to: 0,
                    i: Range::new(0.0, b.most),
                },
                name: items[b.resistor].name.clone(),
                part: None,
                flipped: false,
                current: None,
                drop: None,
                nets: vec![b.from, b.cathode],
                reg: None,
                reads: items[b.resistor].reads.clone(),
            });
        }
    }

    let mut parts: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &n in &free {
        let root = find(&mut group, n);
        parts.entry(root).or_default().insert(n);
    }
    let supplied = supplied_nets(
        members
            .iter()
            .filter(|&&i| !left.contains(&i))
            .map(|&i| &items[i]),
        held,
    );
    parts
        .into_values()
        .filter(|own| {
            own.iter()
                .all(|n| !open.contains(n) && supplied.contains_key(n))
        })
        .map(|own| {
            let of: Vec<usize> = members
                .iter()
                .chain(&loads)
                .copied()
                .filter(|&i| !left.contains(&i))
                .filter(|&i| {
                    // A load from a branch leaves at its first end only.
                    let ends = if loads.contains(&i) {
                        &items[i].nets[..1]
                    } else {
                        &items[i].nets[..]
                    };
                    ends.iter().any(|n| own.contains(n))
                })
                .collect();
            (of, own)
        })
        .filter(|(of, _)| !of.is_empty())
        .collect()
}

fn hold_net(held: &mut BTreeMap<usize, Held_>, net: usize, hold: Hold, range: Range, name: &str) {
    match held.get_mut(&net) {
        None => {
            held.insert(
                net,
                Held_ {
                    hold,
                    range,
                    name: name.to_string(),
                },
            );
        }
        Some(h) => {
            if h.hold == hold && hold != Hold::Conflict {
                h.range = hull(h.range, range);
            } else {
                h.hold = Hold::Conflict;
            }
        }
    }
}

/// A logic pin that can drive its net, with what it takes to model it.
struct Driver {
    terminal: InstId,
    net: usize,
    /// The nets of its supply and its ground, both held.
    pos: usize,
    neg: usize,
    /// The output resistance when it drives high and when it drives low.
    high: Option<Range>,
    low: Option<Range>,
    /// Whether it can let go of the line.
    z: bool,
    /// A pin that states a low and no high (ADR 0075): low or high impedance, never high.
    open_drain: bool,
    /// The resistance of its leakage to either supply when it lets go (`Ii`, amendment 8).
    leak: Option<Range>,
}

/// The drive of a logic pin, from what its part states (ADR 0076, amendment 4). A pin is
/// modelled when it is an output, a tri-state output or a bidirectional pin of a `Logic` (or of
/// a bus's `Levels`) that:
///
/// - is not stated unused, and states no `swing` (a swing says the line goes to a supply that
///   has no pin, and the rail it is a reference to is not what it drives to),
/// - has a reference rail whose two nets a source holds,
/// - states a `voh` and a `vol` that have a value, each with the current it is measured at
///   (`.voh &= .vdd.voltage - 0.4V at 2mA`): the datasheet's own form (question 2 of the ADR).
///
/// A pin that states a `vol` at a current and no `voh` at all is open drain by ADR 0075's
/// inference, the one the levels check makes: low (through `rol`) or high impedance, never high
/// (ADR 0076, amendment 8). A pin that states a `voh` and no `vol` is a boundary: nothing says
/// what its low is.
fn driver_of(
    model: &Model,
    reader: &crate::levels::Run<'_>,
    pin: InstId,
    net: usize,
    net_of: &HashMap<InstId, usize>,
    held: &BTreeMap<usize, Held_>,
) -> Option<Driver> {
    let part = model.owner_of(pin)?;
    if model.instance(part).kind != InstKind::Part || model.unused_by(pin).is_some() {
        return None;
    }
    let z = match model.pin_kind(pin)? {
        PinKind::Output => false,
        PinKind::TriState | PinKind::Bidirectional | PinKind::OpenDrain => true,
        _ => return None,
    };
    let logic = reader.logic_of(pin)?;
    if reader.value(logic, "swing").is_some() {
        return None;
    }
    let Some(Member::Inst(reference)) = model.member(logic, "reference") else {
        return None;
    };
    let (_, pos_pin, neg_pin) = model.rail_of(reference)?;
    let (&pos, &neg) = (net_of.get(&pos_pin)?, net_of.get(&neg_pin)?);
    let (supply, ground) = (held.get(&pos)?, held.get(&neg)?);
    if supply.hold != Hold::Pos(neg) || ground.hold != Hold::Ground {
        return None;
    }
    let level = |name: &str| -> Option<(FieldId, Range, f64)> {
        let (f, q) = reader.value(logic, name)?;
        let test = model.level_test(f)?.current;
        let i = test.lo();
        if q.dim() != Dimension::VOLTAGE || !q.lo().is_finite() || !q.hi().is_finite() {
            return None;
        }
        (i.is_finite() && i > 0.0).then_some((f, Range::new(q.lo(), q.hi()), i))
    };
    // The output resistances: a part that states `.roh` or `.rol` gives them, and otherwise they
    // are the level's drop over its test current (amendment 8).
    let stated = |name: &str| stated_resistance(reader, logic, name);
    let leak = leakage(reader, logic, supply);
    if reader.value(logic, "voh").is_none() {
        reader.value(logic, "vol")?;
        let rol = match stated("rol") {
            Some(r) => r,
            None => {
                let (_, vol_range, iol) = level("vol")?;
                Range::new(0.0, (vol_range.hi / iol).max(MIN_RESISTANCE))
            }
        };
        return Some(Driver {
            terminal: pin,
            net,
            pos,
            neg,
            high: None,
            low: Some(rol),
            z: true,
            open_drain: true,
            leak,
        });
    }
    let roh = match stated("roh") {
        Some(r) => r,
        None => {
            let (voh, voh_range, ioh) = level("voh")?;
            // The datasheet gives `VOH = VDD - 0.4 V at 2 mA`: when the level is written that
            // way the drop is exact, and it is what the resistance is made of. Any other form is
            // the most the supply can be above the lowest high.
            let drop =
                stated_drop(model, voh, net_of, pos).unwrap_or(supply.range.hi - voh_range.lo);
            Range::new(0.0, (drop / ioh).max(MIN_RESISTANCE))
        }
    };
    let rol = match stated("rol") {
        Some(r) => r,
        None => {
            let (_, vol_range, iol) = level("vol")?;
            Range::new(0.0, (vol_range.hi / iol).max(MIN_RESISTANCE))
        }
    };
    Some(Driver {
        terminal: pin,
        net,
        pos,
        neg,
        high: Some(roh),
        low: Some(rol),
        z,
        open_drain: false,
        leak,
    })
}

/// A resistor from a free net into a net that nothing here models (a pull-up to an open-drain
/// line, a series resistor to a pin with no model) is a load of the current it carries, drawn
/// from the free net to the ground of its island, and not an element (issue #1268). As an
/// element it would join the open net to the island, and the whole island, the rail behind a
/// series bead and what feeds it, would be left alone; as a load, the island has what the
/// resistor draws and the open net stays out of it. The current is `given`'s range for the part,
/// or else the one its `.current` has (a `PullUp` states it); with none the resistor stays an
/// element. A resistor whose other end is held stays one as well: a held net is no node of an
/// island, and the balance of the net gives what it draws, as before.
///
/// Only a branch off a node is such a load. A resistor that is what feeds its free net (a bead
/// from a rail with a connector on it to a regulator's input) stays an element: as a current
/// source it would cut the free net from its supply, and the node's voltage would be the current
/// over the least conductance of the solve, megavolts either way. So the free net has to be one
/// that a source reaches without any such resistor (`supplied_nets`), and the current must not
/// be one that only ever enters it.
fn loads_into_open(
    model: &Model,
    given: &HashMap<InstId, Range>,
    open: &BTreeSet<usize>,
    held: &BTreeMap<usize, Held_>,
    items: &mut Vec<Item>,
    loads: &mut Vec<(String, usize, usize, Range)>,
) {
    // The free and the open end of a resistor of a part that has one of each.
    let ends = |item: &Item| {
        let (Kind::Resistor { .. }, Some(_), &[a, b]) = (&item.kind, item.part, &item.nets[..])
        else {
            return None;
        };
        match (open.contains(&a), open.contains(&b)) {
            (false, true) => Some((a, b)),
            (true, false) => Some((b, a)),
            _ => None,
        }
    };
    let supplied = supplied_nets(items.iter().filter(|i| ends(i).is_none()), held);
    items.retain(|item| {
        let (Some((free, into)), Some(part)) = (ends(item), item.part) else {
            return true;
        };
        if held.contains_key(&free) || !supplied.contains_key(&free) {
            return true;
        }
        let Some(i) = given
            .get(&part)
            .copied()
            .or_else(|| stated_current(model, part).map(|(_, i)| i))
        else {
            return true;
        };
        // `.current` flows along the bridge, from `a` to `b` of the element unless it is
        // flipped; the load is what leaves the free net.
        let forward = (free == item.nets[0]) != item.flipped;
        let i = if forward { i } else { Range::new(-i.hi, -i.lo) };
        // One that only ever enters the free net feeds it, beside whatever else does.
        if i.hi <= 0.0 && i.lo < 0.0 {
            return true;
        }
        loads.push((item.name.clone(), free, into, i));
        false
    });
}

/// The nets that a source's positive net reaches through `items`, each with the highest voltage
/// of the sources that do: through a resistor or a switch either way, a diode from its anode to
/// its cathode, and a driving pin from its supply. Nothing is reached through a ground, or through
/// a current (a load, a regulator's input). None of these raises a voltage.
fn supplied_nets<'a>(
    items: impl Iterator<Item = &'a Item>,
    held: &BTreeMap<usize, Held_>,
) -> BTreeMap<usize, f64> {
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for item in items {
        let n = &item.nets;
        match item.kind {
            Kind::Resistor { .. } => edges.extend([(n[0], n[1]), (n[1], n[0])]),
            Kind::Mosfet { .. } => edges.extend([(n[1], n[2]), (n[2], n[1])]),
            Kind::Diode { .. } => edges.push((n[0], n[1])),
            Kind::Pin { .. } => edges.push((n[1], n[0])),
            Kind::Current { .. } | Kind::Regulator { .. } => {}
        }
    }
    let is_ground = |n: usize| held.get(&n).is_some_and(|h| h.hold == Hold::Ground);
    let mut reached: BTreeMap<usize, f64> = held
        .iter()
        .filter(|(_, h)| matches!(h.hold, Hold::Pos(_)))
        .map(|(&n, h)| (n, h.range.hi))
        .collect();
    loop {
        let mut grew = false;
        for &(from, to) in &edges {
            let Some(&v) = reached.get(&from) else {
                continue;
            };
            // A held net has the voltage its source gives it.
            if is_ground(to) || held.contains_key(&to) || reached.get(&to).is_some_and(|&w| w >= v)
            {
                continue;
            }
            reached.insert(to, v);
            grew = true;
        }
        if !grew {
            return reached;
        }
    }
}

/// A part's through-current (its `.current`, for a part with a `bridge`) when it has a range
/// with finite ends: the field and the range. A part the pass does not model is a boundary over
/// it, a current source between the ends of its `bridge`.
fn stated_current(model: &Model, part: InstId) -> Option<(FieldId, Range)> {
    let current = model.through_of(part)?;
    let Domain::Quantity(q) = &model.field(current).domain else {
        return None;
    };
    (q.dim() == Dimension::CURRENT && q.lo().is_finite() && q.hi().is_finite())
        .then(|| (current, Range::new(q.lo(), q.hi())))
}

/// An output resistance that a part states (`.roh &= 20ohm..50ohm`), as a range, when it has a
/// finite value above zero at its greatest. The least is at least the analysis's least resistance.
fn stated_resistance(reader: &crate::levels::Run<'_>, logic: InstId, name: &str) -> Option<Range> {
    let (_, q) = reader.value(logic, name)?;
    (q.dim() == Dimension::RESISTANCE && q.lo().is_finite() && q.hi().is_finite() && q.hi() > 0.0)
        .then(|| Range::new(q.lo().max(MIN_RESISTANCE), q.hi().max(MIN_RESISTANCE)))
}

/// The resistance of a pin's leakage to either of its supplies (`Ii`): the greatest voltage of
/// the supply over the most current the pin leaks, so that the current at the supply's highest
/// is the datasheet's and lower at a lower voltage. A leakage that is zero, or that is not
/// stated, is none.
fn leakage(reader: &crate::levels::Run<'_>, logic: InstId, supply: &Held_) -> Option<Range> {
    let (_, q) = reader.value(logic, "ii")?;
    let i = q.hi();
    (q.dim() == Dimension::CURRENT && i.is_finite() && i > 0.0)
        .then(|| Range::point((supply.range.hi / i).max(MIN_RESISTANCE)))
}

/// An input that states its leakage (`.ii`): it is high impedance, with the leak to its supply
/// or its ground. `None` when it states none (it draws nothing, as before); `Some(None)` when it
/// does and cannot be modelled (the net it is on is then not one that nothing draws from).
fn receiver_of(
    model: &Model,
    reader: &crate::levels::Run<'_>,
    pin: InstId,
    net: usize,
    net_of: &HashMap<InstId, usize>,
    held: &BTreeMap<usize, Held_>,
) -> Option<Option<Driver>> {
    let part = model.owner_of(pin)?;
    if model.instance(part).kind != InstKind::Part
        || model.unused_by(pin).is_some()
        || model.pin_kind(pin)? != PinKind::Input
    {
        return None;
    }
    let logic = reader.logic_of(pin)?;
    reader.value(logic, "ii")?;
    let modelled = (|| {
        if reader.value(logic, "swing").is_some() {
            return None;
        }
        let Some(Member::Inst(reference)) = model.member(logic, "reference") else {
            return None;
        };
        let (_, pos_pin, neg_pin) = model.rail_of(reference)?;
        let (&pos, &neg) = (net_of.get(&pos_pin)?, net_of.get(&neg_pin)?);
        let (supply, ground) = (held.get(&pos)?, held.get(&neg)?);
        if supply.hold != Hold::Pos(neg) || ground.hold != Hold::Ground {
            return None;
        }
        let leak = leakage(reader, logic, supply)?;
        Some(Driver {
            terminal: pin,
            net,
            pos,
            neg,
            high: None,
            low: None,
            z: true,
            open_drain: false,
            leak: Some(leak),
        })
    })();
    // A leakage of nothing is a pin that draws nothing.
    match (modelled, leakage_is_zero(reader, logic)) {
        (None, true) => None,
        (m, _) => Some(m),
    }
}

/// Whether the `.ii` a part states is zero at its greatest.
fn leakage_is_zero(reader: &crate::levels::Run<'_>, logic: InstId) -> bool {
    reader
        .value(logic, "ii")
        .is_some_and(|(_, q)| q.hi() <= 0.0)
}

/// The constant `c` of a `voh` that is stated as `V - c` where `V` is the voltage of a rail whose
/// positive pin is on the net `pos`: the drop that the datasheet gives. `c` is taken at its
/// greatest.
fn stated_drop(
    model: &Model,
    level: FieldId,
    net_of: &HashMap<InstId, usize>,
    pos: usize,
) -> Option<f64> {
    model.relations().iter().find_map(|r| {
        let RExpr::Field(l) = &r.lhs else { return None };
        if *l != level {
            return None;
        }
        let RExpr::Bin(BinOp::Sub, a, b) = &r.rhs else {
            return None;
        };
        let (RExpr::Field(v), RExpr::Const(c)) = (&**a, &**b) else {
            return None;
        };
        let (_, rail_pos, _) = model.rail_of(model.field(*v).owner)?;
        if net_of.get(&rail_pos) != Some(&pos) || c.dim() != Dimension::VOLTAGE {
            return None;
        }
        (c.hi().is_finite() && c.hi() >= 0.0).then_some(c.hi())
    })
}
