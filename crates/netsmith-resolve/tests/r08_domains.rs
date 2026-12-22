//! P5: the rows an order may pick (07 4.3; 08 4.1–4.4; design 4.4.2–4.4.3). A board's column
//! narrowings filter them (a cell equal, or a range inside), a joined pin that only some
//! packages have keeps their rows, and the rows left are in the project's order: the lock,
//! the preferred list, the channel's class, the file. Each cell atom ranges over the rows
//! left.

use std::collections::BTreeMap;

use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::internals::{Domains, OrderDomain, Why, order_domains};
use netsmith_resolve::model::{AtomKind, BoardLock, Dom, Graph, Iv, LockedPick, Pins};
use netsmith_resolve::{Preferences, Project};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, check_fixtures, def, elaborate_board, project, with};

fn inline(src: &str) -> (Checked, Elaborated) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", "T"), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    (checked, done)
}

fn domains(project: &Project<'_>, done: &Elaborated) -> (Domains, Graph) {
    let (d, graph, diagnostics, _) = order_domains(project, done, &Pins::new());
    assert_eq!(diagnostics, vec![]);
    (d, graph)
}

/// The order of the instance at `path`.
fn order_of<'a>(d: &'a Domains, done: &Elaborated, path: &str) -> &'a OrderDomain {
    let inst = done.board.inst_at(path).unwrap_or_else(|| panic!("no {path}"));
    d.orders
        .iter()
        .find(|o| done.board.orders[o.order.index()].insts.contains(&inst))
        .unwrap_or_else(|| panic!("no order of {path}"))
}

fn mpns(o: &OrderDomain) -> Vec<String> {
    o.rows.iter().map(|r| o.identity(r).1.unwrap_or_default()).collect()
}

fn refused(o: &OrderDomain) -> Vec<String> {
    o.refused
        .iter()
        .map(|r| o.identity(&r.row).1.unwrap_or_default())
        .collect()
}

const RESISTOR: &str = r#"
import proof::sources::Rail
import proof::passive::Resistor

board T {
    .s: Rail { .voltage &= 3.3V }
    .r1: Resistor
    .s.pos ~> .r1 ~> .s.neg
"#;

#[test]
fn a_package_narrowing_keeps_the_rows_of_that_package() {
    let (checked, done) = inline(&format!("{RESISTOR}    .r1.package &= \"0603\"\n}}\n"));
    let (d, _) = domains(&project(&checked), &done);
    let o = order_of(&d, &done, "r1");
    assert_eq!(
        mpns(o),
        [
            "0603WAF1200T5E",
            "0603WAF1500T5E",
            "0603WAF6802T5E",
            "0603WAF1201T5E",
            "0603WAF3900T5E"
        ]
    );
    assert!(o.refused.iter().all(|r| matches!(r.why, Why::Column { .. })));
    assert!(refused(o).contains(&"0402WGF1000TCE".to_string()));
}

#[test]
fn a_range_narrowing_keeps_the_rows_inside_it_not_those_that_only_overlap() {
    let (checked, done) = inline(&format!("{RESISTOR}    .r1.resistance &= 100ohm..130ohm\n}}\n"));
    let (d, _) = domains(&project(&checked), &done);
    let o = order_of(&d, &done, "r1");
    // 120 ohm +/- 1% is inside; 100 ohm +/- 1% reaches 99 ohm, and is refused.
    assert_eq!(mpns(o), ["0603WAF1200T5E"]);
    assert!(refused(o).contains(&"0402WGF1000TCE".to_string()));
}

#[test]
fn the_red_leds_come_basic_first_then_in_file_order() {
    let (checked, done) = elaborate_board("fx::boards::indicator_led", "Indicator");
    let (d, _) = domains(&project(&checked), &done);
    let o = order_of(&d, &done, "led");
    assert_eq!(mpns(o), ["KT-0603R", "XL-1608SURC-06", "XL-1005SURC"]);
    assert_eq!(refused(o), ["LTST-C190KGKT"]);
}

#[test]
fn the_preferred_list_beats_the_class_and_the_lock_beats_both() {
    let (checked, done) = elaborate_board("fx::boards::indicator_led", "Indicator");
    let preferred = Project {
        prefs: Preferences {
            preferred: vec![(None, "XL-1005SURC".to_string())],
            ..Preferences::default()
        },
        ..project(&checked)
    };
    let (d, _) = domains(&preferred, &done);
    assert_eq!(
        mpns(order_of(&d, &done, "led")),
        ["XL-1005SURC", "KT-0603R", "XL-1608SURC-06"]
    );
    let lock = BoardLock {
        picks: BTreeMap::from([(
            "led".to_string(),
            LockedPick {
                manufacturer: Some("XINGLIGHT".to_string()),
                mpn: "XL-1608SURC-06".to_string(),
                count: None,
                held: None,
            },
        )]),
        ..BoardLock::default()
    };
    let locked = Project {
        lock: Some(&lock),
        ..preferred.clone()
    };
    let (d, _) = domains(&locked, &done);
    assert_eq!(
        mpns(order_of(&d, &done, "led")),
        ["XL-1608SURC-06", "XL-1005SURC", "KT-0603R"]
    );
}

#[test]
fn a_channel_that_does_not_sort_by_class_leaves_the_file_order() {
    let (checked, done) = elaborate_board("fx::boards::indicator_led", "Indicator");
    let retail = Project {
        prefs: Preferences {
            channels: vec!["lcsc-retail".to_string()],
            ..Preferences::default()
        },
        ..project(&checked)
    };
    let (d, _) = domains(&retail, &done);
    assert_eq!(
        mpns(order_of(&d, &done, "led")),
        ["KT-0603R", "XL-1608SURC-06", "XL-1005SURC"]
    );
}

#[test]
fn each_cell_atom_ranges_over_the_rows_left() {
    let (checked, done) = elaborate_board("fx::boards::indicator_led", "Indicator");
    let (d, graph) = domains(&project(&checked), &done);
    let o = order_of(&d, &done, "led");
    // The red rows' forward voltages: 1.8V..2.4V, 1.9V..2.2V and 1.8V..2.1V.
    let table = checked.program.def(done.board.orders[o.order.index()].table_of);
    let column = table.order.as_ref().unwrap().columns.len();
    let forward = (0..column)
        .find(|&j| {
            o.atoms[j].is_some()
                && o.rows.iter().all(|r| {
                    matches!(&r.cells[j], Some(netsmith_semantics::ir::Value::Range(c)) if c.hi.is_some_and(|h| h < 3.0))
                })
        })
        .expect("the forward voltage's column");
    let a = o.atoms[forward].unwrap();
    assert!(matches!(graph.atoms[a.index()].kind, AtomKind::Cell { .. }));
    assert_eq!(graph.atoms[a.index()].dom, Dom::Range(Iv::new(1.8, 2.4)));
    // A picked row is one value per cell.
    let first = o.doms(&o.rows[0]);
    assert!(first.contains(&(a, Dom::Range(Iv::new(1.8, 2.4)))));
    let second = o.doms(&o.rows[1]);
    assert!(second.contains(&(a, Dom::Range(Iv::new(1.9, 2.2)))));
    assert_eq!(o.pick(&o.rows[0]).mpn, "KT-0603R");
    assert_eq!(o.pick(&o.rows[0]).manufacturer.as_deref(), Some("Hubei KENTO Elec"));
}

const LDO: &str = r#"
import proof::sources::Rail
import src::parts::Ldo9

board T {
    .vin: Rail { .voltage &= 5V }
    .out: Rail
    .u: Ldo9
    .vin ~ .u.vin
    .u.vout ~ .out
    .u.en ~ .vin.pos
"#;

#[test]
fn a_joined_pin_that_one_package_has_keeps_only_its_rows() {
    let (checked, done) = inline(&format!("{LDO}    .u.sense ~ .out.pos\n}}\n"));
    let (d, _) = domains(&project(&checked), &done);
    let o = order_of(&d, &done, "u");
    assert_eq!(mpns(o), ["LDO9-33-DFN"]);
    assert_eq!(refused(o), ["LDO9-33-SOT"]);
    assert!(matches!(&o.refused[0].why, Why::Package { packages, .. } if packages.contains("DFN-8-EP")));
}

#[test]
fn an_unjoined_pin_that_one_package_has_keeps_every_row() {
    let (checked, done) = inline(&format!("{LDO}}}\n"));
    let (d, _) = domains(&project(&checked), &done);
    assert_eq!(mpns(order_of(&d, &done, "u")), ["LDO9-33-DFN", "LDO9-33-SOT"]);
}

#[test]
fn every_fixture_reads_its_rows_with_no_error() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for (module, name) in BOARDS {
        let done = elaborate(&checked, def(&checked, module, name), &Choices::none());
        let (d, _, diagnostics, _) = order_domains(&project(&checked), &done, &Pins::new());
        assert!(diagnostics.iter().all(|x| !x.rule.starts_with("08-")), "{module}::{name}: {diagnostics:?}");
        assert_eq!(d.orders.len(), done.board.orders.len());
    }
}

/// A part whose `.ratio` has a default, read from a catalog that leaves it empty in one row.
/// Invented.
const DEFAULTED: &str = r#"
part Zdef {
    pins {
        .a passive "A" "1"
    }
    .ratio: Number
    .ratio ?= 2
    order (.mpn, .ratio) from "zdef"
}

board T {
    .d: Zdef
}
"#;

#[test]
fn a_members_default_fills_an_empty_cell() {
    // The owner's decision of 2026-12-22 (08 4.1.4): the row that leaves `.ratio` empty has
    // the default, 2, as if it wrote it; the other keeps its own.
    use netsmith_semantics::source::{ModulePath, SourceFile};
    use netsmith_semantics::{CatalogFile, CatalogOrigin, check};
    let mut set = crate::common::sources();
    set.modules.insert(
        ModulePath::parse("fx::t"),
        SourceFile {
            name: "fx/t.nsm".to_string(),
            text: DEFAULTED.to_string(),
        },
    );
    set.catalogs.push(CatalogFile {
        family: "zdef".to_string(),
        name: "catalogs/zdef.csv".to_string(),
        text: "mpn,ratio,source\n\
               ZDEF-1,3,invented for netsmith's solver tests\n\
               ZDEF-2,,invented for netsmith's solver tests\n"
            .to_string(),
        origin: CatalogOrigin::Project,
    });
    let checked = check(&set, &crate::common::options());
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", "T"), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let (d, _) = domains(&project(&checked), &done);
    let o = order_of(&d, &done, "d");
    assert_eq!(mpns(o), ["ZDEF-1", "ZDEF-2"]);
    let ratio = |i: usize| match &o.rows[i].cells[1] {
        Some(netsmith_semantics::ir::Value::Range(r)) => (r.lo, r.hi),
        other => panic!("{other:?}"),
    };
    assert_eq!(ratio(0), (Some(3.0), Some(3.0)));
    assert_eq!(ratio(1), (Some(2.0), Some(2.0)));
}
