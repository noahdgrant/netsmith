//! The package table (`netsmith_kicad::package_row`) held to `std/kicad.toml`: every row of the
//! old mapping, keyed by its kind's `PartKind` and its package, gets the same footprint, symbol
//! and pin names from the table, except the differences listed below, each with its reason.
//! A new difference fails, and so does a listed one that no longer differs.
//!
//! A row's `kind` is a type name of the old std. Its `PartKind` is the type's `#[kind(...)]`,
//! or the one of the first generic it provides, or `Ic` when there is none (the built-in
//! default of the reset language). The test reads them from the old std's files.
//!
//! The old `default = true` is not compared: a part of the reset language states its package
//! (page 07, 4.1.2), so the table has no default row.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use netsmith_core::PartKind;
use netsmith_kicad::{Mapping, PACKAGE_ROWS, package_row};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Differs {
    /// The table has no row for the key.
    Unmapped,
    Footprint,
    Symbol,
    PinNames,
}

const HEADERS: &str = "every header and socket is a connector in `2.54mm`, so the key cannot \
    tell them apart; the new std's connectors need packages that say the arrangement";
const DIODE: &str = "a diode type of its own glyph is a `PartKind::Diode`, drawn as a diode";
const FET: &str = "an N and a P channel MOSFET are one `PartKind::Transistor`: drawn from the \
    pin table";

/// The differences the key `(PartKind, package)` makes, by old type name: every row of the
/// type differs in this way, and no other row differs.
const EXPECTED: &[(&str, Differs, &str)] = &[
    ("Header1x2", Differs::Unmapped, HEADERS),
    ("Header1x4", Differs::Unmapped, HEADERS),
    ("Header1x8", Differs::Unmapped, HEADERS),
    ("Header1x10", Differs::Unmapped, HEADERS),
    ("Header2x3", Differs::Unmapped, HEADERS),
    ("Header2x5", Differs::Unmapped, HEADERS),
    ("Header2x10", Differs::Unmapped, HEADERS),
    ("Socket1x2", Differs::Unmapped, HEADERS),
    ("Socket1x4", Differs::Unmapped, HEADERS),
    ("Socket1x8", Differs::Unmapped, HEADERS),
    ("Socket1x10", Differs::Unmapped, HEADERS),
    ("Schottky", Differs::Symbol, DIODE),
    ("Zener", Differs::Symbol, DIODE),
    ("Tvs", Differs::Symbol, DIODE),
    ("TvsBidirectional", Differs::Symbol, DIODE),
    ("NMosfet", Differs::Symbol, FET),
    ("PMosfet", Differs::Symbol, FET),
];

fn std_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std")
}

fn nsm_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.expect("a folder entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            nsm_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "nsm") {
            out.push(path);
        }
    }
}

/// Each old std type's own `#[kind(...)]` and the generics it provides.
struct OldType {
    kind: Option<PartKind>,
    provides: Vec<String>,
}

fn old_types() -> BTreeMap<String, OldType> {
    let mut files = Vec::new();
    nsm_files(&std_dir(), &mut files);
    let mut types = BTreeMap::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a std file reads");
        let mut pending: Option<PartKind> = None;
        for line in text.lines().map(str::trim) {
            if let Some(word) = line
                .strip_prefix("#[kind(")
                .and_then(|rest| rest.strip_suffix(")]"))
            {
                pending = Some(PartKind::from_word(word).unwrap_or_else(|| {
                    panic!("{}: `#[kind({word})]` is no PartKind", file.display())
                }));
                continue;
            }
            let decl = line
                .strip_prefix("part ")
                .or_else(|| line.strip_prefix("generic "));
            let Some(decl) = decl else { continue };
            let head = decl.trim_end_matches('{').trim();
            let (name, provides) = match head.split_once(" provides ") {
                Some((name, list)) => (
                    name.trim(),
                    list.split(',').map(|g| g.trim().to_string()).collect(),
                ),
                None => (head, Vec::new()),
            };
            let name = name.split(['<', ' ']).next().unwrap_or(name).to_string();
            types.insert(
                name,
                OldType {
                    kind: pending.take(),
                    provides,
                },
            );
        }
    }
    types
}

fn kind_of(types: &BTreeMap<String, OldType>, name: &str) -> PartKind {
    let ty = types
        .get(name)
        .unwrap_or_else(|| panic!("`{name}` of std/kicad.toml is no type of the old std"));
    ty.kind
        .or_else(|| {
            ty.provides
                .iter()
                .find_map(|g| types.get(g).and_then(|g| g.kind))
        })
        .unwrap_or(PartKind::Ic)
}

#[test]
fn the_reader_finds_the_old_kinds() {
    let types = old_types();
    assert_eq!(kind_of(&types, "Resistor"), PartKind::Resistor);
    assert_eq!(kind_of(&types, "Header1x2"), PartKind::Connector);
    assert_eq!(kind_of(&types, "Schottky"), PartKind::Diode);
    assert_eq!(kind_of(&types, "Supercap"), PartKind::Capacitor);
    // No `#[kind]` and no kinded generic: the built-in default.
    assert_eq!(kind_of(&types, "Cell"), PartKind::Ic);
}

#[test]
fn every_row_of_kicad_toml_maps_the_same_way() {
    let types = old_types();
    let mapping = Mapping::standard();
    let mut found: BTreeMap<String, BTreeSet<Differs>> = BTreeMap::new();
    let mut rows_of: BTreeMap<String, usize> = BTreeMap::new();
    for row in mapping.rows() {
        assert!(
            row.table.is_none(),
            "{} {}: the table carries no footprint table",
            row.kind,
            row.package
        );
        *rows_of.entry(row.kind.clone()).or_default() += 1;
        let kind = kind_of(&types, &row.kind);
        let mut differs = BTreeSet::new();
        match package_row(kind, &row.package) {
            None => {
                differs.insert(Differs::Unmapped);
            }
            Some(new) => {
                if new.footprint != row.footprint {
                    differs.insert(Differs::Footprint);
                }
                if new.symbol != row.symbol.as_deref() {
                    differs.insert(Differs::Symbol);
                }
                let names: BTreeMap<String, String> = new
                    .pin_names
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect();
                if names != row.pin_names {
                    differs.insert(Differs::PinNames);
                }
            }
        }
        for d in differs {
            found
                .entry(format!("{} {}", row.kind, row.package))
                .or_default()
                .insert(d);
        }
    }

    let mut expected: BTreeMap<String, BTreeSet<Differs>> = BTreeMap::new();
    for (name, differs, _why) in EXPECTED {
        let rows: Vec<_> = mapping.rows().iter().filter(|r| r.kind == *name).collect();
        assert!(!rows.is_empty(), "`{name}` is listed but has no row");
        for row in rows {
            expected
                .entry(format!("{} {}", row.kind, row.package))
                .or_default()
                .insert(*differs);
        }
    }
    assert_eq!(
        found, expected,
        "the table and std/kicad.toml differ other than as listed"
    );
}

#[test]
fn no_key_is_listed_twice() {
    let mut seen = BTreeSet::new();
    for row in PACKAGE_ROWS {
        assert!(
            seen.insert((row.kind.map(PartKind::word), row.package)),
            "{:?} {} is listed twice",
            row.kind,
            row.package
        );
    }
}

#[test]
fn a_row_of_the_kind_answers_before_the_package_alone() {
    let resistor = package_row(PartKind::Resistor, "0603").expect("a 0603 resistor has a row");
    assert_eq!(resistor.footprint, "Resistor_SMD:R_0603_1608Metric");
    let led = package_row(PartKind::Led, "0603").expect("a 0603 LED has a row");
    assert_eq!(led.footprint, "LED_SMD:LED_0603_1608Metric");
    // An IC in a package of no kind takes the package's row, drawn from its pin table.
    let ic = package_row(PartKind::Ic, "SOT-23-5").expect("SOT-23-5 has a row");
    assert_eq!(ic.footprint, "Package_TO_SOT_SMD:SOT-23-5");
    assert_eq!(ic.symbol, None);
    // A package with no row answers nothing.
    assert_eq!(package_row(PartKind::Resistor, "ODD-PKG"), None);
}
