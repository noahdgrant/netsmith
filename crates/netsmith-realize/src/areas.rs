//! The areas on nets (P9 4.8; ADR 0153): each built-in `Plane` and `Pour` on the board, put
//! on its net. An area is no part: it has no designator and no line of the bill of materials,
//! and its `.copper` is a pin on its net that carries no current (12 4.2 rule 6).
//!
//! - **Its net** is the design net its `.copper` is on, which has a pad: an area joined to no
//!   part's pin is an error ([`messages::AREA_NO_NET`]).
//! - **Its layer** is its `.layer`, one variant of the built-in `Layer`, counted from the top
//!   (P9 4.3 rule 4): `Top`, `Inner1`... and `Bottom`. One past the process's count is an error
//!   at its line ([`messages::AREA_LAYER`]), and so are two areas on one layer
//!   ([`messages::AREA_TWICE`]). The built-in checks hold a plane to an inner layer and a pour
//!   to an outer one, and its settings to the process's floor (P9 4.5 rule 2).
//! - **A pour** becomes a [`Pour`] of the design's features, as the old design stage makes one
//!   from `.process.top`: its stitching pitch at the high end of its range, its clearance,
//!   least width, gap and spokes at the low end, each `None` when it is not stated.
//! - **A plane** makes its inner layer of the process's build-up `InnerUse::Plane` on its net;
//!   an inner layer with no area stays a signal layer (P9 4.8 rule 2). The board model holds a
//!   plane's net only, so a plane that states one of a pour's settings is an error
//!   ([`messages::PLANE_SETTING`]) until it holds them.
//! - **With no process,** a pour is still put in the features, and a plane has no build-up to
//!   go on: every stage after the design refuses the board anyway (P9 4.7).
//! - **An area inside a group tail** (`.stages[1..]`) is one area per copy on one layer, which
//!   is two areas on one layer: an error.

use std::collections::BTreeMap;

use netsmith_core::{Features, InnerUse, PadConnection, Pour, Process};
use netsmith_elaborate::model::{InstId, Slotted};
use netsmith_resolve::Settled;
use netsmith_semantics::query::{Area, area_of};
use netsmith_semantics::{At, Diagnostic};

use crate::Cx;
use crate::messages;
use crate::model::PartTable;
use crate::nets::NetMap;

/// One area of the board, read.
struct Found {
    /// Its path from the board, with a leading dot (`.ground`).
    path: String,
    at: At,
    area: Area,
    inst: InstId,
}

/// Puts the board's areas on their nets: the pours into `features`, the planes into the
/// build-up of `process`.
pub(crate) fn areas(
    cx: &mut Cx<'_>,
    table: &PartTable,
    features: &mut Features,
    process: Option<&mut Process>,
) {
    let found = find(cx);
    if found.is_empty() {
        return;
    }
    let map = NetMap::new(cx, table);
    let layers = process.as_ref().map(|p| p.stackup.layers);
    let board_name = cx.program().def(cx.board().inst(cx.root).def).name.clone();
    let mut planes: Vec<(usize, String)> = Vec::new();
    let mut pours: Vec<(bool, Pour)> = Vec::new();
    let mut on: BTreeMap<String, String> = BTreeMap::new();
    for f in &found {
        let Some(net) = copper_net(cx, &map, f) else {
            cx.report(Diagnostic::error(
                messages::AREA_NO_NET,
                f.at,
                messages::area_no_net(&f.path),
            ));
            continue;
        };
        let Some(layer) = layer_of(cx, f.inst) else {
            cx.report(Diagnostic::error(
                messages::AREA_LAYER,
                f.at,
                messages::area_no_layer(&f.path),
            ));
            continue;
        };
        if let (Some(n), Layer::Inner(i)) = (layers, layer.0)
            && i + 2 > n as usize
        {
            cx.report(Diagnostic::error(
                messages::AREA_LAYER,
                f.at,
                messages::area_layer(&board_name, n, &layer.1),
            ));
            continue;
        }
        if let Some(first) = on.get(&layer.1) {
            cx.report(Diagnostic::error(
                messages::AREA_TWICE,
                f.at,
                messages::area_twice(&layer.1, first, &f.path),
            ));
            continue;
        }
        on.insert(layer.1.clone(), f.path.clone());
        match (f.area, layer.0) {
            (Area::Pour, Layer::Top | Layer::Bottom) => {
                pours.push((layer.0 == Layer::Bottom, pour(cx, f.inst, &layer.1, net)));
            }
            (Area::Plane, Layer::Inner(i)) => {
                let stated: Vec<&str> = SETTINGS
                    .iter()
                    .copied()
                    .filter(|m| settled(cx, f.inst, m).is_some_and(|s| given(&s)))
                    .collect();
                if !stated.is_empty() {
                    cx.report(Diagnostic::error(
                        messages::PLANE_SETTING,
                        f.at,
                        messages::plane_setting(&f.path, &stated),
                    ));
                    continue;
                }
                planes.push((i, net));
            }
            // The built-in checks of `Plane` and `Pour` report an area on the wrong kind of
            // layer.
            _ => {}
        }
    }
    // The old design stage's order: the top's pour, then the bottom's.
    pours.sort_by_key(|(bottom, _)| *bottom);
    features.pours.extend(pours.into_iter().map(|(_, p)| p));
    if let Some(inner) = process.and_then(|p| p.stackup.inner.as_mut()) {
        for (i, net) in planes {
            if let Some(slot) = inner.layers.get_mut(i - 1) {
                *slot = InnerUse::Plane(net);
            }
        }
    }
}

/// A pour's settings a plane does not carry yet (the core's `InnerUse::Plane` is its net).
const SETTINGS: &[&str] = &[
    "clearance",
    "min_width",
    "pads",
    "thermal_gap",
    "spoke_width",
    "stitch_pitch",
];

/// Every area on this board, in the tree's order: an instance of `Plane` or `Pour`, or of
/// what provides one.
fn find(cx: &Cx<'_>) -> Vec<Found> {
    let program = cx.program();
    let board = cx.board();
    board
        .insts
        .iter()
        .enumerate()
        .filter_map(|(i, inst)| {
            let id = InstId::new(i);
            let area = area_of(program, inst.def)?;
            cx.on_board(id).then(|| Found {
                path: format!(".{}", cx.design_path(&inst.path.0)),
                at: inst.declared,
                area,
                inst: id,
            })
        })
        .collect()
}

/// The design net the area's `.copper` is on, when it is on one with a pad and the area is
/// one, outside every group tail.
fn copper_net(cx: &Cx<'_>, map: &NetMap, f: &Found) -> Option<String> {
    let board = cx.board();
    let inst = board.inst(f.inst);
    if !inst.mult.is_one() {
        return None;
    }
    let program = cx.program();
    let copper = program
        .def(inst.def)
        .members
        .iter()
        .position(|m| m.name == "copper")?;
    let Slotted::Pin(pin) = inst.members.get(copper)? else {
        return None;
    };
    map.net_of_pin(cx, *pin, &[]).map(str::to_string)
}

/// A copper layer: the top, the `n`th inner layer from the top, or the bottom.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Top,
    Inner(usize),
    Bottom,
}

/// The area's `.layer`, with its variant's name, when it is one variant.
fn layer_of(cx: &Cx<'_>, inst: InstId) -> Option<(Layer, String)> {
    let program = cx.program();
    let Settled::Variant(e, v) = settled(cx, inst, "layer")? else {
        return None;
    };
    let name = program.enum_(e).variants[v.index()].name.clone();
    let layer = match name.as_str() {
        "Top" => Layer::Top,
        "Bottom" => Layer::Bottom,
        other => Layer::Inner(other.strip_prefix("Inner")?.parse().ok()?),
    };
    Some((layer, name))
}

/// Whether a member is stated: a value, or a range with an end.
fn given(s: &Settled) -> bool {
    match s {
        Settled::None => false,
        Settled::Num(b) => b.outer.lo.is_finite() || b.outer.hi.is_finite(),
        _ => true,
    }
}

/// The member `name` of the area `inst`, as the solved board settles it.
fn settled(cx: &Cx<'_>, inst: InstId, name: &str) -> Option<Settled> {
    let program = cx.program();
    let i = cx.board().inst(inst);
    let m = program
        .def(i.def)
        .members
        .iter()
        .position(|m| m.name == name)?;
    match i.members.get(m)? {
        Slotted::Value(slot) => Some(cx.resolved.settled(program, *slot)),
        _ => None,
    }
}

/// A pour of the design, as the old design stage makes one (`netsmith_design`'s `pours`), on
/// the layer whose `Layer` variant is `variant`: the files spell a layer as its variant in
/// lower case (`top`, `bottom`; P1 3 rule 5).
fn pour(cx: &Cx<'_>, inst: InstId, variant: &str, net: String) -> Pour {
    let ends = |name: &str| match settled(cx, inst, name) {
        Some(Settled::Num(b)) => Some((b.outer.lo, b.outer.hi)),
        _ => None,
    };
    // A length's end in mm, rounded to a nanometre, when it is finite.
    let mm = |x: f64| x.is_finite().then(|| (x * 1e9).round() / 1e6);
    let low = |name: &str| ends(name).and_then(|(lo, _)| mm(lo));
    let pads = match settled(cx, inst, "pads") {
        Some(Settled::Variant(e, v)) => {
            PadConnection::of_variant(&cx.program().enum_(e).variants[v.index()].name)
        }
        _ => None,
    };
    Pour {
        layer: variant.to_ascii_lowercase(),
        net,
        stitch_pitch: ends("stitch_pitch").and_then(|(_, hi)| mm(hi)),
        thermal_gap: low("thermal_gap"),
        spoke_width: low("spoke_width"),
        clearance: low("clearance"),
        min_width: low("min_width"),
        pads,
    }
}
