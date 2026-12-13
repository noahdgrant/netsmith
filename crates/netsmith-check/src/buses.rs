//! What a bus needs from the board around it (ADR 0044).
//!
//! An I2C line is open-drain: no device drives it high, so a resistor to a supply must.
//! `std::bus::I2c` says which pins are the lines, and the checker looks for the resistor. A line
//! that goes out through a connector is followed through the mates of a system to the other
//! boards (ADR 0090).
//!
//! The finder reads a pull-up as a path of parts that have a `bridge` and a `resistance` from
//! the line to a net with the `pos` of a rail: resistors in series, in parallel, a divider (a
//! resistor to ground on a node of the path), `std::bus::PullUp` and `std::bus::I2cPullups`
//! (their resistors are inside a module, so the nets pass through its ports). A resistor to a
//! net no rail is on, and a line tied to a rail or pulled down, are not pull-ups. The
//! undriven-input rule counts every passive pin as a driver, so a connector pin is one.
//!
//! The line is every net that a series part joins to it, so what goes for one of them goes for
//! all: a pull-up, a connector, a port of the board. A series part is a part with a `bridge`
//! that conducts at DC: a resistor, an inductor, a ferrite bead, a fuse, or a part of no
//! `#[kind]` with no `dc diode`, `dc nmos` or `dc pmos` element (a 0 ohm link, a switch). A
//! capacitor, a diode and a transistor end the line. So does a net with the `pos` or `neg` of a
//! rail, since a part to a supply or to ground is not the line going on, and the net of the
//! other line of a bus, since a part between the two does not make them one.
//!
//! In a `system`, a line that leaves its board through connectors is followed: from each
//! connector pin on the line's net the mate gives the pin it meets (contact N of one is
//! contact N of the other), and the same finder looks on the net of that pin in the other
//! board, and through any connector there. If any of those nets has a pull-up the line is
//! satisfied, wherever it is. If a connector on the way has no mate in the model, or the line
//! reaches a port of a board, it goes somewhere the model does not show and is not judged. If
//! every connector is mated and no board has a pull-up the line is an error, once for the bus
//! and not once per board, naming the connectors it passed and the pins of the bus on every
//! board it reaches. A board checked alone behind its connector is not judged: a mate is the
//! one thing that says where the connector leads. A bus with no pull-up anywhere is an
//! electrical fact (ADR 0044), so it is an error here and not a guideline. A part that is not
//! a resistor and pulls a line up (a current source, a bus buffer with a built-in pull-up) is
//! not found: nothing in the part says it is one, and the checker does not guess from a name.
//! A marker for one (a `pins` row flag or an interface member) and a pull-up beyond an
//! unmated connector (a `.pulled_up_outside` member of `I2c`) would be language changes, and
//! are not built (ADR 0090, accepted as built by the owner, 2026-11-11); nor does the
//! undriven-input rule follow a mate, since it already counts a connector pin as a driver and
//! has no false alarm to remove.

use std::collections::HashSet;

use netsmith_quantity::Dimension;

use netsmith_core::PartKind;

use crate::diag::Diagnostic;
use crate::model::{DcKind, FieldKind, InstId, InstKind, Member, Model, Net, PinKind};

/// The interface whose `sda` and `scl` are open-drain. The checker knows it by name, as
/// it knows `Rail` by its `pos` and `neg`.
const I2C: &str = "I2c";

/// The faults of the I2C buses of a board: a data or clock line with no pull-up.
pub(crate) fn i2c_pullups(model: &Model) -> Vec<Diagnostic> {
    let mut found: Vec<(String, Diagnostic)> = Vec::new();
    let mut judged: HashSet<usize> = HashSet::new();
    for (id, inst) in model.instances() {
        if inst.kind != InstKind::Interface || inst.type_name != I2C {
            continue;
        }
        let Some(owner) = model.owner_of(id) else {
            continue;
        };
        if model.board_of(owner).is_none() {
            continue;
        }
        for line in ["sda", "scl"] {
            let Some(Member::Inst(pin)) = model.member(id, line) else {
                continue;
            };
            let Some(index) = model.nets().iter().position(|n| n.pins.contains(&pin)) else {
                continue;
            };
            if judged.contains(&index) {
                continue;
            }
            let mut nets = line_nets(model, index, line);
            judged.extend(nets.iter().copied());
            if nets
                .iter()
                .any(|&n| pulled_up(model, n) || is_port(model, &model.nets()[n]))
            {
                continue;
            }
            let net = &model.nets()[index];
            // A line that goes out through a connector may be pulled up on the other side. In
            // a system whose mates show where every such connector leads, the other side is
            // looked at (ADR 0090); anywhere else this board cannot see it, and says nothing.
            let mut crossed: Vec<String> = Vec::new();
            if leaves_the_board(model, &nets) {
                match beyond_the_connectors(model, &nets, line) {
                    Beyond::Unknown => continue,
                    Beyond::PulledUp(seen) => {
                        judged.extend(seen);
                        continue;
                    }
                    Beyond::Open { seen, mated } => {
                        judged.extend(seen.iter().copied());
                        nets = seen;
                        crossed = mated;
                    }
                }
            }
            let mut lines: Vec<String> = nets
                .iter()
                .flat_map(|&n| model.nets()[n].pins.iter())
                .filter(|&&p| is_line(model, p))
                .map(|&p| format!("`{}`", model.path_of(p)))
                .collect();
            lines.sort();
            let (source, span) = model.instance(owner).at();
            let message = if crossed.is_empty() {
                format!(
                    "net `{}` carries the {line} line of an I2C bus ({}) and has no pull-up: no resistor joins it to the positive pin of a rail; add `std::bus::I2cPullups` to the bus, or a resistor from a rail's `pos` to the line",
                    net.name,
                    lines.join(", ")
                )
            } else {
                format!(
                    "net `{}` carries the {line} line of an I2C bus ({}) and has no pull-up, on this board or on the boards its mated connectors lead to ({}): no resistor joins it to the positive pin of a rail; add `std::bus::I2cPullups` to the bus on one of the boards, or a resistor from a rail's `pos` to the line",
                    net.name,
                    lines.join(", "),
                    crossed.join(", ")
                )
            };
            found.push((
                net.name.clone(),
                Diagnostic {
                    source,
                    span,
                    message,
                },
            ));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().map(|(_, d)| d).collect()
}

/// Whether a pin is the `sda` or `scl` of an `I2c` interface.
fn is_line(model: &Model, pin: InstId) -> bool {
    let inst = model.instance(pin);
    matches!(inst.name.as_str(), "sda" | "scl")
        && inst
            .parent
            .is_some_and(|p| model.instance(p).type_name == I2C)
}

/// The nets that are one line of a bus with the net `start`: those that the series parts of
/// its board join to it, `start` first. `line` is `sda` or `scl`, and the net of the other one
/// is not part of it.
fn line_nets(model: &Model, start: usize, line: &str) -> Vec<usize> {
    let mut nets = vec![start];
    // A line tied to a rail is a fault of its own; what the rail feeds is not the line.
    if on_rail(model, &model.nets()[start]) {
        return nets;
    }
    let mut at = 0;
    while at < nets.len() {
        for &t in &model.nets()[nets[at]].terminals {
            let Some(other) = series_far_end(model, t) else {
                continue;
            };
            let Some(far) = model.nets().iter().position(|n| n.pins.contains(&other)) else {
                continue;
            };
            let net = &model.nets()[far];
            let other_line = net
                .pins
                .iter()
                .any(|&p| is_line(model, p) && model.instance(p).name != line);
            if !nets.contains(&far) && !other_line && !on_rail(model, net) {
                nets.push(far);
            }
        }
        at += 1;
    }
    nets
}

/// The terminal at the other end of a series part that conducts at DC, if `pin` is one end of
/// one.
fn series_far_end(model: &Model, pin: InstId) -> Option<InstId> {
    let part = model.instance(model.owner_of(pin)?);
    let (a, b) = part.bridge?;
    let conducts = match part.marks.declared_kind {
        Some(kind) => matches!(
            kind,
            PartKind::Resistor | PartKind::Inductor | PartKind::FerriteBead | PartKind::Fuse
        ),
        None => !part
            .dc
            .iter()
            .any(|e| matches!(e.kind, DcKind::Diode | DcKind::Nmos | DcKind::Pmos)),
    };
    match pin {
        p if conducts && p == a => Some(b),
        p if conducts && p == b => Some(a),
        _ => None,
    }
}

/// Whether the positive or the negative pin of a rail is on the net.
fn on_rail(model: &Model, net: &Net) -> bool {
    net.pins.iter().any(|&p| {
        model
            .instance(p)
            .parent
            .and_then(|i| model.rail_of(i))
            .is_some_and(|(_, pos, neg)| p == pos || p == neg)
    })
}

/// Whether the net reaches the positive pin of a rail through resistors: a resistor from
/// the net to a rail's `pos`, or to a net that has one, and so on. The net itself being
/// on a rail is a short, not a pull-up.
fn pulled_up(model: &Model, start: usize) -> bool {
    let mut seen = vec![start];
    let mut next = vec![start];
    while let Some(index) = next.pop() {
        for &t in &model.nets()[index].terminals {
            let Some(part) = model.owner_of(t) else {
                continue;
            };
            let Some(other) = resistor_far_end(model, part, t) else {
                continue;
            };
            let Some(far) = model.nets().iter().position(|n| n.pins.contains(&other)) else {
                continue;
            };
            if seen.contains(&far) {
                continue;
            }
            if has_rail_pos(model, &model.nets()[far]) {
                return true;
            }
            seen.push(far);
            next.push(far);
        }
    }
    false
}

/// The terminal at the other end of a resistor, if `pin` is one end of a part that is one:
/// a `bridge` and a `resistance`.
fn resistor_far_end(model: &Model, part: InstId, pin: InstId) -> Option<InstId> {
    let (a, b) = model.instance(part).bridge?;
    let Some(Member::Field(r)) = model.member(part, "resistance") else {
        return None;
    };
    if model.field(r).kind != FieldKind::Quantity(Dimension::RESISTANCE) {
        return None;
    }
    match pin {
        p if p == a => Some(b),
        p if p == b => Some(a),
        _ => None,
    }
}

/// Whether the positive pin of a rail is on the net.
fn has_rail_pos(model: &Model, net: &Net) -> bool {
    net.pins.iter().any(|&p| {
        model
            .instance(p)
            .parent
            .and_then(|i| model.rail_of(i))
            .is_some_and(|(_, pos, _)| pos == p)
    })
}

/// Whether a terminal is a pin of a connector: a part of several passive pins and no bridge.
pub(crate) fn is_connector_pin(model: &Model, t: InstId) -> bool {
    let Some(part) = model.owner_of(t) else {
        return false;
    };
    let inst = model.instance(part);
    inst.bridge.is_none()
        && model
            .pin_facts(t)
            .is_some_and(|r| r.kind == PinKind::Passive)
        && inst.tables.iter().any(|table| table.rows.len() >= 2)
        && inst
            .tables
            .iter()
            .all(|table| table.rows.iter().all(|r| r.kind == PinKind::Passive))
}

/// Whether the line goes out through a connector, from any of its nets. Its other side may
/// have the pull-up, which this board cannot see.
fn leaves_the_board(model: &Model, nets: &[usize]) -> bool {
    nets.iter().any(|&n| {
        model.nets()[n]
            .terminals
            .iter()
            .any(|&t| is_connector_pin(model, t))
    })
}

/// What is on the far side of the connectors a line goes out through.
enum Beyond {
    /// A connector that no mate in this model accounts for: the line leaves for somewhere this
    /// check cannot see, and nothing is said.
    Unknown,
    /// A pull-up on the line's own board or on a board it is mated to; the nets looked at.
    PulledUp(Vec<usize>),
    /// Every connector is mated to another in this model and none of the boards has a pull-up.
    Open {
        /// The nets of the line on every board it reaches.
        seen: Vec<usize>,
        /// The connectors it goes out through.
        mated: Vec<String>,
    },
}

/// The pins of the other connectors that the mates meet `pin` with: contact N of one connector
/// is contact N of the other (ADR 0040). A connector that is not mated, or whose mate is not
/// read, has none; a stack-through connector (ADR 0147) has one for each of its faces that is
/// mated.
pub(crate) fn mated_pins(model: &Model, pin: InstId) -> Vec<InstId> {
    model
        .mates()
        .iter()
        .filter_map(|mate| {
            mate.contacts.iter().find_map(|c| match pin {
                p if p == c.a.pin => Some(c.b.pin),
                p if p == c.b.pin => Some(c.a.pin),
                _ => None,
            })
        })
        .collect()
}

/// Follow a line through the connectors it leaves its board by, as a system mates them, to
/// the nets it is on in the boards behind them, and look for a pull-up on each. The answer is
/// "unknown" as soon as one connector on the way is not mated in this model, since the line
/// then goes somewhere unseen.
fn beyond_the_connectors(model: &Model, start: &[usize], line: &str) -> Beyond {
    let mut seen = start.to_vec();
    let mut mated: Vec<String> = Vec::new();
    let mut at = 0;
    while at < seen.len() {
        let net = &model.nets()[seen[at]];
        at += 1;
        for &t in net
            .terminals
            .iter()
            .filter(|&&t| is_connector_pin(model, t))
        {
            if mated_pins(model, t).is_empty() {
                return Beyond::Unknown;
            }
            if let Some(part) = model.owner_of(t) {
                mated.push(format!("`{}`", model.path_of(part)));
            }
            // Past a contact that a board only passes, the line is on the next wired one.
            let further = model.mate_links();
            let others = further.iter().filter_map(|l| match t {
                t if t == l.a => Some(l.b),
                t if t == l.b => Some(l.a),
                _ => None,
            });
            for other in others {
                // A mated contact on no net of its board has nothing behind it.
                let Some(far) = model.nets().iter().position(|n| n.pins.contains(&other)) else {
                    continue;
                };
                if seen.contains(&far) {
                    continue;
                }
                let nets = line_nets(model, far, line);
                if nets.iter().any(|&n| pulled_up(model, n)) {
                    seen.extend(nets);
                    return Beyond::PulledUp(seen);
                }
                // A port of another board is brought in from outside: its pull-up is not seen.
                if nets.iter().any(|&n| is_port(model, &model.nets()[n])) {
                    return Beyond::Unknown;
                }
                for n in nets {
                    if !seen.contains(&n) {
                        seen.push(n);
                    }
                }
            }
        }
    }
    mated.sort();
    mated.dedup();
    Beyond::Open { seen, mated }
}

/// Whether the line is a port of the board: it is brought in from outside, and its pull-up
/// is the other board's.
fn is_port(model: &Model, net: &Net) -> bool {
    net.pins.iter().any(|&p| {
        is_line(model, p)
            && model
                .owner_of(p)
                .is_some_and(|o| model.instance(o).kind == InstKind::Board)
    })
}
