//! The package table (`netsmith_kicad::package_row`) held to `std/kicad.toml`: every row of the
//! old mapping, looked up by its type name, its kind's `PartKind` and its package, gets the same footprint, symbol
//! and pin names from the table. A header's or socket's package is renamed by its arrangement
//! (`new_package`); every other row is looked up as it is.
//!
//! A row's `kind` is a type name of the old language's std. Its `PartKind` is the type's
//! `#[kind(...)]`, or the one of the first generic it provides, or `Ic` when there is none (the
//! built-in default), as [`KINDS`] lists them, read from the old std's files before they were
//! removed.
//!
//! The old `default = true` is not compared: a part states its package (page 07, 4.1.2), so the
//! table has no default row.

use std::collections::{BTreeMap, BTreeSet};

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

/// The package of an old row in the reset language: a header or socket of the old std is in
/// `2.54mm`, and its package now names its arrangement as KiCad's footprint does
/// (`Header1x4` is `PinHeader_1x04_P2.54mm`). Every other package is unchanged.
fn new_package(old_type: &str, package: &str) -> String {
    let arrangement = [("Header", "PinHeader"), ("Socket", "PinSocket")]
        .iter()
        .find_map(|(old, new)| Some((new, old_type.strip_prefix(old)?.split_once('x')?)));
    match arrangement {
        Some((new, (rows, cols))) if package == "2.54mm" => {
            let cols: u32 = cols.parse().expect("a header's column count is a number");
            format!("{new}_{rows}x{cols:02}_P2.54mm")
        }
        _ => package.to_string(),
    }
}

/// The `PartKind` of each type name of the old std that `std/kicad.toml` names.
const KINDS: &[(&str, &str)] = &[
    ("Attiny13a", "ic"),
    ("Capacitor", "capacitor"),
    ("Cell", "ic"),
    ("Coax", "connector"),
    ("Crystal", "crystal"),
    ("Diode", "diode"),
    ("FerriteBead", "ferrite_bead"),
    ("Fiducial", "fiducial"),
    ("Fuse", "fuse"),
    ("Header1x10", "connector"),
    ("Header1x2", "connector"),
    ("Header1x4", "connector"),
    ("Header1x8", "connector"),
    ("Header2x10", "connector"),
    ("Header2x3", "connector"),
    ("Header2x5", "connector"),
    ("Inductor", "inductor"),
    ("Led", "led"),
    ("LevelTranslator", "ic"),
    ("LinearRegulator", "ic"),
    ("Lmr16006y", "buck_ic"),
    ("Lt8641", "buck_ic"),
    ("MountingHole", "mounting_hole"),
    ("NMosfet", "transistor"),
    ("PMosfet", "transistor"),
    ("PlatedHole", "plated_hole"),
    ("ProgrammingPads6", "connector"),
    ("Resistor", "resistor"),
    ("Rt8059", "buck_ic"),
    ("Schottky", "diode"),
    ("Sn74lvc1g04", "ic"),
    ("Socket1x10", "connector"),
    ("Socket1x2", "connector"),
    ("Socket1x4", "connector"),
    ("Socket1x8", "connector"),
    ("Supercap", "capacitor"),
    ("Switch", "ic"),
    ("TestPoint", "test_point"),
    ("Tps54202", "buck_ic"),
    ("Tvs", "diode"),
    ("TvsBidirectional", "diode"),
    ("UsbC2", "connector"),
    ("UsbCPower", "connector"),
    ("UsbCReceptacle16P", "connector"),
    ("Zener", "diode"),
];

fn kind_of(name: &str) -> PartKind {
    let (_, word) = KINDS
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("`{name}` of std/kicad.toml is no type of the old std"));
    PartKind::from_word(word).unwrap_or_else(|| panic!("`{word}` is no PartKind"))
}

#[test]
fn the_old_kinds_are_part_kinds() {
    assert_eq!(kind_of("Resistor"), PartKind::Resistor);
    assert_eq!(kind_of("Header1x2"), PartKind::Connector);
    assert_eq!(kind_of("Schottky"), PartKind::Diode);
    assert_eq!(kind_of("Supercap"), PartKind::Capacitor);
    // No `#[kind]` and no kinded generic: the built-in default.
    assert_eq!(kind_of("Cell"), PartKind::Ic);
}

#[test]
fn every_row_of_kicad_toml_maps_the_same_way() {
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
        let kind = kind_of(&row.kind);
        let mut differs = BTreeSet::new();
        match package_row(&row.kind, kind, &new_package(&row.kind, &row.package)) {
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

    assert!(
        found.is_empty(),
        "the table and std/kicad.toml differ: {found:?}"
    );
    assert!(rows_of.len() > 40, "std/kicad.toml has its rows");
}

#[test]
fn no_key_is_listed_twice() {
    let mut seen = BTreeSet::new();
    for row in PACKAGE_ROWS {
        assert!(
            seen.insert((row.name, row.kind.map(PartKind::word), row.package)),
            "{:?} {:?} {} is listed twice",
            row.name,
            row.kind,
            row.package
        );
    }
}

#[test]
fn a_row_of_the_kind_answers_before_the_package_alone() {
    let resistor = package_row("R", PartKind::Resistor, "0603").expect("a 0603 resistor has a row");
    assert_eq!(resistor.footprint, "Resistor_SMD:R_0603_1608Metric");
    let led = package_row("L", PartKind::Led, "0603").expect("a 0603 LED has a row");
    assert_eq!(led.footprint, "LED_SMD:LED_0603_1608Metric");
    // An IC in a package of no kind takes the package's row, drawn from its pin table.
    let ic = package_row("U", PartKind::Ic, "SOT-23-5").expect("SOT-23-5 has a row");
    assert_eq!(ic.footprint, "Package_TO_SOT_SMD:SOT-23-5");
    assert_eq!(ic.symbol, None);
    // A definition's own row answers before its kind's.
    let schottky = package_row("Schottky", PartKind::Diode, "SOD-123").expect("a row");
    assert_eq!(schottky.symbol, Some("Device:D_Schottky"));
    let diode = package_row("Rectifier", PartKind::Diode, "SOD-123").expect("a row");
    assert_eq!(diode.symbol, Some("Device:D"));
    // A package with no row answers nothing.
    assert_eq!(package_row("R", PartKind::Resistor, "ODD-PKG"), None);
}
