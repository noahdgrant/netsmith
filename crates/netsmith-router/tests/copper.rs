//! The copper as data (`netsmith_pcb::copper_of`, ADR 0105) is the copper of the Gerbers: for
//! routed example boards, each copper layer drawn from the data and the layer fab writes are
//! rasterised and compared, and so are the pours alone against the filler's own output.

use netsmith_pcb::stage::Routed;
use netsmith_fab::{compare_tolerant, gerber_extent, render_gerber};
use netsmith_geom::{Contour, Gerber, Pt as FabPt};
use netsmith_fab::{RasterImage, RasterView};
use netsmith_pcb::{Area, Copper};
use netsmith_router::route;

use crate::seeded::Seeded;
use crate::common;

/// Pixels per millimetre: 25 µm pixels.
const SCALE: f64 = 40.0;

/// An example as a routed board: its port's design file, with `pours` as the design's outer
/// pours (as `kicad_drc.rs` adds them). On the new road a pour is an area of the board, a
/// `Pour` on `Layer::Top`, not a member of the process (P9 4.8), so it is the design's here.
fn routed(example: &str, pours: &[netsmith_core::Pour]) -> Routed {
    let mut design = common::example_design(example);
    if !pours.is_empty() {
        assert_eq!(example, "four_layer");
        design.features.pours = pours.to_vec();
    }
    let mut board = netsmith_pcb::stage::Routed::unrouted(netsmith_placer::board_from_design(
        &design,
        &common::mapping_for(&design),
        &common::fixtures(),
    )
    .unwrap());
    assert!(route(&mut board).is_empty(), "{example} routes");
    board.seeded()
}

fn fab_pt(p: netsmith_pcb::Pt) -> FabPt {
    FabPt::new(p.x, p.y)
}

/// One area drawn alone: its outline dark, its holes clear.
fn area_gerber(origin: FabPt, a: &Area) -> String {
    let ring = |r: &[netsmith_pcb::Pt]| {
        Contour::polygon(&r.iter().map(|p| fab_pt(*p)).collect::<Vec<_>>())
    };
    let mut g = Gerber::new(origin);
    g.region(ring(&a.outer), None, &[]);
    g.polarity(false);
    for h in &a.holes {
        g.region(ring(h), None, &[]);
    }
    g.text("Other", false, "copper")
}

/// The union of the areas, rasterised on `view`: each drawn alone, so one area's hole never
/// clears another area.
fn render_areas<'a>(origin: FabPt, areas: impl Iterator<Item = &'a Area>, view: &RasterView) -> RasterImage {
    let mut out =
        render_gerber(&Gerber::new(origin).text("Other", false, "x"), view, SCALE).unwrap();
    for a in areas {
        let img = render_gerber(&area_gerber(origin, a), view, SCALE).unwrap();
        for (o, b) in out.bits.iter_mut().zip(&img.bits) {
            *o |= b;
        }
    }
    out
}

/// A copper layer from the data: pours, pads, drawings, tracks and vias.
fn render_layer(c: &Copper, layer: &str, origin: FabPt, view: &RasterView) -> RasterImage {
    let l = c.layers.iter().find(|l| l.layer == layer).unwrap();
    let areas = l
        .pours
        .iter()
        .map(|p| &p.area)
        .chain(l.pads.iter().flat_map(|p| &p.areas))
        .chain(l.fills.iter().map(|f| &f.area))
        .chain(&l.drawings);
    let mut img = render_areas(origin, areas, view);
    let mut g = Gerber::new(origin);
    for t in &l.tracks {
        g.line(t.width, None, fab_pt(t.from), fab_pt(t.to), &[]);
    }
    for v in &c.vias {
        g.flash(
            netsmith_geom::Ap::Circle(v.diameter),
            None,
            fab_pt(v.at),
            &[],
        );
    }
    let strokes = render_gerber(&g.text("Other", false, "x"), view, SCALE).unwrap();
    for (o, b) in img.bits.iter_mut().zip(&strokes.bits) {
        *o |= b;
    }
    img
}

fn suffix(layer: &str) -> String {
    layer.replace('.', "_")
}

/// Compares every copper layer of the board, whole and pours alone.
fn compare(example: &str, pours: &[netsmith_core::Pour]) {
    let board = routed(example, pours);
    let c = board.copper().unwrap();
    let art = netsmith_geom::Artwork::parse(&board.kicad_pcb()).unwrap();
    let rules = netsmith_geom::plot_rules_of(Some(&board.designed().kicad_pro()));
    let plot = netsmith_geom::plot_layer(&art, "b", &rules).unwrap();
    let edge = netsmith_geom::edge_outline(&art).unwrap();
    let mut pours = 0;
    for layer in &art.copper {
        let file = plot
            .files
            .iter()
            .find(|f| f.name == format!("b-{}.gbr", suffix(layer)))
            .unwrap();
        let text = String::from_utf8(file.bytes.clone()).unwrap();
        let view = gerber_extent(&text).unwrap().grow(0.5);

        let want = render_gerber(&text, &view, SCALE).unwrap();
        let got = render_layer(&c, layer, art.origin, &view);
        let diff = compare_tolerant(&want, &got, 1).unwrap();
        assert!(
            diff.only_a + diff.only_b == 0 && want.lit() > 0,
            "{example} {layer}: {diff:?}"
        );

        // The pours alone, against the filler writing them into a Gerber of their own.
        let mut g = Gerber::new(art.origin);
        netsmith_geom::fill_pour(&mut g, &art, layer, &edge, &rules).unwrap();
        let want = render_gerber(&g.text("Copper", false, "b"), &view, SCALE).unwrap();
        let l = c.layers.iter().find(|l| l.layer == *layer).unwrap();
        let got = render_areas(art.origin, l.pours.iter().map(|p| &p.area), &view);
        let diff = compare_tolerant(&want, &got, 1).unwrap();
        assert!(
            diff.only_a + diff.only_b == 0,
            "{example} {layer} pours: {diff:?}"
        );
        pours += l.pours.len();
    }
    // The pours the board has, and no other.
    let zones = board.placed.designed.planes.len() + board.placed.designed.pours.len();
    assert_eq!(
        pours > 0,
        zones > 0,
        "{example}: {pours} pieces of {zones} zones"
    );
}

#[test]
fn the_planes_of_the_four_layer_example_are_its_gerbers_copper() {
    compare("four_layer", &[]);
}

#[test]
fn the_planes_and_signal_layers_of_the_six_layer_example_are_its_gerbers_copper() {
    compare("six_layer", &[]);
}

#[test]
fn the_planes_and_signal_layers_of_the_ten_layer_example_are_its_gerbers_copper() {
    compare("ten_layer", &[]);
}

#[test]
fn outer_pours_with_stitching_vias_are_the_gerbers_copper() {
    compare(
        "four_layer",
        &["top", "bottom"].map(|layer| netsmith_core::Pour {
            layer: layer.into(),
            net: "GND".into(),
            stitch_pitch: Some(7.0),
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        }),
    );
}

#[test]
fn a_board_with_no_pour_is_its_gerbers_copper() {
    compare("led", &[]);
}
