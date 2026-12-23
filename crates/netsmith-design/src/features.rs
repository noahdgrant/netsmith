//! What a board says about its shape and copper beyond its parts and nets (ADR 0020, ADR
//! 0029): rail track widths, the outline and its cutouts, outer pours and keepouts.
//!
//! Everything is read from the checked model by the type of the member, so a module can
//! bring a rail with a width along, and a part can bring a keepout along. Each message names
//! the member and the number involved.

use netsmith_check::{Domain, GuidelineRule, InstId, InstKind, Member, Model, SourceId};
use netsmith_core::{
    CaseModel, Cutout, Features, ImpedanceTarget, KeepApart, Keepout, Label, LengthGroup, Logo,
    LogoLayer, NetPair, Offset, OffsetEnd, Outline, PadConnection, PadContactOffset, PartHeight,
    PartHeightGrowth, PartKind, PartRoutingMargin, PartSilk, PartSoftMargin, PartStandoff,
    PinProtrusion, PlaceBound, PlaceField, Placement, Pour, SilkPrint, StepModel,
    UNDERSIDE_KEEPOUT, is_underside_member,
};
use netsmith_lang::Span;
use std::collections::{BTreeMap, BTreeSet};

/// A length in mm, rounded to a nanometre of the millimetre so `0.1mm` is `0.1`.
pub(crate) fn mm(metres: f64) -> f64 {
    (metres * 1e12).round() / 1e9
}

/// What a field of an instance holds, if it has the field.
pub(crate) fn domain(model: &Model, inst: InstId, name: &str) -> Option<Domain> {
    match model.member(inst, name)? {
        Member::Field(f) => Some(model.field(f).domain.clone()),
        _ => None,
    }
}

/// A length that must be one value: `None` if the design did not state it.
pub(crate) fn exact(
    model: &Model,
    inst: InstId,
    name: &str,
    errors: &mut Vec<String>,
) -> Option<f64> {
    match domain(model, inst, name)? {
        Domain::Quantity(q) if q.is_point() || (q.hi() - q.lo()).abs() < 1e-12 => Some(mm(q.lo())),
        Domain::Quantity(q) => {
            // A range with an open end names the end it has.
            let end = if q.lo().is_finite() { q.lo() } else { q.hi() };
            errors.push(format!(
                "`{}.{name}` is {q}, a range, and a position, a size or a height is one value: say it with `&= {}mm`",
                model.path_of(inst),
                mm(end)
            ));
            None
        }
        _ => None,
    }
}

/// A length that may be a range: its bottom and its top, in mm. An end that is open
/// (`1mm..`, `..5mm`) is infinite: a caller that needs a number there asks `is_finite`.
fn range(model: &Model, inst: InstId, name: &str) -> Option<(f64, f64)> {
    match domain(model, inst, name)? {
        Domain::Quantity(q) => Some((mm(q.lo()), mm(q.hi()))),
        _ => None,
    }
}

/// `"forbid"` or `"allow"`: whether a keepout forbids what the field names. Unstated is
/// `unstated`: forbidden, except for a keepout that states a height limit, which forbids
/// nothing it does not say.
fn forbids(
    model: &Model,
    inst: InstId,
    name: &str,
    unstated: bool,
    errors: &mut Vec<String>,
) -> bool {
    match domain(model, inst, name) {
        Some(Domain::Text(t)) if t == "forbid" => true,
        Some(Domain::Text(t)) if t == "allow" => false,
        Some(Domain::Text(t)) => {
            errors.push(format!(
                "`{}.{name}` is \"{t}\", which is not \"forbid\" or \"allow\"",
                model.path_of(inst)
            ));
            true
        }
        _ => unstated,
    }
}

/// Every copper layer of a board, as a keepout names them: `top`, `inner1`... and `bottom`.
fn copper_layer_names(copper_layers: u32) -> Vec<String> {
    let mut names = vec!["top".to_string()];
    names.extend((1..=copper_layers.saturating_sub(2)).map(|n| format!("inner{n}")));
    names.push("bottom".to_string());
    names
}

/// The copper layers a keepout's `.layers` names, as `top`, `bottom`, `inner1`...
fn layers_of(
    model: &Model,
    inst: InstId,
    copper_layers: u32,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let available = copper_layer_names(copper_layers);
    let Some(Domain::Text(text)) = domain(model, inst, "layers") else {
        return available;
    };
    let mut found = Vec::new();
    for word in text.split(',').map(str::trim) {
        if word == "all" {
            if text.trim() != "all" {
                errors.push(format!(
                    "`{}.layers` is \"{text}\": \"all\" stands alone",
                    model.path_of(inst)
                ));
            }
            return available;
        }
        if available.iter().any(|a| a == word) {
            if !found.iter().any(|f| f == word) {
                found.push(word.to_string());
            }
        } else {
            errors.push(format!(
                "`{}.layers` names \"{word}\", and this {copper_layers}-layer board has {}",
                model.path_of(inst),
                available
                    .iter()
                    .map(|a| format!("\"{a}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    // In board order, whatever order the design listed them in.
    found.sort_by_key(|f| available.iter().position(|a| a == f));
    found
}

/// The width the rails put on each net: the widest bottom of any `min_track` of a rail with
/// a pin on it.
fn net_widths(model: &Model) -> Vec<(String, f64)> {
    by_net_of_rails(model, "min_track")
}

/// The clearance the rails put on each net: the largest bottom of any `min_clearance` of a
/// rail with a pin on it (issue #758).
fn net_clearances(model: &Model) -> Vec<(String, f64)> {
    by_net_of_rails(model, "min_clearance")
}

/// The nets a `Rail` has a pin on, `pos` or `neg`, sorted by name (issue #1006).
fn rail_nets(model: &Model) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (id, inst) in model.instances() {
        if inst.kind != InstKind::Interface || inst.type_name != "Rail" {
            continue;
        }
        let pins: Vec<InstId> = ["pos", "neg"]
            .iter()
            .filter_map(|n| match model.member(id, n) {
                Some(Member::Inst(p)) => Some(p),
                _ => None,
            })
            .collect();
        for net in model.nets() {
            if net.pins.iter().any(|p| pins.contains(p)) && !found.contains(&net.name) {
                found.push(net.name.clone());
            }
        }
    }
    found.sort();
    found
}

/// The largest bottom of the range `field` of the rails with a pin on each net, by net name,
/// sorted by name: both pins of a rail get it, and a net takes the largest of its rails.
fn by_net_of_rails(model: &Model, field: &str) -> Vec<(String, f64)> {
    let mut widths: Vec<(String, f64)> = Vec::new();
    for (id, inst) in model.instances() {
        if inst.kind != InstKind::Interface {
            continue;
        }
        let Some((lo, _)) = range(model, id, field).filter(|(lo, _)| lo.is_finite()) else {
            continue;
        };
        let pins: Vec<InstId> = ["pos", "neg"]
            .iter()
            .filter_map(|n| match model.member(id, n) {
                Some(Member::Inst(p)) => Some(p),
                _ => None,
            })
            .collect();
        for net in model.nets() {
            if !net.pins.iter().any(|p| pins.contains(p)) {
                continue;
            }
            match widths.iter_mut().find(|(n, _)| *n == net.name) {
                Some((_, w)) => *w = w.max(lo),
                None => widths.push((net.name.clone(), lo)),
            }
        }
    }
    widths.sort_by(|a, b| a.0.cmp(&b.0));
    widths
}

/// A quantity that must be one value, in its base unit (ohms for a resistance, metres for a
/// length): `None` if the design did not state it.
pub(crate) fn point(
    model: &Model,
    inst: InstId,
    name: &str,
    errors: &mut Vec<String>,
) -> Option<f64> {
    match domain(model, inst, name)? {
        Domain::Quantity(q) if q.is_point() || (q.hi() - q.lo()).abs() < 1e-12 => Some(q.lo()),
        Domain::Quantity(q) => {
            errors.push(format!(
                "`{}.{name}` is {q}, a range, and a target impedance is one value",
                model.path_of(inst)
            ));
            None
        }
        _ => None,
    }
}

/// The most a pair's two track lengths may differ by, in mm: the top of the member's `.skew`
/// (issue #1234), offered at `0mm..0.1mm` and narrowed by the board. `None` when the member has
/// no such field or leaves it unset; a top that is open or not above 0 is an error.
fn skew_of(model: &Model, inst: InstId, path: &str, errors: &mut Vec<String>) -> Option<f64> {
    let Domain::Quantity(q) = domain(model, inst, "skew")? else {
        return None;
    };
    let top = q.hi();
    if !top.is_finite() {
        errors.push(format!(
            "`{path}.skew` is {q}, with no top, and a skew limit is the most the two lengths may differ by: say it with `&= 0mm..0.1mm`"
        ));
        return None;
    }
    let limit = mm(top);
    if limit <= 0.0 {
        errors.push(format!(
            "`{path}.skew` is {q}, and no two routed tracks are as long to the nanometre: give it a top above 0, `&= 0mm..0.05mm`"
        ));
        return None;
    }
    Some(limit)
}

/// The impedance the design states for the tracks of nets (issue #1007): each `TrackImpedance`
/// and `PairImpedance`, with the nets its pins are on, in the order of their paths.
fn impedance_targets(model: &Model, errors: &mut Vec<String>) -> Vec<ImpedanceTarget> {
    let mut found = Vec::new();
    let mut members: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| {
            i.kind == InstKind::Interface
                && (i.type_name == "TrackImpedance" || i.type_name == "PairImpedance")
        })
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    members.sort();
    for (path, id) in members {
        let pair = model.instance(id).type_name == "PairImpedance";
        let pins: &[&str] = if pair { &["p", "n"] } else { &["line"] };
        let mut nets = Vec::new();
        for pin in pins {
            let on = match model.member(id, pin) {
                Some(Member::Inst(p)) => model
                    .nets()
                    .iter()
                    .find(|n| n.pins.contains(&p))
                    .map(|n| n.name.clone()),
                _ => None,
            };
            match on {
                Some(net) => nets.push(net),
                None => errors.push(format!(
                    "`{path}.{pin}` is on no net: join it with `~` to the pin or the net the tracks are on"
                )),
            }
        }
        let ohms = point(model, id, "impedance", errors);
        if ohms.is_none()
            && domain(model, id, "impedance").is_none_or(|d| matches!(d, Domain::Unset))
        {
            errors.push(format!(
                "`{path}.impedance` is not stated: say it with `&= 50ohm`"
            ));
        }
        let spacing = if pair {
            let s = point(model, id, "spacing", errors).map(mm);
            if s.is_none()
                && domain(model, id, "spacing").is_none_or(|d| matches!(d, Domain::Unset))
            {
                errors.push(format!(
                    "`{path}.spacing` is not stated: say the space between the two tracks, edge to edge, with `&= 0.15mm`"
                ));
            }
            s
        } else {
            None
        };
        let (Some(ohms), true) = (
            ohms,
            nets.len() == pins.len() && (!pair || spacing.is_some()),
        ) else {
            continue;
        };
        if ohms <= 0.0 {
            errors.push(format!(
                "`{path}.impedance` is {ohms} ohm: a target is above 0"
            ));
            continue;
        }
        if let Some(s) = spacing
            && s <= 0.0
        {
            errors.push(format!(
                "`{path}.spacing` is {s} mm: a pair's tracks are apart"
            ));
            continue;
        }
        if pair && nets[0] == nets[1] {
            errors.push(format!(
                "`{path}` joins both of its pins to the net `{}`: a pair is two nets",
                nets[0]
            ));
            continue;
        }
        let skew = if pair {
            skew_of(model, id, &path, errors)
        } else {
            None
        };
        found.push(ImpedanceTarget {
            path,
            nets,
            ohms,
            spacing,
            skew,
        });
    }
    found
}

/// The std interfaces whose two pins are a diff pair with no impedance (issue #1193), with the
/// names of the pins, the positive first: a `DiffPair` the design states, and a bus whose lines
/// are a pair.
const PAIRED: [(&str, [&str; 2]); 3] = [
    ("DiffPair", ["p", "n"]),
    ("Can", ["canh", "canl"]),
    ("Usb2", ["dp", "dm"]),
];

/// The pairs of nets the design states are diff pairs (issue #1193): each `DiffPair`, and the
/// lines of each `Can` and `Usb2`, with the nets their pins are on and the skew they may have
/// (issue #1234), each pair once, in the order of the paths. Members that state the same pair
/// give it the least of their limits. A `DiffPair` whose pin is on no net, or whose two pins are on one, is an error, as for
/// a `PairImpedance`; a bus with a line on no net (a part's interface the board does not use)
/// states no pair. A net that two pairs give two partners is an error.
fn stated_pairs(model: &Model, errors: &mut Vec<String>) -> Vec<NetPair> {
    let mut members: Vec<(String, InstId, bool, [&str; 2])> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Interface)
        .filter_map(|(id, i)| {
            let (name, pins) = PAIRED.iter().find(|(name, _)| *name == i.type_name)?;
            Some((model.path_of(id), id, *name == "DiffPair", *pins))
        })
        .collect();
    members.sort();
    let net_of = |id: InstId, pin: &str| match model.member(id, pin) {
        Some(Member::Inst(p)) => model
            .nets()
            .iter()
            .find(|n| n.pins.contains(&p))
            .map(|n| n.name.clone()),
        _ => None,
    };
    let mut found: Vec<NetPair> = Vec::new();
    for (path, id, stated, pins) in members {
        let (p, n) = (net_of(id, pins[0]), net_of(id, pins[1]));
        let (Some(p), Some(n)) = (p.clone(), n.clone()) else {
            if stated {
                for (pin, net) in pins.iter().zip([p, n]) {
                    if net.is_none() {
                        errors.push(format!(
                            "`{path}.{pin}` is on no net: join it with `~` to a pin or a net of the pair"
                        ));
                    }
                }
            }
            continue;
        };
        if p == n {
            if stated {
                errors.push(format!(
                    "`{path}` joins both of its pins to the net `{p}`: a pair is two nets"
                ));
            }
            continue;
        }
        let skew = skew_of(model, id, &path, errors);
        let same = |q: &NetPair| (q.p == p && q.n == n) || (q.p == n && q.n == p);
        if let Some(q) = found.iter_mut().find(|q| same(q)) {
            q.skew = match (q.skew, skew) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            continue;
        }
        if let Some(other) = found
            .iter()
            .find(|q| [&q.p, &q.n].iter().any(|x| **x == p || **x == n))
        {
            errors.push(format!(
                "`{path}` makes `{p}` and `{n}` a diff pair, but `{}` already makes `{}` and `{}` one: a net is one track of one pair",
                other.path, other.p, other.n
            ));
            continue;
        }
        found.push(NetPair { path, p, n, skew });
    }
    found
}

/// The groups of nets the design matches in length (issue #1252): each `LengthGroup`, with the
/// nets of its lines in the order of their indices and the top of its `.tolerance`, in the
/// order of the paths. The group has as many lines as the indices the board joins, from
/// `lines[0]` to the highest: an index skipped is a line on no net, an error, as are two lines on
/// one net, a group of fewer than two nets and a tolerance with no top or a top of 0.
fn length_groups(model: &Model, errors: &mut Vec<String>) -> Vec<LengthGroup> {
    let mut members: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Interface && i.type_name == "LengthGroup")
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    members.sort();
    let mut found = Vec::new();
    for (path, id) in members {
        // The lines the statements named, by index; the highest says how many there are.
        let mut lines: Vec<(usize, InstId)> = model
            .instance(id)
            .children
            .iter()
            .filter_map(|(name, m)| {
                let index = name
                    .strip_prefix("lines[")?
                    .strip_suffix(']')?
                    .parse()
                    .ok()?;
                match m {
                    Member::Inst(pin) => Some((index, *pin)),
                    _ => None,
                }
            })
            .collect();
        lines.sort();
        let Some(&(last, _)) = lines.last() else {
            errors.push(format!(
                "`{path}` has no lines: join each net of the group to one, `{path}.lines[0] ~ .u.d0`, `{path}.lines[1] ~ .u.d1`, ..."
            ));
            continue;
        };
        let mut nets: Vec<String> = Vec::new();
        let mut faulty = false;
        for k in 0..=last {
            let net = lines
                .iter()
                .find(|(i, _)| *i == k)
                .and_then(|(_, pin)| model.nets().iter().find(|n| n.pins.contains(pin)))
                .map(|n| n.name.clone());
            let Some(net) = net else {
                errors.push(format!(
                    "`{path}.lines[{k}]` is on no net, and the group has a line for each index up to `[{last}]`: join it with `~` to a net of the group, or number the lines from `[0]` with none skipped"
                ));
                faulty = true;
                continue;
            };
            if let Some(j) = nets.iter().position(|n| *n == net) {
                errors.push(format!(
                    "`{path}.lines[{j}]` and `{path}.lines[{k}]` are both on the net `{net}`: each line of a length group is a net of its own"
                ));
                faulty = true;
                continue;
            }
            nets.push(net);
        }
        if faulty {
            continue;
        }
        if nets.len() < 2 {
            errors.push(format!(
                "`{path}` has one line, on `{}`, and a net is matched in length to other nets: join a line for each net of the group, `{path}.lines[1] ~ ...`",
                nets[0]
            ));
            continue;
        }
        let Some(tolerance) = tolerance_of(model, id, &path, errors) else {
            continue;
        };
        found.push(LengthGroup {
            path,
            nets,
            tolerance,
        });
    }
    found
}

/// The top of a length group's `.tolerance`, in mm (issue #1252): stated, with a top, above 0.
fn tolerance_of(model: &Model, inst: InstId, path: &str, errors: &mut Vec<String>) -> Option<f64> {
    let q = match domain(model, inst, "tolerance") {
        Some(Domain::Quantity(q)) => q,
        _ => {
            errors.push(format!(
                "`{path}.tolerance` is not stated, and it is the most the group's nets may differ by: say it with `{path}.tolerance &= 0mm..0.5mm`"
            ));
            return None;
        }
    };
    let top = q.hi();
    if !top.is_finite() {
        errors.push(format!(
            "`{path}.tolerance` is {q}, with no top, and a tolerance is the most the group's nets may differ by: say it with `&= 0mm..0.5mm`"
        ));
        return None;
    }
    let limit = mm(top);
    if limit <= 0.0 {
        errors.push(format!(
            "`{path}.tolerance` is {q}, and no two routed tracks are as long to the nanometre: give it a top above 0, `&= 0mm..0.5mm`"
        ));
        return None;
    }
    Some(limit)
}

/// The height limit a keepout states, in mm: one value above zero, or none.
fn max_height_of(model: &Model, inst: InstId, path: &str, errors: &mut Vec<String>) -> Option<f64> {
    let limit = exact(model, inst, "max_height", errors)?;
    if limit <= 0.0 {
        errors.push(format!(
            "`{path}.max_height` is {limit} mm, and a part cannot stand under a limit of nothing: forbid parts there with `.parts &= \"forbid\"` instead"
        ));
        return None;
    }
    Some(limit)
}

/// The heights the design states for its parts (`.height`), by path. A part that does
/// not state one is not listed: its height is unknown (ADR 0045, "Height limits").
fn heights(model: &Model, errors: &mut Vec<String>) -> Vec<PartHeight> {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let mut found = Vec::new();
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let Some(height) = exact(model, id, "height", errors) else {
            continue;
        };
        if height < 0.0 {
            errors.push(format!(
                "`{path}.height` is {height} mm, and a part does not stand below the board"
            ));
            continue;
        }
        found.push(PartHeight { path, height });
    }
    found
}

/// How much the design says the bodies of its parts may grow in height over their life
/// (`.height_growth`, issue #1263), by path: a cell or a supercapacitor that swells. A part that
/// states none does not grow and is not listed. A negative growth is an error (a body that
/// shrinks is checked at its stated height), and so is a range: the check needs one number.
fn height_growths(model: &Model, errors: &mut Vec<String>) -> Vec<PartHeightGrowth> {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let mut found = Vec::new();
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let Some(growth) = exact(model, id, "height_growth", errors) else {
            continue;
        };
        if growth < 0.0 {
            errors.push(format!(
                "`{path}.height_growth` is {growth} mm, and a growth does not lower a body: state the height it has at its lowest in `.height` and what it grows by in `.height_growth`"
            ));
            continue;
        }
        found.push(PartHeightGrowth { path, growth });
    }
    found
}

/// One margin for routing (`.routing_margin`, issue #1313) of the part or board `inst`, in mm:
/// `None` when it states none. A margin is one value, zero or more; a range or a negative one is
/// an error, which names the path and the number.
fn margin_of(model: &Model, inst: InstId, errors: &mut Vec<String>) -> Option<f64> {
    let path = model.path_of(inst);
    let path = if path.is_empty() {
        "routing_margin".to_string()
    } else {
        format!("{path}.routing_margin")
    };
    match domain(model, inst, "routing_margin")? {
        Domain::Quantity(q) if q.is_point() || (q.hi() - q.lo()).abs() < 1e-12 => {
            let margin = mm(q.lo());
            if margin < 0.0 {
                errors.push(format!(
                    "`{path}` is {margin} mm, and a margin for routing is zero or more: it is the room kept round a courtyard for tracks and vias"
                ));
                return None;
            }
            Some(margin)
        }
        Domain::Quantity(q) => {
            let end = if q.lo().is_finite() { q.lo() } else { q.hi() };
            errors.push(format!(
                "`{path}` is {q}, a range, and a margin for routing is one value: say it with `&= {}mm`",
                mm(end)
            ));
            None
        }
        _ => None,
    }
}

/// How the tracks of the board turn (issue #1508): its own `.corner`, a member of the enum
/// `std::sources::TrackCorner` the board declares (`.corner: TrackCorner`) and narrows to a
/// variant (`.corner &= TrackCorner::Mitered`); `Rounded`, the default, when it declares none
/// or leaves it unset. A `.corner` of another type is an error that says what to write.
fn board_corner(model: &Model, errors: &mut Vec<String>) -> netsmith_core::TrackCorner {
    use netsmith_check::FieldKind;
    let fix = "a board's `.corner` says how its tracks turn: `import std::sources::TrackCorner`, then `.corner: TrackCorner` and `.corner &= TrackCorner::Mitered`";
    match model.member(model.root, "corner") {
        None => netsmith_core::TrackCorner::Rounded,
        Some(Member::Field(f)) => {
            let field = model.field(f);
            match field.kind {
                FieldKind::Enum(e) if model.enum_info(e).name == "TrackCorner" => {
                    match &field.domain {
                        Domain::Text(v) => {
                            netsmith_core::TrackCorner::of_variant(v).unwrap_or_default()
                        }
                        _ => netsmith_core::TrackCorner::Rounded,
                    }
                }
                _ => {
                    errors.push(format!("`corner` is not a `TrackCorner`: {fix}"));
                    netsmith_core::TrackCorner::Rounded
                }
            }
        }
        Some(_) => {
            errors.push(format!("`corner` is not a `TrackCorner`: {fix}"));
            netsmith_core::TrackCorner::Rounded
        }
    }
}

/// The room for routing each part keeps round its courtyard (`.routing_margin`, issue #1313),
/// by path: the part's own, or the board's for a part that states none. A part whose margin is
/// 0 is not listed, so a board that states none has an empty list.
fn routing_margins(model: &Model, errors: &mut Vec<String>) -> Vec<PartRoutingMargin> {
    let board = margin_of(model, model.root, errors).unwrap_or(0.0);
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let mut found = Vec::new();
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let margin = margin_of(model, id, errors).unwrap_or(board);
        if margin > 0.0 {
            found.push(PartRoutingMargin { path, margin });
        }
    }
    found
}

/// The contacts the parts' `pads` blocks state away from their pads' centres (issue #1321), by
/// path and pad: the rows of a block for a package only for a part in that package. A row of a
/// block for one package wins over a row of the block for every package.
fn pad_contacts(model: &Model) -> Vec<PadContactOffset> {
    let mut found: Vec<PadContactOffset> = Vec::new();
    let mut specific: Vec<(String, String)> = Vec::new();
    for c in &model.pad_contacts {
        if let Some(package) = &c.package
            && text(model, c.part, "package").as_deref() != Some(package.as_str())
        {
            continue;
        }
        let path = model.path_of(c.part);
        let key = (path.clone(), c.pad.clone());
        if let Some(at) = found.iter().position(|f| f.path == key.0 && f.pad == key.1) {
            if c.package.is_none() || specific.contains(&key) {
                continue;
            }
            found.remove(at);
        }
        if c.package.is_some() {
            specific.push(key);
        }
        found.push(PadContactOffset {
            path,
            pad: c.pad.clone(),
            offset: c.offset,
        });
    }
    found.sort_by(|a, b| (&a.path, &a.pad).cmp(&(&b.path, &b.pad)));
    found
}

/// The `soft margin` statements of the physical files (issue 1310), by path, and where each is
/// written, in the same order.
pub(crate) fn soft_margins(model: &Model) -> (Vec<PartSoftMargin>, Vec<(SourceId, Span)>) {
    let mut stated: Vec<(String, f64, SourceId, Span)> = model
        .soft_margins()
        .iter()
        .map(|s| (model.path_of(s.part), s.margin, s.source, s.span))
        .collect();
    stated.sort_by(|a, b| a.0.cmp(&b.0));
    let mut margins = Vec::new();
    let mut sites = Vec::new();
    for (path, margin, source, span) in stated {
        // A margin of 0 asks for nothing.
        if margin > 0.0 {
            margins.push(PartSoftMargin {
                path,
                margin,
                source: String::new(),
            });
            sites.push((source, span));
        }
    }
    (margins, sites)
}

/// The `keep` statements of the board's physical file (issue 1277), with the paths of the parts
/// of each kind, and where each is written, in the same order. A distance of 0 asks for nothing.
pub(crate) fn keep_apart(model: &Model) -> (Vec<KeepApart>, Vec<(SourceId, Span)>) {
    let mut rules = Vec::new();
    let mut sites = Vec::new();
    for k in model.keep_aparts() {
        if k.distance <= 0.0 {
            continue;
        }
        let paths = |parts: &[InstId]| {
            let mut paths: Vec<String> = parts.iter().map(|&p| model.path_of(p)).collect();
            paths.sort();
            paths
        };
        rules.push(KeepApart {
            rule: k.text.clone(),
            kinds: k.kinds.clone(),
            distance: k.distance,
            parts: [paths(&k.parts[0]), paths(&k.parts[1])],
            source: String::new(),
        });
        sites.push((k.source, k.span));
    }
    (rules, sites)
}

/// The standoffs the design states for its parts (`.standoff`, issue #775), by path: how high
/// the underside of the body stands above the board. A part that states none stands on the
/// board and is not listed. A negative standoff is an error, as is one that is not below the
/// part's own stated height: the body would have no thickness.
fn standoffs(model: &Model, errors: &mut Vec<String>) -> Vec<PartStandoff> {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let mut found = Vec::new();
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let Some(standoff) = exact(model, id, "standoff", errors) else {
            continue;
        };
        if standoff < 0.0 {
            errors.push(format!(
                "`{path}.standoff` is {standoff} mm, and a body does not stand below the board"
            ));
            continue;
        }
        // The height is read quietly: `heights` has said what is wrong with it.
        if let Some(Domain::Quantity(q)) = domain(model, id, "height")
            && (q.hi() - q.lo()).abs() < 1e-12
            && standoff >= mm(q.lo()) - 1e-9
        {
            errors.push(format!(
                "`{path}.standoff` is {standoff} mm and `{path}.height` is {} mm: the body stands from its standoff up to its height, so the height is the top of the body, above the standoff",
                mm(q.lo())
            ));
            continue;
        }
        found.push(PartStandoff { path, standoff });
    }
    found
}

/// The package of a hole: the one it states (`.package`), or, for a hole that states a
/// `.diameter`, the package that names that drill (`netsmith_core::drilled_package`), which the
/// mapping answers with a generated footprint. A hole that states both is an error: the stock
/// package already says the drill. A diameter that is a range or not above nothing is an error.
pub(crate) fn hole_package(
    model: &Model,
    inst: InstId,
    stated: Option<String>,
    errors: &mut Vec<String>,
) -> Option<String> {
    let plated = match model.instance(inst).marks.declared_kind {
        Some(PartKind::MountingHole) => false,
        Some(PartKind::PlatedHole) => true,
        _ => return stated,
    };
    let path = model.path_of(inst);
    let Some(diameter) = exact(model, inst, "diameter", errors) else {
        return stated;
    };
    if diameter <= 0.0 {
        errors.push(format!(
            "`{path}.diameter` is {diameter} mm, and a hole is wider than nothing: state the drill, for example `&= 3.2mm`"
        ));
        return stated;
    }
    match stated {
        Some(package) => {
            errors.push(format!(
                "`{path}` states `.package` \"{package}\" and `.diameter` {diameter} mm: the package already says the drill, so state one of them"
            ));
            Some(package)
        }
        None => Some(netsmith_core::drilled_package(diameter, plated)),
    }
}

/// The room each mounting hole that states a `.head_diameter` keeps for its screw head
/// (ADR 0045, C3): a keepout the hole carries, centred on the hole, that forbids tracks, vias,
/// copper and parts on every copper layer, named by the member (`hole.head_diameter`). It is the
/// square that holds the head's circle: the geometry of every check is rectangular, and a
/// square is never smaller than the circle. A head that is not one positive value is an error.
fn heads(model: &Model, copper_layers: u32, errors: &mut Vec<String>) -> Vec<Keepout> {
    let mut holes: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part && i.type_name == "MountingHole")
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    holes.sort();
    let mut found = Vec::new();
    for (path, id) in holes {
        netsmith_core::job::checkpoint();
        let Some(head) = exact(model, id, "head_diameter", errors) else {
            continue;
        };
        if head <= 0.0 {
            errors.push(format!(
                "`{path}.head_diameter` is {head} mm, and a screw head is wider than nothing: leave it out for a hole with no head"
            ));
            continue;
        }
        found.push(Keepout {
            name: format!("{path}.{}", netsmith_core::HEAD_DIAMETER),
            part: Some(path),
            at: Some((-head / 2.0, -head / 2.0)),
            size: (head, head),
            layers: copper_layer_names(copper_layers),
            tracks: true,
            vias: true,
            copper: true,
            parts: true,
            max_height: None,
            on_carrier_face: false,
            polygon: None,
        });
    }
    found
}

/// What a field of text holds when it is one value (`"hide"`), if the design states it.
fn text(model: &Model, inst: InstId, name: &str) -> Option<String> {
    match domain(model, inst, name)? {
        Domain::Text(t) => Some(t),
        _ => None,
    }
}

/// What the silkscreen prints for the parts that do not print their designator, by path
/// (`.silk`, `.silk_text`, stated in the physical file). A part prints a text of its own
/// (`.silk_text`) when it states one; otherwise it takes the first `.silk` that says "show" or
/// "hide" of these, the most specific first: its own (a statement, or the default of its
/// kind), the module it is in, the module that module is in and so on, and the board. A part
/// that none of them says anything of prints its designator and is not listed.
fn silks(model: &Model, errors: &mut Vec<String>) -> Vec<PartSilk> {
    // A `.silk` that is neither "show" nor "hide" is an error wherever it is stated.
    let mut stated: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| matches!(i.kind, InstKind::Part | InstKind::Module | InstKind::Board))
        .map(|(id, i)| {
            let path = model.path_of(id);
            let name = if i.kind == InstKind::Board {
                "the board".to_string()
            } else {
                format!("`{path}`")
            };
            (name, id)
        })
        .collect();
    stated.sort();
    for (name, id) in &stated {
        if let Some(t) = text(model, *id, "silk")
            && t != "show"
            && t != "hide"
        {
            errors.push(format!(
                "{name} has `.silk` \"{t}\", which is not \"show\" or \"hide\": say whether the silkscreen prints designators"
            ));
        }
    }
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let mut found = Vec::new();
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        if let Some(t) = text(model, id, "silk_text") {
            if t.trim().is_empty() {
                errors.push(format!(
                    "`{path}.silk_text` is empty: give the text the silkscreen prints, or hide the designator with `.{path}.silk &= \"hide\"`"
                ));
                continue;
            }
            if text(model, id, "silk").as_deref() == Some("hide") {
                errors.push(format!(
                    "`{path}` hides its silkscreen text with `.silk` and gives it the text \"{t}\" with `.silk_text`: keep one of the two"
                ));
                continue;
            }
            found.push(PartSilk {
                path,
                print: SilkPrint::Text(t),
            });
            continue;
        }
        let mut cur = Some(id);
        while let Some(at) = cur {
            match text(model, at, "silk").as_deref() {
                Some("hide") => {
                    found.push(PartSilk {
                        path,
                        print: SilkPrint::Nothing,
                    });
                    break;
                }
                Some("show") => break,
                _ => cur = model.instance(at).parent,
            }
        }
    }
    found
}

/// How far the pins of the design's parts protrude (`.pin_protrusion`, ADR 0045 section 15),
/// by path, and the statements that state each. A protrusion is one value: a part whose
/// protrusion is only bounded (its kind says its pins protrude at most so far, and the board
/// does not say) has an unknown protrusion and is not listed. A negative one is an error.
pub(crate) fn protrusions(
    model: &Model,
    errors: &mut Vec<String>,
) -> (Vec<PinProtrusion>, Vec<Vec<(SourceId, Span)>>) {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let (mut found, mut sites) = (Vec::new(), Vec::new());
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let Some(Member::Field(field)) = model.member(id, "pin_protrusion") else {
            continue;
        };
        let w = netsmith_solve::window(model, field);
        if w.is_open() || !w.lo.is_finite() || !w.hi.is_finite() || (w.hi - w.lo).abs() >= 1e-12 {
            continue;
        }
        let length = mm(w.lo);
        if length < 0.0 {
            errors.push(format!(
                "`{path}.pin_protrusion` is {length} mm, and a pin does not protrude less than nothing"
            ));
            continue;
        }
        found.push(PinProtrusion {
            path,
            length,
            source: String::new(),
        });
        sites.push(w.sites);
    }
    (found, sites)
}

/// The STEP models the design's parts are drawn from (`.model`, ADR 0108), by path, and the
/// statements that state each file. The offset and the rotation are each one value, zero when
/// unstated. A part that states an offset or a rotation and no file is kept as a model with no
/// file and [`StepModel::placement_only`], for the project's model table to give it its model
/// with these numbers (issue #1005); where the table has no model for it,
/// `netsmith_fabricate::models::locate` says there is nothing to place. An empty file name with
/// a placement is an error.
pub(crate) fn models(
    model: &Model,
    errors: &mut Vec<String>,
) -> (Vec<StepModel>, Vec<Vec<(SourceId, Span)>>) {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let (mut found, mut sites) = (Vec::new(), Vec::new());
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let Some(Member::Inst(m)) = model.member(id, "model") else {
            continue;
        };
        let Some(Member::Field(file_field)) = model.member(m, "file") else {
            continue;
        };
        const PLACEMENT: [&str; 6] = ["x", "y", "z", "rx", "ry", "rz"];
        let file = match &model.field(file_field).domain {
            Domain::Text(file) => file.clone(),
            _ => {
                let mut mask = [false; 6];
                let mut at = Vec::new();
                for (slot, n) in mask.iter_mut().zip(PLACEMENT) {
                    if let Some(Member::Field(f)) = model.member(m, n)
                        && !matches!(model.field(f).domain, Domain::Unset)
                    {
                        *slot = true;
                        for site in &model.field(f).narrowed_at {
                            if !at.contains(site) {
                                at.push(*site);
                            }
                        }
                    }
                }
                if mask.contains(&true) {
                    let (offset, rotation) =
                        placement_of(model, m, &format!("{path}.model"), errors);
                    found.push(StepModel {
                        path,
                        file: String::new(),
                        offset,
                        rotation,
                        source: String::new(),
                        stated_in: Vec::new(),
                        resolved: None,
                        footprint: None,
                        placement_only: Some(mask),
                    });
                    sites.push(at);
                }
                continue;
            }
        };
        // An empty file says the part has no model: it is drawn with its generated shape,
        // and the project's model table gives it none (issue #763).
        if file.trim().is_empty() {
            let stated: Vec<String> = PLACEMENT
                .iter()
                .filter(|n| !matches!(domain(model, m, n), None | Some(Domain::Unset)))
                .map(|n| format!("`{path}.model.{n}`"))
                .collect();
            if !stated.is_empty() {
                errors.push(format!(
                    "`{path}.model.file` is empty, which says `{path}` has no model, and {} {} stated, so there is nothing to place: name the STEP file, or remove the placement",
                    stated.join(", "),
                    if stated.len() == 1 { "is" } else { "are" }
                ));
                continue;
            }
        }
        let (offset, rotation) = if file.trim().is_empty() {
            ([0.0; 3], [0.0; 3])
        } else {
            placement_of(model, m, &format!("{path}.model"), errors)
        };
        found.push(StepModel {
            path,
            file: if file.trim().is_empty() {
                String::new()
            } else {
                file
            },
            offset,
            rotation,
            source: String::new(),
            stated_in: Vec::new(),
            resolved: None,
            footprint: None,
            placement_only: None,
        });
        sites.push(model.field(file_field).narrowed_at.clone());
    }
    (found, sites)
}

/// The offset in mm (`.x`, `.y`, `.z`) and the rotation in degrees (`.rx`, `.ry`, `.rz`) of a
/// `StepModel` or a `CaseModel` (ADR 0108, ADR 0109): each one value, zero when unstated.
/// `path` names the instance in a message.
fn placement_of(
    model: &Model,
    inst: InstId,
    path: &str,
    errors: &mut Vec<String>,
) -> ([f64; 3], [f64; 3]) {
    let mut offset = [0.0; 3];
    for (slot, name) in offset.iter_mut().zip(["x", "y", "z"]) {
        *slot = exact(model, inst, name, errors).unwrap_or(0.0);
    }
    let mut rotation = [0.0; 3];
    for (slot, name) in rotation.iter_mut().zip(["rx", "ry", "rz"]) {
        *slot = match domain(model, inst, name) {
            Some(Domain::Quantity(q)) if (q.hi() - q.lo()).abs() < 1e-12 => q.lo(),
            Some(Domain::Quantity(q)) => {
                errors.push(format!(
                    "`{path}.{name}` is {q}, a range, and a rotation is one value in degrees: say it with `&= {}`",
                    q.lo()
                ));
                0.0
            }
            _ => 0.0,
        };
    }
    (offset, rotation)
}

/// The STEP files of the board's case (`CaseModel` members of the `case { }` section, ADR
/// 0109), by name, and the statements that state each file. A case model is a member of the
/// board; one that names no file, or an empty one, is an error, as there is nothing to place.
pub(crate) fn case_models(
    model: &Model,
    errors: &mut Vec<String>,
) -> (Vec<CaseModel>, Vec<Vec<(SourceId, Span)>>) {
    let mut cases: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Interface && i.type_name == "CaseModel")
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    cases.sort();
    let (mut found, mut sites) = (Vec::new(), Vec::new());
    for (path, id) in cases {
        netsmith_core::job::checkpoint();
        if model.instance(id).parent != Some(model.root) {
            errors.push(format!(
                "`{path}` is a `CaseModel`, and a case is the board's: declare it in the `case {{ }}` section of the board's physical file"
            ));
            continue;
        }
        let Some(Member::Field(file_field)) = model.member(id, "file") else {
            continue;
        };
        let file = match &model.field(file_field).domain {
            Domain::Text(file) if !file.trim().is_empty() => file.clone(),
            Domain::Text(_) => {
                errors.push(format!(
                    "`{path}.file` is empty: name the case's STEP file, relative to the physical file that states it"
                ));
                continue;
            }
            _ => {
                errors.push(format!(
                    "`{path}` is a `CaseModel` and names no file, so there is no case to place: name it with `.file &= \"case/box.step\"`, relative to the physical file"
                ));
                continue;
            }
        };
        let (offset, rotation) = placement_of(model, id, &path, errors);
        let mut figures = netsmith_core::CaseFigures::default();
        for (slot, name) in [
            (&mut figures.clearance, "clearance"),
            (&mut figures.reach, "reach"),
            (&mut figures.boss_gap, "boss_gap"),
        ] {
            match exact(model, id, name, errors) {
                Some(v) if v < 0.0 => errors.push(format!(
                    "`{path}.{name}` is {v}mm, and a gap is not negative: state it with `&= 0mm` or more"
                )),
                Some(v) => *slot = v,
                None => {}
            }
        }
        let checked = match domain(model, id, "check") {
            Some(Domain::Text(t)) if t == "fit" => true,
            Some(Domain::Text(t)) if t == "none" => false,
            Some(Domain::Text(t)) => {
                errors.push(format!(
                    "`{path}.check` is \"{t}\", which is not \"fit\" or \"none\": \"fit\" measures the board against the model, \"none\" only draws it"
                ));
                true
            }
            _ => true,
        };
        found.push(CaseModel {
            name: path,
            file,
            offset,
            rotation,
            figures,
            checked,
            // The board's choice (issue #756): a variant's name, or nothing where it says none.
            color: match domain(model, id, "color") {
                Some(Domain::Text(t)) if !t.is_empty() => Some(t),
                _ => None,
            },
            source: String::new(),
            stated_in: Vec::new(),
            resolved: None,
        });
        sites.push(model.field(file_field).narrowed_at.clone());
    }
    (found, sites)
}

/// The least the process makes, in mm, that a pour's settings are judged against.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Least {
    /// Its space between copper, `.min_clearance`.
    pub clearance: f64,
    /// Its narrowest track, `.min_track`.
    pub track: f64,
}

/// The outer pours of the process: the layers whose pour has a net.
fn pours(model: &Model, nets: &[String], floor: Least, errors: &mut Vec<String>) -> Vec<Pour> {
    let mut found = Vec::new();
    for layer in ["top", "bottom"] {
        let Some(Member::Inst(pour)) = model.member(model.root, "process").and_then(|m| match m {
            Member::Inst(p) => model.member(p, layer),
            _ => None,
        }) else {
            continue;
        };
        let Some(Domain::Text(net)) = domain(model, pour, "net") else {
            continue;
        };
        if !nets.contains(&net) {
            errors.push(format!(
                "`process.{layer}` is a pour on the net `{net}`, but the board has no net of that name (its nets: {})",
                nets.iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            continue;
        }
        // The most space between stitching vias; with no upper limit (`5mm..`) it is no limit.
        let stitch_pitch = range(model, pour, "stitch_pitch")
            .map(|(_, hi)| hi)
            .filter(|hi| hi.is_finite());
        if let Some(pitch) = stitch_pitch
            && pitch <= 0.0
        {
            errors.push(format!(
                "`process.{layer}.stitch_pitch` has a top of {pitch} mm, and the most space between stitching vias must be positive"
            ));
        }
        // The gap and the spokes of a thermal relief: the least the process allows, the bottom
        // of the range; with no lower limit (`..1mm`) it is not stated.
        let mut least = |name: &str, what: &str| {
            let low = range(model, pour, name)
                .map(|(lo, _)| lo)
                .filter(|lo| lo.is_finite());
            if let Some(v) = low
                && v <= 0.0
            {
                errors.push(format!(
                    "`process.{layer}.{name}` has a bottom of {v} mm, and the {what} of a thermal relief must be positive"
                ));
            }
            low
        };
        let thermal_gap = least("thermal_gap", "gap");
        let spoke_width = least("spoke_width", "spoke width");
        // The clearance and the least width of the fill (issue #1084): the bottom of the range,
        // and no less than the process makes (as `routes add-zone` refuses for a hand zone).
        let mut at_least = |name: &str, (floor, what): (f64, &str)| {
            let low = range(model, pour, name)
                .map(|(lo, _)| lo)
                .filter(|lo| lo.is_finite());
            if let Some(v) = low
                && (v <= 0.0 || v < floor - 1e-9)
            {
                errors.push(format!(
                    "`process.{layer}.{name}` has a bottom of {v} mm, under {what} of {floor} mm: raise the bottom of the range"
                ));
            }
            low
        };
        let clearance = at_least(
            "clearance",
            (
                floor.clearance,
                "the process's least space between copper (`.min_clearance`)",
            ),
        );
        let min_width = at_least(
            "min_width",
            (floor.track, "the process's narrowest track (`.min_track`)"),
        );
        let pads = match domain(model, pour, "pads") {
            Some(Domain::Text(variant)) => PadConnection::of_variant(&variant),
            _ => None,
        };
        found.push(Pour {
            layer: layer.to_string(),
            net,
            stitch_pitch,
            thermal_gap,
            spoke_width,
            clearance,
            min_width,
            pads,
        });
    }
    found
}

/// The size of a shape: both `.width` and `.height`, stated.
fn size_of(model: &Model, inst: InstId, errors: &mut Vec<String>) -> Option<(f64, f64)> {
    let stated = |name: &str| matches!(domain(model, inst, name), Some(Domain::Quantity(_)));
    let missing: Vec<&str> = ["width", "height"]
        .into_iter()
        .filter(|n| !stated(n))
        .collect();
    if !missing.is_empty() {
        errors.push(format!(
            "`{}` is a `{}` and has no {}: say how big it is, for example `.{} &= 10mm`",
            model.path_of(inst),
            model.instance(inst).type_name,
            missing.join(" or "),
            missing[0]
        ));
        return None;
    }
    let (w, h) = (
        exact(model, inst, "width", errors)?,
        exact(model, inst, "height", errors)?,
    );
    if w <= 0.0 || h <= 0.0 {
        errors.push(format!(
            "`{}` is {w} by {h} mm, and a shape has a size above zero in both",
            model.path_of(inst)
        ));
        return None;
    }
    Some((w, h))
}

/// The position of a shape: both `.x` and `.y`, or neither (the layout file gives it).
fn position_of(model: &Model, inst: InstId, errors: &mut Vec<String>) -> Option<(f64, f64)> {
    let (x, y) = (
        exact(model, inst, "x", errors),
        exact(model, inst, "y", errors),
    );
    match (x, y) {
        (Some(x), Some(y)) => Some((x, y)),
        (None, None) => None,
        _ => {
            errors.push(format!(
                "`{}` states only one of `.x` and `.y`: state both, or neither to take its place from the layout file",
                model.path_of(inst)
            ));
            None
        }
    }
}

/// The corner radius of a shape, 0 if unstated.
fn corner_radius(
    model: &Model,
    inst: InstId,
    size: Option<(f64, f64)>,
    errors: &mut Vec<String>,
) -> f64 {
    let Some(r) = exact(model, inst, "corner_radius", errors) else {
        return 0.0;
    };
    if r < 0.0 {
        errors.push(format!(
            "`{}.corner_radius` is {r} mm, which is below zero",
            model.path_of(inst)
        ));
    }
    if let Some((w, h)) = size
        && r > w.min(h) / 2.0 + 1e-9
    {
        errors.push(format!(
            "`{}.corner_radius` is {r} mm, more than half of the shape's shorter side ({} mm)",
            model.path_of(inst),
            w.min(h)
        ));
    }
    r
}

fn outline_of(model: &Model, inst: InstId, errors: &mut Vec<String>) -> Outline {
    let unbounded = (0.0, f64::INFINITY);
    if let Some(polygon) = model.polygon_of(inst) {
        return polygon_outline(model, inst, polygon, errors);
    }
    // A size has no negative values, so `..100mm` is from nothing up to 100 mm.
    let size = |name: &str| {
        range(model, inst, name)
            .map(|(lo, hi)| (lo.max(0.0), hi))
            .unwrap_or(unbounded)
    };
    let (width, height) = (size("width"), size("height"));
    let tight = (width.0.is_finite() && width.1.is_finite())
        .then_some(())
        .and((height.0.is_finite() && height.1.is_finite()).then_some((width.1, height.1)));
    let corner_radius = corner_radius(model, inst, tight, errors);
    // A rounded corner has to fit in the smallest the outline may be. (When both sizes are
    // limited, `corner_radius` has already compared the radius to the shorter side.)
    for (name, (_, hi)) in [("width", width), ("height", height)] {
        if tight.is_none() && hi < 2.0 * corner_radius - 1e-9 {
            errors.push(format!(
                "`outline.{name}` allows at most {hi} mm and the corner radius {corner_radius} mm needs {} mm",
                2.0 * corner_radius
            ));
        }
    }
    Outline {
        width,
        height,
        corner_radius,
        polygon: None,
    }
}

/// An outline stated as a `polygon` (issue #57): its corners with the fillets made arcs, and
/// its box as the width and height. The polygon says the size and the corners, so `.width`,
/// `.height` and `.corner_radius` stated beside it are refused, each naming the polygon.
fn polygon_outline(
    model: &Model,
    inst: InstId,
    polygon: &netsmith_check::OutlinePolygon,
    errors: &mut Vec<String>,
) -> Outline {
    let path = model.path_of(inst);
    for name in ["width", "height", "corner_radius"] {
        if matches!(domain(model, inst, name), Some(Domain::Quantity(_))) {
            errors.push(format!(
                "`{path}.{name}` is stated beside the `polygon` of `{path}`: the polygon is the whole edge, its corners give the size and the roundings, so leave `.{name}` out"
            ));
        }
    }
    let vertices = match crate::polygon::vertices(&path, &polygon.corners) {
        Ok(v) => v,
        Err(found) => {
            errors.extend(found);
            Vec::new()
        }
    };
    let (w, h) = if vertices.is_empty() {
        (0.0, 0.0)
    } else {
        crate::polygon::size(&vertices)
    };
    Outline {
        width: (w, w),
        height: (h, h),
        corner_radius: 0.0,
        polygon: (!vertices.is_empty()).then_some(vertices),
    }
}

/// The `Label` parts of the model: their text and text height.
fn labels(model: &Model, least_text: f64, errors: &mut Vec<String>) -> Vec<Label> {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part && i.type_name == "Label")
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let mut found = Vec::new();
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let text = match domain(model, id, "text") {
            Some(Domain::Text(t)) if !t.is_empty() => t,
            _ => {
                errors.push(format!(
                    "`{path}` is a `Label` and has no text: say what it prints, for example `.text &= \"REV A\"`"
                ));
                continue;
            }
        };
        let height = range(model, id, "text_height")
            .map(|(lo, _)| lo)
            .filter(|lo| lo.is_finite());
        if let Some(h) = height
            && h < least_text - 1e-9
        {
            errors.push(format!(
                "`{path}.text_height` is {h} mm, under the process's least text height of {least_text} mm"
            ));
        }
        found.push(Label {
            path,
            text,
            text_height: height,
        });
    }
    found
}

/// The `Logo` parts of the model: their file, size and layer, and the lines that state the
/// file (in the order of the logos, for the sources the caller names). `least_text` is the
/// process's smallest text, the least size on the silkscreen, and `least_track` its narrowest
/// track, the least size in copper.
pub(crate) fn logos(
    model: &Model,
    least_text: f64,
    least_track: f64,
    errors: &mut Vec<String>,
) -> (Vec<Logo>, Vec<Vec<(SourceId, Span)>>) {
    let mut parts: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Part && i.type_name == "Logo")
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    parts.sort();
    let (mut found, mut sites) = (Vec::new(), Vec::new());
    for (path, id) in parts {
        netsmith_core::job::checkpoint();
        let Some(Member::Field(file_field)) = model.member(id, "file") else {
            continue;
        };
        let file = match &model.field(file_field).domain {
            Domain::Text(file) if !file.trim().is_empty() => file.clone(),
            Domain::Text(_) => {
                errors.push(format!(
                    "`{path}.file` is empty: name the logo's SVG or DXF file, relative to the file that states it"
                ));
                continue;
            }
            _ => {
                errors.push(format!(
                    "`{path}` is a `Logo` and names no file, so there is nothing to print: name it with `.file &= \"logo.svg\"`, relative to the file that states it"
                ));
                continue;
            }
        };
        let layer = match domain(model, id, "layer") {
            Some(Domain::Text(t)) => match LogoLayer::from_word(&t) {
                Some(layer) => layer,
                None => {
                    errors.push(format!(
                        "`{path}.layer` is \"{t}\", which is not \"silkscreen\" or \"copper\": say where the logo is drawn"
                    ));
                    continue;
                }
            },
            _ => LogoLayer::Silkscreen,
        };
        let (least, what) = match layer {
            LogoLayer::Silkscreen => (least_text, "text height"),
            LogoLayer::Copper => (least_track, "track"),
        };
        let size = match range(model, id, "size").map(|(lo, _)| lo) {
            Some(lo) if lo.is_finite() => lo,
            _ => {
                errors.push(format!(
                    "`{path}` is a `Logo` and states no size: say how long the longer side of the drawing is, for example `.size &= 10mm`"
                ));
                continue;
            }
        };
        if size < least - 1e-9 {
            errors.push(format!(
                "`{path}.size` is {size} mm, under the process's least {what} of {least} mm, which is the smallest {} that is legible",
                match layer {
                    LogoLayer::Silkscreen => "mark on the silkscreen",
                    LogoLayer::Copper => "mark in copper",
                }
            ));
        }
        found.push(Logo {
            path,
            file,
            size,
            layer,
            source: String::new(),
            stated_in: Vec::new(),
            outlines: Vec::new(),
        });
        sites.push(model.field(file_field).narrowed_at.clone());
    }
    (found, sites)
}

/// Read every board feature of the model. `nets` are the board's net names, `layers` the
/// copper layers of its process (2 when it has none), `least_text` its smallest text and
/// `least` its least clearance and track.
pub(crate) fn features_of(
    model: &Model,
    nets: &[String],
    layers: u32,
    least_text: f64,
    least: Least,
    errors: &mut Vec<String>,
) -> Features {
    let rails = rail_nets(model);
    let track_paths = crate::track_path::track_paths(model, &rails, errors);
    let mut impedance_targets = impedance_targets(model, errors);
    crate::track_path::path_targets(&track_paths, &mut impedance_targets, errors);
    let mut features = Features {
        net_widths: net_widths(model),
        net_clearances: net_clearances(model),
        rail_nets: rails,
        impedance_targets,
        track_paths,
        pairs: stated_pairs(model, errors),
        length_groups: length_groups(model, errors),
        pours: pours(model, nets, least, errors),
        labels: labels(model, least_text, errors),
        heights: heights(model, errors),
        standoffs: standoffs(model, errors),
        pad_contacts: pad_contacts(model),
        height_growths: height_growths(model, errors),
        routing_margins: routing_margins(model, errors),
        silks: silks(model, errors),
        corner: board_corner(model, errors),
        ..Features::default()
    };

    let mut instances: Vec<(String, InstId)> = model
        .instances()
        .filter(|(_, i)| i.kind == InstKind::Interface)
        .map(|(id, _)| (model.path_of(id), id))
        .collect();
    instances.sort();
    for (path, id) in instances {
        let parent = model.instance(id).parent;
        let on_board = parent == Some(model.root);
        let owner = model.owner_of(id);
        match model.instance(id).type_name.as_str() {
            "Outline" => {
                if !(on_board && path == "outline") {
                    errors.push(format!(
                        "`{path}` is an `Outline`, and the board's outline is its member `.outline`"
                    ));
                } else {
                    features.outline = Some(outline_of(model, id, errors));
                }
            }
            "Cutout" => {
                if !on_board {
                    errors.push(format!("`{path}` is a `Cutout`, and only a board cuts holes in itself: make it a member of the board"));
                    continue;
                }
                let size = size_of(model, id, errors);
                let at = position_of(model, id, errors);
                let radius = corner_radius(model, id, size, errors);
                if let Some(size) = size {
                    features.cutouts.push(Cutout {
                        name: path,
                        at,
                        size,
                        corner_radius: radius,
                    });
                }
            }
            "Keepout" => {
                let part = match owner {
                    Some(o) if o == model.root => None,
                    Some(o) if model.instance(o).kind == InstKind::Part => Some(model.path_of(o)),
                    _ => {
                        errors.push(format!("`{path}` is a `Keepout`, and it belongs to a board or to a part, which are the things that have a place"));
                        continue;
                    }
                };
                let size = size_of(model, id, errors);
                let at = position_of(model, id, errors);
                if part.is_some() && at.is_none() && size.is_some() {
                    errors.push(format!(
                        "`{path}` is a keepout of a part and has no `.x` and `.y`: say where it is in the part's own frame"
                    ));
                }
                let layer_list = layers_of(model, id, layers, errors);
                let max_height = max_height_of(model, id, &path, errors);
                if max_height.is_some() && !layer_list.iter().any(|l| l == "top" || l == "bottom") {
                    errors.push(format!(
                        "`{path}` states `.max_height` and its `.layers` name neither \"top\" nor \"bottom\", the faces a part stands on, so it limits nothing"
                    ));
                }
                let unstated = max_height.is_none();
                let flags = [
                    forbids(model, id, "tracks", unstated, errors),
                    forbids(model, id, "vias", unstated, errors),
                    forbids(model, id, "copper", unstated, errors),
                    forbids(model, id, "parts", unstated, errors),
                ];
                if matches!(domain(model, id, "parts"), Some(Domain::Text(t)) if t == "forbid")
                    && !layer_list.iter().any(|l| l == "top" || l == "bottom")
                {
                    errors.push(format!(
                        "`{path}.parts` is \"forbid\" and its `.layers` name neither \"top\" nor \"bottom\", the faces a part stands on, so it keeps no part out"
                    ));
                }
                if flags == [false; 4] && max_height.is_none() {
                    errors.push(format!(
                        "`{path}` allows tracks, vias, copper and parts, and forbids nothing"
                    ));
                }
                if let Some(size) = size {
                    features.keepouts.push(Keepout {
                        name: path,
                        part,
                        at,
                        size,
                        layers: layer_list,
                        tracks: flags[0],
                        vias: flags[1],
                        copper: flags[2],
                        parts: flags[3],
                        max_height,
                        on_carrier_face: false,
                        polygon: None,
                    });
                }
            }
            "UndersideKeepout" => {
                if let Some(k) = underside_keepout(model, id, &path, errors) {
                    features.keepouts.push(k);
                }
            }
            _ => {}
        }
    }
    features.keepouts.extend(heads(model, layers, errors));
    features
}

/// A part's `.underside_keepout` (issue #1335): the area under its body, in its own frame, and
/// the tallest a part may stand there, as a keepout the part carries that limits only height, on
/// the face the part is on wherever the placer puts it. It is a rectangle (`.x`, `.y`,
/// `.width`, `.height`) or a `polygon` of straight edges, never both; `.max_height` is one
/// length above zero, the depth under the body there, to which `.solder_allowance` is added and
/// from which `.margin` is taken (issue #1726), and what is left is the limit. It is a part's
/// member named `underside_keepout`, or `underside_keepout_` and a word for each more area
/// (issue #1726), and anything else is an error that says so.
fn underside_keepout(
    model: &Model,
    id: InstId,
    path: &str,
    errors: &mut Vec<String>,
) -> Option<Keepout> {
    let parent = model.instance(id).parent;
    let part = parent.filter(|p| model.instance(*p).kind == InstKind::Part);
    let Some(part) = part.filter(|_| is_underside_member(&model.instance(id).name)) else {
        errors.push(format!(
            "`{path}` is an `UndersideKeepout`, and it is the area under a part's body: declare it in the part as its member `.{UNDERSIDE_KEEPOUT}`, or `.{UNDERSIDE_KEEPOUT}_` and a word (`.{UNDERSIDE_KEEPOUT}_sim`) for each more area with its own depth (issues #1335, #1726)"
        ));
        return None;
    };
    let Some(depth) = exact(model, id, "max_height", errors) else {
        errors.push(format!(
            "`{path}` states no `.max_height`: say how tall a part may stand under the body, for example `.max_height &= 0.5mm`"
        ));
        return None;
    };
    // The solder under the part's own pads lifts its body by `.solder_allowance`, and
    // `.margin` is kept clear under it (issue #1726): a part under it stands at most the depth,
    // plus the one, less the other.
    let mut extra = |name: &str| -> Option<f64> {
        let v = exact(model, id, name, errors).unwrap_or(0.0);
        if v < 0.0 {
            errors.push(format!(
                "`{path}.{name}` is {v} mm, and it is a length of zero or more: leave it out for none"
            ));
            return None;
        }
        Some(v)
    };
    let (allowance, margin) = (extra("solder_allowance")?, extra("margin")?);
    let limit = depth + allowance - margin;
    if depth <= 0.0 || limit <= 1e-9 {
        let what = if allowance > 0.0 || margin > 0.0 {
            format!(
                "is {depth} mm, which with its {allowance} mm `.solder_allowance` and less its {margin} mm `.margin` leaves {} mm,",
                (limit * 1e6).round() / 1e6
            )
        } else {
            format!("is {depth} mm,")
        };
        errors.push(format!(
            "`{path}.max_height` {what} and a part cannot stand under a limit of nothing: give the figure the part's maker allows under its body"
        ));
        return None;
    }
    let stated: Vec<&str> = ["x", "y", "width", "height"]
        .into_iter()
        .filter(|n| matches!(domain(model, id, n), Some(Domain::Quantity(_))))
        .collect();
    let (at, size, polygon) = match model.polygon_of(id) {
        Some(polygon) => {
            if !stated.is_empty() {
                let list: Vec<String> = stated.iter().map(|n| format!("`.{n}`")).collect();
                errors.push(format!(
                    "`{path}` has a `polygon` and states {}: the polygon is the area, so leave them out",
                    list.join(", ")
                ));
                return None;
            }
            let points: Vec<(f64, f64)> = polygon.corners.iter().map(|c| c.at).collect();
            let (lo, hi) = points.iter().fold(
                (
                    (f64::INFINITY, f64::INFINITY),
                    (f64::NEG_INFINITY, f64::NEG_INFINITY),
                ),
                |(lo, hi), p| {
                    (
                        (lo.0.min(p.0), lo.1.min(p.1)),
                        (hi.0.max(p.0), hi.1.max(p.1)),
                    )
                },
            );
            if hi.0 - lo.0 <= 0.0 || hi.1 - lo.1 <= 0.0 {
                errors.push(format!(
                    "`{path}`'s `polygon` has its corners on one line, and an area has a width and a height"
                ));
                return None;
            }
            (lo, (hi.0 - lo.0, hi.1 - lo.1), Some(points))
        }
        None => {
            let size = size_of(model, id, errors)?;
            let Some(at) = position_of(model, id, errors) else {
                errors.push(format!(
                    "`{path}` has no `.x` and `.y`: say where the body's area is in the part's own frame, or give it as a `polygon`"
                ));
                return None;
            };
            (at, size, None)
        }
    };
    Some(Keepout {
        name: path.to_string(),
        part: Some(model.path_of(part)),
        at: Some(at),
        size,
        layers: vec!["top".to_string()],
        tracks: false,
        vias: false,
        copper: false,
        parts: false,
        max_height: Some((limit * 1e6).round() / 1e6),
        on_carrier_face: true,
        polygon,
    })
}

/// Where each requirement of a [`Placement`] is stated: the placement's index in
/// [`Features::constraints`], the name of the field (`x`, `rotation`, `side`...), and the
/// statements that narrow it.
pub type Sites = Vec<(usize, String, Vec<(SourceId, Span)>)>;

/// The requirements the design puts on where its parts and modules go (ADR 0045): the
/// narrowed fields of every `.place`, by the path of the part or module that has it.
pub(crate) fn placements(model: &Model, errors: &mut Vec<String>) -> (Vec<Placement>, Sites) {
    let mut owners: Vec<(String, InstId, InstId)> = model
        .instances()
        .filter(|(id, i)| {
            i.kind == InstKind::Interface
                && i.type_name == "Place"
                && model.instance(*id).parent.is_some()
        })
        .filter_map(|(id, _)| {
            let owner = model.instance(id).parent?;
            matches!(
                model.instance(owner).kind,
                InstKind::Part | InstKind::Module
            )
            .then(|| (model.path_of(owner), owner, id))
        })
        .collect();
    owners.sort();
    let mut found = Vec::new();
    let mut sites: Sites = Vec::new();
    for (path, owner, place) in owners {
        let module = model.instance(owner).kind == InstKind::Module;
        let mut bounds = Vec::new();
        let mut spots: Vec<(String, Vec<(SourceId, Span)>)> = Vec::new();
        for field in PlaceField::ALL {
            let Some(Member::Field(id)) = model.member(place, field.word()) else {
                continue;
            };
            let w = netsmith_solve::window(model, id);
            if !w.open_outline.is_empty() {
                errors.push(format!(
                    "`{path}.place.{}` is measured from the outline's top left corner, and {} does not state one size, so the board has no fixed outline; give `{}` a single value (`&= 30mm`), or state the position without it",
                    field.word(),
                    w.open_outline
                        .iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(" and "),
                    w.open_outline.join("` and `"),
                ));
                continue;
            }
            if w.is_open() {
                continue;
            }
            // Lengths are metres in the model and millimetres here.
            let scale = if field == PlaceField::Rotation {
                1.0
            } else {
                1e3
            };
            let mm = |v: f64| {
                if v.is_finite() {
                    (v * scale * 1e9).round() / 1e9
                } else {
                    v
                }
            };
            let (lo, hi) = (mm(w.lo), mm(w.hi));
            bounds.push(PlaceBound {
                field,
                lo,
                hi,
                source: String::new(),
            });
            spots.push((field.word().to_string(), w.sites));
        }
        let mut side = None;
        // A module's face is stated on each of its parts (ADR 0048): read it there.
        if !module
            && let Some(Member::Field(id)) = model.member(place, "side")
            && let Domain::Text(t) = &model.field(id).domain
        {
            if t != "top" && t != "bottom" {
                errors.push(format!(
                    "`{path}.place.side` is \"{t}\", which is not \"top\" or \"bottom\""
                ));
            }
            side = Some(t.clone());
            spots.push(("side".to_string(), model.field(id).narrowed_at.clone()));
        }
        let turn_step = if module {
            None
        } else {
            turn_step(model, place, &path, errors)
        };
        if bounds.is_empty() && side.is_none() && turn_step.is_none() {
            continue;
        }
        let index = found.len();
        found.push(Placement {
            path,
            module,
            bounds,
            side,
            side_source: String::new(),
            turn_step,
        });
        sites.extend(spots.into_iter().map(|(f, s)| (index, f, s)));
    }
    (found, sites)
}

/// The steps a part may be turned by (issue #1046): 90 degrees, the default, or 45, which
/// lets the placer try the turns between the right angles too.
const TURN_STEPS: [f64; 2] = [90.0, 45.0];

/// The step the part's `.place.turn_step` states, or `None` when it states none or states the
/// default, 90 degrees (so a design that says 90 is written as one that says nothing). A
/// window that is not one value, or a value other than 45 or 90, is an error.
fn turn_step(model: &Model, place: InstId, path: &str, errors: &mut Vec<String>) -> Option<f64> {
    let Some(Member::Field(id)) = model.member(place, "turn_step") else {
        return None;
    };
    let w = netsmith_solve::window(model, id);
    if w.is_open() {
        return None;
    }
    let step = (w.lo == w.hi).then_some(w.lo);
    match step.filter(|s| TURN_STEPS.iter().any(|t| (t - s).abs() < 1e-9)) {
        Some(s) if s < 90.0 => Some(45.0),
        Some(_) => None,
        None => {
            let n = |v: f64| format!("{}", (v * 1e6).round() / 1e6);
            let said = match (w.lo == w.hi, w.lo.is_finite(), w.hi.is_finite()) {
                (true, _, _) => n(w.lo),
                (false, true, true) => format!("{}..{}", n(w.lo), n(w.hi)),
                (false, true, false) => format!("at least {}", n(w.lo)),
                _ => format!("at most {}", n(w.hi)),
            };
            errors.push(format!(
                "`{path}.place.turn_step` is {said}, and the placer turns a part by steps of 90 or 45 degrees; state one of them (`.place.turn_step &= 45`)"
            ));
            None
        }
    }
}

/// The paths of the parts a bank stands for (ADR 0052): `path[0]`, `path[1]`, ... for a bank
/// of two or more, written as the members of `N x Kind` are (ADR 0119). A part that is not a
/// bank, or a bank of one, is just `path`.
fn members(path: &str, banks: &BTreeMap<String, usize>) -> Vec<String> {
    let n = banks.get(path).copied().unwrap_or(1);
    (0..n)
        .map(|k| crate::bank_member_path(path, k, n))
        .collect()
}

/// Make every requirement the design states on the path of a bank hold for each capacitor of
/// it (ADR 0052). The design stage makes one part of the design for each, with a path of its own
/// (`stage.output_cap[1]`), and a requirement that named only the first would leave the others
/// to sit anywhere with nothing said. So a placement (`.place`), a height and a protrusion
/// become one for each capacitor, and a relation between two places becomes one for each pair
/// of capacitors of its two ends. The sites that say where each is stated are copied with it.
/// A note says what was done, once for each statement.
///
/// The choice is every capacitor, not the first (a choice of an agent, for the owner to
/// change). A distance from "the output capacitor" to the inductor is a statement about the
/// bank as a whole, and a bank with only its first capacitor near the inductor would meet the
/// sentence in the file and not its purpose. The cost is that a bank of eight with a tight
/// window may be unplaceable where the first alone was (not tried: the placer reports an unmet
/// requirement for each part it concerns). Rejected: a note that the later capacitors are not
/// covered, which would leave the defect in place with a warning.
#[allow(clippy::too_many_arguments)]
pub(crate) fn expand_banks(
    features: &mut Features,
    place_sites: &mut Sites,
    offset_sites: &mut Vec<(SourceId, Span)>,
    soft_margin_sites: &mut Vec<(SourceId, Span)>,
    protrusion_sites: &mut Vec<Vec<(SourceId, Span)>>,
    model_sites: &mut Vec<Vec<(SourceId, Span)>>,
    banks: &BTreeMap<String, usize>,
    notes: &mut Vec<String>,
) {
    if banks.is_empty() {
        return;
    }
    let mut said: BTreeSet<String> = BTreeSet::new();
    let mut say = |notes: &mut Vec<String>, what: String| {
        if said.insert(what.clone()) {
            notes.push(what);
        }
    };

    let old = std::mem::take(&mut features.constraints);
    let old_sites = std::mem::take(place_sites);
    for (i, p) in old.into_iter().enumerate() {
        let own: Vec<_> = old_sites.iter().filter(|s| s.0 == i).collect();
        let paths = if p.module {
            vec![p.path.clone()]
        } else {
            members(&p.path, banks)
        };
        if paths.len() > 1 {
            say(
                notes,
                format!(
                    "`{}` is a bank of {} capacitors: what `{}.place` requires holds for each of them (`{}`)",
                    p.path,
                    paths.len(),
                    p.path,
                    paths.join("`, `")
                ),
            );
        }
        for path in paths {
            let index = features.constraints.len();
            place_sites.extend(own.iter().map(|(_, f, s)| (index, f.clone(), s.clone())));
            features.constraints.push(Placement { path, ..p.clone() });
        }
    }

    let (old, old_sites) = (
        std::mem::take(&mut features.offsets),
        std::mem::take(offset_sites),
    );
    for (o, site) in old.into_iter().zip(old_sites) {
        let (a_paths, b_paths) = (members(&o.a.path, banks), members(&o.b.path, banks));
        if a_paths.len() * b_paths.len() > 1 {
            say(
                notes,
                format!(
                    "`{}.place.{}` and `{}.place.{}` are related, and {} a bank (ADR 0052): the relation holds for each pair of capacitors ({} pairs)",
                    o.b.path,
                    o.b.field.word(),
                    o.a.path,
                    o.a.field.word(),
                    match (a_paths.len() > 1, b_paths.len() > 1) {
                        (true, true) => "both are",
                        (true, false) => "`a` is",
                        _ => "`b` is",
                    },
                    a_paths.len() * b_paths.len()
                ),
            );
        }
        for b in &b_paths {
            for a in &a_paths {
                features.offsets.push(Offset {
                    a: OffsetEnd {
                        path: a.clone(),
                        ..o.a.clone()
                    },
                    b: OffsetEnd {
                        path: b.clone(),
                        ..o.b.clone()
                    },
                    ..o.clone()
                });
                offset_sites.push(site);
            }
        }
    }

    let old = std::mem::take(&mut features.heights);
    for h in old {
        for path in members(&h.path, banks) {
            features.heights.push(PartHeight { path, ..h.clone() });
        }
    }
    let old = std::mem::take(&mut features.standoffs);
    for s in old {
        for path in members(&s.path, banks) {
            features.standoffs.push(PartStandoff { path, ..s.clone() });
        }
    }
    let old = std::mem::take(&mut features.pad_contacts);
    for c in old {
        for path in members(&c.path, banks) {
            features
                .pad_contacts
                .push(PadContactOffset { path, ..c.clone() });
        }
    }
    let old = std::mem::take(&mut features.height_growths);
    for g in old {
        for path in members(&g.path, banks) {
            features
                .height_growths
                .push(PartHeightGrowth { path, ..g.clone() });
        }
    }
    let old = std::mem::take(&mut features.routing_margins);
    for m in old {
        for path in members(&m.path, banks) {
            features
                .routing_margins
                .push(PartRoutingMargin { path, ..m.clone() });
        }
    }
    let (old, old_sites) = (
        std::mem::take(&mut features.soft_margins),
        std::mem::take(soft_margin_sites),
    );
    for (m, site) in old.into_iter().zip(old_sites) {
        for path in members(&m.path, banks) {
            features
                .soft_margins
                .push(PartSoftMargin { path, ..m.clone() });
            soft_margin_sites.push(site);
        }
    }
    // A bank of a kind is each of its capacitors (issue 1277).
    for rule in &mut features.keep_apart {
        for side in &mut rule.parts {
            *side = side.iter().flat_map(|p| members(p, banks)).collect();
        }
    }
    let old = std::mem::take(&mut features.silks);
    for s in old {
        for path in members(&s.path, banks) {
            features.silks.push(PartSilk { path, ..s.clone() });
        }
    }
    let (old, old_sites) = (
        std::mem::take(&mut features.protrusions),
        std::mem::take(protrusion_sites),
    );
    for (p, site) in old.into_iter().zip(old_sites) {
        for path in members(&p.path, banks) {
            features
                .protrusions
                .push(PinProtrusion { path, ..p.clone() });
            protrusion_sites.push(site.clone());
        }
    }
    let (old, old_sites) = (
        std::mem::take(&mut features.models),
        std::mem::take(model_sites),
    );
    for (m, site) in old.into_iter().zip(old_sites) {
        for path in members(&m.path, banks) {
            features.models.push(StepModel { path, ..m.clone() });
            model_sites.push(site.clone());
        }
    }
}

/// The relations between the places of two parts (ADR 0045, section 3), and where the design
/// states each: `.b.place.x - .a.place.x == 17.5mm +/- 0.05mm` is an offset of `b` from `a`
/// along x. Which relations those are is [`netsmith_solve::offsets`]'s; this puts the parts
/// by path and the window in millimetres. A window no position can meet is an error.
pub(crate) fn offsets(
    model: &Model,
    errors: &mut Vec<String>,
) -> (Vec<Offset>, Vec<(SourceId, Span)>) {
    let mut found = Vec::new();
    let mut sites = Vec::new();
    for o in netsmith_solve::offsets(model) {
        let end = |f: netsmith_check::FieldId| {
            let place = model.field(f).owner;
            let part = model.instance(place).parent?;
            Some(OffsetEnd {
                path: model.path_of(part),
                field: PlaceField::from_word(&model.field(f).name)?,
            })
        };
        let (Some(a), Some(b)) = (end(o.a), end(o.b)) else {
            continue;
        };
        let to_mm = |v: f64| if v.is_finite() { mm(v) } else { v };
        let (lo, hi) = (to_mm(o.lo), to_mm(o.hi));
        let r = &model.relations()[o.relation];
        if lo > hi + 1e-9 {
            errors.push(format!(
                "`{}.place.{}` minus `{}.place.{}` cannot be held: `{} {} {}` leaves it at least {} mm and at most {} mm",
                b.path,
                b.field.word(),
                a.path,
                a.field.word(),
                model.show_expr(&r.lhs),
                r.op.symbol(),
                model.show_expr(&r.rhs),
                show(lo),
                show(hi)
            ));
            continue;
        }
        found.push(Offset {
            a,
            b,
            lo,
            hi,
            source: String::new(),
        });
        sites.push((r.source, r.span));
    }
    (found, sites)
}

fn show(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else if v < 0.0 {
        "no least".to_string()
    } else {
        "no most".to_string()
    }
}

/// What the parts' `layout` blocks state (ADR 0030, issues #829 and #994).
#[derive(Debug, Default)]
pub(crate) struct PartLayout {
    /// The guidelines, by the path of the part, with its pins named as its pin table names them
    /// (`vin.pos`), sorted by part and name.
    pub(crate) guidelines: Vec<netsmith_core::LayoutGuideline>,
    /// The `keepout` statements, as keepouts the parts carry (named `part.name`).
    pub(crate) keepouts: Vec<Keepout>,
    /// The least width of the tracks of a net that a `route` statement asks for, by net name.
    pub(crate) widths: Vec<(String, f64)>,
}

/// The guidelines of the parts' `layout` blocks. A guideline of a `layout "PACKAGE"` block is
/// kept only for a part whose `.package` is that package, and one of a `layout "MPN" for ...`
/// block only for a part whose solver pick is the row with that manufacturer's number.
pub(crate) fn layout(
    model: &Model,
    picks: &[netsmith_solve::Pick],
    copper_layers: u32,
) -> PartLayout {
    let mut found = PartLayout::default();
    for l in &model.layout {
        if let Some(package) = &l.package
            && text(model, l.part, "package").as_deref() != Some(package.as_str())
        {
            continue;
        }
        if let Some(mpn) = &l.mpn
            && !picks
                .iter()
                .any(|p| p.part == l.part && p.mpn.as_deref() == Some(mpn.as_str()))
        {
            continue;
        }
        let pin = |p| model.path_below(p, l.part);
        let part = model.path_of(l.part);
        let near = |s: netsmith_check::NearSelect| match s {
            netsmith_check::NearSelect::Bridging(a, b) => netsmith_core::NearSelect::Bridging {
                a: pin(a),
                b: pin(b),
            },
            netsmith_check::NearSelect::On { pin: p, kind } => {
                netsmith_core::NearSelect::On { pin: pin(p), kind }
            }
        };
        let rule = match l.rule {
            GuidelineRule::Near { select, to, within } => netsmith_core::LayoutRule::Near {
                select: near(select),
                to: pin(to),
                within,
            },
            GuidelineRule::Away {
                select,
                from,
                beyond,
            } => netsmith_core::LayoutRule::Away {
                select: near(select),
                from: pin(from),
                beyond,
            },
            GuidelineRule::Loop { a, b, within } => netsmith_core::LayoutRule::Loop {
                a: pin(a),
                b: pin(b),
                within,
            },
            GuidelineRule::Keepout {
                at,
                size,
                tracks,
                vias,
                copper,
                parts,
            } => {
                found.keepouts.push(Keepout {
                    name: format!("{part}.{}", l.name),
                    part: Some(part),
                    at: Some(at),
                    size,
                    layers: copper_layer_names(copper_layers),
                    tracks,
                    vias,
                    copper,
                    parts,
                    max_height: None,
                    on_carrier_face: false,
                    polygon: None,
                });
                continue;
            }
            GuidelineRule::Edge { pin: p, within } => netsmith_core::LayoutRule::Edge {
                pin: pin(p),
                within,
            },
            GuidelineRule::Vias { pin: p, count } => {
                netsmith_core::LayoutRule::Vias { pin: pin(p), count }
            }
            GuidelineRule::Route {
                pin: p,
                width,
                length,
            } => {
                if let Some(w) = width
                    && let Some(net) = model.nets().iter().find(|n| n.pins.contains(&p))
                {
                    match found.widths.iter_mut().find(|(n, _)| *n == net.name) {
                        Some((_, least)) => *least = least.max(w),
                        None => found.widths.push((net.name.clone(), w)),
                    }
                }
                netsmith_core::LayoutRule::Route {
                    pin: pin(p),
                    width,
                    length,
                }
            }
            GuidelineRule::Kelvin { select, to } => netsmith_core::LayoutRule::Kelvin {
                select: near(select),
                to: pin(to),
            },
        };
        found.guidelines.push(netsmith_core::LayoutGuideline {
            part,
            name: l.name.clone(),
            source: l.source.clone(),
            site: l.site.clone(),
            rule,
        });
    }
    found
        .guidelines
        .sort_by(|a, b| (&a.part, &a.name).cmp(&(&b.part, &b.name)));
    found.keepouts.sort_by(|a, b| a.name.cmp(&b.name));
    found.widths.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// Where the design states each of a list of features, in the same order.
pub(crate) type Stated = Vec<(SourceId, Span)>;

/// The `within` and `route` statements of the physical files (issue #1274), with where each
/// is stated. A `route` of a pin on no net names no net, and two that say different things of
/// one net are an error that names both pins.
pub(crate) fn rf_statements(
    model: &Model,
    errors: &mut Vec<String>,
) -> (
    (Vec<netsmith_core::PinDistance>, Stated),
    (Vec<netsmith_core::NetRoute>, Stated),
) {
    let mut distances = (Vec::new(), Vec::new());
    for d in &model.pin_distances {
        let pin =
            (d.subject != d.subject_part).then(|| model.path_below(d.subject, d.subject_part));
        distances.0.push(netsmith_core::PinDistance {
            part: model.path_of(d.subject_part),
            pin,
            to_part: model.path_of(d.pin_part),
            to_pin: model.path_below(d.pin, d.pin_part),
            within: d.within,
            source: String::new(),
        });
        distances.1.push((d.source, d.span));
    }
    let mut routes: (Vec<netsmith_core::NetRoute>, Stated) = (Vec::new(), Vec::new());
    for r in &model.net_routes {
        let pin = model.path_of(r.pin);
        let word = if r.one_layer {
            "one_layer"
        } else {
            "any_layer"
        };
        let Some(net) = model
            .nets()
            .iter()
            .find(|n| n.pins.contains(&r.pin))
            .map(|n| n.name.clone())
        else {
            errors.push(format!(
                "`.{pin} route {word}` names the net by `{pin}`, which is on no net: join it with `~`, or name a pin that is on the net"
            ));
            continue;
        };
        if let Some(other) = routes
            .0
            .iter()
            .find(|o| o.net == net && o.one_layer != r.one_layer)
        {
            errors.push(format!(
                "`.{pin} route {word}` and `.{} route {}` say different things of the net `{net}`: keep one",
                other.pin,
                if other.one_layer { "one_layer" } else { "any_layer" }
            ));
            continue;
        }
        routes.0.push(netsmith_core::NetRoute {
            net,
            pin,
            one_layer: r.one_layer,
            source: String::new(),
        });
        routes.1.push((r.source, r.span));
    }
    (distances, routes)
}

/// The pins that state how a pour joins their pads (issue #1276), each with its pads (`pads`,
/// the pads of each pin on a net): `.pour_connection`, `Solid` or `Thermal`, and the width of
/// the spokes of a thermal relief, `.spoke_width`, the bottom of the range stated. A pin may not
/// leave its pads unjoined (`None`: the router would have to join them itself, so a pin that
/// must not touch the pour is a keepout's or a zone's), nor state `ThruHoleOnly`, which a pour
/// states for pads of either kind and a pin's pads are of one; a width of spokes beside `Solid`,
/// or not positive, or under the process's narrowest track `least_track`, is refused too.
pub(crate) fn pad_pours(
    model: &Model,
    pads: &std::collections::HashMap<InstId, Vec<netsmith_core::PinRef>>,
    least_track: f64,
    errors: &mut Vec<String>,
) -> Vec<netsmith_core::PadPour> {
    let mut found = Vec::new();
    for (&pin, pins) in pads {
        let connection = match domain(model, pin, "pour_connection") {
            Some(Domain::Text(variant)) => PadConnection::of_variant(&variant),
            _ => None,
        };
        let spoke_width = range(model, pin, "spoke_width")
            .map(|(lo, _)| lo)
            .filter(|lo| lo.is_finite());
        if connection.is_none() && spoke_width.is_none() {
            continue;
        }
        let path = model.path_of(pin);
        match connection {
            Some(PadConnection::None) => {
                errors.push(format!(
                    "`{path}.pour_connection` is `PadConnection::None`, and a pin states only `Solid` or `Thermal` for its pads: a pour joins every pad of its net, so keep it off this one with a keepout that forbids copper, or join no pad of the pour (its `.pads`)"
                ));
                continue;
            }
            Some(PadConnection::ThruHoleOnly) => {
                errors.push(format!(
                    "`{path}.pour_connection` is `PadConnection::ThruHoleOnly`, and a pin states only `Solid` or `Thermal` for its pads: `ThruHoleOnly` chooses by the kind of a pad, and a pin's pads are of the kind they are"
                ));
                continue;
            }
            _ => {}
        }
        if let Some(w) = spoke_width {
            if connection == Some(PadConnection::Solid) {
                errors.push(format!(
                    "`{path}.spoke_width` is {w} mm, but `{path}.pour_connection` is `PadConnection::Solid`, which has no spokes: state one of the two"
                ));
                continue;
            }
            if w <= 0.0 {
                errors.push(format!(
                    "`{path}.spoke_width` has a bottom of {w} mm, and the spoke width of a thermal relief must be positive"
                ));
                continue;
            }
            if w < least_track - 1e-9 {
                errors.push(format!(
                    "`{path}.spoke_width` has a bottom of {w} mm, under the process's narrowest track (`.min_track`) of {least_track} mm: raise the bottom of the range"
                ));
                continue;
            }
        }
        let mut pins = pins.clone();
        pins.sort_by(|a, b| (&a.refdes, &a.pin).cmp(&(&b.refdes, &b.pin)));
        pins.dedup();
        found.push(netsmith_core::PadPour {
            path,
            pins,
            connection,
            spoke_width,
        });
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}
