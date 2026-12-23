//! A board whose outline is a polygon (issue #57): the placer keeps the parts inside it, the
//! placement check measures its edge, `Edge.Cuts` and the editor's sheet draw it, and the
//! router routes inside it, its copper the process's copper to edge space from its edge
//! (issue #495).

use crate::seeded::Seeded;
use crate::common;

use netsmith_pcb::stage::Routed;
use netsmith_core::{Design, Features, Net, Outline, OutlineVertex, Part, PinRef};
use netsmith_pcb::{BoardError, FootprintLibrary, PlaceOptions, PlacementProblem, Pt, Rect};
use netsmith_testkit::TempDir;

use common::process;

/// A 2.2 x 1 mm courtyard with two pads inside it.
const SMALL: &str = "(footprint \"SMALL\" (version 20241229) (generator \"netsmith-test\") (layer \"F.Cu\") \
    (property \"Reference\" \"REF**\" (at 0 -1.6 0) (layer \"F.SilkS\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
    (property \"Value\" \"SMALL\" (at 0 1.6 0) (layer \"F.Fab\") (effects (font (size 0.8 0.8) (thickness 0.12)))) \
    (attr smd) \
    (pad \"1\" smd rect (at -0.6 0) (size 0.6 0.8) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\")) \
    (pad \"2\" smd rect (at 0.6 0) (size 0.6 0.8) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\")) \
    (fp_rect (start -1.1 -0.5) (end 1.1 0.5) (stroke (width 0.05) (type solid)) (fill none) (layer \"F.CrtYd\")))\n";

fn corner(x: f64, y: f64) -> OutlineVertex {
    OutlineVertex {
        at: (x, y),
        through: None,
    }
}

/// An L, 30 x 20 mm, with the top right 14 x 12 mm taken away.
fn ell() -> Vec<OutlineVertex> {
    vec![
        corner(0.0, 0.0),
        corner(16.0, 0.0),
        corner(16.0, 12.0),
        corner(30.0, 12.0),
        corner(30.0, 20.0),
        corner(0.0, 20.0),
    ]
}

fn board(count: usize, polygon: Vec<OutlineVertex>, size: (f64, f64)) -> Result<Routed, BoardError> {
    let folder = TempDir::new("polygon-outline");
    std::fs::write(folder.join("SMALL.kicad_mod"), SMALL).unwrap();
    let parts: Vec<Part> = (1..=count)
        .map(|i| Part {
            provides: Vec::new(),
            declared_kind: netsmith_testkit::std_kind("Resistor").and_then(netsmith_core::PartKind::from_word),
            refdes: format!("R{i}"),
            kind: "Resistor".into(),
            value: "10k".into(),
            package: Some("SMALL".into()),
            path: String::new(),
            pins: Vec::new(),
        })
        .collect();
    let design = Design {
        modules: Vec::new(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        name: "Shaped".into(),
        process: Some(process()),
        features: Features {
            outline: Some(Outline {
                width: (size.0, size.0),
                height: (size.1, size.1),
                corner_radius: 0.0,
                polygon: Some(polygon),
            }),
            ..Features::default()
        },
        parts,
        nets: (1..count)
            .map(|i| Net {
                name: format!("N{i}"),
                pins: vec![
                    PinRef {
                        refdes: format!("R{i}"),
                        pin: "2".into(),
                    },
                    PinRef {
                        refdes: format!("R{}", i + 1),
                        pin: "1".into(),
                    },
                ],
            })
            .collect(),
    };
    let mapping = netsmith_kicad::Mapping::parse(
        "[[part]]\nkind = \"Resistor\"\npackage = \"SMALL\"\nsymbol = \"t:R\"\nfootprint = \"t:SMALL\"\n",
        "shaped",
        std::path::Path::new("."),
    )
    .unwrap();
    let mapping = netsmith_kicad::Mapping::standard().merged(mapping).unwrap();
    let library = FootprintLibrary::at(netsmith_testkit::sample_footprints())
        .with_library("t", folder.path());
    netsmith_placer::board_from_design_placed(&design, &mapping, &library, &PlaceOptions::default())
        .map(Seeded::seeded)
}

/// The notch of the L on the sheet.
fn notch(b: &Routed) -> Rect {
    let o = b.placed.designed.outline.min;
    Rect::new(Pt::new(o.x + 16.0, o.y), Pt::new(o.x + 30.0, o.y + 12.0))
}

#[test]
fn the_parts_of_an_l_board_are_placed_inside_the_l_and_none_in_its_notch() {
    let b = board(12, ell(), (30.0, 20.0)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((b.placed.designed.outline.width(), b.placed.designed.outline.height()), (30.0, 20.0));
    assert!(b.placed.designed.polygon.is_some());
    assert_eq!(b.placed().check_placement(), vec![]);
    let notch = notch(&b);
    for p in &b.placed.designed.parts {
        let c = p.courtyard();
        assert!(!c.overlaps(&notch), "{} is in the notch: {c:?}", p.refdes);
        assert!(b.designed().edge_distance(&c) >= 0.0, "{} is outside the L", p.refdes);
        for pad in &p.footprint.pads {
            let d = b.designed().edge_distance(&p.pad_bounds(pad));
            assert!(
                d >= b.placed.designed.rules.copper_to_edge - 1e-9,
                "{} pad {}: {d}",
                p.refdes,
                pad.number
            );
        }
    }
}

#[test]
fn a_part_moved_into_the_notch_is_outside_the_outline_by_how_far() {
    let mut b = board(1, ell(), (30.0, 20.0)).unwrap_or_else(|e| panic!("{e}"));
    // The courtyard's centre 1 mm above the notch's floor, well inside the box.
    let o = b.placed.designed.outline.min;
    b.placed.designed.parts[0].at = Pt::new(o.x + 20.0, o.y + 11.0);
    b.placed.designed.parts[0].rotation = 0.0;
    let problems = b.placed().check_placement();
    let found = problems
        .iter()
        .find_map(|p| match p {
            PlacementProblem::OutsideOutline { past, cut, .. } => Some((past.clone(), *cut)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{problems:?}"));
    assert!(found.0.is_empty(), "inside the box: {:?}", found.0);
    let cut = found.1.expect("the depth past the polygon's edge");
    assert!((cut - 1.5).abs() < 1e-6, "{cut}");
    let text = problems
        .iter()
        .map(ToString::to_string)
        .find(|t| t.contains("R1"))
        .unwrap();
    assert!(
        text.starts_with(
            "R1 is not wholly inside the board outline: its courtyard is 1.50 mm past the outline's edge"
        ) && text.ends_with(" mm from the board's top left corner"),
        "{text}"
    );
}

#[test]
fn the_l_is_six_lines_on_edge_cuts_and_a_path_on_the_sheet() {
    let b = board(2, ell(), (30.0, 20.0)).unwrap_or_else(|e| panic!("{e}"));
    let pcb = b.kicad_pcb();
    let edge_lines: Vec<&str> = pcb
        .lines()
        .filter(|l| l.contains("Edge.Cuts") && !l.contains("user"))
        .collect();
    let lines = pcb.matches("(gr_line").count();
    assert_eq!(lines, 6, "{edge_lines:?}");
    assert!(!pcb.contains("(gr_rect"), "no box round it");
    let o = b.placed.designed.outline.min;
    // The inner corner of the L is a corner of the edge.
    let inner = format!("{} {}", o.x + 16.0, o.y + 12.0);
    assert!(pcb.contains(&inner), "{inner}");
    let svg = netsmith_pcb::render_svg_view(&b);
    assert!(svg.contains(r#"data-outline="polygon""#), "{svg}");
}

#[test]
fn unequal_corners_are_one_arc_on_edge_cuts() {
    // A 30 x 20 mm rectangle with a 5 mm radius at the bottom right only.
    let s = 5.0 * std::f64::consts::FRAC_1_SQRT_2;
    let polygon = vec![
        corner(0.0, 0.0),
        corner(30.0, 0.0),
        OutlineVertex {
            at: (30.0, 15.0),
            through: Some((25.0 + s, 15.0 + s)),
        },
        corner(25.0, 20.0),
        corner(0.0, 20.0),
    ];
    let b = board(2, polygon, (30.0, 20.0)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(b.placed().check_placement(), vec![]);
    let pcb = b.kicad_pcb();
    assert_eq!(pcb.matches("(gr_arc").count(), 1);
    assert_eq!(pcb.matches("(gr_line").count(), 4);
    // The cut corner is outside, the square ones are not.
    let o = b.placed.designed.outline.min;
    let edge = b.designed().edge();
    assert!(!edge.contains(Pt::new(o.x + 29.5, o.y + 19.5)));
    assert!(edge.contains(Pt::new(o.x + 29.9, o.y + 0.1)));
}

#[test]
fn an_outline_that_crosses_itself_is_refused_with_where() {
    let bow = vec![
        corner(0.0, 0.0),
        corner(20.0, 20.0),
        corner(20.0, 0.0),
        corner(0.0, 20.0),
    ];
    let e = board(1, bow, (20.0, 20.0)).unwrap_err();
    assert!(matches!(e, BoardError::Outline(_)), "{e:?}");
    assert!(
        e.to_string()
            .starts_with("Shaped: the outline crosses or touches itself near"),
        "{e}"
    );
}

/// Moves the two parts of a two-part board to `left` and `right` (from the outline's corner),
/// unturned, so their one line runs from R1's pad 2 to R2's pad 1 across the board.
fn place_two(b: &mut Routed, left: (f64, f64), right: (f64, f64)) {
    let o = b.placed.designed.outline.min;
    for (part, at) in b.placed.designed.parts.iter_mut().zip([left, right]) {
        part.at = Pt::new(o.x + at.0, o.y + at.1);
        part.rotation = 0.0;
    }
    assert_eq!(b.placed().check_placement(), vec![]);
    b.tracks.clear();
    b.vias.clear();
}

/// The least depth inside the board edge of any track's copper, its half width taken off,
/// over points every 0.01 mm along it (an arc through its middle point as two chords).
fn least_track_depth(b: &Routed) -> f64 {
    let edge = b.designed().edge();
    let mut least = f64::MAX;
    for t in &b.tracks {
        let legs = match t.mid {
            Some(m) => vec![(t.from, m), (m, t.to)],
            None => vec![(t.from, t.to)],
        };
        for (a, z) in legs {
            let n = (a.distance(z) / 0.01).ceil().max(1.0) as usize;
            for k in 0..=n {
                let f = k as f64 / n as f64;
                let p = Pt::new(a.x + (z.x - a.x) * f, a.y + (z.y - a.y) * f);
                least = least.min(edge.depth(p) - t.width / 2.0);
            }
        }
    }
    for v in &b.vias {
        least = least.min(edge.depth(v.at) - v.diameter / 2.0);
    }
    least
}

#[test]
fn a_line_across_a_notch_routes_round_it_and_keeps_the_edge_space() {
    // A U, 30 x 20 mm, with a notch 10 mm wide and 14 mm deep down from the top: the two pads
    // face each other across the notch, so the line must go round its floor.
    let u = vec![
        corner(0.0, 0.0),
        corner(10.0, 0.0),
        corner(10.0, 14.0),
        corner(20.0, 14.0),
        corner(20.0, 0.0),
        corner(30.0, 0.0),
        corner(30.0, 20.0),
        corner(0.0, 20.0),
    ];
    let mut b = board(2, u, (30.0, 20.0)).unwrap_or_else(|e| panic!("{e}"));
    place_two(&mut b, (5.0, 4.0), (25.0, 4.0));
    let unrouted = netsmith_router::route(&mut b);
    assert!(unrouted.is_empty(), "{unrouted:?}");
    assert!(!b.tracks.is_empty());
    let o = b.placed.designed.outline.min;
    let floor = o.y + 14.0;
    assert!(
        b.tracks.iter().any(|t| t.from.y.min(t.to.y) > floor),
        "no track goes under the notch's floor: {:?}",
        b.tracks
    );
    let depth = least_track_depth(&b);
    assert!(
        depth >= b.placed.designed.rules.copper_to_edge - 1e-6,
        "copper {depth} mm inside the edge, the space is {}",
        b.placed.designed.rules.copper_to_edge
    );
}

#[test]
fn a_line_under_a_curved_edge_keeps_the_edge_space_along_the_arc() {
    // A 30 x 20 mm board whose top edge is an arc that dips 12 mm into it: the straight way
    // between the pads, 10 mm down, crosses the arc, so the line goes under it, and keeps
    // the space from the arc's every point.
    let dip = vec![
        OutlineVertex {
            at: (0.0, 0.0),
            through: Some((15.0, 12.0)),
        },
        corner(30.0, 0.0),
        corner(30.0, 20.0),
        corner(0.0, 20.0),
    ];
    let mut b = board(2, dip, (30.0, 20.0)).unwrap_or_else(|e| panic!("{e}"));
    place_two(&mut b, (3.0, 10.0), (27.0, 10.0));
    let unrouted = netsmith_router::route(&mut b);
    assert!(unrouted.is_empty(), "{unrouted:?}");
    assert!(!b.tracks.is_empty());
    let depth = least_track_depth(&b);
    assert!(
        depth >= b.placed.designed.rules.copper_to_edge - 1e-6,
        "copper {depth} mm inside the edge, the space is {}",
        b.placed.designed.rules.copper_to_edge
    );
}
