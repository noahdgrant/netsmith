//! The lines of a decoupled power pin (issue #431, S7): the pin runs to its capacitor first.
//!
//! The ratsnest joins a net's pads by the shortest spanning tree, so an IC's power pin may be
//! joined to the rail by a line to a neighbour pin or another part, and its capacitor hang off
//! somewhere else: the current the pin draws then does not pass the capacitor. For each
//! decoupling pair the placer derives ([`netsmith_pcb::decoupling_pairs`]), the router takes
//! the capacitor's supply pad and the nearest power pin it decouples, at most [`NEAR`] away, and
//! makes the line between them the first of the net's tree; the rest of the tree is the
//! shortest over all the net's pads as before, so the rest of the rail joins at the capacitor
//! or at the pin, whichever is nearer. On a net poured as a plane, the pin's line to the plane
//! becomes the line to the capacitor, whose own via is the pin's way to the plane. Only the
//! lines change, not the search. These lines are what the router's decoupling class is
//! ([`decouples`]), so from the second try they are routed early and not ripped up.
//!
//! Making the pin a leaf as well (no other line ends on it, so the rail always goes on from the
//! capacitor) was measured and not kept: on RP2350 it ran the 3.3 V rail from capacitor to
//! capacitor round the QFN, 1.42x the spanning length against 1.29x and 162 vias against 129;
//! letting the pin join pins of its own part only made the same copper as the form built.
//!
//! Of the pair's two nets, the return is left as the ratsnest has it: the net with a pour or a
//! plane, and if both or neither has one, the net with more pads (ground is the net most pads
//! are on). The capacitor's pad on a poured return gets its own short via to the pour
//! ([`return_lines`], [`crate::route`]'s `to_the_pours`, after a complete try). A net with
//! copper on it already is left as it is.

use std::collections::{HashMap, HashSet};

use netsmith_pcb::{PadRef, RatNode, Ratline, ratsnest_nodes_of};

use netsmith_pcb::{DecouplingPair, decoupling_pairs};

/// The farthest a capacitor's pad is from the power pin it decouples for the line between them
/// to be made first, in mm: a capacitor farther off is a bulk capacitor of the rail, and its
/// line would be longer than the via or the neighbour it replaces.
const NEAR: f64 = 5.0;

/// Sets that merge.
struct Sets(Vec<usize>);

impl Sets {
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        self.0[a.max(b)] = a.min(b);
        true
    }
}

/// Whether a net is joined by a plane or poured on an outer layer.
fn poured(board: &netsmith_pcb::stage::Routed, net: &str) -> bool {
    board.placed.designed.planes.iter().any(|p| p.net == net)
        || board.placed.designed.pours.iter().any(|p| p.net == net)
}

/// Which of a pair's two nets is its return: see the module header.
fn return_side(board: &netsmith_pcb::stage::Routed, nets: [usize; 2]) -> usize {
    let [a, b] = nets.map(|n| &board.placed.designed.nets[n]);
    match (poured(board, &a.name), poured(board, &b.name)) {
        (true, false) => 0,
        (false, true) => 1,
        _ => usize::from(b.pads.len() > a.pads.len()),
    }
}

/// The net index of each pad of the board, by (refdes, number).
fn net_of_pads(board: &netsmith_pcb::stage::Routed) -> HashMap<(&str, &str), usize> {
    let mut net_of = HashMap::new();
    for (n, net) in board.placed.designed.nets.iter().enumerate() {
        for pad in &net.pads {
            net_of.insert((pad.refdes.as_str(), pad.number.as_str()), n);
        }
    }
    net_of
}

/// Whether a line joins a decoupling capacitor's pad to a power pin it decouples, on either of
/// the pair's nets: a line of the router's decoupling class ([`crate::route`]'s `Class`).
pub(crate) fn decouples(
    board: &netsmith_pcb::stage::Routed,
    pairs: &[DecouplingPair],
    l: &Ratline,
) -> bool {
    pairs.iter().any(|pair| {
        let cap = &board.placed.designed.parts[pair.cap].refdes;
        pair.nets.iter().any(|n| {
            let ends = |a: &PadRef, b: &PadRef| {
                &a.refdes == cap
                    && a.number == n.cap_pad
                    && n.pins.iter().any(|(part, pad)| {
                        board.placed.designed.parts[*part].refdes == b.refdes && *pad == b.number
                    })
            };
            ends(&l.from, &l.to) || ends(&l.to, &l.from)
        })
    })
}

/// Every pad of a decoupling capacitor on one of its pair's two nets, sorted.
pub(crate) fn capacitor_pads(board: &netsmith_pcb::stage::Routed) -> Vec<PadRef> {
    let mut pads: Vec<PadRef> =
        decoupling_pairs(&board.placed.designed.parts, &board.placed.designed.nets)
            .into_iter()
            .flat_map(|pair| {
                let refdes = board.placed.designed.parts[pair.cap].refdes.clone();
                pair.nets.map(|side| PadRef {
                    refdes: refdes.clone(),
                    number: side.cap_pad,
                })
            })
            .collect();
    pads.sort();
    pads.dedup();
    pads
}

/// The capacitor's pad on the return net of each decoupling pair, with that net's name, by pad:
/// the order the parts come in does not change which capacitor gets its via first (issue #718).
pub(crate) fn return_pads(board: &netsmith_pcb::stage::Routed) -> Vec<(PadRef, String)> {
    let net_of = net_of_pads(board);
    let mut pads: Vec<(PadRef, String)> =
        decoupling_pairs(&board.placed.designed.parts, &board.placed.designed.nets)
            .into_iter()
            .filter_map(|pair| {
                let refdes = board.placed.designed.parts[pair.cap].refdes.as_str();
                let nets = pair
                    .nets
                    .clone()
                    .map(|side| net_of.get(&(refdes, side.cap_pad.as_str())).copied());
                let [Some(a), Some(b)] = nets else {
                    return None;
                };
                let r = return_side(board, [a, b]);
                Some((
                    PadRef {
                        refdes: refdes.to_string(),
                        number: pair.nets[r].cap_pad.clone(),
                    },
                    board.placed.designed.nets[[a, b][r]].name.clone(),
                ))
            })
            .collect();
    pads.sort();
    pads
}

/// A line to the pour from each decoupling capacitor's pad on its return net, where that net
/// is poured on an outer layer the pad is not on and has no plane: on a two-layer board with
/// ground poured on the back, a front capacitor's ground pad reaches the pour through a via of
/// its own beside it. The router routes these after a complete try only, and keeps one only if
/// it is short ([`crate::route`]'s `to_the_pours`); they are never in its orders.
pub(crate) fn return_lines(board: &netsmith_pcb::stage::Routed) -> Vec<Ratline> {
    let mut out = Vec::new();
    for (pad, net) in return_pads(board) {
        if board.placed.designed.planes.iter().any(|p| p.net == net) {
            continue;
        }
        let pours: Vec<_> = board
            .placed
            .designed
            .pours
            .iter()
            .filter(|p| p.net == net)
            .collect();
        if pours.is_empty() {
            continue;
        }
        let Some(n) = board.placed.designed.nets.iter().find(|n| n.name == net) else {
            continue;
        };
        for node in ratsnest_nodes_of(&board.placed.designed.parts, n)
            .iter()
            .filter(|n| n.pad == pad)
        {
            let on_pour = pours.iter().any(|p| match p.layer {
                netsmith_pcb::LayerId::Top => node.front,
                netsmith_pcb::LayerId::Bottom => node.back,
                netsmith_pcb::LayerId::Inner(_) => false,
            });
            if on_pour {
                continue;
            }
            out.push(Ratline {
                net: net.clone(),
                from: node.pad.clone(),
                to: node.pad.clone(),
                from_at: node.centre,
                to_at: node.centre,
                to_plane: true,
            });
        }
    }
    out
}

/// The lines the router routes: `lines` (the board's ratsnest, net by net in board order) with
/// the lines of each net that has a decoupled power pin made again so that the pin runs to its
/// capacitor first (see the module header).
pub(crate) fn lines(board: &netsmith_pcb::stage::Routed, lines: Vec<Ratline>) -> Vec<Ratline> {
    let net_of = net_of_pads(board);
    // For each supply net, the (capacitor pad, power pins) of each pair on it.
    let mut wanted: HashMap<usize, Vec<(PadRef, Vec<PadRef>)>> = HashMap::new();
    for pair in decoupling_pairs(&board.placed.designed.parts, &board.placed.designed.nets) {
        let refdes = &board.placed.designed.parts[pair.cap].refdes;
        let nets = pair.nets.clone().map(|side| {
            net_of
                .get(&(refdes.as_str(), side.cap_pad.as_str()))
                .copied()
        });
        let [Some(a), Some(b)] = nets else {
            continue;
        };
        let supply = 1 - return_side(board, [a, b]);
        let side = &pair.nets[supply];
        let pins = side
            .pins
            .iter()
            .map(|(i, number)| PadRef {
                refdes: board.placed.designed.parts[*i].refdes.clone(),
                number: number.clone(),
            })
            .collect();
        let cap = PadRef {
            refdes: refdes.clone(),
            number: side.cap_pad.clone(),
        };
        wanted.entry([a, b][supply]).or_default().push((cap, pins));
    }
    if wanted.is_empty() {
        return lines;
    }
    let mut remade: HashMap<&str, Vec<Ratline>> = HashMap::new();
    for (&n, caps) in &wanted {
        let net = &board.placed.designed.nets[n];
        let copper = board.tracks.iter().any(|t| t.net == net.name)
            || board.vias.iter().any(|v| v.net == net.name);
        if copper {
            continue;
        }
        let plane = board
            .placed
            .designed
            .planes
            .iter()
            .any(|p| p.net == net.name);
        let own: Vec<Ratline> = lines
            .iter()
            .filter(|l| l.net == net.name)
            .cloned()
            .collect();
        // A net whose pour's fill already joins some of its pads (issue #1770) keeps the lines
        // the ratsnest gave it: a tree made again over every pad would route what the fill joins.
        let nodes = ratsnest_nodes_of(&board.placed.designed.parts, net);
        if !plane
            && board
                .placed
                .designed
                .pours
                .iter()
                .any(|p| p.net == net.name)
            && own.len() + 1 < nodes.len()
        {
            continue;
        }
        remade.insert(net.name.as_str(), tree(&net.name, &nodes, caps, plane, own));
    }
    // Each remade net's lines take the place of its old ones, in board order.
    let mut out = Vec::with_capacity(lines.len());
    let mut done: HashSet<String> = HashSet::new();
    for line in lines {
        match remade.get(line.net.as_str()) {
            None => out.push(line),
            Some(new) => {
                if done.insert(line.net.clone()) {
                    out.extend(new.iter().cloned());
                }
            }
        }
    }
    out
}

fn line(net: &str, a: &RatNode, b: &RatNode) -> Ratline {
    Ratline {
        net: net.to_string(),
        from: a.pad.clone(),
        to: b.pad.clone(),
        from_at: a.centre,
        to_at: b.centre,
        to_plane: false,
    }
}

/// One net's lines with each capacitor's pad joined to its nearest power pin first, then the
/// shortest spanning tree over the rest. `own` is what the ratsnest gave the net, kept for a
/// plane net's lines to the plane.
fn tree(
    net: &str,
    nodes: &[RatNode],
    caps: &[(PadRef, Vec<PadRef>)],
    plane: bool,
    own: Vec<Ratline>,
) -> Vec<Ratline> {
    // The forced lines, as (pin node, capacitor node).
    let mut forced: Vec<(usize, usize)> = Vec::new();
    for (cap, pins) in caps {
        let Some(c) = nodes.iter().position(|n| &n.pad == cap) else {
            continue;
        };
        let at = nodes[c].centre;
        let nearest = (0..nodes.len())
            .filter(|&k| pins.contains(&nodes[k].pad))
            .min_by(|&a, &b| {
                at.distance(nodes[a].centre)
                    .total_cmp(&at.distance(nodes[b].centre))
                    .then(a.cmp(&b))
            });
        // On a plane net a through-hole pin is on the plane where it stands.
        if let Some(p) = nearest
            .filter(|&p| !(plane && nodes[p].front && nodes[p].back))
            .filter(|&p| at.distance(nodes[p].centre) <= NEAR)
        {
            forced.push((p, c));
        }
    }
    if forced.is_empty() {
        return own;
    }
    let mut sets = Sets((0..nodes.len()).collect());
    if plane {
        // Each pin's line to the plane becomes its line to the capacitor; the capacitor's own
        // line to the plane (or its through-hole pad) joins them both. A line is the pin's by its
        // pad and its place: another pad of the same number (a SOT-223's tab) keeps its own.
        let pins: HashSet<usize> = forced.iter().map(|&(p, _)| p).collect();
        let mut out: Vec<Ratline> = own
            .into_iter()
            .filter(|l| {
                !(l.to_plane
                    && pins
                        .iter()
                        .any(|&p| l.from == nodes[p].pad && l.from_at == nodes[p].centre))
            })
            .collect();
        for &(p, c) in &forced {
            if sets.join(p, c) {
                out.push(line(net, &nodes[p], &nodes[c]));
            }
        }
        return out;
    }
    let mut out = Vec::new();
    for &(p, c) in &forced {
        if sets.join(p, c) {
            out.push(line(net, &nodes[p], &nodes[c]));
        }
    }
    // Kruskal over the rest, as the ratsnest does it.
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..nodes.len() {
        for j in i + 1..nodes.len() {
            pairs.push((nodes[i].centre.distance(nodes[j].centre), i, j));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (_, i, j) in pairs {
        if sets.join(i, j) {
            out.push(line(net, &nodes[i], &nodes[j]));
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use netsmith_core::{Design, Net, Part, PartPin, PinKind, PinRef};
    use netsmith_pcb::{BoardPour, LayerId, Pt};

    use super::*;

    fn part(refdes: &str, kind: &str, package: &str, pins: Vec<PartPin>) -> Part {
        Part {
            provides: Vec::new(),
            declared_kind: netsmith_testkit::std_kind(kind)
                .and_then(netsmith_core::PartKind::from_word),
            refdes: refdes.into(),
            kind: kind.into(),
            value: "1".into(),
            package: Some(package.into()),
            path: format!("ldo.{refdes}"),
            pins,
        }
    }

    fn power(name: &str, pad: &str) -> PartPin {
        PartPin {
            name: name.into(),
            datasheet: name.to_uppercase(),
            kind: PinKind::Power,
            pads: vec![pad.into()],
            function: None,
            power_flow: None,
        }
    }

    fn net(name: &str, pins: &[(&str, &str)]) -> Net {
        Net {
            name: name.into(),
            pins: pins
                .iter()
                .map(|(r, p)| PinRef {
                    refdes: (*r).into(),
                    pin: (*p).into(),
                })
                .collect(),
        }
    }

    /// A regulator U1 whose input pin (pad 3) is decoupled by C1, and the rail `IN` going on
    /// to R1, which stands nearer the pin than the capacitor does; ground (`GND`, poured on the
    /// back) joins U1, C1 and R1 too.
    pub(crate) fn decoupled_board() -> netsmith_pcb::stage::Routed {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts: vec![
                part(
                    "U1",
                    "LinearRegulator",
                    "SOT-23",
                    vec![power("vin", "3"), power("gnd", "1")],
                ),
                part("C1", "Capacitor", "0603", Vec::new()),
                part("R1", "Resistor", "0603", Vec::new()),
                part("R2", "Resistor", "0603", Vec::new()),
            ],
            nets: vec![
                net("IN", &[("U1", "3"), ("C1", "1"), ("R1", "1")]),
                net("GND", &[("U1", "1"), ("C1", "2"), ("R1", "2"), ("R2", "2")]),
                net("OUT", &[("U1", "2"), ("R2", "1")]),
            ],
        };
        let mut board = netsmith_pcb::stage::Routed::unrouted(
            crate::board_from_design(
                &design,
                &netsmith_kicad::Mapping::standard(),
                &crate::testlib::fixtures(),
            )
            .unwrap(),
        );
        let place =
            |board: &mut netsmith_pcb::stage::Routed, refdes: &str, at: Pt, rotation: f64| {
                let p = board
                    .placed
                    .designed
                    .parts
                    .iter_mut()
                    .find(|p| p.refdes == refdes)
                    .unwrap();
                p.at = at;
                p.rotation = rotation;
            };
        let o = board.placed.designed.outline.min;
        board.placed.designed.outline = netsmith_pcb::Rect::new(o, Pt::new(o.x + 24.0, o.y + 20.0));
        place(&mut board, "U1", Pt::new(o.x + 10.0, o.y + 10.0), 0.0);
        place(&mut board, "R1", Pt::new(o.x + 10.0, o.y + 7.0), 0.0);
        place(&mut board, "C1", Pt::new(o.x + 14.0, o.y + 10.0), 90.0);
        place(&mut board, "R2", Pt::new(o.x + 10.0, o.y + 14.0), 0.0);
        board.placed.designed.pours.push(BoardPour {
            layer: LayerId::Bottom,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        board
    }

    fn ends(l: &Ratline) -> [String; 2] {
        [&l.from, &l.to].map(|p| format!("{}.{}", p.refdes, p.number))
    }

    #[test]
    fn a_decoupled_power_pin_has_a_line_to_its_capacitor_even_with_a_nearer_pad_on_the_rail() {
        let board = decoupled_board();
        let of_in = |lines: &[Ratline]| -> Vec<[String; 2]> {
            lines.iter().filter(|l| l.net == "IN").map(ends).collect()
        };
        // The spanning tree alone joins the pin to the resistor, which is nearer.
        let plain = board.ratsnest().lines;
        assert!(
            of_in(&plain)
                .iter()
                .any(|e| e.contains(&"U1.3".to_string()) && e.contains(&"R1.1".to_string())),
            "{:?}",
            of_in(&plain)
        );
        let lines = lines(&board, plain.clone());
        let mine = of_in(&lines);
        assert_eq!(mine.len(), 2, "{mine:?}");
        assert!(
            mine.contains(&["U1.3".to_string(), "C1.1".to_string()]),
            "{mine:?}"
        );
        // The return net, which is poured, keeps the ratsnest's lines.
        let gnd = |l: &[Ratline]| -> Vec<[String; 2]> {
            l.iter().filter(|l| l.net == "GND").map(ends).collect()
        };
        assert_eq!(gnd(&lines), gnd(&plain));
        assert_eq!(
            return_pads(&board),
            [(
                PadRef {
                    refdes: "C1".into(),
                    number: "2".into()
                },
                "GND".to_string()
            )]
        );
    }

    #[test]
    fn the_capacitor_is_routed_from_its_pin_and_its_ground_pad_gets_a_short_via_to_the_pour() {
        let mut board = decoupled_board();
        let routing = crate::route::route_with(&mut board, crate::route::RouteOptions::default());
        let left = routing.left;
        assert!(left.is_empty(), "{:?}", left.lines);
        let centre = |refdes: &str, pad: &str| {
            let part = board.designed().part(refdes).unwrap();
            part.pad_centre(part.footprint.pads_numbered(pad).next().unwrap())
        };
        let touches = |net: &str, p: Pt| {
            board.tracks.iter().any(|t| {
                t.net == net
                    && t.layer == LayerId::Top
                    && (t.from.distance(p) < 1e-6 || t.to.distance(p) < 1e-6)
            })
        };
        // The pin's track starts at the pin and the capacitor's pad.
        assert!(touches("IN", centre("U1", "3")) && touches("IN", centre("C1", "1")));
        // The capacitor's ground pad has a via of its own beside it, joined by a short track.
        let pad = centre("C1", "2");
        let via = board
            .vias
            .iter()
            .find(|v| v.net == "GND" && v.at.distance(pad) <= RETURN_NEAR)
            .unwrap_or_else(|| panic!("no GND via beside C1.2: {:?}", board.vias));
        assert!(touches("GND", via.at), "{via:?}");
    }

    #[test]
    fn on_a_plane_net_only_the_pad_joined_to_the_capacitor_gives_up_its_via() {
        // A pin of two pads with one number (a SOT-223's pin 2 and its tab), on a plane net.
        let pad = |refdes: &str, number: &str| PadRef {
            refdes: refdes.into(),
            number: number.into(),
        };
        let node = |p: PadRef, x: f64| RatNode {
            pad: p,
            centre: Pt::new(x, 0.0),
            bounds: netsmith_pcb::Rect::new(Pt::new(x, 0.0), Pt::new(x, 0.0)),
            front: true,
            back: false,
        };
        let nodes = [
            node(pad("U1", "2"), 0.0),
            node(pad("U1", "2"), -3.0),
            node(pad("C1", "1"), 1.5),
        ];
        let to_plane = |n: &RatNode| Ratline {
            net: "3V3".into(),
            from: n.pad.clone(),
            to: n.pad.clone(),
            from_at: n.centre,
            to_at: n.centre,
            to_plane: true,
        };
        let own: Vec<Ratline> = nodes.iter().map(to_plane).collect();
        let caps = [(pad("C1", "1"), vec![pad("U1", "2")])];
        let out = tree("3V3", &nodes, &caps, true, own);
        let ends: Vec<(f64, f64, bool)> = out
            .iter()
            .map(|l| (l.from_at.x, l.to_at.x, l.to_plane))
            .collect();
        // The tab keeps its via, the capacitor keeps its, and the near pad runs to the capacitor.
        assert_eq!(
            ends,
            [(-3.0, -3.0, true), (1.5, 1.5, true), (0.0, 1.5, false)]
        );
    }

    /// How near the test wants the capacitor's via: the router's bound with a cell over.
    const RETURN_NEAR: f64 = 1.6;
}
