//! Catalogs (page 08, 4.1, 4.2 and 4.5; 13 4.6; WP14): the header of every catalog file in
//! every check, and the rows when `load_rows` loads them.
//!
//! Open questions answered by the recommendation (awaiting the owner):
//! - 16: `order ... from "capacitor"` with no file in std or the project is an error.
//! - 17: headers are checked in every check; rows in `load_rows`.
//!
//! An empty cell of a member with a default (`Capacitor`'s `.bias_ratio ?= 1`) is filled by
//! the default (the owner, 2026-12-22): the row loads with no cell there.
//!
//! Beyond the table (awaiting the owner's review): two parts reading one catalog, a family
//! with no file, the header errors other than a column the order header does not list, a cell
//! of the wrong type other than a number with no unit, a row with too many cells, a supplier
//! class, a package with no pin table, and an order row's supplier or class that does not
//! exist.

use netsmith_semantics::ir::{Supplier, Value};
use netsmith_semantics::{
    CatalogFile, CatalogOrigin, Checked, Options, SourceSet, check_fragment, load_rows,
};

use crate::common::{check_proof, proof, proof_options};

const RULES: &[&str] = &[
    "08-catalog-not-a-column",
    "08-catalog-no-part",
    "13-two-family-files",
    "08-catalog-two-parts",
    "08-catalog-no-file",
    "08-catalog-header",
    "08-catalog-csv",
    "08-supplier",
    "08-row-no-source",
    "08-row-cell-type",
    "08-row-empty",
    "08-row-outside",
    "08-row-twice",
    "08-row-cells",
    "08-row-class",
    "08-row-package",
];

const RESISTOR: &str = r#"
part Resistor {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .temperature_coefficient: Number optional
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package, .temperature_coefficient)
        from "resistor"
}
"#;

const HEADER: &str =
    "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,source,lcsc,lcsc_class";

/// A good row, with a quoted source that holds a comma.
const ROW: &str = r#"0402WGF1001TCE,UNI-ROYAL,1kohm +/- 1%,62.5mW,0402,100ppm,"UNI-ROYAL 0402WGF datasheet rev. 2021, p.2",C11702,basic"#;

fn file(name: &str, family: &str, origin: CatalogOrigin, text: &str) -> CatalogFile {
    CatalogFile {
        family: family.to_string(),
        name: name.to_string(),
        text: text.to_string(),
        origin,
    }
}

fn std_file(text: &str) -> CatalogFile {
    file("resistor.csv", "resistor", CatalogOrigin::Std, text)
}

fn check_with(src: &str, files: Vec<CatalogFile>) -> Checked {
    let set = SourceSet {
        catalogs: files,
        ..SourceSet::default()
    };
    check_fragment(src, &set, &Options::default())
}

fn mine(diags: &[netsmith_semantics::Diagnostic]) -> Vec<(String, &'static str)> {
    diags
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// The check's diagnostics of this file's rules.
fn header_errors(src: &str, files: Vec<CatalogFile>) -> Vec<(String, &'static str)> {
    let checked = check_with(src, files);
    mine(&checked.diagnostics)
}

/// The rows of the resistor catalog, after a check that is clean of this file's rules.
fn rows_of(files: Vec<CatalogFile>) -> (usize, Vec<(String, &'static str)>) {
    let checked = check_with(RESISTOR, files);
    assert_eq!(
        mine(&checked.diagnostics),
        Vec::new(),
        "{}",
        checked.render()
    );
    let (rows, diags) = load_rows(&checked, "resistor");
    (rows.len(), mine(&diags))
}

fn one_row_error(rows: &[&str]) -> (String, &'static str) {
    let text = format!("{HEADER}\n{}\n", rows.join("\n"));
    let (_, found) = rows_of(vec![std_file(&text)]);
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().expect("one")
}

fn pair(message: &str, rule: &'static str) -> (String, &'static str) {
    (message.to_string(), rule)
}

// ---------------------------------------------------------------------------------------------
// The rules table of page 08 (and 13's two files for one family)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_row_with_no_source() {
    assert_eq!(
        one_row_error(&["0402WGF1001TCE,UNI-ROYAL,1kohm +/- 1%,62.5mW,0402,,,C11702,basic"]),
        pair(
            "resistor.csv line 2: every row states its source",
            "08-row-no-source"
        )
    );
}

#[test]
fn a_cell_of_the_wrong_type() {
    assert_eq!(
        one_row_error(&["0402WGF1001TCE,UNI-ROYAL,10k,62.5mW,0402,,the datasheet,,"]),
        pair(
            "resistor.csv line 2, resistance: `10k` has no unit; write `10kohm`",
            "08-row-cell-type"
        )
    );
    assert_eq!(
        one_row_error(&["0402WGF1001TCE,UNI-ROYAL,10mA,62.5mW,0402,,the datasheet,,"]),
        pair(
            "resistor.csv line 2, resistance: `.resistance` holds ohm, but `10mA` is A",
            "08-row-cell-type"
        )
    );
}

#[test]
fn an_empty_cell_in_a_column_that_is_not_optional() {
    assert_eq!(
        one_row_error(&[ROW, "0402WGF1002TCE,UNI-ROYAL,10kohm +/- 1%,,0402,,the datasheet,,"]),
        pair(
            "resistor.csv line 3: `max_power` is empty, and `.max_power` is not optional",
            "08-row-empty"
        )
    );
}

/// A member's default fills an empty cell (the owner, 2026-12-22): the row loads, with no
/// cell for it, whether the part or a generic it provides gives the default.
#[test]
fn an_empty_cell_of_a_member_with_a_default() {
    let empty = "0402WGF1002TCE,UNI-ROYAL,10kohm +/- 1%,,0402,,the datasheet,,";
    let text = format!("{HEADER}\n{ROW}\n{empty}\n");
    for src in [
        RESISTOR.replace(".max_power >= 0W", ".max_power >= 0W\n    .max_power ?= 62.5mW"),
        RESISTOR
            .replace("part Resistor {", "generic Rated {\n    .max_power: Power\n    .max_power ?= 62.5mW\n}\npart Resistor provides Rated {")
            .replace("    .max_power: Power\n    .temperature", "    .temperature"),
    ] {
        let checked = check_with(&src, vec![std_file(&text)]);
        assert_eq!(mine(&checked.diagnostics), Vec::new(), "{}", checked.render());
        let (rows, diags) = load_rows(&checked, "resistor");
        assert_eq!(mine(&diags), Vec::new(), "{src}");
        assert_eq!(rows.len(), 2, "{src}");
    }
}

#[test]
fn a_cell_outside_the_parts_own_narrowing() {
    assert_eq!(
        one_row_error(&[
            ROW,
            "0402WGF1002TCE,UNI-ROYAL,10kohm +/- 1%,62.5mW,0402,,the datasheet,,",
            "0402WGF1003TCE,UNI-ROYAL,100kohm +/- 1%,-1W,0402,,the datasheet,,",
        ]),
        pair(
            "resistor.csv line 4: max_power -1W is outside what Resistor states (0W..)",
            "08-row-outside"
        )
    );
}

#[test]
fn a_part_twice() {
    let project = format!("{HEADER}\n\n\n\n\n\n{ROW}\n");
    let (loaded, found) = rows_of(vec![
        std_file(&format!("{HEADER}\n{ROW}\n")),
        file(
            "catalogs/resistor.csv",
            "resistor",
            CatalogOrigin::Project,
            &project,
        ),
    ]);
    assert_eq!(loaded, 1);
    assert_eq!(
        found,
        vec![pair(
            "UNI-ROYAL 0402WGF1001TCE is in resistor.csv line 2 and catalogs/resistor.csv line 7",
            "08-row-twice"
        )]
    );
}

#[test]
fn a_column_the_header_does_not_list() {
    let text = "mpn,manufacturer,resistance,tolerance,max_power,package,temperature_coefficient,source\n";
    assert_eq!(
        header_errors(RESISTOR, vec![std_file(text)]),
        vec![pair(
            "resistor.csv: `tolerance` is not a column of Resistor's order header",
            "08-catalog-not-a-column"
        )]
    );
}

#[test]
fn a_file_of_no_catalog() {
    let found = header_errors(
        RESISTOR,
        vec![
            std_file(&format!("{HEADER}\n")),
            file(
                "catalogs/my-parts.csv",
                "my-parts",
                CatalogOrigin::Project,
                "mpn,source\n",
            ),
        ],
    );
    assert_eq!(
        found,
        vec![pair(
            "catalogs/my-parts.csv is not a catalog of any part in scope",
            "08-catalog-no-part"
        )]
    );
}

#[test]
fn two_files_for_one_family() {
    let text = format!("{HEADER}\n");
    let found = header_errors(
        RESISTOR,
        vec![
            file("catalogs/resistor.csv", "resistor", CatalogOrigin::Project, &text),
            file("more/resistor.csv", "resistor", CatalogOrigin::Project, &text),
        ],
    );
    assert_eq!(
        found,
        vec![pair(
            "the resistor family has two project files; keep one",
            "13-two-family-files"
        )]
    );
}

// ---------------------------------------------------------------------------------------------
// Beyond the table
// ---------------------------------------------------------------------------------------------

#[test]
fn two_parts_read_one_catalog() {
    let src = format!(
        "{RESISTOR}\npart Other {{\n    order (.mpn) from \"resistor\"\n}}\n"
    );
    let found = header_errors(&src, vec![std_file(&format!("{HEADER}\n"))]);
    assert_eq!(
        found,
        vec![pair(
            "the resistor catalog belongs to one part, and Resistor reads it at line 11; Other reads its own family",
            "08-catalog-two-parts"
        )]
    );
}

#[test]
fn a_family_with_no_file() {
    assert_eq!(
        header_errors(RESISTOR, Vec::new()),
        vec![pair(
            "no catalog file `resistor.csv` in std or the project",
            "08-catalog-no-file"
        )]
    );
}

#[test]
fn header_errors_beyond_the_table() {
    let found = header_errors(
        RESISTOR,
        vec![std_file(
            "lcsc,mpn,mpn,manufacturer,resistance,package,source,temperature_coefficient,lcsc_class\n",
        )],
    );
    assert_eq!(
        found,
        vec![
            pair(
                "resistor.csv: `lcsc` is a supplier column, and the supplier columns come after `source`",
                "08-catalog-header"
            ),
            pair(
                "resistor.csv: Resistor's order header has `.max_power`, and the file has no `max_power` column",
                "08-catalog-header"
            ),
            pair("resistor.csv: `mpn` is a column twice", "08-catalog-header"),
            pair(
                "resistor.csv: `temperature_coefficient` comes after `source`; the order header's columns come first, then `source`, then the supplier columns",
                "08-catalog-header"
            ),
        ]
    );
    let found = header_errors(
        RESISTOR,
        vec![std_file(
            "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,lcsc_class\n",
        )],
    );
    assert_eq!(
        found,
        vec![
            pair(
                "resistor.csv: the file has no `source` column; every row states its source",
                "08-catalog-header"
            ),
            pair(
                "resistor.csv: `lcsc_class` is the class of `lcsc`, and the file has no `lcsc` column",
                "08-catalog-header"
            ),
        ]
    );
    assert_eq!(
        header_errors(RESISTOR, vec![std_file(&format!("{HEADER}\n1,\"open\n"))]),
        vec![pair(
            "resistor.csv line 2: a quote opens here and does not close",
            "08-catalog-csv"
        )]
    );
}

#[test]
fn row_errors_beyond_the_table() {
    assert_eq!(
        one_row_error(&["R1,ACME,1kohm,1W,0402,,the datasheet,C1,basik"]),
        pair(
            "resistor.csv line 2: lcsc has no class `basik`; its classes are basic, preferred and extended",
            "08-row-class"
        )
    );
    assert_eq!(
        one_row_error(&["R1,ACME,1kohm,1W,0402,,the datasheet,,basic"]),
        pair(
            "resistor.csv line 2: the row gives a lcsc class and no lcsc number",
            "08-row-class"
        )
    );
    assert_eq!(
        one_row_error(&["R1,ACME,1kohm,1W,0402,,the datasheet,C1,basic,extra"]),
        pair(
            "resistor.csv line 2: this row has 10 cells, and the header 9 columns",
            "08-row-cells"
        )
    );
}

#[test]
fn a_package_with_no_pin_table() {
    let src = r#"
part Diode {
    pins "SOD-123" {
        .a passive "A" "1"
        .k passive "K" "2"
    }
    order (.mpn, .package) from "diode"
}
"#;
    let text = "mpn,package,source\nD1,SOD-123,the datasheet\nD2,SOD-323,the datasheet\n";
    let checked = check_with(src, vec![file("diode.csv", "diode", CatalogOrigin::Std, text)]);
    assert_eq!(mine(&checked.diagnostics), Vec::new(), "{}", checked.render());
    let (rows, diags) = load_rows(&checked, "diode");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        mine(&diags),
        vec![pair(
            "diode.csv line 3: \"SOD-323\" has no pin table in Diode",
            "08-row-package"
        )]
    );
}

#[test]
fn a_catalog_with_no_package_column_for_tables_that_name_packages() {
    let src = r#"
part Diode {
    pins "SOD-123" {
        .a passive "A" "1"
        .k passive "K" "2"
    }
    order (.mpn) from "diode"
}
"#;
    let checked = check_with(
        src,
        vec![file("diode.csv", "diode", CatalogOrigin::Std, "mpn,source\n")],
    );
    let found: Vec<&str> = checked
        .diagnostics
        .iter()
        .filter(|d| d.rule == "07-package-unset")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        found,
        vec![
            "the pin tables of Diode name packages, so its order codes give `.package`: add it as a column"
        ],
        "{}",
        checked.render()
    );
}

#[test]
fn an_order_rows_supplier_words() {
    let src = r#"
part P {
    order (.mpn) {
        "P-1" source "the datasheet" lcsc "C1" basic
        "P-2" source "the datasheet" digikee "D1"
        "P-3" source "the datasheet" mouser "M1" basic
        "P-4" source "the datasheet" lcsc "C4" cheap
    }
}
"#;
    assert_eq!(
        header_errors(src, Vec::new()),
        vec![
            pair(
                "`digikee` is not a supplier; the suppliers are lcsc, digikey and mouser",
                "08-supplier"
            ),
            pair(
                "mouser does not sort its parts, so its code takes no class",
                "08-supplier"
            ),
            pair(
                "lcsc has no class `cheap`; its classes are basic, preferred and extended",
                "08-supplier"
            ),
        ]
    );
}

#[test]
fn a_good_row_loads_with_its_values_and_offers() {
    let text = format!(
        "{HEADER}\n{ROW}\n0402WGF1002TCE,UNI-ROYAL,10kohm +/- 1%,62.5mW,0402,,the datasheet,,\n"
    );
    let checked = check_with(RESISTOR, vec![std_file(&text)]);
    let (rows, diags) = load_rows(&checked, "resistor");
    assert_eq!(mine(&diags), Vec::new());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].line, 2);
    assert_eq!(rows[0].source, "UNI-ROYAL 0402WGF datasheet rev. 2021, p.2");
    assert_eq!(
        rows[0].suppliers,
        vec![Supplier {
            supplier: "lcsc".into(),
            code: "C11702".into(),
            class: Some("basic".into()),
        }]
    );
    assert_eq!(rows[0].cells[0], Some(Value::Text("0402WGF1001TCE".into())));
    let Some(Value::Range(r)) = rows[0].cells[2] else {
        panic!("a resistance: {:?}", rows[0].cells[2]);
    };
    assert!((r.lo.unwrap() - 990.0).abs() < 1e-9 && (r.hi.unwrap() - 1010.0).abs() < 1e-9);
    // The empty cell of the optional `.temperature_coefficient` gives no value.
    assert_eq!(rows[1].cells[5], None);
    assert!(rows[1].suppliers.is_empty());
}

#[test]
fn a_curve_and_a_variant_in_cells() {
    let src = r#"
enum Dielectric {
    C0G
    X7R
}
part Capacitor {
    .capacitance: Capacitance
    .bias_ratio: Number over Voltage
    .dielectric: Dielectric optional
    order (.mpn, .capacitance, .bias_ratio, .dielectric) from "capacitor"
}
"#;
    let text = "mpn,capacitance,bias_ratio,dielectric,source\n\
        C1,47uF +/- 20%,\"linear { 0V: 1, 6.3V: 0.5 }\",X7R,the datasheet\n\
        C2,1uF,1,Dielectric::C0G,the datasheet\n\
        C3,1uF,1,X9Z,the datasheet\n";
    let checked = check_with(src, vec![file("capacitor.csv", "capacitor", CatalogOrigin::Std, text)]);
    assert_eq!(mine(&checked.diagnostics), Vec::new(), "{}", checked.render());
    let (rows, diags) = load_rows(&checked, "capacitor");
    assert_eq!(
        mine(&diags),
        vec![pair(
            "capacitor.csv line 4, dielectric: Dielectric has no variant `X9Z`; its variants are C0G and X7R",
            "08-row-cell-type"
        )]
    );
    assert_eq!(rows.len(), 2);
    assert!(matches!(rows[0].cells[2], Some(Value::Curve(..))), "{:?}", rows[0].cells[2]);
    assert!(matches!(rows[0].cells[3], Some(Value::Variant(..))));
    assert!(matches!(rows[1].cells[2], Some(Value::Range(_))));
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert_eq!(mine(&checked.diagnostics), Vec::new(), "{}", checked.render());
}

#[test]
fn the_proof_catalogs_load() {
    let checked = netsmith_semantics::check(&proof(), &proof_options());
    for family in ["capacitor", "resistor", "inductor"] {
        assert!(checked.program.catalogs.contains_key(family), "{family}");
        let (rows, diags) = load_rows(&checked, family);
        assert_eq!(mine(&diags), Vec::new(), "{family}");
        assert_eq!(rows.len(), 1, "{family}");
    }
}
