//! The voltage a net's routed tracks drop (issue #652): the resistance between two pads along
//! the tracks, measured by hand, on the net's copper as the one network of current.

use netsmith_geom::{Artwork, COPPER_RESISTIVITY, barrel_area};
use netsmith_pcb::{DropCopper, LayerId, PadRef, PinDraw, Pt, track_drop_of};

const OZ: f64 = 0.035;
const PLATING: f64 = 0.018;
const COPPER: DropCopper = DropCopper {
    outer: OZ,
    inner: OZ,
    plating: PLATING,
};

/// A track: its layer, its ends and its width.
type Line = (&'static str, (f64, f64), (f64, f64), f64);

/// A board of net `P`: its copper layers (2 or 4), its pads (a part, a number, a place and the
/// layers, `F.Cu`, `B.Cu` or `*` for a pad through the board, each 1 mm across), its tracks and
/// its vias (0.6 mm, a 0.3 mm hole, through the board, which is 1.6 mm thick).
struct Pcb {
    layers: usize,
    pads: Vec<(&'static str, &'static str, (f64, f64), &'static str)>,
    tracks: Vec<Line>,
    vias: Vec<(f64, f64)>,
}

impl Pcb {
    fn new(layers: usize) -> Pcb {
        Pcb {
            layers,
            pads: Vec::new(),
            tracks: Vec::new(),
            vias: Vec::new(),
        }
    }

    fn pad(mut self, part: &'static str, number: &'static str, at: (f64, f64)) -> Pcb {
        self.pads.push((part, number, at, "F.Cu"));
        self
    }

    fn pad_on(
        mut self,
        part: &'static str,
        number: &'static str,
        at: (f64, f64),
        layer: &'static str,
    ) -> Pcb {
        self.pads.push((part, number, at, layer));
        self
    }

    fn track(mut self, layer: &'static str, a: (f64, f64), b: (f64, f64), w: f64) -> Pcb {
        self.tracks.push((layer, a, b, w));
        self
    }

    fn via(mut self, at: (f64, f64)) -> Pcb {
        self.vias.push(at);
        self
    }

    fn artwork(&self) -> Artwork {
        let layers = if self.layers == 4 {
            r#"(0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal)"#
        } else {
            r#"(0 "F.Cu" signal) (2 "B.Cu" signal)"#
        };
        let mut s = format!("(kicad_pcb (layers {layers}) (net 0 \"\") (net 1 \"P\")\n");
        let mut parts: Vec<&str> = self.pads.iter().map(|p| p.0).collect();
        parts.dedup();
        for part in parts {
            s.push_str(&format!(
                "(footprint \"L:X\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"{part}\")\n"
            ));
            for &(_, number, (x, y), layer) in self.pads.iter().filter(|p| p.0 == part) {
                if layer == "*" {
                    s.push_str(&format!(
                        "(pad \"{number}\" thru_hole circle (at {x} {y}) (size 1 1) (drill 0.5) (layers \"*.Cu\") (net 1 \"P\"))\n"
                    ));
                } else {
                    s.push_str(&format!(
                        "(pad \"{number}\" smd rect (at {x} {y}) (size 1 1) (layers \"{layer}\") (net 1 \"P\"))\n"
                    ));
                }
            }
            s.push_str(")\n");
        }
        for &(layer, a, b, w) in &self.tracks {
            s.push_str(&format!(
                "(segment (start {} {}) (end {} {}) (width {w}) (layer \"{layer}\") (net 1))\n",
                a.0, a.1, b.0, b.1
            ));
        }
        for &(x, y) in &self.vias {
            s.push_str(&format!(
                "(via (at {x} {y}) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net 1))\n"
            ));
        }
        s.push(')');
        Artwork::parse(&s).unwrap()
    }
}

fn pad_ref(refdes: &str, number: &str) -> PadRef {
    PadRef {
        refdes: refdes.into(),
        number: number.into(),
    }
}

/// The pads of the board's pads, each of no known current.
fn unknown(b: &Pcb) -> Vec<(PadRef, Option<PinDraw>)> {
    let mut out: Vec<(PadRef, Option<PinDraw>)> = Vec::new();
    for &(part, number, _, _) in &b.pads {
        let r = pad_ref(part, number);
        if !out.iter().any(|(o, _)| *o == r) {
            out.push((r, None));
        }
    }
    out
}

/// The pads, with `pad` drawing `current` amperes (issue #1541).
fn drawing(b: &Pcb, draws: &[(&str, &str, f64)]) -> Vec<(PadRef, Option<PinDraw>)> {
    unknown(b)
        .into_iter()
        .map(|(r, _)| {
            let draw = draws
                .iter()
                .find(|(part, number, _)| *part == r.refdes && *number == r.number)
                .map(|&(part, _, current)| PinDraw {
                    // The pin's path: a part's pads that draw are one pin.
                    pin: format!("{part}.pin"),
                    current,
                });
            (r, draw)
        })
        .collect()
}

fn ohms(length: f64, width: f64) -> f64 {
    COPPER_RESISTIVITY * length / (width * OZ)
}

/// A via's barrel through the 1.6 mm board.
fn barrel() -> f64 {
    COPPER_RESISTIVITY * 1.6 / barrel_area(0.3, PLATING)
}

#[test]
fn a_track_between_two_pads_drops_its_resistance_times_the_current() {
    // 50 mm at 0.98 mm then 10 mm at 0.5 mm, with a bend between.
    let b = Pcb::new(2)
        .pad("J1", "1", (0.0, 0.0))
        .pad("J2", "1", (50.0, 10.0))
        .track("F.Cu", (0.0, 0.0), (50.0, 0.0), 0.98)
        .track("F.Cu", (50.0, 0.0), (50.0, 10.0), 0.5);
    let d = track_drop_of(&b.artwork(), "P", 2.0, &unknown(&b), &COPPER).unwrap();
    let r = ohms(50.0, 0.98) + ohms(10.0, 0.5);
    assert!((d.resistance - r).abs() < 1e-12, "{} vs {r}", d.resistance);
    assert!((d.drop() - 2.0 * r).abs() < 1e-12);
    assert!((d.length - 60.0).abs() < 1e-9);
    assert_eq!(d.narrowest, 0.5);
    assert_eq!((d.from.refdes.as_str(), d.to.refdes.as_str()), ("J1", "J2"));
    // 2 A through 50 mm of 0.98 mm in 1 oz is about 0.05 V, the figure of the guide.
    assert!((2.0 * ohms(50.0, 0.98) - 0.0501).abs() < 1e-4);
}

#[test]
fn a_branch_that_leaves_a_track_part_way_joins_it_there() {
    // A trunk from J1 to J2 and a branch to J3 from its middle: the worst pair is J1 to J2
    // only when the trunk is longer than the branch's way round.
    let b = Pcb::new(2)
        .pad("J1", "1", (0.0, 0.0))
        .pad("J2", "1", (40.0, 0.0))
        .pad("J3", "1", (20.0, 30.0))
        .track("F.Cu", (0.0, 0.0), (40.0, 0.0), 1.0)
        .track("F.Cu", (20.0, 0.0), (20.0, 30.0), 0.25);
    let d = track_drop_of(&b.artwork(), "P", 1.0, &unknown(&b), &COPPER).unwrap();
    // J3 to either end: 30 mm of 0.25 mm and 20 mm of 1 mm.
    let r = ohms(30.0, 0.25) + ohms(20.0, 1.0);
    assert!((d.resistance - r).abs() < 1e-12, "{} vs {r}", d.resistance);
    assert_eq!(d.to.refdes, "J3");
    assert!((d.length - 50.0).abs() < 1e-9);
}

#[test]
fn a_via_joins_the_layers_through_its_barrel_and_pads_no_track_joins_are_no_pair() {
    let b = Pcb::new(2)
        .pad("U1", "1", (0.0, 0.0))
        .pad_on("U2", "1", (10.0, 10.0), "B.Cu")
        // On the net but joined to nothing.
        .pad("U3", "1", (80.0, 80.0))
        .track("F.Cu", (0.0, 0.0), (10.0, 0.0), 0.3)
        .via((10.0, 0.0))
        .track("B.Cu", (10.0, 0.0), (10.0, 10.0), 0.3);
    let d = track_drop_of(&b.artwork(), "P", 0.5, &unknown(&b), &COPPER).unwrap();
    let r = ohms(20.0, 0.3) + barrel();
    assert!((d.resistance - r).abs() < 1e-12, "{} vs {r}", d.resistance);
    assert!((d.drop() - 0.5 * r).abs() < 1e-12);
    assert!((d.length - 20.0).abs() < 1e-9, "the barrel is no track: {d:?}");
    assert_eq!((d.from.refdes.as_str(), d.to.refdes.as_str()), ("U1", "U2"));

    // Two pads of one part with nothing between them but each other's copper are no pair.
    let b = Pcb::new(2).pad("U1", "1", (0.0, 0.0)).pad("U1", "2", (0.5, 0.0));
    assert_eq!(
        track_drop_of(&b.artwork(), "P", 0.5, &unknown(&b), &COPPER),
        None
    );
}

#[test]
fn of_two_ways_between_two_pads_both_carry_the_current_as_their_resistances_share_it() {
    // 10 mm at 0.2 mm on the front, and round by 20 mm at 2 mm on the back, between two pads
    // through the board: the way round has a fifth of the resistance and carries five sixths
    // of the current. The path listed is the way of least resistance (the old tree took all
    // the current along it).
    let b = Pcb::new(2)
        .pad_on("J1", "1", (0.0, 0.0), "*")
        .pad_on("J2", "1", (10.0, 0.0), "*")
        .track("F.Cu", (0.0, 0.0), (10.0, 0.0), 0.2)
        .track("B.Cu", (0.0, 0.0), (0.0, 5.0), 2.0)
        .track("B.Cu", (0.0, 5.0), (10.0, 5.0), 2.0)
        .track("B.Cu", (10.0, 5.0), (10.0, 0.0), 2.0);
    let d = track_drop_of(&b.artwork(), "P", 1.0, &unknown(&b), &COPPER).unwrap();
    let (round, short) = (ohms(20.0, 2.0), ohms(10.0, 0.2));
    assert!((d.resistance - round).abs() < 1e-12);
    assert_eq!(d.narrowest, 2.0);
    let parallel = round * short / (round + short);
    assert!((d.drop() - parallel).abs() < 1e-12, "{} vs {parallel}", d.drop());
    assert!((d.current - 5.0 / 6.0).abs() < 1e-9, "{d:?}");
}

#[test]
fn a_track_on_an_inner_layer_drops_by_its_own_thinner_copper() {
    // 20 mm at 1 mm on the front, then 20 mm at 1 mm on In2.Cu in 0.0152 mm copper (issue
    // #833): the inner run is the outer track of the same resistance, 0.0152 / 0.035 as wide.
    // The via's barrel from the front to In2.Cu is two thirds of the board.
    const INNER: f64 = 0.0152;
    let b = Pcb::new(4)
        .pad("J1", "1", (0.0, 0.0))
        .pad_on("J2", "1", (40.0, 0.0), "*")
        .track("F.Cu", (0.0, 0.0), (20.0, 0.0), 1.0)
        .via((20.0, 0.0))
        .track("In2.Cu", (20.0, 0.0), (40.0, 0.0), 1.0);
    let copper = DropCopper {
        inner: INNER,
        ..COPPER
    };
    let d = track_drop_of(&b.artwork(), "P", 1.0, &unknown(&b), &copper).unwrap();
    let inner = COPPER_RESISTIVITY * 20.0 / (1.0 * INNER);
    let via = barrel() * 2.0 / 3.0;
    let r = ohms(20.0, 1.0) + inner + via;
    assert!((d.resistance - r).abs() < 1e-12, "{} vs {r}: {d:?}", d.resistance);
    let run = d.runs.iter().find(|r| r.layer == Some(LayerId::Inner(2))).unwrap();
    assert!((run.width - INNER / OZ).abs() < 1e-12 && run.drawn == 1.0, "{run:?}");
}

/// A trunk of 1 mm from the supply's header J1 (0, 0) to the load's header J2 (40, 0), and a
/// branch of 0.2 mm from the trunk's middle 30 mm up to a divider's resistor R1.
fn trunk_and_divider() -> Pcb {
    Pcb::new(2)
        .pad("J1", "1", (0.0, 0.0))
        .pad("J2", "1", (40.0, 0.0))
        .pad("R1", "1", (20.0, 30.0))
        .track("F.Cu", (0.0, 0.0), (40.0, 0.0), 1.0)
        .track("F.Cu", (20.0, 0.0), (20.0, 30.0), 0.2)
}

#[test]
fn a_divider_draws_its_own_current_and_not_the_nets() {
    // Issue #1541: 2 A from J1 to J2, and R1 of a feedback divider takes 50 uA. The divider's
    // branch carries its 50 uA, so the worst drop is J1 to J2 at the net's 2 A and not the
    // net's 2 A through R1's 30 mm of 0.2 mm.
    let b = trunk_and_divider();
    let art = b.artwork();
    let pads = drawing(&b, &[("R1", "1", 50e-6)]);
    let d = track_drop_of(&art, "P", 2.0, &pads, &COPPER).unwrap();
    assert_eq!((d.from.refdes.as_str(), d.to.refdes.as_str()), ("J1", "J2"));
    assert!((d.drop() - 2.0 * ohms(40.0, 1.0)).abs() < 1e-12, "{d:?}");
    assert!(d.whole_current());

    // Without the divider's current it would be 2 A through the 0.2 mm branch.
    let d = track_drop_of(&art, "P", 2.0, &unknown(&b), &COPPER).unwrap();
    assert_eq!(d.to.refdes, "R1");
    let whole = 2.0 * (ohms(20.0, 1.0) + ohms(30.0, 0.2));
    assert!((d.drop() - whole).abs() < 1e-12, "{d:?}");
}

#[test]
fn the_drop_to_a_divider_sums_its_own_current_and_the_trunks_along_the_path() {
    // Only the supply's header is of no known current: J2 draws 1.5 A, R1 50 uA. From J1 the
    // trunk's first 20 mm carry both, its last 20 mm J2's 1.5 A, and the branch R1's 50 uA;
    // the worst drop is to J2.
    let b = trunk_and_divider();
    let pads = drawing(&b, &[("J2", "1", 1.5), ("R1", "1", 50e-6)]);
    let pads: Vec<_> = pads
        .into_iter()
        .map(|(r, d)| {
            // Each its own pin.
            let d = d.map(|mut d| {
                d.pin = r.to_string();
                d
            });
            (r, d)
        })
        .collect();
    let d = track_drop_of(&b.artwork(), "P", 2.0, &pads, &COPPER).unwrap();
    let first = (1.5 + 50e-6) * ohms(20.0, 1.0);
    assert_eq!(d.to.refdes, "J2");
    assert!(
        (d.drop() - (first + 1.5 * ohms(20.0, 1.0))).abs() < 1e-12,
        "{d:?}"
    );
    assert!((d.current - (1.5 + 50e-6)).abs() < 1e-12);
    assert!(!d.whole_current());
    assert_eq!(d.runs.len(), 2);
    assert!((d.runs[1].current - 1.5).abs() < 1e-12, "{:?}", d.runs);
    // R1's own drop is the trunk's first run and its branch at 50 uA, less than J2's.
    let to_r1 = first + 50e-6 * ohms(30.0, 0.2);
    assert!(to_r1 < d.drop());
    // The width that brings it within a budget widens the runs at the current each carries.
    let w = d.width_for(0.5 * d.drop()).unwrap();
    assert!((1.9..=2.1).contains(&w), "{w}");
}

#[test]
fn a_pin_of_two_pads_draws_its_current_once() {
    // R1 is a pin of two pads, each on the branch's end; it draws 1 A once, not twice.
    let b = Pcb::new(2)
        .pad("J1", "1", (0.0, 0.0))
        .pad("R1", "1", (20.0, 30.0))
        .pad("R1", "2", (20.0, 30.0))
        .track("F.Cu", (0.0, 0.0), (40.0, 0.0), 1.0)
        .track("F.Cu", (20.0, 0.0), (20.0, 30.0), 0.2);
    let pads = drawing(&b, &[("R1", "1", 1.0), ("R1", "2", 1.0)]);
    let d = track_drop_of(&b.artwork(), "P", 2.0, &pads, &COPPER).unwrap();
    let r = ohms(20.0, 1.0) + ohms(30.0, 0.2);
    assert!((d.drop() - r).abs() < 1e-12, "{d:?}");
}

#[test]
fn the_path_lists_a_narrow_piece_first_with_its_share_and_the_width_it_needs() {
    // 30 mm at 0.4 mm on the front, 10 mm at 0.09 mm on the back between two vias, 30 mm at
    // 0.4 mm on the front, at 0.3 A (issue #1610).
    let b = Pcb::new(2)
        .pad("J1", "1", (0.0, 0.0))
        .pad("J2", "1", (70.0, 0.0))
        .track("F.Cu", (0.0, 0.0), (30.0, 0.0), 0.4)
        .track("B.Cu", (30.0, 0.0), (40.0, 0.0), 0.09)
        .track("F.Cu", (40.0, 0.0), (70.0, 0.0), 0.4)
        .via((30.0, 0.0))
        .via((40.0, 0.0));
    let d = track_drop_of(&b.artwork(), "P", 0.3, &unknown(&b), &COPPER).unwrap();
    let narrow = 0.3 * ohms(10.0, 0.09);
    let wide = 0.3 * ohms(30.0, 0.4);
    let via = 0.3 * barrel();
    assert!((d.drop() - narrow - 2.0 * wide - 2.0 * via).abs() < 1e-12);
    // A budget of 30 mV: the narrow piece alone must drop no more than 30 mV less the rest.
    let budget = 0.03;
    assert!(d.drop() > budget);
    let pieces = d.pieces(budget);
    // In the order of the path: a track, a via, the narrow track, a via, a track.
    let order: Vec<Option<usize>> = pieces.iter().map(|p| p.track).collect();
    assert_eq!(order, [Some(0), None, Some(1), None, Some(2)]);
    assert_eq!(pieces[1].via, Some(Pt::new(30.0, 0.0)));
    assert_eq!(pieces[2].layer, Some(LayerId::Bottom));
    let worst = netsmith_pcb::DropPiece::worst_first(pieces);
    assert_eq!(worst[0].track, Some(1));
    assert_eq!(worst[0].width, 0.09);
    assert!((worst[0].drop - narrow).abs() < 1e-12);
    assert!((worst[0].current - 0.3).abs() < 1e-12);
    // The width that brings the net under budget, in steps of 0.01 mm: the least `w` with
    // 0.3 A through 10 mm at `w` within what the two wide pieces and the vias leave.
    let needs = worst[0].needs.unwrap();
    let rest = 2.0 * wide + 2.0 * via;
    assert!(0.3 * ohms(10.0, needs) + rest <= budget);
    assert!(0.3 * ohms(10.0, needs - 0.01) + rest > budget);
    assert_eq!(Some(needs), d.width_for(budget));
    // The wide pieces are wide enough; the vias drop their barrels' and need no width.
    assert!(worst[1..].iter().all(|p| p.needs.is_none()));
    assert!(worst[3..].iter().all(|p| p.via.is_some() && (p.drop - via).abs() < 1e-12));
    // Within the budget nothing needs widening.
    assert!(d.pieces(1.0).iter().all(|p| p.needs.is_none()));
}
