//! A catalog row's package against the footprint it names (issue #1658), with the standard
//! mapping and the generated footprints only: no KiCad install is looked for.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use netsmith_fabricate::package_check::{Context, Found, check_files};
use netsmith_kicad::Mapping;
use netsmith_pcb::FootprintLibrary;

/// The catalogs `kinds` names, the given mapping and the footprints netsmith generates.
fn context(kinds: &[(&str, &str)], mapping: Mapping) -> Context {
    let mut by_catalog: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (catalog, kind) in kinds {
        by_catalog
            .entry(catalog.to_string())
            .or_default()
            .insert(kind.to_string());
    }
    Context::with(
        by_catalog,
        mapping,
        FootprintLibrary::at(Path::new("no-kicad-here")).with_generators(),
    )
}

/// The standard mapping with a project's rows: one gives a kind's `SOT-23` the SOT-323
/// footprint, the other the SOT-23 one.
fn sot_323_as_sot_23() -> Mapping {
    let project = Mapping::parse(
        r#"
[[part]]
kind = "Ldo2"
package = "SOT-23"
footprint = "Package_TO_SOT_SMD:SOT-323_SC-70"

[[part]]
kind = "Ldo3"
package = "SOT-23"
footprint = "Package_TO_SOT_SMD:SOT-23"
"#,
        "kicad.toml",
        Path::new("."),
    )
    .unwrap();
    Mapping::standard().merged(project).unwrap()
}

fn file(catalog: &str, text: &str) -> (String, String, String) {
    (
        catalog.to_string(),
        format!("catalogs/{catalog}.csv"),
        text.to_string(),
    )
}

#[test]
fn a_sot_23_row_whose_footprint_is_the_sot_323_is_reported_and_a_correct_row_is_not() {
    let context = context(&[("ldo2", "Ldo2"), ("ldo3", "Ldo3")], sot_323_as_sot_23());
    let report = check_files(
        &context,
        &[
            file(
                "ldo2",
                "mpn,package,source\nWRONG-1,SOT-23,a datasheet\n",
            ),
            // The `ldo3` catalog's kind maps SOT-23 to the SOT-23 footprint.
            file("ldo3", "mpn,package,source\nRIGHT-1,SOT-23,a datasheet\n"),
        ],
    )
    .unwrap();
    let wrong: Vec<_> = report.mismatches().collect();
    assert_eq!(wrong.len(), 1, "{report:?}");
    assert_eq!((wrong[0].mpn.as_str(), wrong[0].line), ("WRONG-1", 2));
    let text = netsmith_fabricate::package_check::render(&report);
    // Both values and the source.
    assert!(
        text.contains("catalogs/ldo2.csv:2: WRONG-1 (ldo2): the footprint `Package_TO_SOT_SMD:SOT-323_SC-70` draws a body 1.35 x 2.2 mm"),
        "{text}"
    );
    assert!(text.contains("1.2-1.4 x 2.8-3 mm"), "{text}");
    assert!(text.contains("JSCJ 2N7002 datasheet"), "{text}");
    assert!(text.contains("kicad.toml line"), "{text}");
    let right = report.rows.iter().find(|r| r.mpn == "RIGHT-1").unwrap();
    assert!(
        matches!(&right.found, Found::Measured(m) if m.iter().all(|m| m.problems.is_empty() && m.unread.is_none())),
        "{right:?}"
    );
}

#[test]
fn a_record_whose_description_names_another_package_is_reported() {
    let context = context(&[], Mapping::standard());
    let found = context.check_record(
        "n_mosfet",
        Some("SOT-23"),
        &["MOSFET N-CH 60V 115mA SOT323"],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`SOT-23`") && found[0].contains("`SOT-323`"), "{found:?}");
    assert!(
        context
            .check_record(
                "n_mosfet",
                Some("SOT-23"),
                &["N-Channel 60V 115mA 0.225W Surface Mount SOT-23"]
            )
            .is_empty()
    );
}
