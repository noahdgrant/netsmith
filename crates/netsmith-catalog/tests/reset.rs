//! The catalog tools on the reset road (`netsmith_catalog::reset`, switch plan 2.7) over
//! std-next's catalogs, in page 08's format: a refresh checks each row's `lcsc` code and writes
//! nothing, an age reads the supply provider alone, and a row added carries its codes inline and
//! is checked against its family's part. No test reaches the network: LCSC is a server on
//! 127.0.0.1 (`netsmith-fabricate`'s `tests/common/endpoints.rs`).

#[path = "../../netsmith-fabricate/tests/common/endpoints.rs"]
mod endpoints;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use endpoints::{Fake, Reply, Seen};
use netsmith_catalog::refresh::{AddError, Options, Status, Target, directory};
use netsmith_catalog::reset::{self, RowCheck};
use netsmith_catalog::search::{
    Answer, FoundPart, Query, SearchProvider, Stock, SupplierOffer, SupplyError,
};
use netsmith_catalog::supply::Supply;
use netsmith_semantics::{
    CatalogOrigin, LangItems, Options as CheckOptions, Severity, SourceSet, check, load_rows,
};
use netsmith_testkit::TempDir;

/// 2026-11-02 12:00 UTC.
const NOW: u64 = 1_793_620_800;

fn std_next() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std-next")
}

/// std-next's catalog files, as targets named from the repository's root.
fn std_targets() -> Vec<Target> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    directory(&std_next().join("catalogs"), &root).expect("std-next's catalogs")
}

/// std-next as the reset road checks it, with `project`'s modules (`src::...`) and catalogs.
fn sources(project: &[(&str, &str)], catalogs: &[(&str, &str)]) -> SourceSet {
    let dir = std_next();
    let mut set = SourceSet::from_dir(&dir, "std").expect("std-next");
    set.add_catalogs(&dir.join("catalogs"), CatalogOrigin::Std)
        .expect("std-next's catalogs");
    for (module, text) in project {
        set.modules.insert(
            netsmith_semantics::ModulePath(vec!["src".into(), (*module).into()]),
            netsmith_semantics::SourceFile {
                name: format!("src/{module}.nsm"),
                text: (*text).into(),
            },
        );
    }
    for (family, text) in catalogs {
        set.catalogs.push(netsmith_semantics::CatalogFile {
            family: (*family).into(),
            name: format!("catalogs/{family}.csv"),
            text: (*text).into(),
            origin: CatalogOrigin::Project,
        });
    }
    set
}

fn options() -> CheckOptions {
    CheckOptions {
        lang: LangItems::std(),
    }
}

fn row_check(set: SourceSet) -> RowCheck {
    RowCheck {
        sources: set,
        options: options(),
        origin: CatalogOrigin::Project,
    }
}

/// The errors of loading `family`'s rows from `set`.
fn row_errors(set: &SourceSet, family: &str) -> Vec<String> {
    let checked = check(set, &options());
    let (_, errors) = load_rows(&checked, family);
    checked
        .diagnostics
        .iter()
        .chain(&errors)
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// LCSC's answer for a part.
fn record(code: &str, mpn: &str, brand: &str, package: &str, stock: u64) -> String {
    format!(
        r#"{{"code":200,"msg":null,"ok":true,"result":{{"productCode":"{code}","productModel":"{mpn}","brandNameEn":"{brand}","encapStandard":"{package}","stockNumber":{stock}}}}}"#
    )
}

const NO_RECORD: &str = r#"{"code":200,"msg":null,"result":null,"ok":true}"#;

fn quiet(_: &str) {}

fn no_vet(_: Option<&str>, _: &[&str]) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// The cells of every row of a CSV text, by column.
fn table(text: &str) -> Vec<BTreeMap<String, String>> {
    let records = netsmith_solve::parse_csv(text).expect("CSV");
    let (_, header) = &records[0];
    records[1..]
        .iter()
        .map(|(_, cells)| header.iter().cloned().zip(cells.iter().cloned()).collect())
        .collect()
}

#[test]
fn std_nexts_catalogs_are_read_and_the_old_format_is_refused() {
    let rows = reset::rows_of(&std_targets()).expect("std-next's rows");
    assert!(rows.len() > 300, "{}", rows.len());
    assert!(
        rows.iter().all(|r| r.mpn.is_some() && r.offer("lcsc").is_some()),
        "every std row has its part number and its LCSC code"
    );
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/jlcpcb/catalog");
    let target = Target::of(old.join("resistor.csv"), &old).unwrap();
    let e = reset::rows_of(&[target]).map(|_| ()).unwrap_err();
    assert!(
        e.contains("`notes` follows `source`") && e.contains(reset::STD_DIR),
        "{e}"
    );
}

/// A refresh of every row of every std file, against an LCSC that agrees with each row, finds
/// each verified and writes no byte: a round trip changes nothing.
#[test]
fn a_refresh_of_every_std_row_verifies_it_and_writes_nothing() {
    let rows = reset::rows_of(&std_targets()).unwrap();
    let answers: BTreeMap<String, String> = rows
        .iter()
        .map(|r| {
            let code = r.offer("lcsc").unwrap().to_string();
            let body = record(
                &code,
                r.mpn.as_deref().unwrap(),
                r.manufacturer.as_deref().unwrap_or(""),
                r.package.as_deref().unwrap_or(""),
                1000,
            );
            (code, body)
        })
        .collect();
    let before: Vec<Vec<u8>> = std_targets()
        .iter()
        .map(|t| fs::read(&t.path).unwrap())
        .collect();
    let fake = Fake::start(move |seen: &Seen| {
        Reply::ok(answers.get(&seen.lcsc()).cloned().unwrap_or(NO_RECORD.into()))
    });
    let options = Options {
        network: fake.network(None, NOW),
        ..Options::default()
    };
    let report = reset::refresh(&std_targets(), &options, &quiet).expect("a refresh");
    let looked: usize = report.files.iter().map(|f| f.rows.len()).sum();
    assert_eq!(looked, rows.len());
    for file in &report.files {
        for row in &file.rows {
            assert_eq!(row.status, Status::Verified, "{}:{}", file.file, row.line);
            assert!(row.changes.is_empty());
        }
        assert!(!file.written);
    }
    assert!(!report.has_findings());
    let after: Vec<Vec<u8>> = std_targets()
        .iter()
        .map(|t| fs::read(&t.path).unwrap())
        .collect();
    assert_eq!(before, after);
    assert!(fake.seen().iter().all(|s| s.path() == "/lcsc"));
    assert!(reset::render_summary(&report).starts_with(reset::NOTICE));
}

#[test]
fn a_refresh_reports_a_conflict_and_a_missing_code_and_changes_no_byte() {
    let dir = TempDir::new("reset-refresh-conflict");
    let path = dir.path().join("resistor.csv");
    let std = fs::read_to_string(std_next().join("catalogs/resistor.csv")).unwrap();
    fs::write(&path, &std).unwrap();
    let fake = Fake::start(|seen: &Seen| match seen.lcsc().as_str() {
        // Reissued for another package.
        "C25104" => Reply::ok(record("C25104", "0402WGF3300TCE", "UNI-ROYAL", "0603", 5)),
        "C25123" => Reply::ok(NO_RECORD),
        _ => Reply::ok(record("C1", "OTHER", "X", "0402", 0)),
    });
    let options = Options {
        network: fake.network(None, NOW),
        lcsc: vec!["C25104".into(), "C25123".into(), "C9999999".into()],
        ..Options::default()
    };
    let target = Target::of(path.clone(), dir.path()).unwrap();
    let report = reset::refresh(&[target], &options, &quiet).unwrap();
    let statuses: Vec<&str> = report.files[0]
        .rows
        .iter()
        .map(|r| r.status.word())
        .collect();
    assert_eq!(statuses, ["CONFLICT", "MISSING"]);
    assert!(
        report.files[0].rows[0]
            .status
            .why()
            .unwrap()
            .contains("LCSC lists the package 0603, the row has 0402")
    );
    assert_eq!(report.unknown_lcsc, ["C9999999"]);
    assert!(report.has_findings());
    assert_eq!(fs::read_to_string(&path).unwrap(), std);
}

#[test]
fn an_age_reads_the_supply_provider_alone() {
    let report = reset::age(&std_targets(), &["led".into()], 90, "2026-11-02", &Supply::none())
        .unwrap();
    let leds = reset::rows_of(&std_targets())
        .unwrap()
        .into_iter()
        .filter(|r| r.family == "led")
        .count();
    assert!(leds > 0);
    assert_eq!(report.rows, leds);
    // No provider and no `date`: every row's price and stock are unknown, none old.
    assert_eq!(report.unknown.len(), leds);
    assert!(report.old.is_empty());
}

/// A project part with a family of its own, whose header the record fills.
const MY_LED: &str = r#"
part MyLed {
    pins {
        .a passive "A" "1"
        .k passive "K" "2"
    }
    order (.mpn, .manufacturer, .package) from "my_led"
}
"#;

#[test]
fn a_row_added_carries_its_code_and_checks_clean_against_its_part() {
    let dir = TempDir::new("reset-add-clean");
    let path = dir.path().join("catalogs/my_led.csv");
    let fake = Fake::start(|_: &Seen| Reply::ok(record("C2286", "KT-0603R", "Hubei KENTO Elec", "0603", 10)));
    let network = fake.network(None, NOW);
    let check = row_check(sources(&[("parts", MY_LED)], &[]));
    // The file is not there: it is made with the part's header.
    let added = reset::add(
        "C2286",
        Some((&path, "catalogs/my_led.csv")),
        network,
        &mut no_vet,
        &check,
    )
    .expect("the row is added");
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(
        text.lines().next(),
        Some("mpn,manufacturer,package,source,lcsc,lcsc_class")
    );
    let rows = table(&text);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["mpn"], "KT-0603R");
    assert_eq!(rows[0]["lcsc"], "C2286");
    assert_eq!(rows[0]["lcsc_class"], "");
    assert!(rows[0]["source"].contains("LCSC product record for C2286"));
    assert_eq!(added.written, Some(("catalogs/my_led.csv".into(), 2)));
    assert!(added.offer.is_none());
    // Only the class is left to fill, and the row loads with no error.
    assert_eq!(added.to_fill.len(), 1, "{:?}", added.to_fill);
    assert!(added.to_fill[0].starts_with("lcsc_class"));
    let set = sources(&[("parts", MY_LED)], &[("my_led", &text)]);
    assert_eq!(row_errors(&set, "my_led"), Vec::<String>::new());
}

#[test]
fn a_row_added_to_a_std_family_lists_what_the_datasheet_must_give() {
    let dir = TempDir::new("reset-add-fill");
    let path = dir.path().join("resistor.csv");
    let header =
        "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class\n";
    fs::write(&path, header).unwrap();
    let fake = Fake::start(|_: &Seen| {
        Reply::ok(record("C9000001", "TEST-R-1", "TESTCO", "0402", 10))
    });
    let network = fake.network(None, NOW);
    let check = row_check(sources(&[], &[]));
    let added = reset::add(
        "C9000001",
        Some((&path, "catalogs/resistor.csv")),
        network,
        &mut no_vet,
        &check,
    )
    .expect("the row is added");
    let to_fill: Vec<&str> = added
        .to_fill
        .iter()
        .map(|c| c.split(':').next().unwrap())
        .collect();
    assert!(to_fill.contains(&"resistance") && to_fill.contains(&"max_power"), "{to_fill:?}");
    assert!(!to_fill.contains(&"temperature_coefficient"), "optional: {to_fill:?}");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with(header), "the file before the row is as it was");
    // The row does not load until it is filled; filled from a datasheet, it checks clean.
    let set = sources(&[], &[("resistor", &text)]);
    assert!(!row_errors(&set, "resistor").is_empty());
    let filled = text.replace(
        "TEST-R-1,TESTCO,,,0402,,,,,",
        "TEST-R-1,TESTCO,1kohm +/- 1%,62.5mW,0402,,-55degC,155degC,,",
    );
    assert_ne!(filled, text, "{text}");
    let set = sources(&[], &[("resistor", &filled)]);
    assert_eq!(row_errors(&set, "resistor"), Vec::<String>::new());
}

#[test]
fn a_row_already_in_a_catalog_is_refused_and_nothing_is_written() {
    let dir = TempDir::new("reset-add-twice");
    let fake = Fake::start(|_: &Seen| {
        Reply::ok(record("C25104", "0402WGF3300TCE", "UNI-ROYAL", "0402", 10))
    });
    let network = fake.network(None, NOW);
    // In std's file: the code is there already.
    let std_copy = dir.path().join("std/resistor.csv");
    fs::create_dir_all(std_copy.parent().unwrap()).unwrap();
    let std = fs::read_to_string(std_next().join("catalogs/resistor.csv")).unwrap();
    fs::write(&std_copy, &std).unwrap();
    let check = RowCheck {
        origin: CatalogOrigin::Std,
        ..row_check(sources(&[], &[]))
    };
    let e = reset::add(
        "C25104",
        Some((&std_copy, "std-next/catalogs/resistor.csv")),
        network.clone(),
        &mut no_vet,
        &check,
    )
    .unwrap_err();
    assert!(matches!(&e, AddError::Refused(w) if w.contains("already has a row of C25104")), "{e:?}");
    assert_eq!(fs::read_to_string(&std_copy).unwrap(), std);
    // In a project's file of the family: the part is std's already, across the files.
    let mine = dir.path().join("catalogs/resistor.csv");
    fs::create_dir_all(mine.parent().unwrap()).unwrap();
    let header = std.lines().next().unwrap().to_string() + "\n";
    fs::write(&mine, &header).unwrap();
    let e = reset::add(
        "C25104",
        Some((&mine, "catalogs/resistor.csv")),
        network,
        &mut no_vet,
        &row_check(sources(&[], &[("resistor", &header)])),
    )
    .unwrap_err();
    assert!(
        matches!(&e, AddError::Refused(w) if w.starts_with("std-next/catalogs/resistor.csv:") && w.contains("already has a row of C25104")),
        "{e:?}"
    );
    assert_eq!(fs::read_to_string(&mine).unwrap(), header);
}

#[test]
fn a_file_of_no_family_is_refused() {
    let dir = TempDir::new("reset-add-no-family");
    let path = dir.path().join("my_parts.csv");
    let fake = Fake::start(|_: &Seen| Reply::ok(record("C2286", "KT-0603R", "KENTO", "0603", 1)));
    let e = reset::add(
        "C2286",
        Some((&path, "catalogs/my_parts.csv")),
        fake.network(None, NOW),
        &mut no_vet,
        &row_check(sources(&[], &[])),
    )
    .unwrap_err();
    assert!(
        matches!(&e, AddError::Refused(w) if w.contains("not a catalog of any part in scope")),
        "{e:?}"
    );
    assert!(!path.exists());
}

/// A search provider that answers every record with one part.
struct OnePart(FoundPart);

impl SearchProvider for OnePart {
    fn name(&self) -> &str {
        "nexar"
    }
    fn describe(&self) -> &str {
        "Nexar (Octopart)"
    }
    fn search(&mut self, _: &Query) -> Result<Answer, SupplyError> {
        unreachable!("only a record is asked for")
    }
    fn record(&mut self, _: &str, _: &str, _: bool) -> Result<Answer, SupplyError> {
        Ok(Answer {
            provider: "nexar".into(),
            described: "Nexar (Octopart)".into(),
            endpoint: "http://127.0.0.1/graphql".into(),
            hits: Some(1),
            parts: vec![self.0.clone()],
            read: NOW,
            cached: false,
            details: true,
            requests: 1,
        })
    }
}

fn offer(supplier: &str, sku: &str) -> SupplierOffer {
    SupplierOffer {
        supplier: supplier.into(),
        seller: supplier.into(),
        authorized: true,
        sku: sku.into(),
        stock: Stock::Unknown,
        packaging: None,
        moq: None,
        price_breaks: Vec::new(),
        currency: None,
        updated: None,
    }
}

#[test]
fn a_row_added_from_a_search_record_carries_each_suppliers_code() {
    let dir = TempDir::new("reset-add-from");
    let path = dir.path().join("catalogs/my_led.csv");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // A file with no digikey column gains it.
    let header = "mpn,manufacturer,package,source,lcsc,lcsc_class\n";
    fs::write(&path, header).unwrap();
    let mut provider = OnePart(FoundPart {
        manufacturer: "Hubei KENTO Elec".into(),
        mpn: "KT-0603R".into(),
        description: Some("red LED 0603".into()),
        package: Some("0603".into()),
        values: Vec::new(),
        datasheet: None,
        url: None,
        offers: vec![offer("lcsc", "C2286"), offer("digikey", "DK-1")],
        other_sellers: 0,
    });
    let check = row_check(sources(&[("parts", MY_LED)], &[]));
    let added = reset::add_from(
        &mut provider,
        ("digikey", "DK-1"),
        true,
        Some((&path, "catalogs/my_led.csv")),
        &mut no_vet,
        &check,
    )
    .expect("the row is added");
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(
        text.lines().next(),
        Some("mpn,manufacturer,package,source,lcsc,lcsc_class,digikey")
    );
    let rows = table(&text);
    assert_eq!((rows[0]["lcsc"].as_str(), rows[0]["digikey"].as_str()), ("C2286", "DK-1"));
    assert_eq!(added.offers.len(), 2);
    let set = sources(&[("parts", MY_LED)], &[("my_led", &text)]);
    assert_eq!(row_errors(&set, "my_led"), Vec::<String>::new());
}

/// `data/offers/lcsc.csv` is folded into std-next: every offer's code and class is in its
/// part's row (a catalog's, or an order table's in a part), and its `source`, which says where
/// the code was read, is inside the row's (08 4.5.1). The file goes with the old road.
#[test]
fn every_lcsc_offer_is_folded_into_its_row() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let offers = table(&fs::read_to_string(root.join("data/offers/lcsc.csv")).unwrap());
    let mut rows: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for t in std_targets() {
        for r in table(&fs::read_to_string(&t.path).unwrap()) {
            rows.insert(r["mpn"].clone(), r);
        }
    }
    let mut parts = String::new();
    let mut stack = vec![std_next()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "nsm") {
                parts.push_str(&fs::read_to_string(&p).unwrap());
            }
        }
    }
    for o in &offers {
        let (mpn, sku, class) = (&o["mpn"], &o["sku"], o["class"].to_lowercase());
        match rows.get(mpn) {
            Some(r) => {
                assert_eq!((&r["lcsc"], &r["lcsc_class"]), (sku, &class), "{mpn}");
                assert!(r["source"].contains(&o["source"]), "{mpn}");
            }
            None => {
                assert!(
                    parts.contains(&format!("\"{mpn}\""))
                        && parts.contains(&format!("lcsc \"{sku}\" {class}"))
                        && parts.contains(&o["source"]),
                    "{mpn} {sku}: in no row of std-next"
                );
            }
        }
    }
}
