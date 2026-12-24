//! The board's [`Artwork`] built from the model (step e of `docs/research/staged-board-design.md`,
//! section 3): no `.kicad_pcb` tree and no text in between. It is the same `Artwork`, field for
//! field, as the board file's reader gives of the board's tree ([`crate::export`]'s
//! `board_tree`), and its tests hold the two to that, so the exporter and the model agree.
//!
//! **What comes from where.** The board's own items (its stackup, nets, tracks, vias, teardrops,
//! planes, pours, the routes file's zones, its rule areas and its edge) come from the model's
//! fields. A footprint's land pattern exists only as its library's KiCad source
//! ([`crate::Footprint::source`]): its pads, drawings, texts and zones are read from that, in
//! the footprint's own frame, and the part's pose places them. A part on the back is read from
//! the source as KiCad's flip leaves it ([`crate::export`]'s `flipped`, a transform of the
//! library's source alone); what the model says of the part (its designator and value, the net of
//! each pad, how a pour joins a pad, whether it is fitted, where its designator is) is the
//! model's.
//!
//! **Precision.** Every number the board file would write is rounded as it writes it, to 0.1 µm
//! (four decimals of a millimetre, [`netsmith_kicad::fmt_num`]), and a point of a footprint is
//! put on the board by the same arithmetic as the board file's reader ([`Artwork::from_sexp`]),
//! so the two agree to the last bit: no join of the design rules check, no fill and no Gerber
//! byte moves when a caller changes from one to the other. Dropping the rounding is question 6.4
//! of the plan.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use netsmith_geom::{
    Arc, Artwork, ArtworkConnect as Connect, ArtworkDrill as Drill, ArtworkFootprint,
    ArtworkGraphic as Graphic, ArtworkKeepout as Keepout, ArtworkPad as Pad,
    ArtworkPadKind as PadKind, ArtworkPadShape as PadShape, ArtworkPrimitive as Primitive,
    ArtworkShape as Shape, ArtworkStackupLayer, ArtworkText as Text, ArtworkTrack, ArtworkVia,
    ArtworkZone as Zone, HAlign, Pt, TrackShape, VAlign,
};
use netsmith_kicad::Sexp;

use crate::board::{KeepoutArea, LayerId, PartAt, Silk, ZoneIslands, ZonePads};
use crate::copper::CopperError;
use crate::polygon::BoardEdge;
use crate::shape::Edge;
use crate::stackup::LayerKind;

impl crate::stage::Routed {
    /// The board in netsmith-geom's plotting model, built from the model itself: what the board
    /// file's reader gives of the `.kicad_pcb` that [`Routed::kicad_pcb`](crate::stage::Routed::kicad_pcb)
    /// writes, the same to the last bit (see the module's documentation), with no text in between.
    /// An error names what of a footprint's source the model cannot be drawn with, as the board
    /// file's reader would.
    pub fn artwork(&self) -> Result<Artwork, CopperError> {
        Builder::new(self).build().map_err(CopperError)
    }

    /// netsmith's design rules check of the board's [`artwork`](Self::artwork) to `rules` (the
    /// whole board's [`check_rules`](crate::stage::Designed::check_rules), for a board cut to
    /// a neighbourhood) and `extras`: what [`netsmith_geom::drc_check`] gives of its
    /// [`kicad_pcb`](Self::kicad_pcb) and the `.kicad_pro` of `rules`, with no text in between.
    /// The mask web is the one the board file's setup states (`solder_mask_min_width`, the
    /// process's least mask bridge), which comes before the one of `extras`, and the setup lets
    /// no mask bridge run inside a footprint.
    pub fn drc(
        &self,
        rules: &netsmith_geom::DrcRules,
        extras: &netsmith_geom::DrcExtras,
    ) -> Result<netsmith_geom::DrcReport, CopperError> {
        let art = self.artwork()?;
        Ok(netsmith_geom::drc_check_artwork(
            &art,
            &self.drc_rules(rules),
            extras,
            false,
        ))
    }

    /// `rules` with the mask web the board file's setup states (`solder_mask_min_width`, the
    /// process's least mask bridge, rounded as the file writes it): what the design rules check
    /// of [`kicad_pcb`](Self::kicad_pcb) holds the board to, with the `.kicad_pro` of `rules`.
    /// The setup lets no mask bridge run inside a footprint.
    pub fn drc_rules(&self, rules: &netsmith_geom::DrcRules) -> netsmith_geom::DrcRules {
        netsmith_geom::DrcRules {
            mask_web: r(self.placed.designed.rules.mask_bridge),
            ..rules.clone()
        }
    }
}

/// The properties of `part`'s footprint that the board file gives a text, by name, as the
/// exporter writes them: a `Reference` and a `Value` its library lacks first, then the library's
/// own (the designator and the value the part's), then the member path. The last of a name
/// stands, as the board file's reader keeps it.
fn properties(source: &Sexp, part: &PartAt<'_>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let own: Vec<&Sexp> = source
        .args()
        .iter()
        .skip(1)
        .filter(|c| c.head() == Some("property"))
        .collect();
    let named = |name: &str| {
        own.iter()
            .any(|c| c.args().first().and_then(Sexp::text) == Some(name))
    };
    for (name, text) in [("Reference", &part.refdes), ("Value", &part.value)] {
        if !named(name) {
            out.insert(name.to_string(), text.clone());
        }
    }
    for p in own {
        let Some(name) = p.args().first().and_then(Sexp::text) else {
            continue;
        };
        let text = match name {
            "Reference" => Some(part.refdes.as_str()),
            "Value" => Some(part.value.as_str()),
            _ => p.args().get(1).and_then(Sexp::text),
        };
        if let Some(text) = text {
            out.insert(name.to_string(), text.to_string());
        }
    }
    out.insert(crate::export::PATH_PROPERTY.to_string(), part.path.clone());
    out
}

/// A number as the board file writes it and its reader reads it back: to 0.1 µm.
pub(crate) fn r(v: f64) -> f64 {
    netsmith_kicad::fmt_num(v)
        .parse()
        .expect("fmt_num writes a number")
}

/// A point of the model, rounded as the board file writes it.
fn rp(p: crate::geometry::Pt) -> Pt {
    Pt::new(r(p.x), r(p.y))
}

type Built<T> = Result<T, String>;

struct Builder<'a> {
    board: &'a crate::stage::Routed,
    copper: Vec<String>,
    /// The board file's numbers of its nets: 0 is no net, then the board's nets in order.
    nets: BTreeMap<i64, String>,
    /// The net of each pad, by designator and number, with its number.
    by_pad: HashMap<(&'a str, &'a str), &'a str>,
    out: Artwork,
}

impl<'a> Builder<'a> {
    fn new(board: &'a crate::stage::Routed) -> Builder<'a> {
        let designed = board.designed();
        let copper: Vec<String> = designed
            .copper_layers()
            .into_iter()
            .map(|l| l.name().to_string())
            .collect();
        let mut nets = BTreeMap::new();
        nets.insert(0, String::new());
        for (i, net) in board.placed.designed.nets.iter().enumerate() {
            nets.insert(i as i64 + 1, net.name.clone());
        }
        let mut by_pad = HashMap::new();
        for net in &board.placed.designed.nets {
            for pad in &net.pads {
                by_pad.insert(
                    (pad.refdes.as_str(), pad.number.as_str()),
                    net.name.as_str(),
                );
            }
        }
        let out = Artwork {
            copper: copper.clone(),
            // The board file sets no drill origin and no paste margins, a mask margin of 0 and
            // tents every via on both faces.
            origin: Pt::default(),
            origin_set: false,
            mask_margin: 0.0,
            paste_margin: 0.0,
            paste_ratio: 0.0,
            tent_front: true,
            tent_back: true,
            pads: Vec::new(),
            vias: Vec::new(),
            tracks: Vec::new(),
            zones: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            footprints: Vec::new(),
            thickness: Some(r(board
                .placed
                .designed
                .process
                .stackup
                .chosen_thickness()
                .expect("a board is only made once its thickness is chosen"))),
            stackup: stackup(designed),
            skipped: Vec::new(),
        };
        Builder {
            board,
            copper,
            nets,
            by_pad,
            out,
        }
    }

    fn build(mut self) -> Built<Artwork> {
        let board = self.board;
        for part in board.placed.parts() {
            self.footprint(part)?;
        }
        for track in &board.tracks {
            let (s, e) = (rp(track.from), rp(track.to));
            let shape = match track.mid {
                Some(mid) => match Arc::through(s, rp(mid), e) {
                    Some(arc) => TrackShape::Arc(arc),
                    None => TrackShape::Line(s, e),
                },
                None => TrackShape::Line(s, e),
            };
            self.out.tracks.push(ArtworkTrack {
                shape,
                width: r(track.width),
                layer: track.layer.name().to_string(),
                net: Some(track.net.clone()).filter(|n| !n.is_empty()),
            });
        }
        for via in &board.vias {
            self.via(via)?;
        }
        let mut zones: Vec<Zone> = Vec::new();
        for drop in &board.teardrops {
            zones.push(self.teardrop(drop));
        }
        let designed = board.designed();
        for plane in board
            .placed
            .designed
            .planes
            .iter()
            .filter(|p| !board.replaced(p.layer, &p.net))
        {
            let fill = crate::export::Fill::of(designed, None);
            zones.push(self.process_zone(plane.layer, &plane.net, &fill));
        }
        for pour in board
            .placed
            .designed
            .pours
            .iter()
            .filter(|p| !board.replaced(p.layer, &p.net))
        {
            let fill = crate::export::Fill::of(designed, Some(pour));
            zones.push(self.process_zone(pour.layer, &pour.net, &fill));
        }
        let lift = board.zone_lift();
        for z in &board.zones {
            zones.push(self.fixed_zone(z, lift));
        }
        for area in board
            .placed()
            .keepout_areas()
            .iter()
            .filter(|a| a.carrier.is_none() && a.forbids_anything())
        {
            zones.push(rule_area(area, String::new()));
        }
        zones.extend(sense_rule_areas(board));
        // No two zones of one net that meet on a layer share a priority (the board file's
        // `distinct_priorities`).
        if zones.len() >= 2 {
            let refs: Vec<&Zone> = zones.iter().collect();
            let priorities = crate::export::zone_priorities(&refs);
            for (z, p) in zones.iter_mut().zip(priorities) {
                z.priority = p;
            }
        }
        self.out.zones.extend(zones);
        edge_cuts(&mut self.out, &board.designed().edge());
        for (_, shape) in board.designed().cutout_shapes() {
            edge_cuts(&mut self.out, &BoardEdge::Round(shape));
        }
        Ok(self.out)
    }

    fn net(&self, name: &str) -> Option<String> {
        Some(name.to_string()).filter(|n| !n.is_empty())
    }

    fn via(&mut self, via: &crate::board::Via) -> Built<()> {
        let at = rp(via.at);
        let (from, to, kind) = match via.span {
            None => ("F.Cu", "B.Cu", None),
            Some(span) => {
                let (a, b) = span.positions(self.board.designed().copper_count());
                let kind = if b == a + 1 { "micro" } else { "blind" };
                (span.from.name(), span.to.name(), Some(kind))
            }
        };
        let place = |l: &str| self.copper.iter().position(|c| c == l);
        let Some((a, b)) = place(from).zip(place(to)).filter(|(a, b)| a != b) else {
            return Err(format!(
                "the via at ({}, {}) runs {from} to {to}, which are not two copper layers of the board",
                at.x, at.y
            ));
        };
        let (a, b) = (a.min(b), a.max(b));
        let through = a == 0 && b + 1 == self.copper.len();
        self.out.vias.push(ArtworkVia {
            at,
            diameter: r(via.diameter),
            drill: r(via.drill),
            net: self.net(&via.net),
            tented: (self.out.tent_front, self.out.tent_back),
            span: (!through).then_some((a, b)),
            micro: kind == Some("micro"),
        });
        Ok(())
    }

    fn teardrop(&self, drop: &crate::board::Teardrop) -> Zone {
        let points: Vec<Pt> = drop.points.iter().map(|p| rp(*p)).collect();
        let layer = drop.layer.name().to_string();
        Zone {
            net: self.net(&drop.net),
            layers: vec![layer.clone()],
            outlines: vec![points.clone()],
            holes: Vec::new(),
            priority: r(crate::export::TEARDROP_PRIORITY).max(0.0) as u32,
            filled: vec![(layer, points)],
            keepout: None,
            owner: String::new(),
            clearance: 0.0,
            min_thickness: r(crate::export::TEARDROP_MIN_THICKNESS),
            connect: Connect::Solid,
            thermal_gap: r(crate::export::THERMAL),
            thermal_bridge: r(crate::export::THERMAL),
            islands: netsmith_geom::ArtworkIslands::Remove,
            name: "$teardrop_padvia$".to_string(),
            teardrop: true,
        }
    }

    /// The zone of a plane or an outer pour of the process: the outline inset by the least
    /// space to the edge.
    fn process_zone(&self, layer: LayerId, net: &str, fill: &crate::export::Fill) -> Zone {
        let inset = self
            .board
            .placed
            .designed
            .outline
            .expanded(-self.board.placed.designed.rules.copper_to_edge);
        Zone {
            net: self.net(net),
            layers: expand_zone_layers(vec![layer.name().to_string()], &self.copper),
            outlines: vec![inset.corners().iter().map(|c| rp(*c)).collect()],
            holes: Vec::new(),
            priority: 0,
            filled: Vec::new(),
            keepout: None,
            owner: String::new(),
            clearance: r(fill.clearance),
            min_thickness: r(fill.min_width),
            connect: connect_of(fill.pads),
            thermal_gap: r(fill.thermal_gap),
            thermal_bridge: r(fill.spoke_width),
            islands: netsmith_geom::ArtworkIslands::Remove,
            name: String::new(),
            teardrop: false,
        }
    }

    /// A zone of the routes file, its priority raised by `lift` over the process's.
    fn fixed_zone(&self, z: &crate::board::BoardZone, lift: u32) -> Zone {
        let ring = |ring: &[crate::geometry::Pt]| ring.iter().map(|p| rp(*p)).collect::<Vec<_>>();
        Zone {
            net: self.net(&z.net),
            layers: expand_zone_layers(
                z.layers.iter().map(|l| l.name().to_string()).collect(),
                &self.copper,
            ),
            outlines: vec![ring(&z.outline)],
            holes: z.holes.iter().map(|h| ring(h)).collect(),
            priority: z.priority.saturating_add(lift),
            filled: Vec::new(),
            keepout: None,
            owner: String::new(),
            clearance: r(z.clearance),
            min_thickness: r(z.min_width),
            connect: connect_of(z.pads),
            thermal_gap: r(z.thermal_gap),
            thermal_bridge: r(z.spoke_width),
            islands: match z.islands {
                ZoneIslands::Remove => netsmith_geom::ArtworkIslands::Remove,
                ZoneIslands::Keep => netsmith_geom::ArtworkIslands::Keep,
                ZoneIslands::RemoveBelow => {
                    netsmith_geom::ArtworkIslands::RemoveBelow(r(z.island_min_area.unwrap_or(0.0)))
                }
            },
            name: String::new(),
            teardrop: false,
        }
    }

    fn footprint(&mut self, part: PartAt<'a>) -> Built<()> {
        let designed = self.board.designed();
        let mirrored = part.mirrored();
        let orientation = crate::export::file_orientation(&part);
        let source = &part.part.footprint.source;
        let frame = Frame {
            at: rp(part.pose.at_mm()),
            angle: if orientation != 0.0 {
                r(orientation)
            } else {
                0.0
            },
            part: part.part.refdes.clone(),
            value: part.part.value.clone(),
            footprint: part.part.library_id.clone(),
            mask_margin: child_num(source, "solder_mask_margin"),
            paste_margin: child_num(source, "solder_paste_margin"),
            paste_ratio: child_num(source, "solder_paste_ratio"),
            clearance: child_num(source, "clearance"),
            zone_connect: zone_connect_of(source),
        };
        // Only a `dnp` the library's own `attr` says, or one the model adds to that `attr`: a
        // footprint with no `attr` is written with none.
        let attr = source.find("attr");
        let has =
            |name: &str| attr.is_some_and(|a| a.args().iter().any(|i| i.text() == Some(name)));
        self.out.footprints.push(ArtworkFootprint {
            part: frame.part.clone(),
            footprint: frame.footprint.clone(),
            at: frame.at,
            angle: frame.angle,
            back: part.pose.side.copper() == LayerId::Bottom,
            not_fitted: attr.is_some() && (has("dnp") || designed.not_fitted(&part.part.refdes)),
            properties: properties(source, &part),
            exclude_from_bom: has("exclude_from_bom"),
            board_only: has("board_only"),
            smd: has("smd"),
            through_hole: has("through_hole"),
        });
        // What the footprint's source holds, as KiCad's flip leaves it for a part on the back.
        let face = |node: &'a Sexp| -> Cow<'a, Sexp> {
            if mirrored {
                Cow::Owned(crate::export::flipped(node, None))
            } else {
                Cow::Borrowed(node)
            }
        };
        let has = |name: &str| {
            source.args().iter().any(|c| {
                c.head() == Some("property") && c.args().first().and_then(Sexp::text) == Some(name)
            })
        };
        // A library file with no `Reference` or `Value` property gets them first.
        for (name, layer, y) in [("Reference", "F.SilkS", -2.0), ("Value", "F.Fab", 2.0)] {
            if !has(name) {
                let made = crate::export::missing_property(name, layer, y);
                let faced = if mirrored {
                    crate::export::flipped(&made, None)
                } else {
                    made.clone()
                };
                self.property(&made, &faced, &part, &frame)?;
            }
        }
        // The keepouts the part carries are rule areas of its footprint, before its 3D models.
        let mut carried: Vec<Zone> = self
            .board
            .placed()
            .keepout_areas()
            .iter()
            .filter(|a| {
                a.carrier.as_deref() == Some(part.part.path.as_str()) && a.forbids_anything()
            })
            .map(|a| rule_area(a, part.part.refdes.clone()))
            .collect();
        for child in source.args().iter().skip(1) {
            let head = child.head();
            if matches!(
                head,
                Some("version" | "generator" | "generator_version" | "layer" | "uuid" | "at")
            ) || head.is_some_and(|h| crate::export::NEWER_THAN_9_0.contains(&h))
            {
                continue;
            }
            if head == Some("model") && !carried.is_empty() {
                self.out.zones.append(&mut carried);
            }
            match head {
                Some("property") => self.property(child, &face(child), &part, &frame)?,
                Some("pad") => self.pad(&face(child), &part, &frame)?,
                Some("zone") => {
                    let mut zone = self.zone(&face(child), &|p| place_zone_point(p, &part))?;
                    zone.owner = frame.part.clone();
                    self.out.zones.push(zone);
                }
                Some(h) if h.starts_with("fp_") => self.drawing(&face(child), &frame)?,
                _ => {}
            }
        }
        self.out.zones.append(&mut carried);
        Ok(())
    }

    /// A property of a footprint: its source as it is (`node`) and on the part's face (`faced`).
    /// The reference and the value are the part's, and the reference is where the model puts
    /// it, at least as large as the process prints, and hidden when the silkscreen prints
    /// something else; with a text in its place, that text follows it.
    fn property(
        &mut self,
        node: &Sexp,
        faced: &Sexp,
        part: &PartAt<'_>,
        frame: &Frame,
    ) -> Built<()> {
        let rules = &self.board.placed.designed.rules;
        let mirrored = part.mirrored();
        let side = |v: f64| if mirrored { r(-v) } else { v };
        match node.args().first().and_then(Sexp::text) {
            Some("Reference") => {
                let added_hide = part.silk != Silk::Designator
                    && !node.items().iter().any(|i| i.head() == Some("hide"));
                let at = node.find("at").map(|_| {
                    let at = part.reference_at(rules);
                    (Pt::new(r(at.x), side(r(at.y))), side(r(part.text_turn())))
                });
                let effects = faced.find("effects");
                let mut style = font_style(effects)?;
                if effects.is_some() {
                    raise(&mut style, effects, rules);
                }
                let layer = layer_of(faced);
                let hidden = added_hide
                    || flag(faced, "hide").unwrap_or(false)
                    || effects.is_some_and(|e| flag(e, "hide").unwrap_or(false));
                self.push_text(&part.refdes, hidden, layer.clone(), at, &style, frame);
                // The text the design prints in place of the designator: shown, whatever the
                // library does with its reference.
                if let Silk::Text(text) = &part.silk {
                    self.push_text(text, false, layer, at, &style, frame);
                }
                Ok(())
            }
            Some("Value") => self.text(faced, Some(&part.value), frame),
            _ => self.text(faced, None, frame),
        }
    }

    fn push_text(
        &mut self,
        raw: &str,
        hidden: bool,
        layer: String,
        at: Option<(Pt, f64)>,
        style: &FontStyle,
        frame: &Frame,
    ) {
        if hidden || raw.is_empty() {
            return;
        }
        let (local, angle) = at.unwrap_or_default();
        self.out.texts.push(Text {
            layer,
            text: expand(raw, frame),
            at: frame.world(local),
            angle,
            size: style.size,
            thickness: style.thickness,
            mirror: style.mirror,
            italic: style.italic,
            h: style.h,
            v: style.v,
            owner: frame.part.clone(),
        });
    }

    /// A `property` or `fp_text` of a footprint, as the board file's reader reads it; `text` in
    /// place of the one it holds.
    fn text(&mut self, item: &Sexp, text: Option<&str>, frame: &Frame) -> Built<()> {
        let head = item.head().unwrap_or("");
        let first = if matches!(head, "fp_text" | "property") {
            2
        } else {
            1
        };
        let raw = text
            .or_else(|| item.items().get(first).and_then(Sexp::text))
            .unwrap_or("");
        let effects = item.find("effects");
        let hidden = flag(item, "hide").unwrap_or(false)
            || effects.is_some_and(|e| flag(e, "hide").unwrap_or(false));
        if hidden || raw.is_empty() {
            return Ok(());
        }
        let at_node = item.find("at");
        let local = match at_node {
            Some(a) => point(a, "a text's position")?,
            None => Pt::default(),
        };
        let angle = at_node
            .and_then(|a| a.items().get(3)?.text()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let style = font_style(effects)?;
        self.push_text(
            raw,
            false,
            layer_of(item),
            Some((local, angle)),
            &style,
            frame,
        );
        Ok(())
    }

    /// An `fp_*` drawing or text of a footprint.
    fn drawing(&mut self, item: &Sexp, frame: &Frame) -> Built<()> {
        let world = |p: Pt| frame.world(p);
        let head = item.head().unwrap_or("");
        let kind = head.split_once('_').map_or(head, |(_, k)| k);
        let width = stroke_width(item);
        let fill = is_filled(item);
        let layer = layer_of(item);
        let local = |name: &str| -> Built<Pt> {
            child_point(item, name, &format!("a {head}'s {name}"))?.ok_or_else(|| {
                format!("the board file is malformed: a {head} on {layer} has no ({name}")
            })
        };
        let pt = |name: &str| local(name).map(world);
        let shape = match kind {
            "line" => Shape::Line(pt("start")?, pt("end")?),
            "rect" => {
                let (s, e) = (local("start")?, local("end")?);
                Shape::Poly(
                    [s, Pt::new(e.x, s.y), e, Pt::new(s.x, e.y)]
                        .map(world)
                        .to_vec(),
                )
            }
            "circle" => {
                let c = pt("center")?;
                let e = pt("end")?;
                Shape::Circle {
                    centre: c,
                    radius: c.dist(e),
                }
            }
            "arc" => {
                let (s, m, e) = (pt("start")?, pt("mid").or_else(|_| pt("end"))?, pt("end")?);
                match Arc::through(s, m, e) {
                    Some(a) => Shape::Arc(a),
                    None => Shape::Line(s, e),
                }
            }
            "poly" => {
                let points = points_of(item, &format!("a {head}"), &|p| p)?;
                Shape::Poly(points.into_iter().map(world).collect())
            }
            "text" => return self.text(item, None, frame),
            "text_box" => return self.text_box(item, frame),
            "curve" => {
                let pts = points_of(item, &format!("a {head} on {layer}"), &|p| p)?;
                let [a, b, c, d] = pts[..] else {
                    return Err(format!(
                        "the board file is malformed: a {head} on {layer} has {} points, not 4",
                        pts.len()
                    ));
                };
                let line = netsmith_geom::bezier_points(world(a), world(b), world(c), world(d));
                for w in line.windows(2).filter(|w| w[0] != w[1]) {
                    self.out.graphics.push(Graphic {
                        layer: layer.clone(),
                        owner: frame.part.clone(),
                        shape: Shape::Line(w[0], w[1]),
                        width,
                        fill: false,
                    });
                }
                return Ok(());
            }
            other => {
                self.out
                    .skipped
                    .push(format!("a {head} on {layer} ({other}) is not plotted"));
                return Ok(());
            }
        };
        self.out.graphics.push(Graphic {
            layer,
            owner: frame.part.clone(),
            shape,
            width,
            fill,
        });
        Ok(())
    }

    /// An `fp_text_box`: its text broken into lines that fit the box and justified in it, and
    /// its border when it has one.
    fn text_box(&mut self, item: &Sexp, frame: &Frame) -> Built<()> {
        let head = item.head().unwrap_or("");
        let world = |p: Pt| frame.world(p);
        let layer = layer_of(item);
        let raw = item.items().get(1).and_then(Sexp::text).unwrap_or("");
        let corners: [Pt; 4] = if item.find("pts").is_some() {
            let pts = points_of(item, &format!("a {head} on {layer}"), &|p| p)?;
            let [a, b, c, d] = pts[..] else {
                return Err(format!(
                    "the board file is malformed: a {head} on {layer} has {} corners, not 4",
                    pts.len()
                ));
            };
            [a, b, c, d]
        } else {
            let need = |name: &str| -> Built<Pt> {
                child_point(item, name, &format!("a {head}'s {name}"))?.ok_or_else(|| {
                    format!("the board file is malformed: a {head} on {layer} has no ({name}")
                })
            };
            let (s, e) = (need("start")?, need("end")?);
            [s, Pt::new(e.x, s.y), e, Pt::new(s.x, e.y)]
        };
        let border = match item.find("border") {
            Some(_) => flag(item, "border") == Some(true),
            None => item.find("stroke").is_some_and(|s| {
                child_num(s, "width").unwrap_or(0.0) > 0.0
                    && s.find("type").and_then(|t| t.items().get(1)?.text()) != Some("none")
            }),
        };
        let width = stroke_width(item);
        if border {
            self.out.graphics.push(Graphic {
                layer: layer.clone(),
                owner: frame.part.clone(),
                shape: Shape::Poly(corners.map(world).to_vec()),
                width,
                fill: false,
            });
        }
        let effects = item.find("effects");
        let hidden = effects.is_some_and(|e| flag(e, "hide").unwrap_or(false));
        let text = expand(raw, frame);
        if hidden || text.is_empty() {
            return Ok(());
        }
        let style = font_style(effects)?;
        let own = child_num(item, "angle").unwrap_or(0.0);
        let angle = own + frame.angle;
        let (w, h) = (corners[0].dist(corners[1]), corners[1].dist(corners[2]));
        let centre = world(Pt::new(
            corners.iter().map(|c| c.x).sum::<f64>() / 4.0,
            corners.iter().map(|c| c.y).sum::<f64>() / 4.0,
        ));
        let default_margin = width / 2.0 + style.size.1 / 4.0;
        let [ml, mt, mr, mb] = match item.find("margins") {
            Some(m) => {
                let n = |i: usize| num(m.items().get(i), "a text box's margins");
                [n(1)?, n(2)?, n(3)?, n(4)?]
            }
            None => [default_margin; 4],
        };
        let inner = (w - ml - mr).max(0.0);
        let wrapped = netsmith_geom::font_wrap(&text, style.size.0, inner);
        let dx = match style.h {
            HAlign::Left => -w / 2.0 + ml,
            HAlign::Centre => (ml - mr) / 2.0,
            HAlign::Right => w / 2.0 - mr,
        };
        let dy = match style.v {
            VAlign::Top => -h / 2.0 + mt,
            VAlign::Centre => (mt - mb) / 2.0,
            VAlign::Bottom => h / 2.0 - mb,
        };
        self.out.texts.push(Text {
            layer,
            text: wrapped,
            at: centre + Pt::new(dx, dy).rotate(angle),
            angle,
            size: style.size,
            thickness: style.thickness,
            mirror: style.mirror,
            italic: style.italic,
            h: style.h,
            v: style.v,
            owner: frame.part.clone(),
        });
        Ok(())
    }

    /// A pad of a footprint, on the part's face (`item`): turned with the part, on the net the
    /// model gives it, joined to a pour as its pin states.
    fn pad(&mut self, item: &Sexp, part: &PartAt<'_>, frame: &Frame) -> Built<()> {
        let items = item.items();
        let number = items.get(1).and_then(Sexp::text).unwrap_or("").to_string();
        let where_ = format!("pad {}.{}", frame.part, number);
        let kind = match items.get(2).and_then(Sexp::text) {
            Some("smd") => PadKind::Smd,
            Some("thru_hole") => PadKind::Thru,
            Some("np_thru_hole") => PadKind::Npth,
            Some("connect") => PadKind::Connect,
            other => return Err(format!("{where_} has the type `{}`", other.unwrap_or(""))),
        };
        let shape = match items.get(3).and_then(Sexp::text) {
            Some("circle") => PadShape::Circle,
            Some("rect") => PadShape::Rect,
            Some("oval") => PadShape::Oval,
            Some("roundrect") => PadShape::RoundRect,
            Some("trapezoid") => PadShape::Trapezoid,
            Some("custom") => PadShape::Custom,
            other => return Err(format!("{where_} has the shape `{}`", other.unwrap_or(""))),
        };
        if item.find("padstack").is_some() {
            return Err(format!(
                "{where_} has a padstack (a different shape on different layers), which is not supported"
            ));
        }
        let at_node = item.find("at");
        let local = at_node
            .map(|a| point(a, &format!("{where_}'s position")))
            .transpose()?
            .unwrap_or_default();
        // The pad's turn on the board, its footprint's in it; on the back its own turn is
        // negated, as KiCad's flip does.
        let angle = at_node.map_or(0.0, |a| {
            let own: f64 = a
                .args()
                .get(2)
                .and_then(Sexp::text)
                .and_then(|t| t.parse().ok())
                .unwrap_or(0.0);
            let angle = if part.mirrored() {
                crate::export::file_orientation(part) - own
            } else {
                own + part.pose.rotation()
            };
            if angle != 0.0 { r(angle) } else { 0.0 }
        });
        let size = item
            .find("size")
            .map(|s| -> Built<(f64, f64)> {
                let w = num(s.items().get(1), &format!("{where_}'s size"))?;
                let h = s.items().get(2).map_or(Ok(w), |_| {
                    num(s.items().get(2), &format!("{where_}'s size"))
                })?;
                Ok((w, h))
            })
            .transpose()?
            .unwrap_or((0.0, 0.0));
        let drill = item
            .find("drill")
            .map(|d| -> Built<Drill> {
                let args: Vec<&Sexp> = d
                    .items()
                    .iter()
                    .skip(1)
                    .filter(|a| a.head().is_none())
                    .collect();
                let what = format!("{where_}'s drill");
                let (w, l) = if args.is_empty() {
                    (0.0, 0.0)
                } else if args.first().and_then(|a| a.text()) == Some("oval") {
                    (
                        num(args.get(1).copied(), &what)?,
                        num(args.get(2).copied(), &what)?,
                    )
                } else {
                    let w = num(args.first().copied(), &what)?;
                    let l = match args.get(1) {
                        Some(a) => num(Some(a), &what)?,
                        None => w,
                    };
                    (w, l)
                };
                Ok(Drill {
                    width: w,
                    length: l,
                    offset: child_point(d, "offset", &format!("{where_}'s drill offset"))?
                        .unwrap_or_default(),
                })
            })
            .transpose()?;
        let offset = drill.map_or(Pt::default(), |d| d.offset);
        let drill = drill.filter(|d| d.width > 0.0);
        let layers = expand_pad_layers(
            item.find("layers")
                .map(|l| {
                    l.items()
                        .iter()
                        .skip(1)
                        .filter_map(Sexp::text)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
            &self.copper,
        );
        let mut chamfer = [false; 4];
        if let Some(c) = item.find("chamfer") {
            for corner in c.items().iter().skip(1).filter_map(Sexp::text) {
                match corner {
                    "top_left" => chamfer[0] = true,
                    "top_right" => chamfer[1] = true,
                    "bottom_left" => chamfer[2] = true,
                    "bottom_right" => chamfer[3] = true,
                    _ => {}
                }
            }
        }
        let primitives = match item.find("primitives") {
            Some(p) => primitives(p, &where_)?,
            None => Vec::new(),
        };
        let anchor_rect = item
            .find("options")
            .and_then(|o| o.find("anchor")?.items().get(1)?.text())
            == Some("rect");
        // How a pour joins the pad, as its pin states it, over what the library says.
        let own = self.board.designed().pad_pour(&part.refdes, &number);
        let connect = match own.and_then(|p| p.connection) {
            Some(netsmith_core::PadConnection::Solid) => Some(Connect::Solid),
            Some(netsmith_core::PadConnection::Thermal) => Some(Connect::Thermal),
            _ => zone_connect_of(item),
        }
        .or(frame.zone_connect);
        let thermal_bridge = match own.and_then(|p| p.spoke_width) {
            Some(width) => Some(r(width)),
            None => child_num(item, "thermal_bridge_width"),
        }
        .filter(|w| *w > 0.0);
        // The library's own net, if its pad names one, else the model's.
        let net = match item.find("net") {
            Some(_) => self.net_name(item),
            None => self
                .by_pad
                .get(&(part.refdes.as_str(), number.as_str()))
                .and_then(|n| self.net(n)),
        };
        let pad = Pad {
            part: frame.part.clone(),
            number,
            function: item
                .find("pinfunction")
                .and_then(|f| f.items().get(1)?.text())
                .map(str::to_string),
            net,
            kind,
            shape,
            at: frame.world(local) + offset.rotate(angle),
            angle,
            size,
            roundrect_ratio: child_num(item, "roundrect_rratio").unwrap_or(0.25),
            rect_delta: item
                .find("rect_delta")
                .map(|d| {
                    (
                        num(d.items().get(1), "rect_delta").unwrap_or(0.0),
                        num(d.items().get(2), "rect_delta").unwrap_or(0.0),
                    )
                })
                .unwrap_or((0.0, 0.0)),
            chamfer_ratio: child_num(item, "chamfer_ratio").unwrap_or(0.0),
            chamfer,
            primitives,
            anchor_rect,
            drill,
            layers,
            mask_margin: child_num(item, "solder_mask_margin").or(frame.mask_margin),
            own_mask_margin: child_num(item, "solder_mask_margin").is_some(),
            footprint_mask_margin: frame.mask_margin,
            paste_margin: child_num(item, "solder_paste_margin").or(frame.paste_margin),
            paste_ratio: child_num(item, "solder_paste_margin_ratio").or(frame.paste_ratio),
            zone_connect: connect,
            thermal_angle: child_num(item, "thermal_bridge_angle"),
            thermal_bridge,
            remove_unused_layers: flag(item, "remove_unused_layers").unwrap_or(false),
            clearance: child_num(item, "clearance").or(frame.clearance),
        };
        self.out.pads.push(pad);
        Ok(())
    }

    /// The net a node of a footprint's source names, by the board file's numbers.
    fn net_name(&self, node: &Sexp) -> Option<String> {
        let n = node.find("net")?;
        if let Some(name) = n.items().get(2).and_then(Sexp::text) {
            return Some(name).filter(|n| !n.is_empty()).map(str::to_string);
        }
        let first = n.items().get(1)?.text()?;
        match first.parse::<i64>().ok().and_then(|i| self.nets.get(&i)) {
            Some(name) => Some(name).filter(|n| !n.is_empty()).cloned(),
            None => None,
        }
    }

    /// A zone of a footprint's source, each point put on the board by `place`.
    fn zone(&self, item: &Sexp, place: &dyn Fn(Pt) -> Pt) -> Built<Zone> {
        let named: Vec<String> = match item.find("layers") {
            Some(l) => l
                .items()
                .iter()
                .skip(1)
                .filter_map(Sexp::text)
                .map(str::to_string)
                .collect(),
            None => vec![layer_of(item)],
        };
        let layers = expand_zone_layers(named, &self.copper);
        let keepout = item.find("keepout").map(|k| {
            let not_allowed = |name: &str| {
                k.find(name).and_then(|c| c.items().get(1)?.text()) == Some("not_allowed")
            };
            Keepout {
                tracks: not_allowed("tracks"),
                vias: not_allowed("vias"),
                pads: not_allowed("pads"),
                copperpour: not_allowed("copperpour"),
                footprints: not_allowed("footprints"),
            }
        });
        let name = item
            .find("name")
            .and_then(|n| n.items().get(1)?.text())
            .unwrap_or("")
            .to_string();
        let connect_pads = item.find("connect_pads");
        let connect = match connect_pads
            .and_then(|c| c.items().get(1))
            .and_then(Sexp::text)
        {
            Some("yes") => Connect::Solid,
            Some("no") => Connect::None,
            Some("thru_hole_only") => Connect::ThruHoleOnly,
            _ => Connect::Thermal,
        };
        let fill = item.find("fill");
        if let Some(mode) = fill
            .and_then(|f| f.find("mode"))
            .and_then(|m| m.items().get(1)?.text())
            && mode != "solid"
        {
            return Err(format!(
                "the zone {} on {} is filled in `{mode}` mode; only solid fills are supported",
                if name.is_empty() { "(unnamed)" } else { &name },
                layers.join(", ")
            ));
        }
        let mut outlines = item
            .find_all("polygon")
            .map(|p| points_of(p, "a zone's polygon", place))
            .collect::<Built<Vec<_>>>()?;
        let holes = if outlines.len() > 1 {
            outlines.split_off(1)
        } else {
            Vec::new()
        };
        let mut filled = Vec::new();
        for f in item.find_all("filled_polygon") {
            filled.push((layer_of(f), points_of(f, "a zone's filled polygon", place)?));
        }
        Ok(Zone {
            net: self.net_name(item),
            layers,
            outlines,
            holes,
            priority: child_num(item, "priority").map_or(0, |p| p.max(0.0) as u32),
            filled,
            keepout,
            owner: String::new(),
            clearance: connect_pads
                .and_then(|c| child_num(c, "clearance"))
                .unwrap_or(0.0),
            min_thickness: child_num(item, "min_thickness").unwrap_or(0.0),
            connect,
            thermal_gap: fill
                .and_then(|f| child_num(f, "thermal_gap"))
                .unwrap_or(0.5),
            thermal_bridge: fill
                .and_then(|f| child_num(f, "thermal_bridge_width"))
                .unwrap_or(0.5),
            islands: match fill.and_then(|f| child_num(f, "island_removal_mode")) {
                Some(1.0) => netsmith_geom::ArtworkIslands::Keep,
                Some(2.0) => netsmith_geom::ArtworkIslands::RemoveBelow(
                    fill.and_then(|f| child_num(f, "island_area_min"))
                        .unwrap_or(0.0),
                ),
                _ => netsmith_geom::ArtworkIslands::Remove,
            },
            name,
            teardrop: item
                .find("attr")
                .is_some_and(|a| a.find("teardrop").is_some()),
        })
    }
}

/// A point of a zone of a footprint's source on the board: KiCad's board file holds a
/// footprint's zones in board coordinates (issue #1237), turned by the footprint's orientation as
/// the file writes it and moved to its place, then written to 0.1 µm.
fn place_zone_point(p: Pt, part: &PartAt<'_>) -> Pt {
    let q = part.pose.at_mm()
        + crate::geometry::Pt::new(p.x, p.y).rotate(crate::export::file_orientation(part));
    rp(q)
}

/// A footprint's place on the board, as the board file's reader has it.
struct Frame {
    at: Pt,
    angle: f64,
    part: String,
    value: String,
    footprint: String,
    mask_margin: Option<f64>,
    paste_margin: Option<f64>,
    paste_ratio: Option<f64>,
    clearance: Option<f64>,
    zone_connect: Option<Connect>,
}

impl Frame {
    fn world(&self, local: Pt) -> Pt {
        self.at + local.rotate(self.angle)
    }
}

/// A footprint's text variables put in: `${REFERENCE}`, `${VALUE}`, `${FOOTPRINT_NAME}`.
fn expand(text: &str, f: &Frame) -> String {
    text.replace("${REFERENCE}", &f.part)
        .replace("${VALUE}", &f.value)
        .replace(
            "${FOOTPRINT_NAME}",
            f.footprint.rsplit(':').next().unwrap_or(&f.footprint),
        )
}

/// The layers of the board file's stackup, top to bottom, as its setup writes them.
fn stackup(board: &crate::stage::Designed) -> Vec<ArtworkStackupLayer> {
    // A layer's thickness is the sum of its sublayers', as the reader adds them.
    let layer = |name: &str, kind: &str, plies: &[f64]| ArtworkStackupLayer {
        name: name.to_string(),
        kind: kind.to_string(),
        thickness: plies.iter().map(|t| r(*t)).sum(),
    };
    let mut out = vec![
        layer("F.SilkS", "Top Silk Screen", &[]),
        layer("F.Paste", "Top Solder Paste", &[]),
    ];
    for l in crate::stackup::layers(board) {
        out.push(match l.kind {
            LayerKind::Mask => {
                let kind = if l.name.starts_with("F.") {
                    "Top Solder Mask"
                } else {
                    "Bottom Solder Mask"
                };
                layer(&l.name, kind, &[l.thickness])
            }
            LayerKind::Copper => layer(&l.name, "copper", &[l.thickness]),
            LayerKind::Core | LayerKind::Prepreg if l.plies.is_empty() => {
                layer(&l.name, l.kind.word(), &[l.thickness])
            }
            LayerKind::Core | LayerKind::Prepreg => {
                let plies: Vec<f64> = l.plies.iter().map(|(mm, ..)| *mm).collect();
                layer(&l.name, l.kind.word(), &plies)
            }
        });
    }
    out.push(layer("B.Paste", "Bottom Solder Paste", &[]));
    out.push(layer("B.SilkS", "Bottom Silk Screen", &[]));
    out
}

/// How a zone that joins its net's pads so is read.
fn connect_of(pads: ZonePads) -> Connect {
    match pads {
        ZonePads::Solid => Connect::Solid,
        ZonePads::Thermal => Connect::Thermal,
        ZonePads::None => Connect::None,
        ZonePads::ThruHoleOnly => Connect::ThruHoleOnly,
    }
}

/// A keepout as a rule area, its corners written to 0.1 µm; `owner` is the designator of the
/// part that carries it, empty for one of the board. One a part carries allows pads.
fn rule_area(k: &KeepoutArea, owner: String) -> Zone {
    let layers = k.layers.iter().map(|l| l.name().to_string()).collect();
    let keepout = Keepout {
        tracks: k.tracks,
        vias: k.vias,
        pads: k.parts && k.carrier.is_none(),
        copperpour: k.copper,
        footprints: k.parts,
    };
    let rings = [k.rect.corners().to_vec()];
    let mut zone = rule_area_of(&k.name, layers, keepout, &rings);
    zone.owner = owner;
    zone
}

fn rule_area_of(
    name: &str,
    layers: Vec<String>,
    keepout: Keepout,
    rings: &[Vec<crate::geometry::Pt>],
) -> Zone {
    let mut rings = rings
        .iter()
        .map(|ring| ring.iter().map(|p| rp(*p)).collect::<Vec<_>>());
    let outlines: Vec<Vec<Pt>> = rings.next().into_iter().collect();
    Zone {
        net: None,
        // A keepout's layers are named one by one (`LayerId::name`), never by a shorthand
        // the reader would expand.
        layers,
        outlines,
        holes: rings.collect(),
        priority: 0,
        filled: Vec::new(),
        keepout: Some(keepout),
        owner: String::new(),
        clearance: 0.0,
        min_thickness: r(crate::export::ZONE_MIN_THICKNESS),
        connect: Connect::Thermal,
        thermal_gap: r(crate::export::THERMAL),
        thermal_bridge: r(crate::export::THERMAL),
        islands: netsmith_geom::ArtworkIslands::Remove,
        name: name.to_string(),
        teardrop: false,
    }
}

/// The rule areas that keep the pours of a sense pin's net off its sense copper.
fn sense_rule_areas(board: &crate::stage::Routed) -> Vec<Zone> {
    let mut out = Vec::new();
    for carve in crate::kelvin::sense_carves(board) {
        let name = format!("kelvin {}", carve.pin);
        for (layer, areas) in &carve.layers {
            for area in areas {
                let mut rings = vec![area.outer.clone()];
                rings.extend(area.holes.iter().cloned());
                out.push(rule_area_of(
                    &name,
                    vec![layer.name().to_string()],
                    Keepout {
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

/// The board edge's drawings: a rectangle with square corners, or the lines and arcs round it.
fn edge_cuts(out: &mut Artwork, shape: &BoardEdge) {
    const EDGE_WIDTH: f64 = 0.05;
    let graphic = |shape: Shape| Graphic {
        layer: "Edge.Cuts".to_string(),
        owner: String::new(),
        shape,
        width: r(EDGE_WIDTH),
        fill: false,
    };
    if let BoardEdge::Round(shape) = shape
        && shape.radius == 0.0
    {
        let (s, e) = (rp(shape.rect.min), rp(shape.rect.max));
        out.graphics.push(graphic(Shape::Poly(vec![
            s,
            Pt::new(e.x, s.y),
            e,
            Pt::new(s.x, e.y),
        ])));
        return;
    }
    for edge in shape.edges() {
        out.graphics.push(graphic(match edge {
            Edge::Line(a, b) => Shape::Line(rp(a), rp(b)),
            Edge::Arc { start, mid, end } => {
                let (s, m, e) = (rp(start), rp(mid), rp(end));
                match Arc::through(s, m, e) {
                    Some(a) => Shape::Arc(a),
                    None => Shape::Line(s, e),
                }
            }
        }));
    }
}

/// A zone's layers as the reader reads them: `F&B.Cu` is both outer layers, `*.Cu` every one.
fn expand_zone_layers(named: Vec<String>, copper: &[String]) -> Vec<String> {
    let mut layers = Vec::new();
    for l in named {
        match l.as_str() {
            "F&B.Cu" => layers.extend(["F.Cu".to_string(), "B.Cu".to_string()]),
            "*.Cu" => layers.extend(copper.iter().cloned()),
            _ => layers.push(l),
        }
    }
    layers
}

/// A pad's layers as the reader reads them: `*.Cu` every copper layer, `*.Mask` both masks,
/// `F&B.Cu` the outer two.
fn expand_pad_layers(names: Vec<&str>, copper: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |l: String| {
        if !out.contains(&l) {
            out.push(l);
        }
    };
    for n in names {
        match n {
            "*.Cu" => copper.iter().cloned().for_each(&mut push),
            "F&B.Cu" => {
                if let Some(f) = copper.first() {
                    push(f.clone());
                }
                if let Some(b) = copper.last() {
                    push(b.clone());
                }
            }
            other if other.starts_with("*.") => {
                push(format!("F.{}", &other[2..]));
                push(format!("B.{}", &other[2..]));
            }
            other => push(other.to_string()),
        }
    }
    out
}

fn primitives(node: &Sexp, where_: &str) -> Built<Vec<Primitive>> {
    let mut out = Vec::new();
    for p in node.items().iter().skip(1) {
        let head = p.head().unwrap_or("");
        let width = stroke_width(p);
        let pt = |name: &str| -> Built<Pt> {
            child_point(p, name, &format!("a {head} in {where_}"))?.ok_or_else(|| {
                format!("the board file is malformed: a {head} in {where_} has no ({name}")
            })
        };
        match head {
            "gr_bbox" | "gr_vector" => continue,
            "gr_curve" => {
                let pts = points_of(p, &format!("a gr_curve in {where_}"), &|p| p)?;
                let [a, b, c, d] = pts[..] else {
                    return Err(format!(
                        "the board file is malformed: a gr_curve in {where_} has {} points, not 4",
                        pts.len()
                    ));
                };
                let line = netsmith_geom::bezier_points(a, b, c, d);
                out.extend(line.windows(2).map(|w| Primitive::Line {
                    a: w[0],
                    b: w[1],
                    width,
                }));
                continue;
            }
            _ => {}
        }
        out.push(match head {
            "gr_line" => Primitive::Line {
                a: pt("start")?,
                b: pt("end")?,
                width,
            },
            "gr_arc" => {
                let (s, m, e) = (pt("start")?, pt("mid")?, pt("end")?);
                match Arc::through(s, m, e) {
                    Some(arc) => Primitive::Arc { arc, width },
                    None => Primitive::Line { a: s, b: e, width },
                }
            }
            "gr_circle" => {
                let c = pt("center")?;
                Primitive::Circle {
                    centre: c,
                    radius: c.dist(pt("end")?),
                    width,
                    fill: is_filled(p),
                }
            }
            "gr_rect" => {
                let (a, b) = (pt("start")?, pt("end")?);
                Primitive::Poly {
                    points: vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)],
                    width,
                    fill: is_filled(p),
                }
            }
            "gr_poly" => Primitive::Poly {
                points: points_of(p, &format!("a gr_poly in {where_}"), &|p| p)?,
                width,
                fill: is_filled(p),
            },
            other => {
                return Err(format!(
                    "{where_} is a custom pad with a `{other}` primitive, which is not supported"
                ));
            }
        });
    }
    Ok(out)
}

/// How a text is written: what its `(effects ...)` say.
struct FontStyle {
    size: (f64, f64),
    thickness: f64,
    mirror: bool,
    italic: bool,
    h: HAlign,
    v: VAlign,
}

fn font_style(effects: Option<&Sexp>) -> Built<FontStyle> {
    let font = effects.and_then(|e| e.find("font"));
    let size = font
        .and_then(|f| f.find("size"))
        .map(|s| -> Built<(f64, f64)> {
            let height = num(s.items().get(1), "a text's size")?;
            let width = match s.items().get(2) {
                Some(_) => num(s.items().get(2), "a text's size")?,
                None => height,
            };
            Ok((width, height))
        })
        .transpose()?
        .unwrap_or((1.0, 1.0));
    let thickness = font
        .and_then(|f| child_num(f, "thickness"))
        .unwrap_or(size.1 * 0.15);
    let justify: Vec<&str> = effects
        .and_then(|e| e.find("justify"))
        .map(|j| j.items().iter().skip(1).filter_map(Sexp::text).collect())
        .unwrap_or_default();
    Ok(FontStyle {
        size,
        thickness,
        mirror: justify.contains(&"mirror"),
        italic: font.is_some_and(|f| {
            f.items().iter().any(|i| i.text() == Some("italic")) || flag(f, "italic") == Some(true)
        }),
        h: if justify.contains(&"left") {
            HAlign::Left
        } else if justify.contains(&"right") {
            HAlign::Right
        } else {
            HAlign::Centre
        },
        v: if justify.contains(&"top") {
            VAlign::Top
        } else if justify.contains(&"bottom") {
            VAlign::Bottom
        } else {
            VAlign::Centre
        },
    })
}

/// The reference's font no smaller than the process prints on silkscreen, as the board file
/// writes it: every number of the font's `size` and `thickness` at least the least, rounded.
fn raise(style: &mut FontStyle, effects: Option<&Sexp>, rules: &crate::rules::Rules) {
    let font = effects.and_then(|e| e.find("font"));
    let size = font.and_then(|f| f.find("size"));
    if size.is_some() {
        let least = rules.min_text_height;
        style.size = (r(style.size.0.max(least)), r(style.size.1.max(least)));
    }
    match font.and_then(|f| child_num(f, "thickness")) {
        Some(t) => style.thickness = r(t.max(rules.min_text_thickness)),
        None => style.thickness = style.size.1 * 0.15,
    }
}

fn num(s: Option<&Sexp>, what: &str) -> Built<f64> {
    s.and_then(Sexp::text)
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| format!("the board file is malformed: {what} is not a number"))
}

fn point(node: &Sexp, what: &str) -> Built<Pt> {
    Ok(Pt::new(
        num(node.items().get(1), what)?,
        num(node.items().get(2), what)?,
    ))
}

fn child_point(node: &Sexp, name: &str, what: &str) -> Built<Option<Pt>> {
    node.find(name).map(|c| point(c, what)).transpose()
}

fn child_num(node: &Sexp, name: &str) -> Option<f64> {
    node.find(name)?.items().get(1)?.text()?.parse().ok()
}

/// A flag written `(name yes)`, `(name no)` or just `(name)`.
fn flag(node: &Sexp, name: &str) -> Option<bool> {
    let c = node.find(name)?;
    Some(!matches!(c.items().get(1).and_then(Sexp::text), Some("no")))
}

fn stroke_width(node: &Sexp) -> f64 {
    node.find("stroke")
        .and_then(|s| child_num(s, "width"))
        .or_else(|| child_num(node, "width"))
        .unwrap_or(0.0)
}

fn is_filled(node: &Sexp) -> bool {
    matches!(
        node.find("fill")
            .and_then(|f| f.items().get(1))
            .and_then(Sexp::text),
        Some("yes" | "solid")
    )
}

fn zone_connect_of(node: &Sexp) -> Option<Connect> {
    match child_num(node, "zone_connect") {
        Some(0.0) => Some(Connect::None),
        Some(1.0) => Some(Connect::Thermal),
        Some(2.0) => Some(Connect::Solid),
        Some(3.0) => Some(Connect::ThruHoleOnly),
        _ => None,
    }
}

fn layer_of(node: &Sexp) -> String {
    node.find("layer")
        .and_then(|l| l.items().get(1)?.text())
        .unwrap_or("")
        .to_string()
}

fn points_of(node: &Sexp, what: &str, place: &dyn Fn(Pt) -> Pt) -> Built<Vec<Pt>> {
    let Some(pts) = node.find("pts") else {
        return Err(format!("the board file is malformed: {what} has no (pts"));
    };
    outline_in_order(pts, what, place)
}

/// The points of a `(pts ...)` list in order, each put on the board by `place`, an `(arc ...)`
/// among them read as points no further than `ARC_ERROR` from it, as the board file's reader
/// reads an outline.
fn outline_in_order(pts: &Sexp, what: &str, place: &dyn Fn(Pt) -> Pt) -> Built<Vec<Pt>> {
    // A point is placed only where the board file moves it: an `(xy x y)` of two numbers.
    let at = |node: &Sexp| -> Built<Pt> {
        let p = point(node, what)?;
        let numbers = node.items().len() == 3
            && node.items()[1..]
                .iter()
                .all(|i| i.text().is_some_and(|t| t.parse::<f64>().is_ok()));
        Ok(if numbers { place(p) } else { p })
    };
    let mut out: Vec<Pt> = Vec::new();
    for item in pts.args() {
        match item.head() {
            Some("xy") => out.push(at(item)?),
            Some("arc") => {
                let end = |name: &str| -> Built<Pt> {
                    let node = item.find(name).ok_or_else(|| {
                        format!("the board file is malformed: an arc of {what} has no ({name}")
                    })?;
                    at(node)
                };
                let (s, m, e) = (end("start")?, end("mid")?, end("end")?);
                let arc = if s.dist(e) < 1e-9 && s.dist(m) > 1e-9 {
                    Some(Arc {
                        start: s,
                        end: s,
                        centre: Pt::new((s.x + m.x) / 2.0, (s.y + m.y) / 2.0),
                        radius: s.dist(m) / 2.0,
                        ccw: true,
                    })
                } else {
                    Arc::through(s, m, e)
                };
                let flat = arc.map_or_else(|| vec![s, e], |arc| arc.points());
                let skip = usize::from(out.last().is_some_and(|p| p.dist(s) < 1e-6));
                out.extend(flat.into_iter().skip(skip));
            }
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
