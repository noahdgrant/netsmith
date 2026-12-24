//! The KiCad 9 `.kicad_pcb` writer.
//!
//! Each footprint is the library's own file with its position, reference, value and nets
//! filled in, so the pads, drawings and 3D model are exactly what KiCad's library holds.
//! Net names are written as the design has them (`VCC`), with no sheet prefix. Each footprint
//! names the symbol it is drawn by in the schematic that `build` writes (`(path ...)`,
//! `(sheetname ...)`, `(sheetfile ...)`, from [`netsmith_kicad::Hierarchy`]), so KiCad's update
//! of the board from the schematic matches every part, on the root sheet or a module's.

use std::collections::HashMap;

use netsmith_kicad::Sexp;
use uuid::Uuid;

use crate::board::{KeepoutArea, LayerId, Placed, Plane, Silk};
use crate::geometry::{Pt, Rect};
use crate::placement::ORIGIN;
use crate::polygon::BoardEdge;
use crate::rules::Rules;
use crate::shape::Edge;
use crate::stackup::LayerKind;

/// The file format KiCad 9.0 writes.
const VERSION: &str = "20241229";

/// The thinnest copper a plane may be left with, in mm: KiCad's default for a zone.
pub(crate) const ZONE_MIN_THICKNESS: f64 = 0.25;

/// The gap and the spoke width of a thermal relief, in mm: KiCad's defaults.
pub(crate) const THERMAL: f64 = 0.5;

/// Width of the board edge line, in mm.
const EDGE_WIDTH: f64 = 0.05;

/// Fixed namespace so UUIDs are stable across runs and machines ("netsmith" in ASCII, as in
/// the schematic writer, but a different last digit so the two never collide).
const NAMESPACE: Uuid = Uuid::from_u128(0x6e65_7473_6d69_7468_0000_0000_0000_0002);

fn uuid_for(name: &str) -> Sexp {
    Sexp::node(
        "uuid",
        vec![Sexp::string(
            Uuid::new_v5(&NAMESPACE, name.as_bytes()).to_string(),
        )],
    )
}

/// The smallest standard sheet the outline fits on, with the margin round the board that
/// `ORIGIN` leaves.
fn paper_for(outline: &Rect) -> &'static str {
    const SHEETS: [(&str, f64, f64); 4] = [
        ("A4", 297.0, 210.0),
        ("A3", 420.0, 297.0),
        ("A2", 594.0, 420.0),
        ("A1", 841.0, 594.0),
    ];
    SHEETS
        .iter()
        .find(|(_, w, h)| outline.max.x + ORIGIN.x <= *w && outline.max.y + ORIGIN.y <= *h)
        .map_or("A0", |(name, _, _)| name)
}

/// The stackup the board's process builds ([`crate::stackup::layers`], the list the 3D scene
/// reads too), with KiCad's silkscreen and paste layers round it.
/// KiCad's name of a surface finish, for the board file's `copper_finish`: the process's word
/// (JLCPCB's names, `std::mfg::jlcpcb`) mapped to the name KiCad's board setup lists. A word
/// KiCad has no name for is written as it is.
fn kicad_finish(finish: &str) -> &str {
    match finish {
        "HASL lead-free" => "HAL lead-free",
        "HASL leaded" => "HAL SnPb",
        other => other,
    }
}

fn setup(board: &crate::stage::Designed) -> Sexp {
    let layer = |name: &str, kind: &str, rest: Vec<Sexp>| {
        let mut items = vec![
            Sexp::string(name),
            Sexp::node("type", vec![Sexp::string(kind)]),
        ];
        items.extend(rest);
        Sexp::node("layer", items)
    };
    let thickness = |t: f64| Sexp::node("thickness", vec![Sexp::num(t)]);
    let text = |key: &str, v: &str| Sexp::node(key, vec![Sexp::string(v)]);
    let silk = |name: &str, kind: &str| {
        layer(
            name,
            kind,
            vec![text("color", "White"), text("material", "Liquid Photo")],
        )
    };
    let mut body = vec![
        silk("F.SilkS", "Top Silk Screen"),
        layer("F.Paste", "Top Solder Paste", vec![]),
    ];
    for l in crate::stackup::layers(board) {
        let material = || text("material", l.material.as_deref().unwrap_or_default());
        let epsilon = || Sexp::node("epsilon_r", vec![Sexp::num(l.epsilon.unwrap_or_default())]);
        body.push(match l.kind {
            LayerKind::Mask => {
                let kind = if l.name.starts_with("F.") {
                    "Top Solder Mask"
                } else {
                    "Bottom Solder Mask"
                };
                layer(
                    &l.name,
                    kind,
                    vec![
                        // The board's stated mask colour (issue #771), KiCad's own default green
                        // where it states none.
                        text(
                            "color",
                            board
                                .process
                                .stackup
                                .mask_colour
                                .as_deref()
                                .unwrap_or("Green"),
                        ),
                        thickness(l.thickness),
                        material(),
                        epsilon(),
                        Sexp::node("loss_tangent", vec![Sexp::num(0.0)]),
                    ],
                )
            }
            LayerKind::Copper => layer(&l.name, "copper", vec![thickness(l.thickness)]),
            LayerKind::Core | LayerKind::Prepreg if l.plies.is_empty() => layer(
                &l.name,
                l.kind.word(),
                vec![
                    thickness(l.thickness),
                    material(),
                    epsilon(),
                    Sexp::node("loss_tangent", vec![Sexp::num(0.02)]),
                ],
            ),
            // A layer pressed from several plies is one KiCad dielectric layer with a sublayer
            // for each ply after the first: KiCad writes the first ply's fields on the layer
            // and each further ply after the word `addsublayer`, and sums their thicknesses.
            LayerKind::Core | LayerKind::Prepreg => {
                let mut fields = Vec::new();
                for (i, (mm, material, e)) in l.plies.iter().enumerate() {
                    if i > 0 {
                        fields.push(Sexp::atom("addsublayer"));
                    }
                    fields.extend([
                        thickness(*mm),
                        text("material", material),
                        Sexp::node("epsilon_r", vec![Sexp::num(*e)]),
                        Sexp::node("loss_tangent", vec![Sexp::num(0.02)]),
                    ]);
                }
                layer(&l.name, l.kind.word(), fields)
            }
        });
    }
    body.extend([
        layer("B.Paste", "Bottom Solder Paste", vec![]),
        silk("B.SilkS", "Bottom Silk Screen"),
        text("copper_finish", kicad_finish(&board.process.finish)),
        Sexp::node("dielectric_constraints", vec![Sexp::atom("no")]),
    ]);
    Sexp::node(
        "setup",
        vec![
            Sexp::node("stackup", body),
            Sexp::node("pad_to_mask_clearance", vec![Sexp::num(0.0)]),
            // The least mask between two openings, which both KiCad's check and netsmith's
            // read as the web the process can make.
            Sexp::node(
                "solder_mask_min_width",
                vec![Sexp::num(board.rules.mask_bridge)],
            ),
            Sexp::node(
                "allow_soldermask_bridges_in_footprints",
                vec![Sexp::atom("no")],
            ),
            Sexp::node("tenting", vec![Sexp::atom("front"), Sexp::atom("back")]),
        ],
    )
}

/// KiCad's number for a copper layer: the front is 0, the back 2, and the inner layers
/// 4, 6, ... from the top.
fn copper_number(layer: &str) -> u32 {
    match layer.strip_prefix("In").and_then(|n| n.strip_suffix(".Cu")) {
        Some(n) => 2 + 2 * n.parse::<u32>().expect("an inner layer is named In<n>.Cu"),
        None if layer == "F.Cu" => 0,
        None => 2,
    }
}

fn layer_table(board: &crate::stage::Designed) -> Sexp {
    // A plane is KiCad's `power` layer, any other copper layer a `signal` one (ADR 0111).
    let copper: Vec<(u32, &str, &str, Option<&str>)> = board
        .copper_layers()
        .into_iter()
        .map(|layer| {
            let kind = if board.planes.iter().any(|p| p.layer == layer) {
                "power"
            } else {
                "signal"
            };
            let name = layer.name();
            (copper_number(name), name, kind, None)
        })
        .collect();
    let rows: [(u32, &str, &str, Option<&str>); 18] = [
        (9, "F.Adhes", "user", Some("F.Adhesive")),
        (11, "B.Adhes", "user", Some("B.Adhesive")),
        (13, "F.Paste", "user", None),
        (15, "B.Paste", "user", None),
        (5, "F.SilkS", "user", Some("F.Silkscreen")),
        (7, "B.SilkS", "user", Some("B.Silkscreen")),
        (1, "F.Mask", "user", None),
        (3, "B.Mask", "user", None),
        (17, "Dwgs.User", "user", Some("User.Drawings")),
        (19, "Cmts.User", "user", Some("User.Comments")),
        (21, "Eco1.User", "user", Some("User.Eco1")),
        (23, "Eco2.User", "user", Some("User.Eco2")),
        (25, "Edge.Cuts", "user", None),
        (27, "Margin", "user", None),
        (31, "F.CrtYd", "user", Some("F.Courtyard")),
        (29, "B.CrtYd", "user", Some("B.Courtyard")),
        (35, "F.Fab", "user", None),
        (33, "B.Fab", "user", None),
    ];
    Sexp::node(
        "layers",
        copper
            .iter()
            .chain(rows.iter())
            .map(|(number, name, kind, alias)| {
                let mut items = vec![Sexp::string(*name), Sexp::atom(*kind)];
                items.extend(alias.map(Sexp::string));
                Sexp::node(&number.to_string(), items)
            })
            .collect(),
    )
}

/// The node without any `(uuid ...)`.
fn without_uuid(node: &Sexp) -> Vec<Sexp> {
    match node {
        Sexp::List(items) => items
            .iter()
            .filter(|i| i.head() != Some("uuid"))
            .cloned()
            .collect(),
        other => vec![other.clone()],
    }
}

/// The node with a `(uuid ...)` made from `key` as its last item.
fn with_uuid(node: &Sexp, key: &str) -> Sexp {
    let mut items = without_uuid(node);
    items.push(uuid_for(key));
    Sexp::List(items)
}

/// The numbers KiCad gives nets: 0 is no net, then the board's nets in order.
struct NetNumbers<'a> {
    by_pad: HashMap<(&'a str, &'a str), (usize, &'a str)>,
}

impl<'a> NetNumbers<'a> {
    fn of(board: &'a crate::stage::Designed) -> Self {
        let mut by_pad = HashMap::new();
        for (i, net) in board.nets.iter().enumerate() {
            for pad in &net.pads {
                by_pad.insert(
                    (pad.refdes.as_str(), pad.number.as_str()),
                    (i + 1, net.name.as_str()),
                );
            }
        }
        Self { by_pad }
    }
}

/// The fields of a footprint that a library saved by a newer KiCad holds and KiCad 9.0.0 does
/// not know: it refuses the whole board for one ("Failed to load board", issue #1221). The board
/// file is written in 9.0's format ([`VERSION`]), so they are left out: a footprint's units (the
/// pins of each unit of its symbol, which the board does not use) and its jumper pads, which
/// only KiCad's own check reads.
pub(crate) const NEWER_THAN_9_0: [&str; 3] = [
    "units",
    "duplicate_pad_numbers_are_jumpers",
    "jumper_pad_groups",
];

fn footprint(board: &crate::stage::Placed, part: &Placed, nets: &NetNumbers) -> Sexp {
    let key = format!("{}/{}", board.designed.name, part.refdes);
    let mut at = vec![Sexp::num(part.at.x), Sexp::num(part.at.y)];
    let orientation = file_orientation(part);
    if orientation != 0.0 {
        at.push(Sexp::num(orientation));
    }
    let mut items = vec![
        Sexp::atom("footprint"),
        Sexp::string(part.library_id.clone()),
        Sexp::node("layer", vec![Sexp::string(part.side.copper().name())]),
        uuid_for(&key),
        Sexp::node("at", at),
    ];
    // A library file with no `Reference` or `Value` property (a project's own footprint may have
    // none, issue #1552) gets them, so the board names the footprint's designator: a keep-out
    // zone of the footprint, and every reader that takes the designator from the board file,
    // needs it. They come first, as KiCad writes them.
    let source = part.footprint.source.args();
    let has = |name: &str| {
        source.iter().any(|c| {
            c.head() == Some("property") && c.args().first().and_then(Sexp::text) == Some(name)
        })
    };
    let mut children: Vec<(String, &Sexp)> = Vec::new();
    let made: Vec<(&str, Sexp)> = [("Reference", "F.SilkS", -2.0), ("Value", "F.Fab", 2.0)]
        .into_iter()
        .filter(|(name, ..)| !has(name))
        .map(|(name, layer, y)| (name, missing_property(name, layer, y)))
        .collect();
    children.extend(made.iter().map(|(name, p)| (format!("{key}/{name}"), p)));
    children.extend(
        source
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, c)| (format!("{key}/{i}"), c)),
    );
    for (child_key, child) in children {
        // Skip what only a library file has, and what was just written above.
        if matches!(
            child.head(),
            Some("version" | "generator" | "generator_version" | "layer" | "uuid" | "at")
        ) || NEWER_THAN_9_0.contains(&child.head().unwrap_or_default())
        {
            continue;
        }
        let written = match child.head() {
            Some("property") => property(child, part, &board.designed.rules, &child_key),
            Some("pad") => pad(board.designed(), child, part, nets, &child_key),
            Some(
                "fp_line" | "fp_rect" | "fp_circle" | "fp_arc" | "fp_poly" | "fp_curve" | "fp_text"
                | "fp_text_box" | "zone",
            ) => with_uuid(child, &child_key),
            // A part that is not fitted (issue #1273) is `dnp` in KiCad, which leaves it off
            // KiCad's placement file and marks it on the fabrication drawing.
            Some("attr") if board.designed().not_fitted(&part.refdes) => {
                let mut attr = child.clone();
                if let Sexp::List(items) = &mut attr
                    && !items.iter().any(|i| i.text() == Some("dnp"))
                {
                    items.push(Sexp::atom("dnp"));
                }
                attr
            }
            _ => child.clone(),
        };
        // KiCad stores a footprint on the back already flipped: the drawings of the file as
        // seen in a mirror, and on the layers of the other face.
        // The text the design prints in place of the designator (`.silk_text`): a text of its
        // own where the reference was, which the reference gives up (it is hidden, below).
        let own_text = (child.head() == Some("property")
            && child.args().first().and_then(Sexp::text) == Some("Reference"))
        .then(|| silk_text(&written, part, &format!("{key}/silk_text")))
        .flatten();
        let mut pushed = if part.mirrored() && child.head() != Some("model") {
            flipped(&written, None)
        } else {
            written.clone()
        };
        if child.head() == Some("zone") {
            pushed = zone_in_board(&pushed, part.at, file_orientation(part));
        }
        items.push(pushed);
        if let Some(text) = own_text {
            items.push(if part.mirrored() {
                flipped(&text, None)
            } else {
                text
            });
        }
    }
    // The part's member path, hidden, so that a tool that reads the board knows which part of
    // the source each footprint is without building the design (the parity checker pairs a
    // port's parts by it, #456). It goes after the footprint's last property.
    let path = path_property(part, &format!("{key}/path"));
    let after = items
        .iter()
        .rposition(|i| i.head() == Some("property"))
        .map_or(items.len(), |i| i + 1);
    items.insert(
        after,
        if part.mirrored() {
            flipped(&path, None)
        } else {
            path
        },
    );
    // The keepouts the part carries (a mounting hole's screw head, a module's antenna area,
    // issue #1745) are rule areas of its footprint, so that KiCad's check and the design rules
    // check both know their owner and excuse it: a footprint's rule area never flags the
    // footprint itself. They go after its pads and zones, before its 3D models, where KiCad
    // writes a footprint's zones.
    let carried: Vec<Sexp> = board
        .keepout_areas()
        .iter()
        .filter(|a| a.carrier.as_deref() == Some(part.path.as_str()) && a.forbids_anything())
        .map(|a| rule_area(board.designed(), a))
        .collect();
    if !carried.is_empty() {
        let at = items
            .iter()
            .position(|i| i.head() == Some("model"))
            .unwrap_or(items.len());
        items.splice(at..at, carried);
    }
    // Where its symbol is in the schematic (KiCad's link from a footprint to its symbol), after
    // the properties as KiCad writes it.
    if let Some(link) = &part.symbol {
        let at = after + 1;
        items.splice(
            at..at,
            [
                Sexp::node("path", vec![Sexp::string(link.path.clone())]),
                Sexp::node("sheetname", vec![Sexp::string(link.sheet_name.clone())]),
                Sexp::node("sheetfile", vec![Sexp::string(link.sheet_file.clone())]),
            ],
        );
    }
    Sexp::List(items)
}

/// A `Reference` or `Value` property for a footprint whose library file has none: the text of
/// the property is filled in by [`property`], so only its place and look are made here.
pub(crate) fn missing_property(name: &str, layer: &str, y: f64) -> Sexp {
    Sexp::node(
        "property",
        vec![
            Sexp::string(name),
            Sexp::string(""),
            Sexp::node("at", vec![Sexp::num(0.0), Sexp::num(y), Sexp::num(0.0)]),
            Sexp::node("layer", vec![Sexp::string(layer)]),
            Sexp::node(
                "effects",
                vec![Sexp::node(
                    "font",
                    vec![
                        Sexp::node("size", vec![Sexp::num(1.0), Sexp::num(1.0)]),
                        Sexp::node("thickness", vec![Sexp::num(0.15)]),
                    ],
                )],
            ),
        ],
    )
}

/// The name of the hidden property that holds a footprint's member path in the design.
pub const PATH_PROPERTY: &str = "netsmith_path";

/// `(property "netsmith_path" "<path>" ...)`, hidden, on the fabrication layer of the front (a
/// part on the back has it flipped with the rest).
fn path_property(part: &Placed, key: &str) -> Sexp {
    Sexp::node(
        "property",
        vec![
            Sexp::string(PATH_PROPERTY),
            Sexp::string(part.path.clone()),
            Sexp::node("at", vec![Sexp::num(0.0), Sexp::num(0.0), Sexp::num(0.0)]),
            Sexp::node("layer", vec![Sexp::string("F.Fab")]),
            Sexp::node("hide", vec![Sexp::atom("yes")]),
            uuid_for(key),
            Sexp::node(
                "effects",
                vec![Sexp::node(
                    "font",
                    vec![
                        Sexp::node("size", vec![Sexp::num(1.0), Sexp::num(1.0)]),
                        Sexp::node("thickness", vec![Sexp::num(0.15)]),
                    ],
                )],
            ),
        ],
    )
}

/// A layer name on the other face: `F.SilkS` is `B.SilkS`. Layers of both faces and the
/// inner layers stay as they are.
fn other_face(layer: &str) -> String {
    match layer.split_once('.') {
        Some(("F", rest)) => format!("B.{rest}"),
        Some(("B", rest)) => format!("F.{rest}"),
        _ => layer.to_string(),
    }
}

/// The footprint's orientation as the file writes it. On the front it is the part's
/// rotation. On the back it is the rotation plus a half turn: netsmith mirrors a back part in
/// x in its own frame (`Placed::to_board`), and KiCad's flip mirrors it in y (`FOOTPRINT::Flip`
/// mirrors around the x axis, and its 3D viewer and STEP exporter place a back footprint's
/// model by its orientation and a mirror in y). A mirror in x is a mirror in y turned by a
/// half, so the file says the turn plus 180 with every point of the footprint's frame mirrored
/// in y: the pads and drawings land where netsmith puts them, and so does the 3D model (#553).
pub(crate) fn file_orientation(part: &Placed) -> f64 {
    if part.mirrored() {
        let a = (part.rotation + 180.0).rem_euclid(360.0);
        if a.abs() < 1e-9 || (a - 360.0).abs() < 1e-9 {
            0.0
        } else {
            a
        }
    } else {
        part.rotation
    }
}

/// The node as it is written for a footprint on the back of the board, as KiCad's flip leaves
/// it (`FOOTPRINT::Flip`, `PAD::Flip`): every y in the footprint's frame and in a pad's own is
/// negated (`start`, `end`, `mid`, `center`, `xy`, `at`, `offset`, a trapezoid's
/// `rect_delta`; see [`file_orientation`]), a chamfer's corners swap top and bottom, the layers
/// are the other face's, and text is mirrored. The turn of a pad is written by [`pad`]. Text,
/// whose turn the file writes absolute, keeps where and how it is drawn: its turn is negated and
/// its left and right swapped, as a mirror in x would draw it. `parent` is the head of the node
/// it is in.
pub(crate) fn flipped(node: &Sexp, parent: Option<&str>) -> Sexp {
    let Sexp::List(items) = node else {
        return node.clone();
    };
    let head = node.head();
    let mut out: Vec<Sexp> = Vec::with_capacity(items.len());
    for (k, item) in items.iter().enumerate() {
        out.push(match (head, item) {
            (Some("layer" | "layers"), Sexp::Str(name)) if k > 0 => Sexp::string(other_face(name)),
            (
                Some("start" | "end" | "mid" | "center" | "xy" | "at" | "offset" | "rect_delta"),
                Sexp::Atom(y),
            ) if k == 2 => match y.parse::<f64>() {
                Ok(v) => Sexp::num(-v),
                Err(_) => item.clone(),
            },
            // Text turns the other way when it is mirrored.
            (Some("at"), Sexp::Atom(angle))
                if k == 3 && matches!(parent, Some("property" | "fp_text")) =>
            {
                match angle.parse::<f64>() {
                    Ok(v) => Sexp::num(-v),
                    Err(_) => item.clone(),
                }
            }
            // A text box's angle is written less the footprint's orientation (unlike other
            // text), so the half turn more of a back footprint is taken off it again.
            (Some("angle"), Sexp::Atom(angle)) if k == 1 && parent == Some("fp_text_box") => {
                match angle.parse::<f64>() {
                    Ok(v) => Sexp::num((v - 180.0).rem_euclid(360.0)),
                    Err(_) => item.clone(),
                }
            }
            (Some("chamfer"), Sexp::Atom(corner)) if k > 0 => Sexp::atom(match corner.as_str() {
                "top_left" => "bottom_left",
                "bottom_left" => "top_left",
                "top_right" => "bottom_right",
                "bottom_right" => "top_right",
                other => other,
            }),
            (Some("justify"), Sexp::Atom(a)) if k > 0 && a == "left" => Sexp::atom("right"),
            (Some("justify"), Sexp::Atom(a)) if k > 0 && a == "right" => Sexp::atom("left"),
            _ => flipped(item, head),
        });
    }
    if head == Some("effects") && node.find("justify").is_none() {
        out.push(Sexp::node("justify", vec![Sexp::atom("mirror")]));
    }
    if head == Some("justify") && !out.iter().any(|i| i.text() == Some("mirror")) {
        out.push(Sexp::atom("mirror"));
    }
    Sexp::List(out)
}

/// A zone of a footprint as KiCad's board file has it: its points (`xy`) in board coordinates.
/// A footprint's other drawings are in its own frame, but a zone it carries (a library's keepout
/// over its pads) is in the board's, as KiCad saves it; a `.kicad_mod`, whose footprint is at the
/// origin, has it in the footprint's (issue #1237). `zone` is already as the footprint's side
/// leaves it (flipped on the back), so a point is turned by the orientation written in the
/// footprint's `at` and moved to its position, as `Placed::to_board` does for a point of the
/// library's frame.
///
/// A zone's outline can hold arcs, `(arc (start ..) (mid ..) (end ..))` (a keepout round a
/// mounting hole is often one circle drawn as an arc, issue #1299): the three points of an
/// arc are moved as an `xy` is, which keeps the arc a circle (a turn and a move do), and the
/// board file's reader flattens it to points within `ARC_ERROR` of it, as it does a drawn arc.
fn zone_in_board(zone: &Sexp, at: Pt, orientation: f64) -> Sexp {
    match zone {
        Sexp::List(items) if zone.head() == Some("arc") => Sexp::List(
            items
                .iter()
                .map(|i| match i {
                    Sexp::List(p) if matches!(i.head(), Some("start" | "mid" | "end")) => {
                        let moved = zone_in_board(&Sexp::List(retag(p, "xy")), at, orientation);
                        match moved {
                            Sexp::List(m) => Sexp::List(retag(&m, i.head().unwrap_or_default())),
                            other => other,
                        }
                    }
                    other => other.clone(),
                })
                .collect(),
        ),
        Sexp::List(items) if zone.head() == Some("xy") && items.len() == 3 => {
            let num = |i: usize| items[i].text().and_then(|t| t.parse::<f64>().ok());
            match (num(1), num(2)) {
                (Some(x), Some(y)) => {
                    let p = at + Pt::new(x, y).rotate(orientation);
                    Sexp::node("xy", vec![Sexp::num(p.x), Sexp::num(p.y)])
                }
                _ => zone.clone(),
            }
        }
        Sexp::List(items) => Sexp::List(
            items
                .iter()
                .map(|i| zone_in_board(i, at, orientation))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The list with its head replaced.
fn retag(items: &[Sexp], head: &str) -> Vec<Sexp> {
    let mut out = items.to_vec();
    if let Some(first) = out.first_mut() {
        *first = Sexp::atom(head);
    }
    out
}

/// `(fp_text user "UART" ...)` in the place of the written reference `property`, for a part
/// whose silkscreen prints a text of the design's in place of its designator.
fn silk_text(property: &Sexp, part: &Placed, key: &str) -> Option<Sexp> {
    let Silk::Text(text) = &part.silk else {
        return None;
    };
    let mut out = vec![
        Sexp::atom("fp_text"),
        Sexp::atom("user"),
        Sexp::string(text.clone()),
    ];
    for name in ["at", "layer"] {
        out.extend(property.find(name).cloned());
    }
    out.push(uuid_for(key));
    // The text is shown, whatever the library does with its reference.
    if let Some(Sexp::List(effects)) = property.find("effects") {
        out.push(Sexp::List(
            effects
                .iter()
                .filter(|e| e.head() != Some("hide"))
                .cloned()
                .collect(),
        ));
    }
    Some(Sexp::List(out))
}

/// The reference and value are the part's; every other property is the library's.
fn property(child: &Sexp, part: &Placed, rules: &Rules, key: &str) -> Sexp {
    let mut items = without_uuid(child);
    match child.args().first().and_then(Sexp::text) {
        Some("Reference") => {
            items[2] = Sexp::string(part.refdes.clone());
            // A part whose silkscreen prints something else, or nothing, keeps its designator
            // as a hidden property: KiCad's BOM, its placement file and the fabrication layer
            // read it from there.
            if part.silk != Silk::Designator && !items.iter().any(|i| i.head() == Some("hide")) {
                items.push(Sexp::node("hide", vec![Sexp::atom("yes")]));
            }
            let at = part.reference_at(rules);
            for item in &mut items {
                if item.head() == Some("at") {
                    // The angle is the board's: 0 is upright, or the layout file's turn
                    // (issue #1506).
                    *item = Sexp::node(
                        "at",
                        vec![
                            Sexp::num(at.x),
                            Sexp::num(at.y),
                            Sexp::num(part.text_turn()),
                        ],
                    );
                } else if item.head() == Some("effects") {
                    *item = text_no_smaller(item, rules);
                }
            }
        }
        Some("Value") => items[2] = Sexp::string(part.value.clone()),
        _ => {}
    }
    items.push(uuid_for(key));
    Sexp::List(items)
}

/// The text's effects with the font no smaller than the process allows on silkscreen: a
/// library may draw its reference at 0.5 mm, which the fabricator cannot print.
fn text_no_smaller(node: &Sexp, rules: &Rules) -> Sexp {
    let Sexp::List(items) = node else {
        return node.clone();
    };
    let at_least = |item: &Sexp, least: f64| match item {
        Sexp::Atom(a) => a
            .parse::<f64>()
            .map_or_else(|_| item.clone(), |v| Sexp::num(v.max(least))),
        other => other.clone(),
    };
    Sexp::List(
        items
            .iter()
            .map(|item| match item.head() {
                Some("size") => Sexp::node(
                    "size",
                    item.args()
                        .iter()
                        .map(|a| at_least(a, rules.min_text_height))
                        .collect(),
                ),
                Some("thickness") => Sexp::node(
                    "thickness",
                    item.args()
                        .iter()
                        .map(|a| at_least(a, rules.min_text_thickness))
                        .collect(),
                ),
                _ => text_no_smaller(item, rules),
            })
            .collect(),
    )
}

/// A pad with its net, and its angle on the board (KiCad writes the pad's turn including
/// the footprint's). On the back the pad's own turn is negated, as KiCad's flip does, and the
/// footprint's is the file's ([`file_orientation`]).
fn pad(
    board: &crate::stage::Designed,
    child: &Sexp,
    part: &Placed,
    nets: &NetNumbers,
    key: &str,
) -> Sexp {
    let number = child
        .args()
        .first()
        .and_then(Sexp::text)
        .expect("the footprint reader checked that a pad has a number");
    let mut items: Vec<Sexp> = without_uuid(child)
        .into_iter()
        .map(|item| {
            if item.head() != Some("at") {
                return item;
            }
            let args = item.args();
            let own: f64 = args
                .get(2)
                .and_then(Sexp::text)
                .and_then(|a| a.parse().ok())
                .unwrap_or(0.0);
            let mut at = args[..2].to_vec();
            let angle = if part.mirrored() {
                file_orientation(part) - own
            } else {
                own + part.rotation
            };
            if angle != 0.0 {
                at.push(Sexp::num(angle));
            }
            Sexp::node("at", at)
        })
        .collect();
    if let Some((n, name)) = nets.by_pad.get(&(part.refdes.as_str(), number)) {
        items.push(Sexp::node(
            "net",
            vec![Sexp::num(*n as f64), Sexp::string(*name)],
        ));
    }
    if let Some(own) = board.pad_pour(&part.refdes, number) {
        pad_pour(&mut items, own);
    }
    items.push(uuid_for(key));
    Sexp::List(items)
}

/// Writes on a pad how a pour joins it, as its pin states it (issue #1276), in place of what
/// the footprint's library says: KiCad's `zone_connect` (1 thermal, 2 solid) and its
/// `thermal_bridge_width`, which KiCad's filler and netsmith's take over the zone's.
fn pad_pour(items: &mut Vec<Sexp>, own: &netsmith_core::PadPour) {
    let mut set = |key: &str, value: f64| {
        let node = Sexp::node(key, vec![Sexp::num(value)]);
        match items.iter_mut().find(|i| i.head() == Some(key)) {
            Some(item) => *item = node,
            None => items.push(node),
        }
    };
    match own.connection {
        Some(netsmith_core::PadConnection::Solid) => set("zone_connect", 2.0),
        Some(netsmith_core::PadConnection::Thermal) => set("zone_connect", 1.0),
        _ => {}
    }
    if let Some(width) = own.spoke_width {
        set("thermal_bridge_width", width);
    }
}

impl crate::stage::Designed {
    /// The text of the `.kicad_pro` that goes beside the board's `.kicad_pcb`, holding the
    /// board's design rules so KiCad's checks use them.
    pub fn kicad_pro(&self) -> String {
        self.rules.kicad_pro(&self.name, &self.net_classes())
    }
}

impl crate::stage::Designed {
    /// The rules of the board's [`kicad_pro`](crate::stage::Designed::kicad_pro), built from the
    /// model: what [`netsmith_geom::DrcRules::from_project`] reads from that text, to the last
    /// bit ([`Designed::check_rules`](crate::stage::Designed::check_rules)).
    pub fn check_rules(&self) -> netsmith_geom::DrcRules {
        self.rules.check_rules(&self.net_classes())
    }

    /// The rules the plot and netsmith's fill need of the board, built from the model: what
    /// [`netsmith_geom::plot_rules_of`] reads from its
    /// [`kicad_pro`](crate::stage::Designed::kicad_pro), to the last bit.
    pub fn plot_rules(&self) -> netsmith_geom::PlotRules {
        self.rules.plot_rules(&self.net_classes())
    }
}

impl crate::stage::Designed {
    /// The text of the `.kicad_dru` that goes beside the board's `.kicad_pro`: the process's rules
    /// that the project file cannot hold, as KiCad custom rules (issue #1185), and the reach of
    /// `near_rule_area` in a comment (issue #1591), and how near a pad a via's hole and ring come
    /// before the check notes them (issue #1579).
    pub fn kicad_dru(&self) -> String {
        self.rules.kicad_dru_noting(
            &self.net_classes(),
            &netsmith_geom::DrcExtras {
                rule_area_reach: Some(self.process.rule_area_reach),
                via_hole_pad_reach: Some(self.process.hole_pad_reach()),
                via_ring_pad_reach: Some(self.process.ring_pad_reach()),
                ..netsmith_geom::DrcExtras::default()
            },
        )
    }
}

/// The zone that pours a plane: the whole board inside the least space to the edge, kept
/// `plane_clearance` from copper of other nets, joined to its own pads and vias with
/// KiCad's thermal reliefs (gap and spoke width 0.5 mm, its defaults).
///
/// [`Routed::kicad_pcb`](crate::stage::Routed::kicad_pcb) writes no fill; [`Routed::kicad_pcb_filled`](crate::stage::Routed::kicad_pcb_filled), the file `fab` writes, adds netsmith's.
fn zone(board: &crate::stage::Designed, plane: &Plane, net: Sexp) -> Sexp {
    zone_with(board, plane, net, &Fill::of(board, None))
}

/// The settings of a plane's or a pour's zone that change its copper, in mm.
pub(crate) struct Fill {
    pub(crate) clearance: f64,
    pub(crate) min_width: f64,
    pub(crate) pads: crate::board::ZonePads,
    pub(crate) thermal_gap: f64,
    pub(crate) spoke_width: f64,
}

impl Fill {
    /// A pour's settings, each the board's default where the design states none; a plane's
    /// (`None`) are all the defaults.
    pub(crate) fn of(
        board: &crate::stage::Designed,
        pour: Option<&crate::board::BoardPour>,
    ) -> Fill {
        Fill {
            clearance: pour
                .and_then(|p| p.clearance)
                .unwrap_or(board.rules.plane_clearance),
            min_width: pour.and_then(|p| p.min_width).unwrap_or(ZONE_MIN_THICKNESS),
            pads: pour.and_then(|p| p.pads).unwrap_or_default(),
            thermal_gap: pour.and_then(|p| p.thermal_gap).unwrap_or(THERMAL),
            spoke_width: pour.and_then(|p| p.spoke_width).unwrap_or(THERMAL),
        }
    }
}

impl crate::stage::Designed {
    /// The zones the board's process states, each as the routes file would hold it (issue #1116):
    /// one for each inner plane and each outer pour, on its layer and net, with the outline and the
    /// settings [`zone_with`] writes (in the file's places, from the outline's top left corner), so
    /// that a zone of a KiCad board `fab` wrote can be told from a hand zone
    /// ([`crate::RouteZone::same_copper`]). Each is paired with its net.
    pub fn process_zones(&self) -> Vec<(String, crate::RouteZone)> {
        let inset = self.outline.expanded(-self.rules.copper_to_edge);
        let outline: Vec<[f64; 2]> = inset
            .corners()
            .iter()
            .map(|c| {
                let q = *c - self.outline.min;
                [q.x, q.y]
            })
            .collect();
        let zone = |layer: LayerId, net: &str, fill: Fill| {
            let mut zone =
                crate::RouteZone::new(self, vec![layer.word().to_string()], outline.clone());
            zone.clearance = fill.clearance;
            zone.min_width = fill.min_width;
            zone.pads = fill.pads;
            zone.thermal_gap = fill.thermal_gap;
            zone.spoke_width = fill.spoke_width;
            Some((net.to_string(), zone))
        };
        let planes = self
            .planes
            .iter()
            .filter_map(|p| zone(p.layer, &p.net, Fill::of(self, None)));
        let pours = self
            .pours
            .iter()
            .filter_map(|p| zone(p.layer, &p.net, Fill::of(self, Some(p))));
        planes.chain(pours).collect()
    }
}

/// KiCad's `(connect_pads` of a zone that joins its net's pads so, `clearance` from other nets.
fn connect_pads(pads: crate::board::ZonePads, clearance: f64) -> Sexp {
    use crate::board::ZonePads;
    let mut connect = Vec::new();
    match pads {
        ZonePads::Solid => connect.push(Sexp::atom("yes")),
        ZonePads::Thermal => {}
        ZonePads::None => connect.push(Sexp::atom("no")),
        ZonePads::ThruHoleOnly => connect.push(Sexp::atom("thru_hole_only")),
    }
    connect.push(Sexp::node("clearance", vec![Sexp::num(clearance)]));
    Sexp::node("connect_pads", connect)
}

/// [`zone`] with the settings of a pour.
fn zone_with(board: &crate::stage::Designed, plane: &Plane, net: Sexp, fill: &Fill) -> Sexp {
    let inset = board.outline.expanded(-board.rules.copper_to_edge);
    let points: Vec<Sexp> = inset
        .corners()
        .iter()
        .map(|c| Sexp::node("xy", vec![Sexp::num(c.x), Sexp::num(c.y)]))
        .collect();
    let key = process_zone_key(board, plane.layer.name());
    Sexp::node(
        "zone",
        vec![
            net,
            Sexp::node("net_name", vec![Sexp::string(plane.net.clone())]),
            Sexp::node("layer", vec![Sexp::string(plane.layer.name())]),
            uuid_for(&key),
            Sexp::node("hatch", vec![Sexp::atom("edge"), Sexp::num(0.5)]),
            connect_pads(fill.pads, fill.clearance),
            Sexp::node("min_thickness", vec![Sexp::num(fill.min_width)]),
            Sexp::node("filled_areas_thickness", vec![Sexp::atom("no")]),
            Sexp::node(
                "fill",
                vec![
                    Sexp::atom("yes"),
                    Sexp::node("thermal_gap", vec![Sexp::num(fill.thermal_gap)]),
                    Sexp::node("thermal_bridge_width", vec![Sexp::num(fill.spoke_width)]),
                ],
            ),
            Sexp::node("polygon", vec![Sexp::node("pts", points)]),
        ],
    )
}

/// The name the uuid of the process's own zone on `layer` (KiCad's name) is made from.
fn process_zone_key(board: &crate::stage::Designed, layer: &str) -> String {
    format!("{}/zone/{layer}", board.name)
}

impl crate::stage::Designed {
    /// The `(uuid` that [`Routed::kicad_pcb`](crate::stage::Routed::kicad_pcb) gives the zone of the process's plane or pour on `layer`
    /// (KiCad's name, `F.Cu`, `In1.Cu`, ...) of `board`, the same on every run: KiCad keeps it when it
    /// saves the board again, so `routes import` knows a zone `fab` wrote for the process by it, also
    /// after the zone was changed in KiCad or the process states other settings now (issue #1609).
    pub fn process_zone_uuid(&self, layer: &str) -> String {
        Uuid::new_v5(&NAMESPACE, process_zone_key(self, layer).as_bytes()).to_string()
    }
}

/// A zone of the routes file as KiCad writes one, unfilled (the fill is [`Routed::kicad_pcb_filled`](crate::stage::Routed::kicad_pcb_filled)'s): its outline and each hole a
/// `(polygon`, and its settings, so that KiCad's fill makes the copper of the zone it was imported
/// from (a priority of 0, and islands removed, are KiCad's defaults and not written). Its
/// priority is raised by [`Routed::zone_lift`](crate::stage::Routed::zone_lift) where a pour or a plane is drawn under it.
fn fixed_zone(
    board: &crate::stage::Routed,
    i: usize,
    z: &crate::board::BoardZone,
    net: Sexp,
) -> Sexp {
    use crate::board::ZoneIslands;
    let polygon = |ring: &[crate::geometry::Pt]| {
        Sexp::node(
            "polygon",
            vec![Sexp::node(
                "pts",
                ring.iter()
                    .map(|p| Sexp::node("xy", vec![Sexp::num(p.x), Sexp::num(p.y)]))
                    .collect(),
            )],
        )
    };
    let layers = match z.layers.as_slice() {
        [one] => Sexp::node("layer", vec![Sexp::string(one.name())]),
        many => Sexp::node(
            "layers",
            many.iter().map(|l| Sexp::string(l.name())).collect(),
        ),
    };
    let mut fields = vec![
        net,
        Sexp::node("net_name", vec![Sexp::string(z.net.clone())]),
        layers,
        uuid_for(&format!("{}/routes-zone/{i}", board.placed.designed.name)),
        Sexp::node("hatch", vec![Sexp::atom("edge"), Sexp::num(0.5)]),
    ];
    let priority = z.priority.saturating_add(board.zone_lift());
    if priority > 0 {
        fields.push(Sexp::node("priority", vec![Sexp::num(f64::from(priority))]));
    }
    fields.push(connect_pads(z.pads, z.clearance));
    fields.push(Sexp::node("min_thickness", vec![Sexp::num(z.min_width)]));
    fields.push(Sexp::node("filled_areas_thickness", vec![Sexp::atom("no")]));
    let mut fill = vec![
        Sexp::atom("yes"),
        Sexp::node("thermal_gap", vec![Sexp::num(z.thermal_gap)]),
        Sexp::node("thermal_bridge_width", vec![Sexp::num(z.spoke_width)]),
    ];
    match z.islands {
        ZoneIslands::Remove => {}
        ZoneIslands::Keep => fill.push(Sexp::node("island_removal_mode", vec![Sexp::num(1.0)])),
        ZoneIslands::RemoveBelow => {
            fill.push(Sexp::node("island_removal_mode", vec![Sexp::num(2.0)]));
            fill.push(Sexp::node(
                "island_area_min",
                vec![Sexp::num(z.island_min_area.unwrap_or(0.0))],
            ));
        }
    }
    fields.push(Sexp::node("fill", fill));
    fields.push(polygon(&z.outline));
    fields.extend(z.holes.iter().map(|h| polygon(h)));
    Sexp::node("zone", fields)
}

/// A teardrop as KiCad 9 writes one: a zone of the track's net on its layer, marked as a
/// teardrop, joined solid to its pad, with the polygon as its outline and as its fill, so that
/// netsmith's Gerbers and check, and KiCad, take the copper as it is (see `crate::teardrop`).
fn teardrop(
    board: &crate::stage::Designed,
    i: usize,
    drop: &crate::board::Teardrop,
    net: Sexp,
) -> Sexp {
    let pts = || {
        Sexp::node(
            "pts",
            drop.points
                .iter()
                .map(|p| Sexp::node("xy", vec![Sexp::num(p.x), Sexp::num(p.y)]))
                .collect(),
        )
    };
    let layer = drop.layer.name();
    Sexp::node(
        "zone",
        vec![
            net,
            Sexp::node("net_name", vec![Sexp::string(drop.net.clone())]),
            Sexp::node("layer", vec![Sexp::string(layer)]),
            uuid_for(&format!("{}/teardrop/{i}", board.name)),
            Sexp::node("name", vec![Sexp::string("$teardrop_padvia$")]),
            Sexp::node("hatch", vec![Sexp::atom("full"), Sexp::num(0.1)]),
            Sexp::node("priority", vec![Sexp::num(TEARDROP_PRIORITY)]),
            Sexp::node(
                "attr",
                vec![Sexp::node(
                    "teardrop",
                    vec![Sexp::node("type", vec![Sexp::atom("padvia")])],
                )],
            ),
            Sexp::node(
                "connect_pads",
                vec![
                    Sexp::atom("yes"),
                    Sexp::node("clearance", vec![Sexp::num(0.0)]),
                ],
            ),
            Sexp::node("min_thickness", vec![Sexp::num(TEARDROP_MIN_THICKNESS)]),
            Sexp::node("filled_areas_thickness", vec![Sexp::atom("no")]),
            Sexp::node(
                "fill",
                vec![
                    Sexp::atom("yes"),
                    Sexp::node("thermal_gap", vec![Sexp::num(THERMAL)]),
                    Sexp::node("thermal_bridge_width", vec![Sexp::num(THERMAL)]),
                ],
            ),
            Sexp::node("polygon", vec![pts()]),
            Sexp::node(
                "filled_polygon",
                vec![Sexp::node("layer", vec![Sexp::string(layer)]), pts()],
            ),
        ],
    )
}

/// The least width of a teardrop zone's fill, KiCad 9's for its own teardrops: a teardrop is
/// narrower than a pour's least width, and KiCad's filler (the cross-check fills the zones again)
/// would erase it at that.
pub(crate) const TEARDROP_MIN_THICKNESS: f64 = 0.0254;

/// The priority KiCad 9 gives its teardrop zones, above every pour, so that a pour KiCad fills
/// again keeps its clearance from them. Teardrops of one net that overlap (round a via two
/// tracks leave) take this and the numbers above it, one each ([`zone_priorities`]).
pub(crate) const TEARDROP_PRIORITY: f64 = 16962.0;

/// A shape drawn on the board edge layer: one `gr_rect` if it is a rectangle with square
/// corners, else the lines and arcs round it (a polygon outline's pieces as they are, issue
/// #57). `key` makes the uuids.
fn edge_cuts(shape: &BoardEdge, key: &str) -> Vec<Sexp> {
    let at = |p: Pt| vec![Sexp::num(p.x), Sexp::num(p.y)];
    let stroke = || {
        Sexp::node(
            "stroke",
            vec![
                Sexp::node("width", vec![Sexp::num(EDGE_WIDTH)]),
                Sexp::node("type", vec![Sexp::atom("default")]),
            ],
        )
    };
    let layer = || Sexp::node("layer", vec![Sexp::string("Edge.Cuts")]);
    if let BoardEdge::Round(shape) = shape
        && shape.radius == 0.0
    {
        return vec![Sexp::node(
            "gr_rect",
            vec![
                Sexp::node("start", at(shape.rect.min)),
                Sexp::node("end", at(shape.rect.max)),
                stroke(),
                Sexp::node("fill", vec![Sexp::atom("no")]),
                layer(),
                uuid_for(key),
            ],
        )];
    }
    shape
        .edges()
        .into_iter()
        .enumerate()
        .map(|(k, edge)| {
            let uuid = uuid_for(&format!("{key}/{k}"));
            match edge {
                Edge::Line(a, b) => Sexp::node(
                    "gr_line",
                    vec![
                        Sexp::node("start", at(a)),
                        Sexp::node("end", at(b)),
                        stroke(),
                        layer(),
                        uuid,
                    ],
                ),
                Edge::Arc { start, mid, end } => Sexp::node(
                    "gr_arc",
                    vec![
                        Sexp::node("start", at(start)),
                        Sexp::node("mid", at(mid)),
                        Sexp::node("end", at(end)),
                        stroke(),
                        layer(),
                        uuid,
                    ],
                ),
            }
        })
        .collect()
}

/// A keepout as a KiCad rule area: a zone with no net that says what it does not allow, in board
/// coordinates (also inside a footprint, as KiCad's board file has a footprint's zones). A
/// keepout of the board that forbids parts forbids their pads as well. One a part carries is
/// written in that part's footprint and allows pads: KiCad flags a footprint's own pads in its
/// own rule area (measured with KiCad 9.0.0, issue #1745: a mounting hole's pad in its screw
/// head), and `footprints` already keeps every other part, pads and all, out.
fn rule_area(board: &crate::stage::Designed, k: &KeepoutArea) -> Sexp {
    let layers: Vec<String> = k.layers.iter().map(|l| l.name().to_string()).collect();
    let corners = k.rect.corners().to_vec();
    rule_area_of(
        &format!("{}/keepout/{}", board.name, k.name),
        &k.name,
        &layers,
        Forbids {
            tracks: k.tracks,
            vias: k.vias,
            pads: k.parts && k.carrier.is_none(),
            copperpour: k.copper,
            footprints: k.parts,
        },
        &[corners],
    )
}

/// What a rule area does not allow.
struct Forbids {
    tracks: bool,
    vias: bool,
    pads: bool,
    copperpour: bool,
    footprints: bool,
}

/// A KiCad rule area on `layers`: its outline the first of `rings`, the others its holes.
fn rule_area_of(
    key: &str,
    name: &str,
    layers: &[String],
    forbids: Forbids,
    rings: &[Vec<Pt>],
) -> Sexp {
    let flag = |name: &str, forbidden: bool| {
        Sexp::node(
            name,
            vec![Sexp::atom(if forbidden {
                "not_allowed"
            } else {
                "allowed"
            })],
        )
    };
    let mut items = vec![
        Sexp::node("net", vec![Sexp::num(0.0)]),
        Sexp::node("net_name", vec![Sexp::string("")]),
        Sexp::node(
            "layers",
            layers.iter().map(|l| Sexp::string(l.clone())).collect(),
        ),
        uuid_for(key),
        Sexp::node("name", vec![Sexp::string(name.to_string())]),
        Sexp::node("hatch", vec![Sexp::atom("edge"), Sexp::num(0.5)]),
        Sexp::node(
            "connect_pads",
            vec![Sexp::node("clearance", vec![Sexp::num(0.0)])],
        ),
        Sexp::node("min_thickness", vec![Sexp::num(ZONE_MIN_THICKNESS)]),
        Sexp::node("filled_areas_thickness", vec![Sexp::atom("no")]),
        Sexp::node(
            "keepout",
            vec![
                flag("tracks", forbids.tracks),
                flag("vias", forbids.vias),
                flag("pads", forbids.pads),
                flag("copperpour", forbids.copperpour),
                flag("footprints", forbids.footprints),
            ],
        ),
        Sexp::node(
            "fill",
            vec![
                Sexp::node("thermal_gap", vec![Sexp::num(THERMAL)]),
                Sexp::node("thermal_bridge_width", vec![Sexp::num(THERMAL)]),
            ],
        ),
    ];
    for ring in rings {
        let points: Vec<Sexp> = ring
            .iter()
            .map(|c| Sexp::node("xy", vec![Sexp::num(c.x), Sexp::num(c.y)]))
            .collect();
        items.push(Sexp::node("polygon", vec![Sexp::node("pts", points)]));
    }
    Sexp::node("zone", items)
}

/// The rule areas that keep the pours of a sense pin's net off its sense copper
/// ([`crate::sense_carves`], issue #1174): one for each piece of the carve on each layer, named
/// `kelvin U1.1`, that forbids pours alone.
fn sense_rule_areas(board: &crate::stage::Routed) -> Vec<Sexp> {
    let mut out = Vec::new();
    for carve in crate::kelvin::sense_carves(board) {
        let name = format!("kelvin {}", carve.pin);
        for (layer, areas) in &carve.layers {
            for (i, area) in areas.iter().enumerate() {
                let mut rings = vec![area.outer.clone()];
                rings.extend(area.holes.iter().cloned());
                out.push(rule_area_of(
                    &format!(
                        "{}/kelvin/{}/{}/{i}",
                        board.placed.designed.name,
                        carve.pin,
                        layer.name()
                    ),
                    &name,
                    &[layer.name().to_string()],
                    Forbids {
                        tracks: false,
                        vias: false,
                        pads: false,
                        copperpour: true,
                        footprints: false,
                    },
                    &rings,
                ));
            }
        }
    }
    out
}

impl crate::stage::Routed {
    /// The text of a `.kicad_pcb` for the board, its pours and planes unfilled: what netsmith's own
    /// stages read the board from in memory (the check, the copper as data, the editor) and what
    /// `layout export` writes. [`Routed::kicad_pcb_filled`](crate::stage::Routed::kicad_pcb_filled) is the file `fab` writes.
    pub fn kicad_pcb(&self) -> String {
        board_tree(self).to_kicad_string()
    }
}

impl crate::stage::Routed {
    /// The text of the `.kicad_pcb` that `fab` writes (issue #1184): [`Routed::kicad_pcb`](crate::stage::Routed::kicad_pcb) with netsmith's
    /// own fill in each zone of the board that pours copper, the planes, the outer pours and the
    /// zones of the routes file. The fill is the one the Gerbers get ([`netsmith_geom::zone_fills`]:
    /// the clearances round other nets' copper, the thermal reliefs with the spokes KiCad's filler
    /// makes, the copper under the zone's minimum thickness and the copper islands taken out, the
    /// rule areas of a Kelvin sense pin kept clear), each piece of each layer one `filled_polygon`
    /// with its holes joined to its outline by bridges of no width, as KiCad keeps a fill
    /// ([`netsmith_geom::PolygonArea::fractured`]). The zones already say `(fill yes ...)`, so
    /// KiCad 9 reads them as filled: the board opens poured, and `kicad-cli pcb drc` checks this
    /// fill unless it is told to refill. KiCad refills a zone only when a person asks it to (`B`).
    ///
    /// The points are written to 0.1 µm (four decimals of a millimetre, [`netsmith_kicad::Sexp::num`]),
    /// so a fill is that much off the Gerbers' at most. netsmith reads the fill of a file it wrote
    /// as none and makes it again ([`netsmith_geom::ArtworkZone::filled`]), so its checks of the
    /// file are those of the board. An error is the filler's, the one [`crate::copper`] and the
    /// Gerbers would give for the board: two zones of different nets on one layer with one
    /// priority whose outlines overlap.
    ///
    /// A file KiCad cannot open is worse than one it opens unfilled (issue #1221), so a zone whose
    /// fill cannot be written as KiCad 9.0 reads it ([`fill_fault`]) is written unfilled, as
    /// [`Routed::kicad_pcb`](crate::stage::Routed::kicad_pcb) writes it, and [`FilledPcb::unfilled`] says which and why, for the notes.
    pub fn kicad_pcb_filled(&self) -> Result<FilledPcb, crate::CopperError> {
        let mut tree = board_tree(self);
        let unfilled = write_fills(self, &mut tree)?;
        let text = tree.to_kicad_string();
        // Each fill is held to KiCad's limit as it is added; this is the file as a whole.
        if netsmith_kicad::longest_line(&text) > netsmith_kicad::KICAD_LINE_MAX {
            return Ok(FilledPcb {
                text: self.kicad_pcb(),
                unfilled: vec![format!(
                    "the zones are written unfilled in the .kicad_pcb: with their fill it has a \
                     line longer than KiCad reads ({} bytes); {UNFILLED_HINT}",
                    netsmith_kicad::KICAD_LINE_MAX
                )],
            });
        }
        Ok(FilledPcb { text, unfilled })
    }
}

/// The `.kicad_pcb` that `fab` writes ([`Routed::kicad_pcb_filled`](crate::stage::Routed::kicad_pcb_filled)).
#[derive(Debug, Clone)]
pub struct FilledPcb {
    /// The text of the file.
    pub text: String,
    /// A line for each zone written unfilled because its fill could not be written as KiCad
    /// reads it, naming the zone and why: a warning of `fab-notes.txt`. Empty when every zone
    /// that pours copper holds its fill.
    pub unfilled: Vec<String>,
}

/// What the notes add to a zone written unfilled.
const UNFILLED_HINT: &str = "KiCad fills it when the zones are filled (B); the Gerbers hold \
    netsmith's fill";

/// Why KiCad 9.0 cannot read `fill`, a zone's `filled_polygon`s, as written, or `None` when it
/// can. KiCad refuses the whole board ("Failed to load board") for a line of the file longer than
/// [`netsmith_kicad::KICAD_LINE_MAX`]: issue #1221 was a plane's fill of 69,000 points written
/// on one line of 1.4 MB, which the writer now wraps ([`Sexp::to_kicad_string`]). The points are
/// numbers and each polygon has three at least ([`filled_polygon`]); this holds the text that is
/// written to it all the same, so that no change to the writer can make a board KiCad cannot open.
fn fill_fault(fill: &[Sexp]) -> Option<String> {
    for polygon in fill {
        let points: Vec<&Sexp> = polygon
            .find("pts")
            .map(|p| p.find_all("xy").collect())
            .unwrap_or_default();
        if points.len() < 3 {
            return Some(format!("a piece of its fill has {} points", points.len()));
        }
        let number = |s: &Sexp| {
            s.text()
                .and_then(|t| t.parse::<f64>().ok())
                .filter(|v| v.is_finite())
        };
        if let Some(bad) = points
            .iter()
            .find(|p| p.args().len() != 2 || p.args().iter().any(|a| number(a).is_none()))
        {
            let mut text = String::new();
            bad.write(&mut text);
            return Some(format!("a point of its fill is no number: {text}"));
        }
        // The zone's own indent is at most a few tabs more than the polygon's alone.
        let longest = netsmith_kicad::longest_line(&polygon.to_kicad_string()) + 8;
        if longest > netsmith_kicad::KICAD_LINE_MAX {
            return Some(format!(
                "its fill would have a line of {longest} bytes, longer than KiCad reads ({})",
                netsmith_kicad::KICAD_LINE_MAX
            ));
        }
    }
    None
}

/// The zone of `fields` (a `(zone` item's) as the notes name it: its net and its layers.
fn zone_label(fields: &[Sexp]) -> String {
    let zone = Sexp::List(fields.to_vec());
    let net = zone
        .find("net_name")
        .and_then(|n| n.args().first())
        .and_then(Sexp::text)
        .unwrap_or("")
        .to_string();
    let layers: Vec<&str> = ["layer", "layers"]
        .iter()
        .filter_map(|h| zone.find(h))
        .flat_map(|l| l.args().iter().filter_map(Sexp::text))
        .collect();
    format!("the zone of {net} on {}", layers.join(", "))
}

/// Adds the fill of each zone of the board in `tree` to it ([`Routed::kicad_pcb_filled`](crate::stage::Routed::kicad_pcb_filled)), and returns
/// a note for each zone left unfilled ([`fill_fault`]).
fn write_fills(
    board: &crate::stage::Routed,
    tree: &mut Sexp,
) -> Result<Vec<String>, crate::CopperError> {
    let err = |e: String| crate::CopperError(e);
    // The board's artwork is the one of its tree (`crate::artwork`), zone for zone.
    let art = board.artwork()?;
    if !art
        .zones
        .iter()
        .any(|z| z.keepout.is_none() && !z.teardrop && z.owner.is_empty())
    {
        return Ok(Vec::new());
    }
    let rules = board.designed().plot_rules();
    let outline = netsmith_geom::edge_outline(&art).map_err(err)?;
    let mut fills: Vec<Vec<Sexp>> = vec![Vec::new(); art.zones.len()];
    for layer in &art.copper {
        for (i, areas) in netsmith_geom::zone_fills(&art, layer, &outline, &rules).map_err(err)? {
            fills[i].extend(areas.iter().filter_map(|a| filled_polygon(layer, a)));
        }
    }
    // The zones of the board are the tree's `(zone` items, in the artwork's order; a
    // footprint's zones come before them in the artwork and are left as the library has them.
    let board_zones: Vec<usize> = (0..art.zones.len())
        .filter(|&i| art.zones[i].owner.is_empty())
        .collect();
    let Sexp::List(items) = tree else {
        return Ok(Vec::new());
    };
    let mut unfilled = Vec::new();
    let zones = items.iter_mut().filter(|i| i.head() == Some("zone"));
    for (item, &i) in zones.zip(&board_zones) {
        if let Sexp::List(fields) = item {
            unfilled.extend(add_fill(fields, std::mem::take(&mut fills[i])));
        }
    }
    Ok(unfilled)
}

/// Adds `fill` to the fields of a `(zone`, or leaves the zone unfilled and says why when KiCad
/// could not read the fill as written ([`fill_fault`]).
fn add_fill(fields: &mut Vec<Sexp>, mut fill: Vec<Sexp>) -> Option<String> {
    match fill_fault(&fill) {
        None => {
            fields.append(&mut fill);
            None
        }
        Some(why) => Some(format!(
            "{} is written unfilled in the .kicad_pcb: {why}; {UNFILLED_HINT}",
            zone_label(fields)
        )),
    }
}

/// One piece of a zone's fill as KiCad's `(filled_polygon (layer ...) (pts ...))`: its outline
/// and holes as one ring, each point as the file writes it, and no point that is the one
/// before it once written. `None` for a piece that is no polygon once written. A plane's piece
/// can have tens of thousands of points: KiCad 9.0.0 refused the whole board for one written on
/// a line longer than 1,000,000 bytes (issue #1221), so [`Sexp::to_kicad_string`] writes the
/// points of a `pts` a line of about 100 bytes at a time, and [`fill_fault`] holds the text to
/// KiCad's limit.
fn filled_polygon(layer: &str, area: &netsmith_geom::PolygonArea) -> Option<Sexp> {
    let mut points: Vec<(String, String)> = Vec::new();
    for p in area.fractured() {
        let q = (netsmith_kicad::fmt_num(p.x), netsmith_kicad::fmt_num(p.y));
        if points.last() != Some(&q) {
            points.push(q);
        }
    }
    while points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if points.len() < 3 {
        return None;
    }
    Some(Sexp::node(
        "filled_polygon",
        vec![
            Sexp::node("layer", vec![Sexp::string(layer)]),
            Sexp::node(
                "pts",
                points
                    .into_iter()
                    .map(|(x, y)| Sexp::node("xy", vec![Sexp::atom(&x), Sexp::atom(&y)]))
                    .collect(),
            ),
        ],
    ))
}

/// The `.kicad_pcb` of the board as a tree, before it is written as text: what
/// [`crate::copper`] reads the board's copper from, so that it is the copper of the file.
pub(crate) fn board_tree(board: &crate::stage::Routed) -> Sexp {
    let nets = NetNumbers::of(board.designed());

    let mut items = vec![
        Sexp::atom("kicad_pcb"),
        Sexp::node("version", vec![Sexp::atom(VERSION)]),
        Sexp::node("generator", vec![Sexp::string("netsmith")]),
        Sexp::node(
            "generator_version",
            vec![Sexp::string(env!("CARGO_PKG_VERSION"))],
        ),
        Sexp::node(
            "general",
            vec![
                Sexp::node(
                    "thickness",
                    vec![Sexp::num(
                        board
                            .placed
                            .designed
                            .process
                            .stackup
                            .chosen_thickness()
                            .expect("a board is only made once its thickness is chosen"),
                    )],
                ),
                Sexp::node("legacy_teardrops", vec![Sexp::atom("no")]),
            ],
        ),
        Sexp::node(
            "paper",
            vec![Sexp::string(paper_for(&board.placed.designed.outline))],
        ),
        Sexp::node(
            "title_block",
            vec![Sexp::node(
                "title",
                vec![Sexp::string(board.placed.designed.name.clone())],
            )],
        ),
        layer_table(board.designed()),
        setup(board.designed()),
        Sexp::node("net", vec![Sexp::num(0.0), Sexp::string("")]),
    ];
    for (i, net) in board.placed.designed.nets.iter().enumerate() {
        items.push(Sexp::node(
            "net",
            vec![Sexp::num((i + 1) as f64), Sexp::string(net.name.clone())],
        ));
    }
    for part in &board.placed.designed.parts {
        items.push(footprint(board.placed(), part, &nets));
    }
    let net_number = |name: &str| {
        let i = board
            .placed
            .designed
            .nets
            .iter()
            .position(|n| n.name == name)
            .expect("routed copper is on a net of the board");
        Sexp::node("net", vec![Sexp::num((i + 1) as f64)])
    };
    for (i, track) in board.tracks.iter().enumerate() {
        let at = |p: crate::geometry::Pt| vec![Sexp::num(p.x), Sexp::num(p.y)];
        // An arc is KiCad's `(arc (start) (mid) (end))`, a straight track its `segment`.
        let (kind, mid) = match track.mid {
            Some(mid) => ("arc", vec![Sexp::node("mid", at(mid))]),
            None => ("segment", Vec::new()),
        };
        let mut fields = vec![Sexp::node("start", at(track.from))];
        fields.extend(mid);
        fields.extend([
            Sexp::node("end", at(track.to)),
            Sexp::node("width", vec![Sexp::num(track.width)]),
            Sexp::node("layer", vec![Sexp::string(track.layer.name())]),
            net_number(&track.net),
            uuid_for(&format!("{}/track/{i}", board.placed.designed.name)),
        ]);
        items.push(Sexp::node(kind, fields));
    }
    for (i, via) in board.vias.iter().enumerate() {
        // A through via joins F.Cu and B.Cu. A blind or a buried via (issue #1015) names the two
        // layers it ends on, and KiCad's type: `micro` for one between neighbouring layers, the
        // laser-drilled blind via of an HDI process, `blind` for any other, as KiCad calls a
        // buried via too.
        let mut fields = Vec::new();
        let (from, to) = match via.span {
            None => ("F.Cu", "B.Cu"),
            Some(span) => {
                let (a, b) = span.positions(board.designed().copper_count());
                fields.push(Sexp::atom(if b == a + 1 { "micro" } else { "blind" }));
                (span.from.name(), span.to.name())
            }
        };
        fields.extend([
            Sexp::node("at", vec![Sexp::num(via.at.x), Sexp::num(via.at.y)]),
            Sexp::node("size", vec![Sexp::num(via.diameter)]),
            Sexp::node("drill", vec![Sexp::num(via.drill)]),
            Sexp::node("layers", vec![Sexp::string(from), Sexp::string(to)]),
            net_number(&via.net),
            uuid_for(&format!("{}/via/{i}", board.placed.designed.name)),
        ]);
        items.push(Sexp::node("via", fields));
    }
    for (i, drop) in board.teardrops.iter().enumerate() {
        items.push(teardrop(board.designed(), i, drop, net_number(&drop.net)));
    }
    // A zone of the routes file of a plane's or a pour's own net on its layer restates it; a
    // zone of another net is written above it ([`Routed::zone_lift`](crate::stage::Routed::zone_lift)) and has its area.
    for plane in board
        .placed
        .designed
        .planes
        .iter()
        .filter(|p| !board.replaced(p.layer, &p.net))
    {
        items.push(zone(board.designed(), plane, net_number(&plane.net)));
    }
    // An outer pour is the same zone on an outer layer; KiCad fills it round the tracks.
    for pour in board
        .placed
        .designed
        .pours
        .iter()
        .filter(|p| !board.replaced(p.layer, &p.net))
    {
        let layer = Plane {
            layer: pour.layer,
            net: pour.net.clone(),
        };
        let fill = Fill::of(board.designed(), Some(pour));
        items.push(zone_with(
            board.designed(),
            &layer,
            net_number(&pour.net),
            &fill,
        ));
    }
    for (i, z) in board.zones.iter().enumerate() {
        items.push(fixed_zone(board, i, z, net_number(&z.net)));
    }
    // A keepout that only limits height is no rule area: KiCad has nothing to say about it.
    // One a part carries is in the part's footprint ([`footprint`]).
    for area in board
        .placed()
        .keepout_areas()
        .iter()
        .filter(|a| a.carrier.is_none() && a.forbids_anything())
    {
        items.push(rule_area(board.designed(), area));
    }
    // The pours of a sense pin's net keep off its sense copper (issue #1174).
    items.extend(sense_rule_areas(board));
    items.extend(edge_cuts(
        &board.designed().edge(),
        &format!("{}/outline", board.placed.designed.name),
    ));
    for (cutout, shape) in board.designed().cutout_shapes() {
        items.extend(edge_cuts(
            &BoardEdge::Round(shape),
            &format!("{}/cutout/{}", board.placed.designed.name, cutout.name),
        ));
    }
    let mut tree = Sexp::List(items);
    distinct_priorities(&mut tree);
    tree
}

/// Gives the zones of the board in `tree` the priorities [`zone_priorities`] finds, so that no
/// two zones of one net that meet on a layer share a priority. KiCad 9 (9.0.8, not 9.0.0) calls
/// two such zones an error, `zones_intersect` ("intersecting zones must have distinct
/// priorities"): the teardrops round a via that two tracks of one net leave are two zones, each
/// at KiCad's teardrop priority. A zone of a footprint and a rule area keep theirs.
fn distinct_priorities(tree: &mut Sexp) {
    let Sexp::List(items) = &*tree else {
        return;
    };
    let count = items.iter().filter(|i| i.head() == Some("zone")).count();
    if count < 2 {
        return;
    }
    let Ok(art) = netsmith_geom::Artwork::from_sexp(tree) else {
        return;
    };
    // The zones of the board are the tree's `(zone` items, in the artwork's order; a
    // footprint's zones come before them in the artwork.
    let zones: Vec<&netsmith_geom::ArtworkZone> =
        art.zones.iter().filter(|z| z.owner.is_empty()).collect();
    if zones.len() != count {
        return;
    }
    let priorities = zone_priorities(&zones);
    let Sexp::List(items) = tree else {
        return;
    };
    let written = items.iter_mut().filter(|i| i.head() == Some("zone"));
    for (item, (z, &p)) in written.zip(zones.iter().zip(&priorities)) {
        if p != z.priority {
            set_priority(item, p);
        }
    }
}

/// The priority of each of `zones` (the zones of a board, in the file's order) as written: each
/// zone's own, but where zones of one priority include two of one net that meet on a layer, each
/// zone of that priority one of its own, the first in the file the highest, and the zones of
/// higher priorities raised as far as that needs. The order is the one netsmith's fill already
/// takes ([`netsmith_geom::zone_fills`]: the higher priority first, of equal ones the one first
/// in the file), so the copper is the same: the numbers only say it, as KiCad 9 asks. A
/// priority where two zones of different nets overlap (not teardrops) is left as it is: the
/// fill refuses that board, and an order the writer chose would hide it. A rule area keeps its
/// priority and takes no part.
pub(crate) fn zone_priorities(zones: &[&netsmith_geom::ArtworkZone]) -> Vec<u32> {
    let boxes: Vec<Option<[f64; 4]>> = zones.iter().map(|z| outline_box(z)).collect();
    let meet = |a: usize, b: usize| match (boxes[a], boxes[b]) {
        (Some(p), Some(q)) => {
            const EPS: f64 = 1e-6;
            p[0] <= q[2] + EPS && q[0] <= p[2] + EPS && p[1] <= q[3] + EPS && q[1] <= p[3] + EPS
        }
        _ => false,
    } && share_layer(zones[a], zones[b]);
    let mut out: Vec<u32> = zones.iter().map(|z| z.priority).collect();
    // The lowest first; of equal priorities, the one last in the file.
    let mut order: Vec<usize> = (0..zones.len())
        .filter(|&i| zones[i].keepout.is_none())
        .collect();
    order.sort_by(|&a, &b| zones[a].priority.cmp(&zones[b].priority).then(b.cmp(&a)));
    let mut top: Option<u32> = None;
    for group in order.chunk_by(|&a, &b| zones[a].priority == zones[b].priority) {
        let pairs = || {
            group
                .iter()
                .enumerate()
                .flat_map(move |(k, &a)| group[k + 1..].iter().map(move |&b| (a, b)))
        };
        let tied = pairs().any(|(a, b)| zones[a].net == zones[b].net && meet(a, b));
        let refused = || {
            pairs().any(|(a, b)| {
                let (za, zb) = (zones[a], zones[b]);
                za.net != zb.net
                    && !za.teardrop
                    && !zb.teardrop
                    && meet(a, b)
                    && netsmith_geom::zones_overlap(za, zb)
            })
        };
        let order_them = tied && !refused();
        let base = zones[group[0]]
            .priority
            .max(top.map_or(0, |t| t.saturating_add(1)));
        let mut p = base;
        for &i in group {
            out[i] = p;
            if order_them {
                p = p.saturating_add(1);
            }
        }
        top = group.last().map(|&i| out[i]);
    }
    out
}

/// The box round a zone's outline, `[min x, min y, max x, max y]`.
fn outline_box(z: &netsmith_geom::ArtworkZone) -> Option<[f64; 4]> {
    let mut points = z.outlines.iter().flatten();
    let first = points.next()?;
    Some(points.fold([first.x, first.y, first.x, first.y], |b, p| {
        [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)]
    }))
}

/// Whether two zones have a layer in common (a layer set such as `F&B.Cu` or `*.Cu` is taken to).
fn share_layer(a: &netsmith_geom::ArtworkZone, b: &netsmith_geom::ArtworkZone) -> bool {
    let wide = |z: &netsmith_geom::ArtworkZone| z.layers.iter().any(|l| l.contains(['*', '&']));
    wide(a) || wide(b) || a.layers.iter().any(|l| b.layers.contains(l))
}

/// Sets the `(priority N)` of a `(zone`, after its `hatch` when it has none.
fn set_priority(zone: &mut Sexp, priority: u32) {
    let Sexp::List(fields) = zone else {
        return;
    };
    let node = Sexp::node("priority", vec![Sexp::num(f64::from(priority))]);
    if let Some(at) = fields.iter().position(|f| f.head() == Some("priority")) {
        fields[at] = node;
    } else {
        let at = fields
            .iter()
            .position(|f| f.head() == Some("hatch"))
            .map_or(fields.len(), |h| h + 1);
        fields.insert(at, node);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::board::tests::led_design;
    use crate::board::{LayerId, Track};
    use crate::geometry::Pt;

    use super::*;

    fn led() -> crate::stage::Routed {
        crate::board::tests::led_board()
    }

    fn parsed(board: &crate::stage::Routed) -> Sexp {
        Sexp::parse(&board.kicad_pcb()).unwrap()
    }

    fn footprint_of<'a>(pcb: &'a Sexp, refdes: &str) -> &'a Sexp {
        pcb.find_all("footprint")
            .find(|f| {
                f.find_all("property").any(|p| {
                    p.args().first().and_then(Sexp::text) == Some("Reference")
                        && p.args().get(1).and_then(Sexp::text) == Some(refdes)
                })
            })
            .unwrap_or_else(|| panic!("no footprint {refdes}"))
    }

    fn pad_net<'a>(fp: &'a Sexp, number: &str) -> Option<(&'a str, &'a str)> {
        let pad = fp
            .find_all("pad")
            .find(|p| p.args().first().and_then(Sexp::text) == Some(number))?;
        let net = pad.find("net")?;
        Some((net.args()[0].text()?, net.args()[1].text()?))
    }

    #[test]
    fn writes_the_header_the_layers_and_the_net_list() {
        let pcb = parsed(&led());
        assert_eq!(pcb.head(), Some("kicad_pcb"));
        assert_eq!(
            pcb.find("version").unwrap().args()[0].text(),
            Some("20241229")
        );
        assert_eq!(
            pcb.find("generator").unwrap().args()[0].text(),
            Some("netsmith")
        );
        assert_eq!(pcb.find("paper").unwrap().args()[0].text(), Some("A4"));
        let layers = pcb.find("layers").unwrap();
        assert!(layers.find("0").is_some() && layers.find("2").is_some());
        assert!(layers.find("25").is_some(), "Edge.Cuts");
        let nets: Vec<(&str, &str)> = pcb
            .find_all("net")
            .map(|n| (n.args()[0].text().unwrap(), n.args()[1].text().unwrap()))
            .collect();
        // Net names carry no sheet prefix.
        assert_eq!(
            nets,
            [
                ("0", ""),
                ("1", "GND"),
                ("2", "VCC"),
                ("3", "net-led.anode")
            ]
        );
    }

    #[test]
    fn every_footprint_is_placed_with_its_reference_and_value() {
        let mut board = led();
        board
            .placed
            .designed
            .parts
            .iter_mut()
            .for_each(|p| p.rotation = 0.0);
        let pcb = parsed(&board);
        assert_eq!(pcb.find_all("footprint").count(), 3);
        let r1 = footprint_of(&pcb, "R1");
        assert_eq!(r1.args()[0].text(), Some("Resistor_SMD:R_0402_1005Metric"));
        let at = r1.find("at").unwrap();
        let placed = board.designed().part("R1").unwrap().at;
        assert_eq!(at.args()[0].text(), Some(fmt(placed.x).as_str()));
        assert_eq!(at.args()[1].text(), Some(fmt(placed.y).as_str()));
        assert_eq!(at.args().len(), 2, "no angle when it is zero");
        let value = r1
            .find_all("property")
            .find(|p| p.args()[0].text() == Some("Value"))
            .unwrap();
        assert_eq!(value.args()[1].text(), Some("300"));
        assert!(r1.find("model").is_some(), "the library's 3D model is kept");
    }

    #[test]
    fn a_part_on_the_back_is_written_flipped_on_the_back_layers() {
        let mut board = led();
        let (r1_at, r1_pad2) = {
            let r1 = board.designed().part("R1").unwrap();
            (r1.at, r1.footprint.pads_numbered("2").next().unwrap().at)
        };
        board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == "R1")
            .unwrap()
            .side = crate::board::Side::Back;
        let pcb = parsed(&board);
        let r1 = footprint_of(&pcb, "R1");
        assert_eq!(r1.find("layer").unwrap().args()[0].text(), Some("B.Cu"));
        let at = r1.find("at").unwrap();
        assert_eq!(at.args()[0].text(), Some(fmt(r1_at.x).as_str()));
        // KiCad's flip mirrors in y and turns by a half (#553): the footprint is turned 180, the
        // pad's y is negated, and it is on the back layers.
        assert_eq!(at.args()[2].text(), Some("180"));
        let pad2 = r1
            .find_all("pad")
            .find(|p| p.args()[0].text() == Some("2"))
            .unwrap();
        let pad_at = pad2.find("at").unwrap();
        assert_eq!(pad_at.args()[0].text(), Some(fmt(r1_pad2.x).as_str()));
        assert_eq!(pad_at.args()[1].text(), Some(fmt(-r1_pad2.y).as_str()));
        let layers: Vec<&str> = pad2
            .find("layers")
            .unwrap()
            .args()
            .iter()
            .filter_map(Sexp::text)
            .collect();
        assert!(
            layers.contains(&"B.Cu") && layers.contains(&"B.Paste"),
            "{layers:?}"
        );
        assert!(!layers.iter().any(|l| l.starts_with("F.")), "{layers:?}");
        // Silkscreen text and the courtyard are on the back, and the text is mirrored.
        let reference = r1
            .find_all("property")
            .find(|p| p.args()[0].text() == Some("Reference"))
            .unwrap();
        assert_eq!(
            reference.find("layer").unwrap().args()[0].text(),
            Some("B.SilkS")
        );
        assert!(reference.find("effects").unwrap().find("justify").is_some());
        let r1_text = r1.to_kicad_string();
        assert!(
            !r1_text.contains("F.CrtYd") && !r1_text.contains("F.SilkS"),
            "{r1_text}"
        );
        // The others are still on the front.
        let d1 = footprint_of(&pcb, "D1");
        assert_eq!(d1.find("layer").unwrap().args()[0].text(), Some("F.Cu"));
    }

    /// A number of the file.
    fn number(node: &Sexp, k: usize) -> f64 {
        node.args()
            .get(k)
            .and_then(Sexp::text)
            .map_or(0.0, |t| t.parse().unwrap())
    }

    /// A back-face footprint with nothing symmetric about it, turned 30: KiCad reads the file
    /// as its `at`, its orientation and points of its frame mirrored in y (`FOOTPRINT::Flip`),
    /// and places the 3D model with the same mirror (`RENDER_3D_OPENGL`, `STEP_PCB_MODEL::
    /// getModelLocation`). Read that way, the pads, the drawings and the model
    /// are where netsmith puts them (`Placed::to_board`), which a mirror in x at the same
    /// angle puts a half turn away (#553).
    #[test]
    fn kicad_reads_a_back_footprint_where_netsmith_places_it() {
        let mut board = led();
        let r1 = board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == "R1")
            .unwrap();
        r1.footprint = crate::footprint::Footprint::parse(
            "T:Lopsided",
            r#"(footprint "Lopsided"
                (property "Reference" "REF**" (at 0 -2 0) (layer "F.SilkS")
                    (effects (font (size 1 1) (thickness 0.15))))
                (fp_line (start 1 1) (end 2.5 -0.5) (stroke (width 0.1) (type solid))
                    (layer "F.SilkS"))
                (pad "1" smd roundrect (at 1.2 0.4 90) (size 0.6 0.9) (layers "F.Cu" "F.Mask"))
                (pad "2" smd rect (at -0.7 -1.3) (size 0.5 0.5) (layers "F.Cu" "F.Mask"))
                (model "${KICAD9_3DMODEL_DIR}/X.wrl" (offset (xyz 0 0 0)) (scale (xyz 1 1 1))
                    (rotate (xyz 0 0 0))))"#,
        )
        .unwrap();
        r1.side = crate::board::Side::Back;
        r1.rotation = 30.0;
        let part = board.designed().part("R1").unwrap().clone();
        let pcb = parsed(&board);
        let r1 = footprint_of(&pcb, "R1");
        let at = r1.find("at").unwrap();
        let (origin, angle) = (Pt::new(number(at, 0), number(at, 1)), number(at, 2));
        assert_eq!(
            angle, 210.0,
            "KiCad's orientation is netsmith's plus a half"
        );
        let kicad = |local: Pt| origin + local.rotate(angle);
        let close =
            |a: Pt, b: Pt| assert!((a.x - b.x).hypot(a.y - b.y) < 1e-9, "{a:?} against {b:?}");
        for (pad, file) in part.footprint.pads.iter().zip(r1.find_all("pad")) {
            let at = file.find("at").unwrap();
            close(
                kicad(Pt::new(number(at, 0), number(at, 1))),
                part.pad_centre(pad),
            );
        }
        // Pad 1's own turn of 90 is negated with the footprint's flip, and the file writes it
        // with the footprint's: 210 - 90.
        let pad1 = r1.find("pad").unwrap();
        assert_eq!(number(pad1.find("at").unwrap(), 2), 120.0);
        let line = r1.find("fp_line").unwrap();
        let point = |n: &str| {
            let p = line.find(n).unwrap();
            kicad(Pt::new(number(p, 0), number(p, 1)))
        };
        close(point("start"), part.to_board(Pt::new(1.0, 1.0)));
        close(point("end"), part.to_board(Pt::new(2.5, -0.5)));
        // The model: KiCad mirrors a point of it in y in the footprint's frame on the back.
        for m in [Pt::new(1.0, 0.0), Pt::new(0.3, 2.0)] {
            close(kicad(Pt::new(m.x, -m.y)), part.to_board(m));
        }
    }

    #[test]
    fn a_front_footprint_keeps_its_rotation_and_its_points() {
        let mut board = led();
        board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == "R1")
            .unwrap()
            .rotation = 30.0;
        let part = board.designed().part("R1").unwrap().clone();
        let pcb = parsed(&board);
        let r1 = footprint_of(&pcb, "R1");
        let at = r1.find("at").unwrap();
        assert_eq!(number(at, 2), 30.0);
        let pad = r1.find("pad").unwrap();
        let local = part.footprint.pads[0].at;
        assert_eq!(
            (
                number(pad.find("at").unwrap(), 0),
                number(pad.find("at").unwrap(), 1)
            ),
            (local.x, local.y)
        );
    }

    /// A footprint of a project's own library with no properties at all (issue #1552): the board
    /// file still names its designator and value, so a keep-out zone it carries is read back with
    /// its part, not as the board's.
    #[test]
    fn a_footprint_with_no_properties_is_written_with_a_reference_and_a_value() {
        let mut board = led();
        board.placed.designed.parts[1].footprint = crate::footprint::Footprint::parse(
            "T:Bare",
            r#"(footprint "Bare"
                (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask"))
                (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask"))
                (zone (net 0) (net_name "") (layers "F.Cu") (name "bare keepout")
                    (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25)
                    (keepout (tracks not_allowed) (vias not_allowed) (pads allowed)
                        (copperpour not_allowed) (footprints allowed))
                    (fill (thermal_gap 0.5) (thermal_bridge_width 0.5))
                    (polygon (pts (xy -2 -2) (xy 2 -2) (xy 2 2) (xy -2 2)))))"#,
        )
        .unwrap();
        let refdes = board.placed.designed.parts[1].refdes.clone();
        let value = board.placed.designed.parts[1].value.clone();
        let text = board.kicad_pcb();
        let pcb = Sexp::parse(&text).unwrap();
        let fp = footprint_of(&pcb, &refdes);
        let value_property = fp
            .find_all("property")
            .find(|p| p.args().first().and_then(Sexp::text) == Some("Value"))
            .expect("a Value property");
        assert_eq!(value_property.args()[1].text(), Some(value.as_str()));
        let art = netsmith_geom::Artwork::parse(&text).unwrap();
        let zone = art
            .zones
            .iter()
            .find(|z| z.name == "bare keepout")
            .expect("the footprint's keep-out zone");
        assert_eq!(zone.owner, refdes);
    }

    /// The reference property of a footprint and its `fp_text user` items.
    fn silk_of<'a>(pcb: &'a Sexp, refdes: &str) -> (&'a Sexp, Vec<&'a Sexp>) {
        let fp = footprint_of(pcb, refdes);
        let property = fp
            .find_all("property")
            .find(|p| p.args()[0].text() == Some("Reference"))
            .unwrap();
        let texts = fp
            .find_all("fp_text")
            .filter(|t| t.args()[0].text() == Some("user"))
            .filter(|t| {
                t.find("layer")
                    .and_then(|l| l.args()[0].text())
                    .is_some_and(|l| l.ends_with("SilkS"))
            })
            .collect();
        (property, texts)
    }

    #[test]
    fn a_part_that_prints_nothing_keeps_its_designator_as_a_hidden_property() {
        let mut board = led();
        board.placed.designed.parts[0].silk = Silk::Nothing;
        let refdes = board.placed.designed.parts[0].refdes.clone();
        let other = board.placed.designed.parts[1].refdes.clone();
        let pcb = parsed(&board);
        let (property, texts) = silk_of(&pcb, &refdes);
        assert_eq!(property.args()[1].text(), Some(refdes.as_str()));
        assert!(property.find("hide").is_some(), "the reference is hidden");
        assert!(texts.is_empty(), "and nothing takes its place");
        let (property, _) = silk_of(&pcb, &other);
        assert!(property.find("hide").is_none(), "the others print theirs");
    }

    #[test]
    fn a_part_that_prints_a_text_has_it_in_the_place_of_its_reference() {
        let mut board = led();
        board.placed.designed.parts[0].silk = Silk::Text("5V".into());
        let refdes = board.placed.designed.parts[0].refdes.clone();
        let pcb = parsed(&board);
        let (property, texts) = silk_of(&pcb, &refdes);
        assert_eq!(property.args()[1].text(), Some(refdes.as_str()));
        assert!(property.find("hide").is_some());
        assert_eq!(texts.len(), 1);
        let text = texts[0];
        assert_eq!(text.args()[1].text(), Some("5V"));
        assert_eq!(text.find("at"), property.find("at"));
        assert_eq!(text.find("layer"), property.find("layer"));
        assert!(text.find("effects").unwrap().find("hide").is_none());
    }

    #[test]
    fn a_text_on_a_part_on_the_back_is_on_the_back_silkscreen() {
        let mut board = led();
        board.placed.designed.parts[0].side = crate::board::Side::Back;
        board.placed.designed.parts[0].silk = Silk::Text("5V".into());
        let refdes = board.placed.designed.parts[0].refdes.clone();
        let pcb = parsed(&board);
        let (_, texts) = silk_of(&pcb, &refdes);
        assert_eq!(texts.len(), 1);
        assert_eq!(
            texts[0].find("layer").unwrap().args()[0].text(),
            Some("B.SilkS")
        );
    }

    #[test]
    fn a_reference_is_never_written_smaller_than_the_process_prints() {
        let mut board = led();
        // A library that draws its references at 0.5 mm with a thin stroke.
        let source = board.placed.designed.parts[0]
            .footprint
            .source
            .to_kicad_string();
        board.placed.designed.parts[0].footprint.source = Sexp::parse(
            &source
                .replace("(size 1 1)", "(size 0.5 0.6)")
                .replace("(thickness 0.15)", "(thickness 0.08)"),
        )
        .unwrap();
        let pcb = parsed(&board);
        let refdes = board.placed.designed.parts[0].refdes.clone();
        let fp = footprint_of(&pcb, &refdes);
        let reference = fp
            .find_all("property")
            .find(|p| p.args()[0].text() == Some("Reference"))
            .unwrap();
        let font = reference.find("effects").unwrap().find("font").unwrap();
        let size: Vec<&str> = font
            .find("size")
            .unwrap()
            .args()
            .iter()
            .filter_map(Sexp::text)
            .collect();
        assert_eq!(size, ["1", "1"], "{}", font.to_kicad_string());
        assert_eq!(
            font.find("thickness").unwrap().args()[0].text(),
            Some("0.15")
        );
    }

    fn fmt(v: f64) -> String {
        netsmith_kicad::fmt_num(v)
    }

    #[test]
    fn a_straight_track_is_a_segment_and_an_arc_is_an_arc_through_its_mid_point() {
        let mut board = led();
        let mid = Pt::new(11.0, 10.4);
        board.tracks.push(Track::straight(
            "GND",
            LayerId::Top,
            Pt::new(10.0, 10.0),
            Pt::new(10.5, 10.0),
            0.2,
        ));
        board.tracks.push(Track {
            mid: Some(mid),
            ..Track::straight(
                "GND",
                LayerId::Top,
                Pt::new(10.5, 10.0),
                Pt::new(11.3, 10.8),
                0.2,
            )
        });
        let pcb = parsed(&board);
        let segment = pcb.find("segment").expect("a segment");
        assert_eq!(segment.find("start").unwrap().args()[0].text(), Some("10"));
        let arc = pcb.find("arc").expect("an arc");
        let numbers = |key: &str| -> Vec<&str> {
            arc.find(key)
                .unwrap()
                .args()
                .iter()
                .filter_map(Sexp::text)
                .collect()
        };
        assert_eq!(numbers("start"), ["10.5", "10"]);
        assert_eq!(numbers("mid"), ["11", "10.4"]);
        assert_eq!(numbers("end"), ["11.3", "10.8"]);
        assert_eq!(numbers("layer"), ["F.Cu"]);
        assert_eq!(numbers("width"), ["0.2"]);
    }

    #[test]
    fn each_pad_carries_its_net() {
        let pcb = parsed(&led());
        let d1 = footprint_of(&pcb, "D1");
        let j1 = footprint_of(&pcb, "J1");
        let r1 = footprint_of(&pcb, "R1");
        assert_eq!(pad_net(d1, "1"), Some(("1", "GND")));
        assert_eq!(pad_net(d1, "2"), Some(("3", "net-led.anode")));
        assert_eq!(pad_net(j1, "1"), Some(("2", "VCC")));
        assert_eq!(pad_net(j1, "2"), Some(("1", "GND")));
        assert_eq!(pad_net(r1, "1"), Some(("2", "VCC")));
        assert_eq!(pad_net(r1, "2"), Some(("3", "net-led.anode")));
    }

    #[test]
    fn pads_that_share_a_number_share_a_net_and_a_pad_on_no_net_has_none() {
        let mut design = led_design();
        design.parts.push(netsmith_core::Part {
            provides: Vec::new(),
            declared_kind: netsmith_testkit::std_kind("LinearRegulator")
                .and_then(netsmith_core::PartKind::from_word),
            refdes: "U1".into(),
            kind: "LinearRegulator".into(),
            value: "LDO".into(),
            package: Some("SOT-223".into()),
            path: String::new(),
            pins: Vec::new(),
        });
        design.nets[0].pins.push(netsmith_core::PinRef {
            refdes: "U1".into(),
            pin: "2".into(),
        });
        let pcb = parsed(&crate::board::tests::unplaced_board(&design));
        let u1 = footprint_of(&pcb, "U1");
        let on_net: Vec<_> = u1
            .find_all("pad")
            .filter(|p| p.args()[0].text() == Some("2"))
            .map(|p| {
                p.find("net")
                    .map(|n| n.args()[1].text().unwrap().to_string())
            })
            .collect();
        assert_eq!(on_net, [Some("GND".to_string()), Some("GND".to_string())]);
        assert_eq!(pad_net(u1, "1"), None);
    }

    #[test]
    fn the_outline_is_on_edge_cuts() {
        let board = led();
        let pcb = parsed(&board);
        let rect = pcb.find("gr_rect").unwrap();
        assert_eq!(
            rect.find("layer").unwrap().args()[0].text(),
            Some("Edge.Cuts")
        );
        let corner = |name: &str| -> Pt {
            let n = rect.find(name).unwrap();
            Pt::new(
                n.args()[0].text().unwrap().parse().unwrap(),
                n.args()[1].text().unwrap().parse().unwrap(),
            )
        };
        assert_eq!(corner("start"), board.placed.designed.outline.min);
        assert_eq!(corner("end"), board.placed.designed.outline.max);
    }

    #[test]
    fn uuids_are_valid_unique_and_stable() {
        fn collect(node: &Sexp, out: &mut Vec<String>) {
            if node.head() == Some("uuid") {
                out.push(node.args()[0].text().unwrap().to_string());
            }
            for child in node.args() {
                collect(child, out);
            }
        }
        let text = led().kicad_pcb();
        let mut uuids = Vec::new();
        collect(&Sexp::parse(&text).unwrap(), &mut uuids);
        assert!(uuids.len() > 40);
        assert!(uuids.iter().all(|u| Uuid::parse_str(u).is_ok()));
        assert_eq!(uuids.iter().collect::<HashSet<_>>().len(), uuids.len());
        assert_eq!(text, led().kicad_pcb());
    }

    #[test]
    fn nothing_from_the_library_file_header_is_copied() {
        let text = led().kicad_pcb();
        assert_eq!(text.matches("(generator ").count(), 1);
        assert_eq!(text.matches("(version ").count(), 1);
        assert!(!text.contains("REF**"));
    }

    #[test]
    fn a_rotated_part_writes_its_angle_on_the_footprint_and_its_pads() {
        let mut board = led();
        board
            .placed
            .designed
            .parts
            .iter_mut()
            .find(|p| p.refdes == "R1")
            .unwrap()
            .rotation = 90.0;
        let pcb = parsed(&board);
        let r1 = footprint_of(&pcb, "R1");
        assert_eq!(r1.find("at").unwrap().args()[2].text(), Some("90"));
        let pad = r1.find("pad").unwrap();
        assert_eq!(pad.find("at").unwrap().args()[2].text(), Some("90"));
    }

    fn four() -> crate::stage::Routed {
        crate::board::tests::four_layer_board()
    }

    fn numbers(node: &Sexp, key: &str) -> Vec<f64> {
        node.find(key)
            .map(|n| {
                n.args()
                    .iter()
                    .filter_map(|a| a.text()?.parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_four_layer_board_lists_its_copper_layers_front_to_back() {
        let pcb = parsed(&four());
        let layers = pcb.find("layers").unwrap();
        let names: Vec<(&str, &str)> = layers
            .args()
            .iter()
            .take(4)
            .map(|l| (l.head().unwrap(), l.args()[0].text().unwrap()))
            .collect();
        assert_eq!(
            names,
            [
                ("0", "F.Cu"),
                ("4", "In1.Cu"),
                ("6", "In2.Cu"),
                ("2", "B.Cu")
            ]
        );
        // The two-layer file is as it was.
        let two = parsed(&led());
        assert!(!led().kicad_pcb().contains("In1.Cu"));
        assert_eq!(two.find("layers").unwrap().args().len(), 20);
    }

    fn six() -> crate::stage::Routed {
        crate::board::tests::six_layer_board()
    }

    /// The library's keepout of `keep_zone_board` below: a rectangle over two pads, off the
    /// footprint's origin so that a wrong frame cannot hide behind a symmetry.
    const LIBRARY_KEEPOUT: [(f64, f64); 4] = [(-1.0, -2.0), (3.0, -2.0), (3.0, 1.0), (-1.0, 1.0)];

    /// The LED board with a keepout zone in its first part's footprint, as a library has it
    /// (footprint coordinates), the part at (10, 20) turned by `rotation` on `side`.
    fn keep_zone_board(rotation: f64, side: crate::board::Side) -> crate::stage::Routed {
        let points: String = LIBRARY_KEEPOUT
            .iter()
            .map(|(x, y)| format!("(xy {x} {y})"))
            .collect();
        keep_zone_board_with(rotation, side, &points)
    }

    /// [`keep_zone_board`] with the zone's outline `points` (the inside of its `(pts ...)`).
    fn keep_zone_board_with(
        rotation: f64,
        side: crate::board::Side,
        points: &str,
    ) -> crate::stage::Routed {
        let mut board = led();
        let part = &mut board.placed.designed.parts[0];
        part.at = Pt::new(10.0, 20.0);
        part.rotation = rotation;
        part.side = side;
        let zone = format!(
            r#"(zone (net 0) (net_name "") (layers "F.Cu") (hatch full 0.508)
                (connect_pads (clearance 0)) (min_thickness 0.254)
                (keepout (tracks allowed) (vias not_allowed) (pads allowed)
                    (copperpour not_allowed) (footprints allowed))
                (fill (thermal_gap 0.5) (thermal_bridge_width 0.5))
                (polygon (pts {points})))"#
        );
        let Sexp::List(fields) = &mut part.footprint.source else {
            panic!("a footprint is a list");
        };
        fields.push(Sexp::parse(&zone).unwrap());
        board
    }

    /// The points and the layers of the keepout zone the first part's footprint holds in the
    /// board file `board` is written as.
    fn written_keep_zone(board: &crate::stage::Routed) -> (Vec<(f64, f64)>, Vec<String>) {
        let pcb = parsed(board);
        let fp = footprint_of(&pcb, &board.placed.designed.parts[0].refdes);
        let zone = fp.find("zone").expect("the footprint's zone is written");
        let points = zone
            .find("polygon")
            .unwrap()
            .find("pts")
            .unwrap()
            .find_all("xy")
            .map(|xy| {
                let n = |i: usize| xy.items()[i].text().unwrap().parse::<f64>().unwrap();
                (n(1), n(2))
            })
            .collect();
        let layers = zone
            .find("layers")
            .unwrap()
            .args()
            .iter()
            .filter_map(|l| l.text().map(str::to_string))
            .collect();
        (points, layers)
    }

    #[test]
    fn a_footprints_keepout_is_written_in_board_coordinates_at_its_position_turned_and_on_the_back()
    {
        // Issue #1237: KiCad keeps the points of a zone a footprint carries in board
        // coordinates (a `.kicad_mod` has them in the footprint's frame). The expected points
        // are worked out by hand: a point of the library's frame is mirrored along x on the
        // back, turned counter-clockwise on screen (y points down: x' = x cos + y sin,
        // y' = y cos - x sin) and moved to the part's position (10, 20).
        use crate::board::Side::{Back, Front};
        let cases = [
            (
                0.0,
                Front,
                [(9.0, 18.0), (13.0, 18.0), (13.0, 21.0), (9.0, 21.0)],
                "F.Cu",
            ),
            (
                90.0,
                Front,
                [(8.0, 21.0), (8.0, 17.0), (11.0, 17.0), (11.0, 21.0)],
                "F.Cu",
            ),
            (
                0.0,
                Back,
                [(11.0, 18.0), (7.0, 18.0), (7.0, 21.0), (11.0, 21.0)],
                "B.Cu",
            ),
            (
                90.0,
                Back,
                [(8.0, 19.0), (8.0, 23.0), (11.0, 23.0), (11.0, 19.0)],
                "B.Cu",
            ),
        ];
        for (rotation, side, expected, layer) in cases {
            let board = keep_zone_board(rotation, side);
            let (points, layers) = written_keep_zone(&board);
            assert_eq!(
                points.len(),
                expected.len(),
                "{rotation} degrees on {side:?}"
            );
            for (got, want) in points.iter().zip(expected) {
                assert!(
                    (got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6,
                    "{rotation} degrees on {side:?}: {points:?}, not {expected:?}"
                );
            }
            assert_eq!(layers, [layer], "{rotation} degrees on {side:?}");
        }
    }

    #[test]
    fn a_footprints_keepout_lies_where_its_pads_are_and_is_read_back_as_written() {
        // Issue #1237: the points of the zone are where the part's own frame puts them
        // (`Placed::to_board`, which the pads follow), at any angle and on either face, and
        // the reader keeps them as they are: a round trip gives the same points.
        for side in [crate::board::Side::Front, crate::board::Side::Back] {
            for rotation in [0.0, 30.0, 90.0, 215.0] {
                let board = keep_zone_board(rotation, side);
                let part = &board.placed.designed.parts[0];
                let (points, _) = written_keep_zone(&board);
                let expected: Vec<Pt> = LIBRARY_KEEPOUT
                    .iter()
                    .map(|&(x, y)| part.to_board(Pt::new(x, y)))
                    .collect();
                assert_eq!(points.len(), expected.len());
                for (got, want) in points.iter().zip(&expected) {
                    assert!(
                        (got.0 - want.x).abs() < 1e-3 && (got.1 - want.y).abs() < 1e-3,
                        "{rotation} degrees on {side:?}: {points:?}, not {expected:?}"
                    );
                }
                let art = netsmith_geom::Artwork::parse(&board.kicad_pcb()).unwrap();
                let zone = art
                    .zones
                    .iter()
                    .find(|z| z.keepout.is_some() && z.owner == part.refdes)
                    .expect("the keepout is read");
                assert_eq!(zone.outlines.len(), 1);
                for (got, want) in zone.outlines[0].iter().zip(&expected) {
                    assert!(
                        (got.x - want.x).abs() < 1e-3 && (got.y - want.y).abs() < 1e-3,
                        "{rotation} degrees on {side:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_footprints_keepout_drawn_as_a_circle_of_one_arc_is_written_round_the_footprint_and_read() {
        // Issue #1299: a library draws the keepout round a mounting hole as one arc whose
        // start is its end: the circle of centre (1, -0.5) and radius 1.5 in the footprint's
        // frame. Its three points are moved as an `xy` is, on either face and at any angle,
        // and the board file's reader and the footprint's own read it as that circle.
        const CENTRE: (f64, f64) = (1.0, -0.5);
        const RADIUS: f64 = 1.5;
        let arc = "(arc (start 2.5 -0.5) (mid -0.5 -0.5) (end 2.5 -0.5))";
        for side in [crate::board::Side::Front, crate::board::Side::Back] {
            for rotation in [0.0, 30.0, 90.0, 215.0] {
                let who = format!("{rotation} degrees on {side:?}");
                let board = keep_zone_board_with(rotation, side, arc);
                let part = &board.placed.designed.parts[0];
                let centre = part.to_board(Pt::new(CENTRE.0, CENTRE.1));
                // The written arc: each of its points where the frame puts it.
                let pcb = parsed(&board);
                let zone = footprint_of(&pcb, &part.refdes)
                    .find("zone")
                    .expect("the footprint's zone is written")
                    .clone();
                let written = zone
                    .find("polygon")
                    .and_then(|p| p.find("pts"))
                    .and_then(|p| p.find("arc"))
                    .unwrap_or_else(|| panic!("{who}: the arc is written"));
                for (name, library) in [
                    ("start", (2.5, -0.5)),
                    ("mid", (-0.5, -0.5)),
                    ("end", (2.5, -0.5)),
                ] {
                    let want = part.to_board(Pt::new(library.0, library.1));
                    let node = written.find(name).unwrap();
                    let n = |i: usize| node.items()[i].text().unwrap().parse::<f64>().unwrap();
                    assert!(
                        (n(1) - want.x).abs() < 1e-3 && (n(2) - want.y).abs() < 1e-3,
                        "{who}: {name} is ({}, {}), not {want:?}",
                        n(1),
                        n(2)
                    );
                }
                // The board file's reader: a circle round the footprint's centre.
                let art_centre = netsmith_geom::Pt::new(centre.x, centre.y);
                let art = netsmith_geom::Artwork::parse(&board.kicad_pcb()).unwrap();
                let read = art
                    .zones
                    .iter()
                    .find(|z| z.keepout.is_some() && z.owner == part.refdes)
                    .unwrap_or_else(|| panic!("{who}: the keepout is read"));
                assert_eq!(read.outlines.len(), 1, "{who}");
                assert!(read.outlines[0].len() >= 16, "{who}");
                for p in &read.outlines[0] {
                    assert!((p.dist(art_centre) - RADIUS).abs() < 1e-3, "{who}: {p:?}");
                }
                // The footprint's keepout, in the library's frame (the board turns it).
                let keepouts = part.footprint.keepouts();
                assert_eq!(keepouts.len(), 1, "{who}");
                assert!(keepouts[0].polygon.len() >= 16, "{who}");
                for p in &keepouts[0].polygon {
                    assert!(
                        (p.distance(Pt::new(CENTRE.0, CENTRE.1)) - RADIUS).abs() < 1e-9,
                        "{who}: {p:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_footprint_saved_by_a_newer_kicad_is_written_without_what_kicad_9_0_cannot_read() {
        // Issue #1221: a project's library saved by a newer KiCad gives each footprint its
        // units and `duplicate_pad_numbers_are_jumpers`, and KiCad 9.0.0 refuses the board.
        let mut board = led();
        let Sexp::List(fields) = &mut board.placed.designed.parts[0].footprint.source else {
            panic!("a footprint is a list");
        };
        for field in [
            r#"(units (unit (name "A") (pins "1" "2")))"#,
            "(duplicate_pad_numbers_are_jumpers no)",
            r#"(jumper_pad_groups ("1" "2"))"#,
        ] {
            fields.push(Sexp::parse(field).unwrap());
        }
        let text = board.kicad_pcb();
        for head in NEWER_THAN_9_0 {
            assert!(!text.contains(&format!("({head}")), "{head}");
        }
        assert_eq!(text, led().kicad_pcb());
    }

    #[test]
    fn a_zone_whose_fill_kicad_could_not_read_is_written_unfilled_and_the_note_says_why() {
        // Issue #1221: a board its owner cannot open is worse than an unfilled one.
        let zone = || {
            match Sexp::parse(
            r#"(zone (net 1) (net_name "GND") (layer "In1.Cu") (fill yes) (polygon (pts (xy 0 0) (xy 9 0) (xy 9 9))))"#,
        )
        .unwrap()
        {
            Sexp::List(fields) => fields,
            _ => unreachable!(),
        }
        };
        let polygon = |pts: &str| {
            Sexp::parse(&format!(r#"(filled_polygon (layer "In1.Cu") (pts {pts}))"#)).unwrap()
        };
        let good = polygon("(xy 0 0) (xy 9 0) (xy 9 9)");
        let mut fields = zone();
        assert_eq!(add_fill(&mut fields, vec![good.clone()]), None);
        assert_eq!(fields.last(), Some(&good));
        // A piece of fewer than three points, a point that is no number, and a line longer
        // than KiCad's reader takes: each leaves the zone as `kicad_pcb` writes it.
        let long = Sexp::node(
            "filled_polygon",
            vec![
                Sexp::node(
                    "layer",
                    vec![Sexp::string("x".repeat(netsmith_kicad::KICAD_LINE_MAX))],
                ),
                good.find("pts").unwrap().clone(),
            ],
        );
        for (fill, why) in [
            (
                polygon("(xy 0 0) (xy 9 0)"),
                "a piece of its fill has 2 points",
            ),
            (
                polygon("(xy 0 0) (xy NaN 0) (xy 9 9)"),
                "a point of its fill is no number: (xy NaN 0)",
            ),
            (
                long,
                "its fill would have a line of 1000019 bytes, longer than KiCad reads (1000000)",
            ),
        ] {
            let mut fields = zone();
            let note = add_fill(&mut fields, vec![good.clone(), fill]).unwrap();
            assert_eq!(fields, zone());
            assert_eq!(
                note,
                format!(
                    "the zone of GND on In1.Cu is written unfilled in the .kicad_pcb: {why}; \
                     KiCad fills it when the zones are filled (B); the Gerbers hold netsmith's fill"
                )
            );
        }
    }

    #[test]
    fn the_board_fab_writes_holds_each_planes_fill_and_netsmith_reads_it_as_the_board() {
        // Issue #1184: each plane's zone holds its fill, one `filled_polygon` for each piece on
        // its layer, and is otherwise the zone `kicad_pcb` writes.
        let board = six();
        let plain = board.kicad_pcb();
        let filled = board.kicad_pcb_filled().unwrap();
        assert_eq!(filled.unfilled, Vec::<String>::new());
        let filled = filled.text;
        assert!(filled.len() > plain.len());
        let mut tree = Sexp::parse(&filled).unwrap();
        let zones: Vec<&Sexp> = tree.find_all("zone").collect();
        assert_eq!(zones.len(), 2);
        for z in &zones {
            let layer = z.find("layer").unwrap().args()[0].text().unwrap();
            let fills: Vec<&Sexp> = z.find_all("filled_polygon").collect();
            assert!(!fills.is_empty(), "{layer}");
            for f in fills {
                assert_eq!(f.find("layer").unwrap().args()[0].text(), Some(layer));
                assert!(f.find("pts").unwrap().find_all("xy").count() >= 3);
            }
        }
        if let Sexp::List(items) = &mut tree {
            for z in items.iter_mut().filter(|i| i.head() == Some("zone")) {
                if let Sexp::List(fields) = z {
                    fields.retain(|f| f.head() != Some("filled_polygon"));
                }
            }
        }
        assert_eq!(tree.to_kicad_string(), plain);
        // A file netsmith wrote is read with no fill held, so its checks and its Gerbers fill
        // the zones again, as of the board.
        assert_eq!(
            netsmith_geom::Artwork::parse(&filled).unwrap(),
            netsmith_geom::Artwork::parse(&plain).unwrap()
        );
        // A board with no zone that pours copper is the same file either way.
        assert_eq!(led().kicad_pcb_filled().unwrap().text, led().kicad_pcb());
    }

    #[test]
    fn a_six_layer_board_lists_its_planes_as_power_and_the_rest_as_signal_layers() {
        let pcb = parsed(&six());
        let layers = pcb.find("layers").unwrap();
        let rows: Vec<(&str, &str, &str)> = layers
            .args()
            .iter()
            .take(6)
            .map(|l| {
                (
                    l.head().unwrap(),
                    l.args()[0].text().unwrap(),
                    l.args()[1].text().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("0", "F.Cu", "signal"),
                ("4", "In1.Cu", "power"),
                ("6", "In2.Cu", "signal"),
                ("8", "In3.Cu", "signal"),
                ("10", "In4.Cu", "power"),
                ("2", "B.Cu", "signal")
            ]
        );
        // A zone on each plane, none on a signal layer.
        let text = six().kicad_pcb();
        assert_eq!(text.matches("(zone").count(), 2);
        let setup = pcb.find("setup").unwrap().find("stackup").unwrap();
        assert_eq!(
            setup.find("copper_finish").unwrap().args()[0].text(),
            Some("ENIG"),
            "the six-layer process offers ENIG and OSP, and defaults to ENIG"
        );
    }

    #[test]
    fn the_board_files_copper_finish_is_kicads_name_of_the_process_finish() {
        assert_eq!(kicad_finish("HASL lead-free"), "HAL lead-free");
        assert_eq!(kicad_finish("HASL leaded"), "HAL SnPb");
        assert_eq!(kicad_finish("ENIG"), "ENIG");
        assert_eq!(kicad_finish("OSP"), "OSP");
        // The two-layer LED board is made with the process's default.
        let pcb = parsed(&led());
        let setup = pcb.find("setup").unwrap().find("stackup").unwrap();
        assert_eq!(
            setup.find("copper_finish").unwrap().args()[0].text(),
            Some("HAL lead-free")
        );
    }

    #[test]
    fn the_masks_colour_is_what_the_board_states_and_kicads_green_where_it_states_none() {
        // Issue #771: both mask layers of the board file's stackup, and no other layer's colour.
        let colours = |board: &crate::stage::Routed| -> Vec<(String, String)> {
            let pcb = parsed(board);
            let setup = pcb.find("setup").unwrap().find("stackup").unwrap();
            setup
                .find_all("layer")
                .filter(|l| {
                    l.find("type")
                        .and_then(|t| t.args()[0].text())
                        .is_some_and(|t| t.ends_with("Solder Mask"))
                })
                .map(|l| {
                    (
                        l.args()[0].text().unwrap().to_string(),
                        l.find("color").unwrap().args()[0]
                            .text()
                            .unwrap()
                            .to_string(),
                    )
                })
                .collect()
        };
        let green = vec![
            ("F.Mask".to_string(), "Green".to_string()),
            ("B.Mask".to_string(), "Green".to_string()),
        ];
        assert_eq!(colours(&led()), green);
        let mut black = led();
        black.placed.designed.process.stackup.mask_colour = Some("Black".into());
        let want: Vec<_> = green
            .iter()
            .map(|(n, _)| (n.clone(), "Black".to_string()))
            .collect();
        assert_eq!(colours(&black), want);
    }

    #[test]
    fn a_six_layer_stackup_is_the_build_up_the_process_states() {
        let pcb = parsed(&six());
        let stackup = pcb.find("setup").unwrap().find("stackup").unwrap();
        let rows: Vec<(&str, f64, Option<&str>)> = stackup
            .args()
            .iter()
            .filter(|l| l.head() == Some("layer"))
            .filter_map(|l| {
                let name = l.args()[0].text()?;
                (name.ends_with(".Cu") || name.starts_with("dielectric")).then(|| {
                    (
                        name,
                        numbers(l, "thickness")[0],
                        l.find("material").and_then(|m| m.args()[0].text()),
                    )
                })
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("F.Cu", 0.035, None),
                ("dielectric 1", 0.0994, Some("3313")),
                ("In1.Cu", 0.0152, None),
                ("dielectric 2", 0.55, Some("FR4")),
                ("In2.Cu", 0.0152, None),
                ("dielectric 3", 0.1088, Some("2116")),
                ("In3.Cu", 0.0152, None),
                ("dielectric 4", 0.55, Some("FR4")),
                ("In4.Cu", 0.0152, None),
                ("dielectric 5", 0.0994, Some("3313")),
                ("B.Cu", 0.035, None),
            ]
        );
        let total: f64 = rows.iter().map(|r| r.1).sum();
        assert!((total - 1.5384).abs() < 1e-9, "{total}");
        assert!((total - 1.6).abs() <= crate::stackup::thickness_tolerance(1.6));
    }

    #[test]
    fn a_ten_layer_board_lists_ten_copper_layers_and_its_build_up() {
        let board = crate::board::tests::ten_layer_board();
        let pcb = parsed(&board);
        let copper: Vec<(&str, &str, &str)> = pcb
            .find("layers")
            .unwrap()
            .args()
            .iter()
            .take(10)
            .map(|l| {
                (
                    l.head().unwrap(),
                    l.args()[0].text().unwrap(),
                    l.args()[1].text().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            copper,
            [
                ("0", "F.Cu", "signal"),
                ("4", "In1.Cu", "power"),
                ("6", "In2.Cu", "signal"),
                ("8", "In3.Cu", "signal"),
                ("10", "In4.Cu", "signal"),
                ("12", "In5.Cu", "signal"),
                ("14", "In6.Cu", "signal"),
                ("16", "In7.Cu", "signal"),
                ("18", "In8.Cu", "power"),
                ("2", "B.Cu", "signal")
            ]
        );
        let stackup = pcb.find("setup").unwrap().find("stackup").unwrap();
        let rows: Vec<(&str, f64)> = stackup
            .args()
            .iter()
            .filter(|l| l.head() == Some("layer"))
            .filter_map(|l| {
                let name = l.args()[0].text()?;
                (name.ends_with(".Cu") || name.starts_with("dielectric"))
                    .then(|| (name, numbers(l, "thickness")[0]))
            })
            .collect();
        let names: Vec<&str> = rows.iter().map(|r| r.0).collect();
        assert_eq!(
            names,
            [
                "F.Cu",
                "dielectric 1",
                "In1.Cu",
                "dielectric 2",
                "In2.Cu",
                "dielectric 3",
                "In3.Cu",
                "dielectric 4",
                "In4.Cu",
                "dielectric 5",
                "In5.Cu",
                "dielectric 6",
                "In6.Cu",
                "dielectric 7",
                "In7.Cu",
                "dielectric 8",
                "In8.Cu",
                "dielectric 9",
                "B.Cu"
            ]
        );
        let total: f64 = rows.iter().map(|r| r.1).sum();
        assert!((total - 1.6168).abs() < 1e-9, "{total}");
        assert_eq!(board.kicad_pcb().matches("(zone").count(), 2);
    }

    /// A dielectric layer pressed from several plies (JLCPCB's `JLC04161H-7628C`: three sheets
    /// of 7628 between each outer layer and its plane) is one KiCad dielectric layer, the first
    /// ply's fields on it and each further ply after `addsublayer`, as KiCad writes one.
    #[test]
    fn a_dielectric_layer_of_several_plies_is_one_layer_with_a_sublayer_for_each_further_ply() {
        use netsmith_core::{DielectricLayer, DielectricPly};
        let mut board = four();
        let ply = |thickness: f64| DielectricPly {
            core: false,
            glass: "7628".into(),
            thickness,
            epsilon: 4.4,
        };
        let inner = board
            .placed
            .designed
            .process
            .stackup
            .inner
            .as_mut()
            .unwrap();
        inner.build = "JLC04161H-7628C".into();
        inner.dielectrics = vec![
            DielectricLayer::of_plies(vec![ply(0.218), ply(0.218), ply(0.2104)]),
            DielectricLayer::single(true, String::new(), 0.15, 4.6),
            DielectricLayer::of_plies(vec![ply(0.2104), ply(0.218), ply(0.218)]),
        ];
        let pcb = parsed(&board);
        let stackup = pcb.find("setup").unwrap().find("stackup").unwrap();
        let layer = |name: &str| {
            stackup
                .args()
                .iter()
                .find(|l| l.args().first().and_then(Sexp::text) == Some(name))
                .unwrap_or_else(|| panic!("no layer {name}"))
        };
        let top = layer("dielectric 1");
        assert_eq!(top.find("type").unwrap().args()[0].text(), Some("prepreg"));
        let thicknesses: Vec<f64> = top
            .find_all("thickness")
            .map(|t| t.args()[0].text().unwrap().parse().unwrap())
            .collect();
        assert_eq!(thicknesses, [0.218, 0.218, 0.2104]);
        let sublayers = top
            .args()
            .iter()
            .filter(|a| a.text() == Some("addsublayer"))
            .count();
        assert_eq!(sublayers, 2, "a sublayer for each ply after the first");
        assert_eq!(top.find_all("epsilon_r").count(), 3);
        assert_eq!(top.find_all("material").count(), 3);
        let bottom = layer("dielectric 3");
        let first: Vec<f64> = numbers(bottom, "thickness");
        assert_eq!(
            first,
            [0.2104],
            "the bottom layer's first ply lies on In2.Cu"
        );
        // The core between the planes is one ply and has no sublayer.
        let core = layer("dielectric 2");
        assert_eq!(core.find_all("thickness").count(), 1);
        // KiCad adds up the plies; the stackup is the page's 1.5432 mm.
        let total: f64 = stackup
            .args()
            .iter()
            .filter(|l| l.head() == Some("layer"))
            .filter(|l| {
                let name = l.args()[0].text().unwrap();
                name.ends_with(".Cu") || name.starts_with("dielectric")
            })
            .flat_map(|l| l.find_all("thickness"))
            .map(|t| t.args()[0].text().unwrap().parse::<f64>().unwrap())
            .sum();
        assert!((total - 1.5432).abs() < 1e-9, "{total}");
    }

    #[test]
    fn a_four_layer_stackup_is_the_one_the_process_states() {
        let pcb = parsed(&four());
        let stackup = pcb.find("setup").unwrap().find("stackup").unwrap();
        let rows: Vec<(&str, Option<f64>)> = stackup
            .args()
            .iter()
            .filter(|l| l.head() == Some("layer"))
            .map(|l| {
                (
                    l.args()[0].text().unwrap(),
                    numbers(l, "thickness").first().copied(),
                )
            })
            .collect();
        let copper_and_dielectric: Vec<_> = rows
            .iter()
            .filter(|(n, _)| n.ends_with(".Cu") || n.starts_with("dielectric"))
            .collect();
        assert_eq!(
            copper_and_dielectric,
            [
                &("F.Cu", Some(0.035)),
                &("dielectric 1", Some(0.2104)),
                &("In1.Cu", Some(0.0152)),
                &("dielectric 2", Some(1.065)),
                &("In2.Cu", Some(0.0152)),
                &("dielectric 3", Some(0.2104)),
                &("B.Cu", Some(0.035)),
            ]
        );
        let total: f64 = copper_and_dielectric.iter().filter_map(|(_, t)| *t).sum();
        assert!((total - 1.5862).abs() < 1e-9, "{total}");
        let prepreg = stackup
            .args()
            .iter()
            .find(|l| l.args().first().and_then(Sexp::text) == Some("dielectric 1"))
            .unwrap();
        assert_eq!(
            prepreg.find("type").unwrap().args()[0].text(),
            Some("prepreg")
        );
        assert_eq!(numbers(prepreg, "epsilon_r"), [4.4]);
        assert_eq!(
            pcb.find("general")
                .unwrap()
                .find("thickness")
                .unwrap()
                .args()[0]
                .text(),
            Some("1.6")
        );
    }

    #[test]
    fn a_routes_zone_is_kicads_zone_above_the_designs_plane_of_another_net() {
        use crate::board::{BoardZone, ZoneIslands, ZonePads};
        let mut board = four();
        let p = |x: f64, y: f64| board.placed.designed.outline.min + Pt::new(x, y);
        board.zones.push(BoardZone {
            patch: false,
            net: "3V3".into(),
            layers: vec![LayerId::Top, LayerId::Inner(1)],
            outline: vec![p(1.0, 1.0), p(6.0, 1.0), p(6.0, 5.0)],
            holes: vec![vec![p(4.0, 2.0), p(5.0, 2.0), p(5.0, 3.0)]],
            priority: 3,
            clearance: 0.15,
            min_width: 0.25,
            pads: ZonePads::Solid,
            thermal_gap: 0.508,
            spoke_width: 0.4,
            islands: ZoneIslands::RemoveBelow,
            island_min_area: Some(30.0),
        });
        let pcb = parsed(&board);
        let zones: Vec<&Sexp> = pcb.find_all("zone").collect();
        // In1.Cu's GND plane stays, written under the routes file's 3V3 zone, which is raised
        // above it (issue #1314); In2.Cu keeps its plane.
        assert_eq!(zones.len(), 3);
        let layer = |z: &Sexp| {
            z.find("layer").unwrap().args()[0]
                .text()
                .map(str::to_string)
        };
        assert_eq!(layer(zones[0]).as_deref(), Some("In1.Cu"));
        assert_eq!(layer(zones[1]).as_deref(), Some("In2.Cu"));
        assert!(zones[0].find("priority").is_none() && zones[1].find("priority").is_none());
        assert_eq!(board.zone_lift(), 1);
        let z = zones[2];
        let layers: Vec<&str> = z
            .find("layers")
            .unwrap()
            .args()
            .iter()
            .filter_map(Sexp::text)
            .collect();
        assert_eq!(layers, ["F.Cu", "In1.Cu"]);
        assert_eq!(z.find("net_name").unwrap().args()[0].text(), Some("3V3"));
        assert_eq!(numbers(z, "priority"), [4.0]);
        let connect = z.find("connect_pads").unwrap();
        assert_eq!(connect.args()[0].text(), Some("yes"));
        assert_eq!(numbers(connect, "clearance"), [0.15]);
        assert_eq!(numbers(z, "min_thickness"), [0.25]);
        let fill = z.find("fill").unwrap();
        assert_eq!(numbers(fill, "thermal_gap"), [0.508]);
        assert_eq!(numbers(fill, "thermal_bridge_width"), [0.4]);
        assert_eq!(numbers(fill, "island_removal_mode"), [2.0]);
        assert_eq!(numbers(fill, "island_area_min"), [30.0]);
        // The outline, then the hole.
        let polygons: Vec<usize> = z
            .find_all("polygon")
            .map(|poly| poly.find("pts").unwrap().find_all("xy").count())
            .collect();
        assert_eq!(polygons, [3, 3]);
        assert!(z.find("filled_polygon").is_none());
    }

    #[test]
    fn a_routes_zone_of_a_planes_own_net_restates_it() {
        use crate::board::{BoardZone, ZoneIslands, ZonePads};
        let mut board = four();
        let p = |x: f64, y: f64| board.placed.designed.outline.min + Pt::new(x, y);
        board.zones.push(BoardZone {
            patch: false,
            net: "GND".into(),
            layers: vec![LayerId::Inner(1)],
            outline: vec![p(1.0, 1.0), p(6.0, 1.0), p(6.0, 5.0)],
            holes: Vec::new(),
            priority: 0,
            clearance: 0.2,
            min_width: 0.25,
            pads: ZonePads::Thermal,
            thermal_gap: 0.5,
            spoke_width: 0.5,
            islands: ZoneIslands::Remove,
            island_min_area: None,
        });
        assert!(
            board.replaced(LayerId::Inner(1), "GND") && !board.replaced(LayerId::Inner(1), "3V3")
        );
        // The plane of GND on In1.Cu is the zone now; no pour is under a zone, so nothing is
        // raised.
        assert_eq!(board.zone_lift(), 0);
        let pcb = parsed(&board);
        let zones: Vec<&Sexp> = pcb.find_all("zone").collect();
        assert_eq!(zones.len(), 2);
        assert_eq!(
            zones[0].find("layer").unwrap().args()[0].text(),
            Some("In2.Cu")
        );
        assert!(zones[1].find("priority").is_none());
    }

    #[test]
    fn a_patch_zone_of_a_planes_own_net_is_written_above_the_plane_that_stays() {
        // Issue #1608: a zone of GND marked `patch` on In1.Cu keeps the GND plane there, written
        // at priority 0, and is KiCad's zone of GND one priority above it, so that KiCad's fill
        // and netsmith's give the zone's settings the area inside its outline.
        use crate::board::{BoardZone, ZoneIslands, ZonePads};
        let mut board = four();
        let p = |x: f64, y: f64| board.placed.designed.outline.min + Pt::new(x, y);
        board.zones.push(BoardZone {
            patch: true,
            net: "GND".into(),
            layers: vec![LayerId::Inner(1)],
            outline: vec![p(1.0, 1.0), p(6.0, 1.0), p(6.0, 5.0)],
            holes: Vec::new(),
            priority: 0,
            clearance: 0.2,
            min_width: 0.25,
            pads: ZonePads::Solid,
            thermal_gap: 0.5,
            spoke_width: 0.5,
            islands: ZoneIslands::Remove,
            island_min_area: None,
        });
        assert!(!board.replaced(LayerId::Inner(1), "GND"));
        assert_eq!(board.zone_lift(), 1);
        let pcb = parsed(&board);
        let zones: Vec<&Sexp> = pcb.find_all("zone").collect();
        assert_eq!(zones.len(), 3);
        let of = |z: &Sexp| {
            (
                z.find("layer").unwrap().args()[0]
                    .text()
                    .unwrap()
                    .to_string(),
                z.find("net_name").unwrap().args()[0]
                    .text()
                    .unwrap()
                    .to_string(),
                z.find("priority").map(|_| numbers(z, "priority")[0]),
            )
        };
        assert_eq!(of(zones[0]), ("In1.Cu".into(), "GND".into(), None));
        assert_eq!(of(zones[1]), ("In2.Cu".into(), "3V3".into(), None));
        assert_eq!(of(zones[2]), ("In1.Cu".into(), "GND".into(), Some(1.0)));
        assert_eq!(
            zones[2].find("connect_pads").unwrap().args()[0].text(),
            Some("yes")
        );
    }

    #[test]
    fn each_plane_is_a_zone_on_its_layer_and_net() {
        let board = four();
        let pcb = parsed(&board);
        let zones: Vec<&Sexp> = pcb.find_all("zone").collect();
        assert_eq!(zones.len(), 2);
        let summary: Vec<(String, String, String)> = zones
            .iter()
            .map(|z| {
                (
                    z.find("layer").unwrap().args()[0].text().unwrap().into(),
                    z.find("net_name").unwrap().args()[0].text().unwrap().into(),
                    z.find("net").unwrap().args()[0].text().unwrap().into(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("In1.Cu".into(), "GND".into(), "1".into()),
                ("In2.Cu".into(), "3V3".into(), "2".into())
            ]
        );
        let z = zones[0];
        // Clear of copper of other nets by the plane's clearance, thermal reliefs at KiCad's
        // defaults, and a fill that KiCad makes.
        assert_eq!(numbers(z.find("connect_pads").unwrap(), "clearance"), [0.3]);
        let fill = z.find("fill").unwrap();
        assert_eq!(fill.args()[0].text(), Some("yes"));
        assert_eq!(numbers(fill, "thermal_gap"), [0.5]);
        assert_eq!(numbers(fill, "thermal_bridge_width"), [0.5]);
        // The pour is the board inside the least space to the edge.
        let pts: Vec<(f64, f64)> = z
            .find("polygon")
            .unwrap()
            .find("pts")
            .unwrap()
            .args()
            .iter()
            .map(|p| {
                (
                    p.args()[0].text().unwrap().parse().unwrap(),
                    p.args()[1].text().unwrap().parse().unwrap(),
                )
            })
            .collect();
        let inset = board
            .placed
            .designed
            .outline
            .expanded(-board.placed.designed.rules.copper_to_edge);
        assert_eq!(pts.len(), 4);
        assert_eq!(pts[0], (inset.min.x, inset.min.y));
        assert_eq!(pts[2], (inset.max.x, inset.max.y));
    }

    #[test]
    fn a_two_layer_board_has_no_zones() {
        assert_eq!(parsed(&led()).find_all("zone").count(), 0);
    }

    #[test]
    fn a_big_board_moves_to_a_bigger_sheet() {
        let mut outline = led().placed.designed.outline;
        assert_eq!(paper_for(&outline), "A4");
        outline.max = Pt::new(300.0, 100.0);
        assert_eq!(paper_for(&outline), "A3");
        outline.max = Pt::new(300.0, 400.0);
        assert_eq!(paper_for(&outline), "A2");
    }

    /// Zones of one priority are numbered apart where two of one net meet on a layer, in the
    /// order netsmith's fill takes them (the first in the file the highest), and a higher
    /// priority stays higher; a priority with no such pair keeps its number.
    #[test]
    fn zones_of_one_net_that_meet_on_a_layer_take_distinct_priorities_in_the_fills_order() {
        let square = |x: f64, layer: &str, net: &str, priority: u32| {
            format!(
                r#"(zone (net 1) (net_name "{net}") (layer "{layer}") (priority {priority})
                  (polygon (pts (xy {x} 0) (xy {} 0) (xy {} 5) (xy {x} 5))))"#,
                x + 5.0,
                x + 5.0
            )
        };
        let art = netsmith_geom::Artwork::parse(&format!(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (net 0 "") (net 1 "GND") (net 2 "SIG")
            {} {} {} {} {} {})"#,
            // Two GND zones of priority 0 that overlap on F.Cu, and one on B.Cu.
            square(0.0, "F.Cu", "GND", 0),
            square(3.0, "F.Cu", "GND", 0),
            square(0.0, "B.Cu", "GND", 0),
            // SIG above them at 1, which must stay above both.
            square(20.0, "F.Cu", "SIG", 1),
            // Two SIG zones of priority 5 apart from each other: they keep 5.
            square(40.0, "F.Cu", "SIG", 5),
            square(60.0, "F.Cu", "SIG", 5),
        ))
        .unwrap();
        let zones: Vec<_> = art.zones.iter().collect();
        assert_eq!(zone_priorities(&zones), [2, 1, 0, 3, 5, 5]);
    }
}
