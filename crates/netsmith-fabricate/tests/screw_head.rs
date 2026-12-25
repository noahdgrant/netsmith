//! A mounting hole that states `.head_diameter` keeps room for its screw head (ADR 0045, C3):
//! the placer keeps the other parts out of it, the placement check names a part that is in it,
//! and the board file has it as a rule area, so KiCad's own check and the design rules check
//! keep tracks, vias and pours out too. Every board here is invented: a 40 by 30 mm board
//! with a mounting hole in the middle and resistors.

use netsmith_check::Loader;
use netsmith_fabricate::fab::{FabOptions, fab_with_options};
use netsmith_kicad::{Mapping, Search, SymbolLib};
use netsmith_pcb::{FootprintLibrary, PlacementProblem, Rect, place_options};
use netsmith_pipeline::{Libraries, build_with};
use netsmith_solve::Catalogs;
use netsmith_testkit::TempDir;

/// The board: a rail and `parts` resistors between its nets.
fn source(parts: usize) -> String {
    let mut body = String::new();
    for n in 1..=parts {
        body += &format!(
            "    .r{n}: Resistor {{ .resistance &= 15kohm +/- 1% }}\n    .rail.pos ~> .r{n} ~> .rail.neg\n"
        );
    }
    format!(
        "import std::parts::passive::Resistor
import std::sources::Rail
import std::mfg::jlcpcb::TwoLayer

board Widget {{
    .process: TwoLayer {{
        .stackup.thickness &= 1.6mm
    }}
    .rail: Rail {{
        .voltage &= 5V +/- 5%
        .pos.net &= \"VCC\"
        .neg.net &= \"GND\"
    }}
{body}}}
"
    )
}

/// The physical file: a 40 by 30 mm outline, a hole in its middle with a 12 mm head, and
/// `extra`.
fn physical(head: &str, extra: &str) -> String {
    format!(
        "import std::parts::mechanical::MountingHole
import std::pcb::Outline

physical for Widget {{
    case {{
        .outline: Outline {{
            .width &= 40mm
            .height &= 30mm
        }}
        .hole: MountingHole {{
{head}        }}
    }}
    .hole.place.x &= 20mm
    .hole.place.y &= 15mm
{extra}}}
"
    )
}

const HEAD: &str = "            .head_diameter &= 12mm\n";

fn loader(head: &str, extra: &str) -> Loader {
    Loader::std().with_physical(
        "widget.nsm",
        "widget.physical.nsm",
        &physical(head, extra),
    )
}

/// The libraries: the standard mapping, and footprints that netsmith generates, so that no
/// KiCad install is read (a hole's footprint is generated).
fn libraries() -> Libraries {
    let nowhere = TempDir::new("screw-head-no-kicad");
    let footprints = FootprintLibrary::installed_by(&Search::under(nowhere.path()));
    Libraries::with_mapping(
        Mapping::standard(),
        SymbolLib::at(netsmith_testkit::sample_symbols()),
        footprints,
    )
}

/// The board of `parts` resistors, placed by the placer on the sample libraries.
fn place(parts: usize, head: &str, extra: &str) -> netsmith_pcb::stage::Routed {
    let libraries = libraries();
    let built = build_with(
        "widget.nsm",
        &source(parts),
        &loader(head, extra),
        &Catalogs::jlcpcb(),
        &libraries,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let libraries = crate::common::road::mapped(&libraries, built.iter().map(|b| &b.design));
    let mut options = place_options(&built[0].design, None);
    options.lines_warn = true;
    netsmith_pcb::stage::Routed::unrouted(netsmith_placer::board_from_design_placed(
        &built[0].design,
        &libraries.mapping,
        &libraries.footprints,
        &options,
    )
    .unwrap_or_else(|e| panic!("{e}")))
    
}

#[test]
fn the_head_is_a_keepout_the_hole_carries_round_its_centre() {
    let board = place(1, HEAD, "");
    let hole = board.placed.part("H1").expect("H1");
    let areas = board.placed().keepout_areas();
    assert_eq!(areas.len(), 1, "{areas:?}");
    let head = &areas[0];
    assert_eq!(head.name, "hole.head_diameter");
    assert_eq!(head.carrier.as_deref(), Some("hole"));
    assert!(head.tracks && head.vias && head.copper && head.parts);
    let c = hole.pose.at_mm();
    assert_eq!(
        (head.rect.min.x, head.rect.min.y, head.rect.max.x, head.rect.max.y),
        (c.x - 6.0, c.y - 6.0, c.x + 6.0, c.y + 6.0)
    );
}

#[test]
fn a_hole_with_no_head_keeps_nothing_out() {
    let board = place(1, "", "");
    assert!(board.placed().keepout_areas().is_empty());
}

#[test]
fn the_placer_keeps_every_other_part_out_of_the_head() {
    let board = place(5, HEAD, "");
    let problems = board.placed().check_placement();
    assert_eq!(problems, vec![], "a clean placement");
    let hole = board.placed.part("H1").expect("H1").pose.at_mm();
    let head = Rect::new(
        netsmith_pcb::Pt::new(hole.x - 6.0, hole.y - 6.0),
        netsmith_pcb::Pt::new(hole.x + 6.0, hole.y + 6.0),
    );
    for part in board.placed.parts().filter(|p| p.refdes != "H1") {
        for room in part.courtyards() {
            let apart = room.max.x <= head.min.x
                || room.min.x >= head.max.x
                || room.max.y <= head.min.y
                || room.min.y >= head.max.y;
            assert!(apart, "{} is in the head of H1: {room:?}", part.refdes);
        }
    }
}

#[test]
fn a_part_pinned_in_the_head_is_named_with_the_screw_head() {
    let board = place(
        1,
        HEAD,
        "    .r1.place.x &= 25mm\n    .r1.place.y &= 15mm\n",
    );
    let problems = board.placed().check_placement();
    let text: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.iter().any(|p| matches!(
            p,
            PlacementProblem::InKeepout { refdes, keepout, .. }
                if refdes == "R1" && keepout == "hole.head_diameter"
        )),
        "{text:?}"
    );
    assert!(
        text.iter().any(|t| t.ends_with("overlaps the screw head of `hole`, which forbids parts")),
        "{text:?}"
    );
}

/// The first word of the `field` node of `item`: a zone's `name`, a keepout's `pads`.
fn word<'a>(item: &'a netsmith_kicad::Sexp, field: &str) -> Option<&'a str> {
    item.find(field)?.args().first()?.text()
}

/// Whether `item` is a rule area named `hole.head_diameter`.
fn is_head(item: &netsmith_kicad::Sexp) -> bool {
    item.head() == Some("zone") && word(item, "name") == Some("hole.head_diameter")
}

#[test]
fn the_board_file_has_the_head_as_a_rule_area_of_the_holes_footprint() {
    let text = (place(1, HEAD, "")).kicad_pcb();
    let tree = netsmith_kicad::Sexp::parse(&text).unwrap();
    let hole = tree
        .find_all("footprint")
        .find(|f| {
            f.find_all("property")
                .any(|p| p.args().iter().filter_map(netsmith_kicad::Sexp::text).eq(["Reference", "H1"]))
        })
        .expect("H1's footprint");
    let head = hole
        .args()
        .iter()
        .find(|z| is_head(z))
        .unwrap_or_else(|| panic!("no head in H1's footprint:\n{text}"));
    let keepout = head.find("keepout").expect("a rule area");
    for (flag, said) in [
        ("tracks", "not_allowed"),
        ("vias", "not_allowed"),
        ("copperpour", "not_allowed"),
        ("footprints", "not_allowed"),
        // KiCad flags a footprint's own pads in its own rule area: the hole's pad is allowed,
        // and `footprints` keeps every other part out.
        ("pads", "allowed"),
    ] {
        assert_eq!(word(keepout, flag), Some(said), "{flag}");
    }
    // It is not also a rule area of the board.
    assert!(!tree.args().iter().any(is_head), "{text}");
}

#[test]
fn a_picture_draws_the_head_as_a_keepout_and_not_again_as_a_rule_area() {
    let board = place(1, HEAD, "");
    let drawn = netsmith_fabricate::drc::rule_areas_to_draw(&board).unwrap();
    assert!(
        !drawn.iter().any(|a| a.name == "hole.head_diameter"),
        "{drawn:?}"
    );
}

/// The `items_not_allowed` findings of netsmith's design rules check on the board file.
fn not_allowed(board: &netsmith_pcb::stage::Routed) -> Vec<String> {
    let report = netsmith_geom::drc_check(
        &board.kicad_pcb(),
        Some(&board.designed().kicad_pro()),
        &netsmith_geom::DrcExtras::default().with_rules_file(&board.designed().kicad_dru()),
    )
    .unwrap();
    report
        .findings
        .iter()
        .filter(|f| f.rule == netsmith_geom::DrcRule::ItemsNotAllowed)
        .map(|f| f.message.clone())
        .collect()
}

#[test]
fn the_design_rules_check_does_not_flag_the_hole_in_its_own_head() {
    // Issue #1745: the head was a rule area of the board, so the check flagged H1 in it.
    let board = place(1, HEAD, "");
    assert_eq!(not_allowed(&board), Vec::<String>::new());
}

#[test]
fn the_design_rules_check_flags_another_part_in_the_head() {
    let mut board = place(1, HEAD, "");
    let hole = board.placed.part("H1").expect("H1").pose.at_mm();
    let r1 = board.placed.pose_mut("R1").unwrap();
    r1.set_at_mm(netsmith_pcb::Pt::new(hole.x + 2.0, hole.y));
    let found = not_allowed(&board);
    assert!(
        found
            .iter()
            .any(|f| f.starts_with("R1 is inside the rule area") && f.contains("hole.head_diameter")),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.starts_with("H1 ")), "{found:?}");
}

#[test]
fn fab_packages_a_board_with_a_screw_head() {
    // Issue #1745: the design rules check flagged the hole in its own head, and fab wrote no
    // package.
    let dir = TempDir::unused("screw-head-fab-ok");
    let made = fab_with_options(
        "widget.nsm",
        &source(1),
        &loader(HEAD, ""),
        &dir.join("fab"),
        &Catalogs::jlcpcb(),
        &libraries(),
        None,
        &FabOptions::default(),
    );
    if let Err(error) = made {
        panic!("{error}");
    }
}

#[test]
fn fab_refuses_a_part_pinned_in_the_head() {
    let dir = TempDir::unused("screw-head-fab");
    let made = fab_with_options(
        "widget.nsm",
        &source(1),
        &loader(HEAD, "    .r1.place.x &= 25mm\n    .r1.place.y &= 15mm\n"),
        &dir.join("fab"),
        &Catalogs::jlcpcb(),
        &libraries(),
        None,
        &FabOptions::default(),
    );
    let error = made.expect_err("R1 is in the head of H1");
    assert!(error.contains("screw head"), "{error}");
}

#[test]
fn the_router_lays_no_track_through_the_head() {
    // The two resistors share a net and stand on either side of the head, so the straight
    // way between them is through it.
    let mut board = place(
        2,
        HEAD,
        "    .r1.place.x &= 6mm\n    .r1.place.y &= 15mm\n    .r2.place.x &= 34mm\n    .r2.place.y &= 15mm\n",
    );
    assert_eq!(board.placed().check_placement(), vec![], "a clean placement");
    netsmith_router::route(&mut board);
    assert!(!board.tracks.is_empty(), "the router laid tracks");
    let hole = board.placed.part("H1").expect("H1").pose.at_mm();
    for track in &board.tracks {
        for step in 0..=50 {
            let t = f64::from(step) / 50.0;
            let (x, y) = (
                track.from.x + (track.to.x - track.from.x) * t,
                track.from.y + (track.to.y - track.from.y) * t,
            );
            assert!(
                (x - hole.x).abs() >= 6.0 - 1e-6 || (y - hole.y).abs() >= 6.0 - 1e-6,
                "a track of {} is in the head at ({x:.2}, {y:.2})",
                track.net
            );
        }
    }
}
