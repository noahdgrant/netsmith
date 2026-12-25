//! Currents and track widths (design 4.7): each net's and pin's current from the DC analysis,
//! the branch currents a source states, and their IPC-2221 widths when a process is given. A
//! net with a pin whose current is not evaluated gets a note (`messages::track_part`).
//!
//! - **A pin's current** is its `.current` in the base state (`Resolved::dc`), the current into
//!   the part (12 4.2.1), at its outer bounds. The analysis gives a physical pin the current of
//!   its node, its aliases' with it (07 4.1.4), so only the pins with pads are read. A pin the
//!   analysis gives no finite bound is not evaluated.
//! - **A net's current** is the larger of the high ends of two sums over its pins: what goes
//!   into the parts and what comes out of them. By Kirchhoff's law at the net one balances the
//!   other, and on a net where current enters the board from outside (`Net::boundary`) the
//!   larger is still the least the copper carries. It is a lower bound where a pin on the net
//!   is not evaluated, and the net gets a note.
//! - **A pin's own current** (`pin_currents`) is listed where it is below its net's, on a net
//!   that no current enters from outside: there the outside's current comes in through some
//!   pad that the analysis does not say, so no pin is held to less than the net.
//! - **A branch** (`branch_currents`) is a pin whose `.current` the source narrows: its copper
//!   is sized for that current, where it is below its net's (a branch that carries its net's
//!   current says nothing more), or on a net with no known current.
//!
//! The widths are IPC-2221's (`netsmith_geom::ipc2221`) at the process's copper, rise and
//! tolerance. With no process there are no currents and no widths, as on the old path.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_core::{
    BranchCurrent, CurrentFrom, Features, Net, NetCurrent, PinCurrent, PinRef, Process,
};
use netsmith_elaborate::model::{PinId, PinSource};
use netsmith_geom::ipc2221::{TrackSizing, sizing_of};
use netsmith_semantics::display;
use netsmith_semantics::units::{Dim, QTy, TempKind};

use crate::Cx;
use crate::messages;
use crate::model::{PartRow, PartTable, RowPin};

/// Two currents closer than this, relatively, are one: the analysis's bounds of one current
/// read through two pins differ in their last digits.
const SAME: f64 = 1e-9;

/// Fills `net_widths`, `net_currents`, `pin_currents` and `branch_currents` of `features` on
/// `process`, the board's with its areas' planes on its inner layers, and adds the notes of the
/// nets sized for part of their current to `Cx::notes`.
pub(crate) fn currents(
    cx: &mut Cx<'_>,
    table: &PartTable,
    nets: &[Net],
    process: Option<&Process>,
    features: &mut Features,
) {
    let Some(process) = process else {
        return;
    };
    let Some(sizing) = sizing_of(process) else {
        return;
    };
    let on = pins_on(table, nets);
    let boundary = boundary_nets(cx, table, nets);
    let planes: BTreeSet<&str> = process
        .stackup
        .inner
        .iter()
        .flat_map(|i| i.planes().map(|(_, net)| net))
        .collect();
    let round = |w: f64| (w * 100.0 - 1e-9).ceil() / 100.0;

    for (n, net) in nets.iter().enumerate() {
        // A net of one pad has no track; a plane is an area, not a track.
        if net.pins.len() < 2 || planes.contains(net.name.as_str()) {
            continue;
        }
        let mut into = 0.0;
        let mut out = 0.0;
        let mut unknown = Vec::new();
        for &(r, p) in &on[n] {
            match pin_current(cx, table.rows[r].pins[p].pin) {
                Some((lo, hi)) => {
                    into += hi.max(0.0);
                    out += (-lo).max(0.0);
                }
                None => unknown.push(pin_path(&table.rows[r], &table.rows[r].pins[p])),
            }
        }
        let current: f64 = into.max(out);
        let asks = round(sizing.least_width(current));
        let width = if asks > process.min_track {
            features.net_widths.push((net.name.clone(), asks));
            asks
        } else {
            process.min_track
        };
        if !unknown.is_empty() {
            let known = (current > 0.0).then(|| amps(current));
            cx.notes.push(messages::track_part(
                &net.name,
                &unknown,
                &format!("{} mm", mm(width)),
                known.as_deref(),
            ));
        }
        if current <= 0.0 {
            continue;
        }
        features.net_currents.push(NetCurrent {
            net: net.name.clone(),
            current,
            least_width: sizing.least_width(current),
            inner_least_width: sizing.inner_least_width(current),
            vias: sizing.vias(current),
            source: messages::net_current_source(&unknown),
            from: CurrentFrom::Analysis,
            lower_bound: !unknown.is_empty(),
            rms: None,
            rms_source: String::new(),
        });
    }

    for (n, net) in nets.iter().enumerate() {
        let total = features
            .net_currents
            .iter()
            .find(|c| c.net == net.name)
            .map(|c| c.current);
        for &(r, p) in &on[n] {
            let (row, pin) = (&table.rows[r], &table.rows[r].pins[p]);
            if let Some(stated) = stated_current(cx, pin.pin) {
                if total.is_none_or(|t| stated < t * (1.0 - SAME)) {
                    features.branch_currents.push(branch(
                        &sizing,
                        process.min_track,
                        net,
                        row,
                        pin,
                        stated,
                    ));
                }
                continue;
            }
            let (Some(total), false) = (total, boundary.contains(&n)) else {
                continue;
            };
            let Some((lo, hi)) = pin_current(cx, pin.pin) else {
                continue;
            };
            let current = lo.abs().max(hi.abs());
            if current < total * (1.0 - SAME) {
                features.pin_currents.push(PinCurrent {
                    net: net.name.clone(),
                    path: pin_path(row, pin)[1..].to_string(),
                    pins: refs(row, pin),
                    current,
                    rms: None,
                });
            }
        }
    }
    features.net_widths.sort_by(|a, b| a.0.cmp(&b.0));
    features.net_currents.sort_by(|a, b| a.net.cmp(&b.net));
    let by_path = |a: &str, b: &str| netsmith_core::designators::natural_path_order(a, b);
    features
        .pin_currents
        .sort_by(|a, b| by_path(&a.path, &b.path));
    features
        .branch_currents
        .sort_by(|a, b| by_path(&a.path, &b.path));
}

/// The pins of the table on each net, by net, as (row, pin) of `table`: each pin once, by
/// its first pad.
fn pins_on(table: &PartTable, nets: &[Net]) -> Vec<Vec<(usize, usize)>> {
    let mut net_of: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (n, net) in nets.iter().enumerate() {
        for r in &net.pins {
            net_of.insert((r.refdes.as_str(), r.pin.as_str()), n);
        }
    }
    let mut on = vec![Vec::new(); nets.len()];
    for (r, row) in table.rows.iter().enumerate() {
        for (p, pin) in row.pins.iter().enumerate() {
            let Some(pad) = pin.pads.first() else {
                continue;
            };
            if let Some(&n) = net_of.get(&(row.refdes.as_str(), pad.as_str())) {
                on[n].push((r, p));
            }
        }
    }
    on
}

/// The design nets that current enters the board by from outside: those with a pin of an
/// elaborated net that carries a bundle the board declares (`Net::boundary`), directly or
/// through a line put on the pin.
fn boundary_nets(cx: &Cx<'_>, table: &PartTable, nets: &[Net]) -> BTreeSet<usize> {
    let board = cx.board();
    let mut physical: BTreeSet<PinId> = BTreeSet::new();
    for net in board.nets.iter().filter(|n| n.boundary) {
        for &p in &net.pins {
            match board.pin(p).source {
                PinSource::Line(line) => physical.extend(cx.resolved.pins.get(&line).copied()),
                _ => {
                    physical.insert(p);
                }
            }
        }
    }
    let on = pins_on(table, nets);
    (0..nets.len())
        .filter(|&n| {
            on[n]
                .iter()
                .any(|&(r, p)| physical.contains(&table.rows[r].pins[p].pin))
        })
        .collect()
}

/// The pin's current in the base state, into the part, at its outer bounds; `None` when the
/// analysis gives it no finite bound (not evaluated).
fn pin_current(cx: &Cx<'_>, pin: PinId) -> Option<(f64, f64)> {
    let b = cx.resolved.dc.pin_currents.get(&pin)?;
    (b.outer.lo.is_finite() && b.outer.hi.is_finite()).then_some((b.outer.lo, b.outer.hi))
}

/// The current a pin's branch carries, when the source narrows its `.current` (a stated
/// draw): the larger end of its range, in size.
fn stated_current(cx: &Cx<'_>, pin: PinId) -> Option<f64> {
    let board = cx.board();
    let slot = board.pin(pin).current;
    if board.class(board.slot(slot).class).narrowings.is_empty() {
        return None;
    }
    let b = cx.resolved.values.get(slot.index())?.outer;
    (b.lo.is_finite() && b.hi.is_finite()).then(|| b.lo.abs().max(b.hi.abs()))
}

/// The branch of `pin`, sized for `current` amperes: never narrower than the process's least.
fn branch(
    sizing: &TrackSizing,
    min_track: f64,
    net: &Net,
    row: &PartRow,
    pin: &RowPin,
    current: f64,
) -> BranchCurrent {
    let least_width = sizing.least_width(current);
    BranchCurrent {
        net: net.name.clone(),
        path: pin_path(row, pin)[1..].to_string(),
        pins: refs(row, pin),
        current,
        width: ((least_width * 100.0 - 1e-9).ceil() / 100.0).max(min_track),
        least_width,
        inner_least_width: sizing.inner_least_width(current),
        vias: sizing.vias(current),
        rms: None,
    }
}

/// The pin's path in the design, as a message writes it: from its board, with a leading dot
/// (`.stage.regulator.vin.pos`).
fn pin_path(row: &PartRow, pin: &RowPin) -> String {
    format!(".{}.{}", row.path, pin.name)
}

/// The pads of a pin, as the design's `PinRef`s.
fn refs(row: &PartRow, pin: &RowPin) -> Vec<PinRef> {
    pin.pads
        .iter()
        .map(|pad| PinRef {
            refdes: row.refdes.clone(),
            pin: pad.clone(),
        })
        .collect()
}

/// A length in mm for a message: three decimals at most, no trailing zeros (the old design
/// stage's).
fn mm(x: f64) -> String {
    let text = format!("{x:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A current for a message, to three significant digits: `500 mA`, `2 A`, `745 mA` (the old
/// design stage's), in page 01's unit of current.
fn amps(x: f64) -> String {
    let ampere = display::unit(QTy {
        dim: Dim::AMPERE,
        temp: TempKind::None,
    });
    let (value, milli) = if x < 1.0 { (x * 1e3, "m") } else { (x, "") };
    let decimals = if value == 0.0 {
        0
    } else {
        (2 - value.abs().log10().floor() as i32).max(0) as usize
    };
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    format!("{text} {milli}{ampere}")
}
