//! The parity test (design 6.1): each ported example is realized with its committed design
//! file's process, written with `netsmith_core::design_file`, and compared key by key with the
//! committed `examples/<stem>.design.json`, the old path's design, which the `designs` job keeps
//! current. No old crate is needed.
//!
//! Every difference must be one of the named exceptions below, each with its reason (design
//! 6.2), and every exception must still differ on each port it names: a new difference fails,
//! and so does an exception that no longer differs, so the list cannot rot.
//!
//! The currents and their widths (W4's `currents.rs`) are compared by a test of their own,
//! [`the_currents_are_the_old_paths`], so that the rest is held while they land.

use std::collections::BTreeMap;
use std::fmt;

use netsmith_core::design_file;
use serde_json::Value;

use crate::common::{PORTS, manifest_dir, messages, port_set, resolve_port};
use netsmith_realize::{Held, realize};

/// The features the currents fill (design 4.7, W4), compared by
/// [`the_currents_are_the_old_paths`] alone.
const CURRENTS: &[&str] = &[
    "net_widths",
    "net_currents",
    "pin_currents",
    "branch_currents",
];

/// The relative gap two numbers may have and be equal: two analyses of one circuit (design
/// 6.2). It is 2e-9, not 1e-9: led's committed file gives `net-led.anode`'s current twice,
/// and its own two readings differ by 1.1e-9.
const TOLERANCE: f64 = 2e-9;

/// One difference: where it is (`parts[0].value`), and the old and the new value there, `None`
/// where one side has nothing.
#[derive(Debug, Clone)]
struct Diff {
    at: String,
    old: Option<Value>,
    new: Option<Value>,
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |v: &Option<Value>| match v {
            Some(v) => v.to_string(),
            None => "(nothing)".to_string(),
        };
        write!(f, "{}: old {} new {}", self.at, show(&self.old), show(&self.new))
    }
}

/// Every difference between `old` and `new` under `at`, key by key and element by element.
/// Numbers within [`TOLERANCE`] of each other are equal, and their gap is printed when it is not
/// zero.
fn diff(at: &str, old: &Value, new: &Value, out: &mut Vec<Diff>) {
    let join = |key: &str| {
        if at.is_empty() {
            key.to_string()
        } else {
            format!("{at}.{key}")
        }
    };
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, va) in a {
                match b.get(key) {
                    Some(vb) => diff(&join(key), va, vb, out),
                    None => out.push(Diff {
                        at: join(key),
                        old: Some(va.clone()),
                        new: None,
                    }),
                }
            }
            for (key, vb) in b {
                if !a.contains_key(key) {
                    out.push(Diff {
                        at: join(key),
                        old: None,
                        new: Some(vb.clone()),
                    });
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for i in 0..a.len().max(b.len()) {
                let here = format!("{at}[{i}]");
                match (a.get(i), b.get(i)) {
                    (Some(va), Some(vb)) => diff(&here, va, vb, out),
                    (va, vb) => out.push(Diff {
                        at: here,
                        old: va.cloned(),
                        new: vb.cloned(),
                    }),
                }
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            let (x, y) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            let gap = (x - y).abs() / x.abs().max(y.abs()).max(f64::MIN_POSITIVE);
            if gap <= TOLERANCE {
                if x != y {
                    println!("{at}: {x} and {y}, equal within a relative gap of {gap:e}");
                }
            } else {
                out.push(Diff {
                    at: at.to_string(),
                    old: Some(old.clone()),
                    new: Some(new.clone()),
                });
            }
        }
        _ if old == new => {}
        _ => out.push(Diff {
            at: at.to_string(),
            old: Some(old.clone()),
            new: Some(new.clone()),
        }),
    }
}

/// The old designs of the example `stem`, as JSON, and the new ones, realized with the old
/// ones' process, as `design_file` writes them: each board's by its name, a system's boards in
/// the order of the old file. Every board of the old file is one of the new, and no more.
fn designs(module: &str, name: &str, stem: &str) -> Vec<(String, Value, Value)> {
    let path = manifest_dir().join(format!("../../examples/{stem}.design.json"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let old_designs = design_file::from_json(&text).expect("the committed design reads");
    let process = old_designs[0].process.clone();
    assert!(
        old_designs.iter().all(|d| d.process == process),
        "{stem}: one process for every board"
    );
    let done = resolve_port(module, name, stem);
    let realized = realize(port_set(stem), done, &Held::new(), process.as_ref())
        .unwrap_or_else(|e| panic!("{stem}: {:?}", messages(&e)));
    let designs: Vec<_> = realized.into_iter().map(|r| r.design).collect();
    let new = design_file::to_json(&designs);
    let parse = |t: &str| match serde_json::from_str::<Value>(t).expect("a design file is JSON") {
        Value::Array(boards) => boards,
        _ => panic!("{stem}: a design file is a list of boards"),
    };
    let (old, mut new) = (parse(&text), parse(&new));
    assert_eq!(old.len(), new.len(), "{stem}: as many boards");
    old.into_iter()
        .map(|o| {
            let board = o["name"].as_str().unwrap_or_default().to_string();
            let at = new
                .iter()
                .position(|n| n["name"] == o["name"])
                .unwrap_or_else(|| panic!("{stem}: no board {board} in the new design"));
            (board, o, new.remove(at))
        })
        .collect()
}

/// The pins of a net, `refdes.pad`, sorted.
fn net_pins(net: &Value) -> Vec<String> {
    let mut pins: Vec<String> = net["pins"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| format!("{}.{}", p["refdes"], p["pin"]))
        .collect();
    pins.sort();
    pins
}

/// Renames in `old` every net the old path named after a part pin (`net-...`) whose pins are
/// those of a net `new` names otherwise after a part pin: everywhere a net's name is written,
/// with the nets sorted by name again, as the design keeps them. Each rename is a difference at
/// `nets[<old name>]`, which an exception must name.
fn rename_nets(old: &mut Value, new: &Value, out: &mut Vec<Diff>) {
    let mut renames = std::collections::BTreeMap::new();
    for o in old["nets"].as_array().into_iter().flatten() {
        let name = o["name"].as_str().unwrap_or_default();
        if !name.starts_with("net-") {
            continue;
        }
        let same = new["nets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|n| net_pins(n) == net_pins(o));
        if let Some(n) = same.and_then(|n| n["name"].as_str())
            && n != name
            && n.starts_with("net-")
        {
            renames.insert(name.to_string(), n.to_string());
        }
    }
    for (from, to) in &renames {
        out.push(Diff {
            at: format!("nets[{from}]"),
            old: Some(Value::from(from.as_str())),
            new: Some(Value::from(to.as_str())),
        });
    }
    // Every string that is a whole net name is one: nets, rail nets, interfaces' and modules'
    // members, and the currents.
    fn walk(v: &mut Value, renames: &std::collections::BTreeMap<String, String>) {
        match v {
            Value::String(s) => {
                if let Some(to) = renames.get(s.as_str()) {
                    *s = to.clone();
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, renames)),
            Value::Object(o) => {
                for (k, x) in o.iter_mut() {
                    if matches!(k.as_str(), "name" | "net" | "rail_nets" | "nets" | "features")
                        || x.is_array()
                        || x.is_object()
                    {
                        walk(x, renames);
                    }
                }
            }
            _ => {}
        }
    }
    for key in ["nets", "features", "interfaces", "modules"] {
        walk(&mut old[key], &renames);
    }
    if let Some(nets) = old["nets"].as_array_mut() {
        nets.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    }
}

/// The lists compared element by element by a key, not by index (`interfaces[stage.vin]`):
/// their path in the design, and the field of an element that is its key (`0`, an element's
/// first item). Where both sides have the list, it is taken out of each once compared, so the
/// rest of the design is compared as it was.
const KEYED: &[(&str, &str)] = &[
    ("/interfaces", "path"),
    ("/modules", "path"),
    ("/features/net_currents", "net"),
    ("/features/pin_currents", "path"),
    ("/features/branch_currents", "path"),
    ("/features/net_widths", "0"),
];

/// The key of `element` by `field`, as [`KEYED`] names it.
fn key_of(element: &Value, field: &str) -> String {
    let v = match field {
        "0" => &element[0],
        f => &element[f],
    };
    v.as_str().unwrap_or_default().to_string()
}

/// The differences of the lists of [`KEYED`] both sides have, each at `<list>[<key>]`, the
/// element of one side alone as a whole (a connector's `Mating`, which the old path's did not
/// list, is `interfaces[power_in.mating]`). A module's ports are compared by name.
fn diff_keyed(old: &mut Value, new: &mut Value, out: &mut Vec<Diff>) {
    diff_keyed_under("/", old, new, out);
}

/// [`diff_keyed`] for the lists of [`KEYED`] under `under` (`/features/` for the currents).
fn diff_keyed_under(under: &str, old: &mut Value, new: &mut Value, out: &mut Vec<Diff>) {
    for v in [&mut *old, &mut *new] {
        for m in v["modules"].as_array_mut().into_iter().flatten() {
            if let Some(ports) = m["ports"].as_array() {
                let by_name: serde_json::Map<String, Value> = ports
                    .iter()
                    .map(|p| {
                        let name = p["name"].as_str().unwrap_or_default().to_string();
                        (name, p["net"].clone())
                    })
                    .collect();
                m["ports"] = Value::Object(by_name);
            }
        }
    }
    for &(pointer, field) in KEYED.iter().filter(|(p, _)| p.starts_with(under)) {
        let (Some(Value::Array(a)), Some(Value::Array(b))) =
            (old.pointer(pointer).cloned(), new.pointer(pointer).cloned())
        else {
            continue;
        };
        let at = pointer.trim_start_matches('/').replace('/', ".");
        let key = |v: &Value| key_of(v, field);
        let find = |l: &[Value], k: &str| l.iter().find(|x| key(x) == k).cloned();
        for o in &a {
            let k = key(o);
            match find(&b, &k) {
                Some(n) => diff(&format!("{at}[{k}]"), o, &n, out),
                None => out.push(Diff {
                    at: format!("{at}[{k}]"),
                    old: Some(o.clone()),
                    new: None,
                }),
            }
        }
        for n in &b {
            let k = key(n);
            if find(&a, &k).is_none() {
                out.push(Diff {
                    at: format!("{at}[{k}]"),
                    old: None,
                    new: Some(n.clone()),
                });
            }
        }
        for v in [&mut *old, &mut *new] {
            if let Some(x) = v.pointer_mut(pointer) {
                *x = Value::Null;
            }
        }
    }
}

/// A note's key: its kind, its path and its text. Notes are compared by key, and the notes both
/// sides have must come in the same order.
fn note_key(note: &Value) -> String {
    format!(
        "{} {:?} {}",
        note["kind"].as_str().unwrap_or_default(),
        note["path"].as_str().unwrap_or_default(),
        note["text"].as_str().unwrap_or_default()
    )
}

/// The differences of the notes, by [`note_key`]: `notes[<key>]...`.
fn diff_notes(old: &Value, new: &Value, out: &mut Vec<Diff>) {
    let list = |v: &Value| -> Vec<(String, Value)> {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|n| (note_key(n), n.clone()))
            .collect()
    };
    let (old, new) = (list(old), list(new));
    fn find<'a>(l: &'a [(String, Value)], k: &str) -> Option<&'a Value> {
        l.iter().find(|(x, _)| x == k).map(|(_, v)| v)
    }
    for (k, o) in &old {
        match find(&new, k) {
            Some(n) => diff(&format!("notes[{k}]"), o, n, out),
            None => out.push(Diff {
                at: format!("notes[{k}]"),
                old: Some(o.clone()),
                new: None,
            }),
        }
    }
    for (k, n) in &new {
        if find(&old, k).is_none() {
            out.push(Diff {
                at: format!("notes[{k}]"),
                old: None,
                new: Some(n.clone()),
            });
        }
    }
    let shared = |a: &[(String, Value)], b: &[(String, Value)]| -> Vec<String> {
        a.iter()
            .filter(|(k, _)| find(b, k).is_some())
            .map(|(k, _)| k.clone())
            .collect()
    };
    assert_eq!(shared(&old, &new), shared(&new, &old), "the notes' order");
}

/// The differences of the example `stem`, of every board: with the currents left out
/// (`currents` false) or the currents alone. Each board's are printed under its name.
fn differences(module: &str, name: &str, stem: &str, currents: bool) -> Vec<Diff> {
    let mut out = Vec::new();
    for (board, old, new) in designs(module, name, stem) {
        let diffs = differences_of(old, new, currents);
        for d in &diffs {
            println!("{stem} {board}: {d}");
        }
        out.extend(diffs);
    }
    out
}

/// The kinds of the parts the physical file adds (a case's holes, a board's fiducials, a
/// label), which the ports leave out with the physical file.
const PHYSICAL_KINDS: &[&str] = &["MountingHole", "Fiducial", "Label"];

/// Takes out of `old` each part of [`PHYSICAL_KINDS`] that `new` has no part at the path of,
/// and its path out of `hand_fitted`: each is a difference at `parts[<path>]`, which an
/// exception must name. The other parts are then compared by index as they were.
fn take_physical_parts(old: &mut Value, new: &Value, out: &mut Vec<Diff>) {
    let in_new = |path: &Value| {
        new["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| &p["path"] == path)
    };
    let Some(parts) = old["parts"].as_array_mut() else {
        return;
    };
    let mut taken = Vec::new();
    parts.retain(|p| {
        let physical = p["kind"].as_str().is_some_and(|k| PHYSICAL_KINDS.contains(&k));
        if physical && !in_new(&p["path"]) {
            taken.push(p.clone());
            return false;
        }
        true
    });
    for p in &taken {
        out.push(Diff {
            at: format!("parts[{}]", p["path"].as_str().unwrap_or_default()),
            old: Some(p.clone()),
            new: None,
        });
    }
    if let Some(fitted) = old.pointer_mut("/features/hand_fitted").and_then(Value::as_array_mut) {
        fitted.retain(|f| !taken.iter().any(|p| p["path"] == *f));
    }
}

/// The differences of `new` from `old`, as [`differences`] finds them.
fn differences_of(mut old: Value, mut new: Value, currents: bool) -> Vec<Diff> {
    let mut out = Vec::new();
    rename_nets(&mut old, &new, &mut out);
    take_physical_parts(&mut old, &new, &mut out);
    for v in [&mut old, &mut new] {
        let features = v["features"].as_object_mut().expect("features");
        if currents {
            features.retain(|k, _| CURRENTS.contains(&k.as_str()));
        } else {
            for k in CURRENTS {
                features.remove(*k);
            }
        }
    }
    if currents {
        out.clear();
        diff_keyed_under("/features/", &mut old, &mut new, &mut out);
        diff("features", &old["features"], &new["features"], &mut out);
        return out;
    }
    diff_keyed(&mut old, &mut new, &mut out);
    diff_notes(&old["notes"], &new["notes"], &mut out);
    for v in [&mut old, &mut new] {
        v.as_object_mut().expect("a design").remove("notes");
    }
    diff("", &old, &new, &mut out);
    out
}

/// A difference the new path is expected to have, with its reason (design 6.2).
struct Exception {
    name: &'static str,
    reason: &'static str,
    /// The ports (by stem) it is expected on: on each of them it must match a difference.
    ports: &'static [&'static str],
    matches: fn(&Diff) -> bool,
}

/// The ports whose example has no committed design file, so no design to compare: its parts
/// are invented and have no KiCad symbol, so the old path checks and solves it but never builds
/// it (`scripts/check-example-designs.sh`'s `no_design`). Its picks are held by `ports.rs`, and
/// its designators by [`the_designators_are_the_old_locks`].
const NO_DESIGN: &[&str] = &["carrier_and_cards"];

/// The stem of `examples/enclosure_sensor/enclosure_sensor.nsm`.
const ENCLOSURE: &str = "enclosure_sensor/enclosure_sensor";

/// The stem of `examples/power_manifold_charger/src/main.nsm`, a project folder.
const CHARGER: &str = "power_manifold_charger/src/main";

/// The stem of `examples/two_buck/two_buck.nsm`.
const TWO_BUCK: &str = "two_buck/two_buck";

/// The stem of `examples/schematic_bench/schematic_bench.nsm`.
const BENCH: &str = "schematic_bench/schematic_bench";

/// The stem of `examples/rp2350_minimal/src/main.nsm`, a project folder.
const RP2350: &str = "rp2350_minimal/src/main";

/// The stem of `examples/easyduino_esp32s3/src/main.nsm`, a project folder.
const EASYDUINO: &str = "easyduino_esp32s3/src/main";

/// The stem of `examples/orbit/src/main.nsm`, a project folder.
const ORBIT: &str = "orbit/src/main";

/// The ports with a header (all but [`CHARGER`], [`RP2350`] and [`EASYDUINO`], whose
/// connectors are parts of their own).
const ALL: &[&str] = &[
    "led",
    "linear_regulator",
    "status_indicator",
    "buck_converter",
    "led_panel",
    "two_boards",
    ENCLOSURE,
    "four_layer",
    "six_layer",
    "ten_layer",
    "outline_and_pours",
    TWO_BUCK,
    BENCH,
];

/// The ports with one of std's headers: [`ALL`] and [`ORBIT`].
const HEADERS: &[&str] = &[
    "led",
    "linear_regulator",
    "status_indicator",
    "buck_converter",
    "led_panel",
    "two_boards",
    ENCLOSURE,
    "four_layer",
    "six_layer",
    "ten_layer",
    "outline_and_pours",
    TWO_BUCK,
    BENCH,
    ORBIT,
];

/// Every port with a design file.
const EVERY: &[&str] = &[
    "led",
    "linear_regulator",
    "status_indicator",
    "buck_converter",
    "led_panel",
    "two_boards",
    ENCLOSURE,
    CHARGER,
    "four_layer",
    "six_layer",
    "ten_layer",
    "outline_and_pours",
    TWO_BUCK,
    BENCH,
    RP2350,
    EASYDUINO,
    ORBIT,
];

fn text(v: &Option<Value>) -> Option<&str> {
    v.as_ref().and_then(Value::as_str)
}

/// Whether `at` is `<array>[<i>].<field>` for some index or key (`parts[2].value` is `parts`,
/// `value`; `features.net_currents[GND].source` is `features.net_currents`, `source`).
fn is_field(at: &str, array: &str, field: &str) -> bool {
    at.strip_prefix(array)
        .and_then(|r| r.strip_prefix('['))
        .and_then(|r| r.split_once("]."))
        .is_some_and(|(i, f)| !i.is_empty() && f == field)
}

/// What a note difference is about: the note's whole object (`notes[<key>]`), or a field of it.
fn is_note(at: &str, field: Option<&str>) -> bool {
    let Some(rest) = at.strip_prefix("notes[") else {
        return false;
    };
    match field {
        None => rest.ends_with(']'),
        Some(f) => rest.ends_with(&format!("].{f}")),
    }
}

/// The differences the new path is expected to have outside the currents.
const EXCEPTIONS: &[Exception] = &[
    Exception {
        name: "heights",
        reason: "a part's height is physical (the catalog's `height`, the physical file): it waits \
                 (design 1.3)",
        ports: EVERY,
        matches: |d| d.at.starts_with("features.heights[") && d.new.is_none(),
    },
    Exception {
        name: "value",
        reason: "a part's value is its `.label` as std renders it (`330ohm`, `10uF 10V`), not the \
                 old catalog's label (12 4.1.5; gap S2)",
        ports: EVERY,
        matches: |d| is_field(&d.at, "parts", "value"),
    },
    Exception {
        name: "header package",
        reason: "a header or a socket states its package (`PinHeader_1x02_P2.54mm`, \
                 `PinSocket_1x02_P2.54mm`), where the old one took its kind's default row \
                 (07 4.1.2), or the pitch the example stated (`.package &= \"2.54mm\"`, \
                 schematic_bench), which is no package of std-next's headers",
        ports: HEADERS,
        matches: |d| {
            is_field(&d.at, "parts", "package")
                && (d.old == Some(Value::Null) || text(&d.old) == Some("2.54mm"))
                && text(&d.new)
                    .is_some_and(|p| p.starts_with("PinHeader_") || p.starts_with("PinSocket_"))
        },
    },
    Exception {
        name: "header provides",
        reason: "a header provides `MatingConnector`, a `Connector` with a `.mating` (std \
                 step 8), and lists both generics, the nearest first",
        ports: HEADERS,
        matches: |d| {
            d.at.starts_with("parts[")
                && ((d.at.ends_with("].provides[0]")
                    && text(&d.old) == Some("Connector")
                    && text(&d.new) == Some("MatingConnector"))
                    || (d.at.ends_with("].provides[1]")
                        && d.old.is_none()
                        && text(&d.new) == Some("Connector")))
        },
    },
    Exception {
        name: "header mating",
        reason: "a header's `.mating` holds its contacts, the pins a mate pairs (12 4.3.2), so \
                 it is an interface on the header's nets; the old path's `Mating` had no pins",
        ports: HEADERS,
        matches: |d| {
            d.at.starts_with("interfaces[")
                && d.old.is_none()
                && d.new.as_ref().is_some_and(|n| n["type_name"] == "Mating")
        },
    },
    Exception {
        name: "provider kind",
        reason: "today's bare-IC `LinearRegulator` is std's `LdoIc` (choice 3 of the std \
                 proposal), and its catalog's part is `CatalogLdo`, which provides it: the part \
                 is of the provider's definition (open question 4), and lists the std generic. \
                 power_manifold_charger's own LP2985 provides `LdoIc` where the example's \
                 provided `LinearRegulator`",
        ports: &[
            "linear_regulator",
            "two_boards",
            ENCLOSURE,
            CHARGER,
            "four_layer",
            "six_layer",
            "ten_layer",
            "outline_and_pours",
            TWO_BUCK,
            RP2350,
            EASYDUINO,
        ],
        matches: |d| {
            (is_field(&d.at, "parts", "kind")
                && text(&d.old) == Some("LinearRegulator")
                && text(&d.new) == Some("CatalogLdo"))
                || (d.at.starts_with("parts[")
                    && d.at.ends_with("].provides[0]")
                    && (d.old.is_none() || text(&d.old) == Some("LinearRegulator"))
                    && text(&d.new) == Some("LdoIc"))
        },
    },
    Exception {
        name: "catalog provider kind",
        reason: "every family is a generic, and std's catalog is its provider part (the owner's \
                 decision of 2026-12-24; std step 4 for the diodes): a catalog row's part is of \
                 the provider's definition (`CatalogResistor`, `CatalogSchottky`), and provides \
                 the family (`Resistor`, `Schottky`), which a tool reads",
        ports: EVERY,
        matches: |d| {
            let family = |name: Option<&str>| {
                name.is_some_and(|n| {
                    matches!(
                        n,
                        "Resistor"
                            | "Capacitor"
                            | "Inductor"
                            | "Led"
                            | "Schottky"
                            | "Fuse"
                            | "Tvs"
                            | "FerriteBead"
                            | "Crystal"
                    )
                })
            };
            (is_field(&d.at, "parts", "kind")
                && family(text(&d.old))
                && text(&d.new).and_then(|n| n.strip_prefix("Catalog")) == text(&d.old))
                || (d.at.starts_with("parts[")
                    && d.at.ends_with("].provides[0]")
                    && d.old.is_none()
                    && family(text(&d.new)))
        },
    },
    Exception {
        name: "derived net names",
        reason: "a net no source names is named after its first part pin in declaration order \
                 (elaborate open question 6), not the old path's: a buck's feedback net after \
                 its IC's FB, and SHDN's after the LMR16006Y's pull-up, since a part's `support` \
                 parts come before its own pins, as its bootstrap capacitor names CB's net on \
                 both paths",
        ports: &[
            "status_indicator",
            "buck_converter",
            ENCLOSURE,
            CHARGER,
            TWO_BUCK,
            BENCH,
            RP2350,
            EASYDUINO,
            ORBIT,
        ],
        matches: |d| text(&d.old).is_some_and(|o| d.at == format!("nets[{o}]")),
    },
    Exception {
        name: "note files",
        reason: "a note's file is the port's, under `ports/`, or under `src/` of a project \
                 folder whose example's source is at its root (enclosure_sensor), not the \
                 example's",
        ports: ALL,
        matches: |d| {
            is_note(&d.at, Some("at.file"))
                && matches!((text(&d.old), text(&d.new)),
                    (Some(o), Some(n)) if n.strip_prefix("ports/").or_else(|| n.strip_prefix("src/")) == Some(o))
        },
    },
    Exception {
        name: "note lines",
        reason: "a note's line is the port's: the ports say what they change, in lines of their \
                 own",
        ports: EVERY,
        matches: |d| is_note(&d.at, Some("at.line")),
    },
    Exception {
        name: "derived relation",
        reason: "a chain writes no relation: the DC analysis does the work the old checker's \
                 derived KVL relation did (design 4.6)",
        ports: &["led", "led_panel", "two_boards", ENCLOSURE, TWO_BUCK, EASYDUINO],
        matches: |d| {
            is_note(&d.at, None)
                && d.new.is_none()
                && d.old.as_ref().is_some_and(|o| o["derived"] == Value::Bool(true))
        },
    },
    Exception {
        name: "the output's draw",
        reason: "the port states the output's draw on its header's pins, with a `==` that is a \
                 relation note, and its doc comment on that statement, which declares nothing \
                 and so gives no doc note; the example states `.output.current` on its rail. \
                 two_boards states no draw (the LED board's comes through the mate) and keeps \
                 no doc comment that names one",
        ports: &[
            "linear_regulator",
            "buck_converter",
            "two_boards",
            "four_layer",
            "six_layer",
            "ten_layer",
            "outline_and_pours",
            TWO_BUCK,
        ],
        matches: |d| {
            is_note(&d.at, None)
                && match (&d.old, &d.new) {
                    (Some(o), None) => o["kind"] == "doc" && o["path"] == "output",
                    (None, Some(n)) => {
                        n["kind"] == "relation"
                            && text(&Some(n["text"].clone()))
                                .is_some_and(|t| t.starts_with(".power_"))
                    }
                    _ => false,
                }
        },
    },
    Exception {
        name: "group of one",
        reason: "a group of one keeps its index in the path (`reg.input_cap[0]`, the design \
                 seam's open question 7, logged under the seam in checker-open-questions.md), \
                 where the old path's bank of one was the bare member",
        ports: &["buck_converter", TWO_BUCK],
        matches: |d| {
            is_field(&d.at, "parts", "path")
                && matches!((text(&d.old), text(&d.new)),
                    (Some(o), Some(n)) if n.strip_suffix("[0]") == Some(o))
        },
    },
    Exception {
        name: "enable pin",
        reason: "the LMR16006Y's SHDN is `BuckIc.en` (std step 7), so its pin is `en`",
        ports: &["buck_converter"],
        matches: |d| {
            d.at.starts_with("parts[")
                && d.at.ends_with("].name")
                && text(&d.old) == Some("shdn")
                && text(&d.new) == Some("en")
        },
    },
    Exception {
        name: "divider supply",
        reason: "std-next's `FeedbackDivider` has no `.supply` rail: today's let `Buck` read the \
                 divider's current from outside (ADR 0116), which page 04 reaches inside the \
                 module for, and the DC analysis gives each resistor its current (std step 6; \
                 logged in checker-open-questions.md, example ports batch 2)",
        ports: &["buck_converter", TWO_BUCK, ORBIT],
        matches: |d| {
            let divider = |at: &str| {
                (at.starts_with("interfaces[") && at.ends_with(".divider.supply]"))
                    || (at.starts_with("modules[") && at.contains(".divider].ports.supply."))
            };
            d.new.is_none() && divider(&d.at)
        },
    },
    Exception {
        name: "switch node",
        reason: "a switching regulator's output that another pair is one value with is its \
                 switch node, held on the average only, and no rail (the seam's choice, logged \
                 under the seam in checker-open-questions.md; `graph::a_bucks_rail_is_its_\
                 output_and_not_its_switch_node`); the old path listed it",
        ports: &["buck_converter", TWO_BUCK],
        matches: |d| {
            d.at.starts_with("features.rail_nets[")
                && text(&d.old).is_some_and(|o| o.ends_with(".ic.boost.b"))
                && d.new.is_none()
        },
    },
    Exception {
        name: "layout statements",
        reason: "the LMR16006Y's layout block (SNVSA24 11.1) waits for the layout spec \
                 (std-next/GAPS.md, step 7, Not gaps)",
        ports: &["buck_converter"],
        matches: |d| d.at == "features.layout" && d.new.is_none(),
    },
    Exception {
        name: "outline",
        reason: "a board's outline is in its physical file (`led_panel.physical.nsm`), which \
                 comes with the physical file in the new language",
        ports: &[
            "led_panel",
            ENCLOSURE,
            CHARGER,
            "outline_and_pours",
            RP2350,
            EASYDUINO,
            ORBIT,
        ],
        matches: |d| d.at == "features.outline" && d.new == Some(Value::Null),
    },
    Exception {
        name: "physical parts",
        reason: "the holes of a case, the fiducials and the label a physical file adds \
                 (`enclosure_sensor.physical.nsm`, its `src/case.nsm`; \
                 `outline_and_pours.physical.nsm`, with the doc comments it writes; \
                 rp2350_minimal's four mounting holes) come with the physical file in the new \
                 language",
        ports: &[ENCLOSURE, "outline_and_pours", RP2350, ORBIT],
        matches: |d| {
            d.new.is_none()
                && ((d.at.starts_with("parts[")
                    && d.old.as_ref().is_some_and(|o| {
                        o["kind"].as_str().is_some_and(|k| PHYSICAL_KINDS.contains(&k))
                    }))
                    || (is_note(&d.at, None)
                        && d.old.as_ref().is_some_and(|o| {
                            o["at"]["file"]
                                .as_str()
                                .is_some_and(|f| f.ends_with(".physical.nsm"))
                        })))
        },
    },
    Exception {
        name: "physical requirements",
        reason: "what a physical file requires of the board (the case's cutout and models, \
                 keep-outs, places, offsets, pin protrusions and the lines that state them) comes \
                 with the physical file in the new language",
        ports: &[ENCLOSURE, CHARGER, "outline_and_pours", RP2350, EASYDUINO, ORBIT],
        matches: |d| {
            d.new.is_none()
                && [
                    "case_models",
                    "constraints",
                    "cutouts",
                    "keepouts",
                    "labels",
                    "line_texts",
                    "offsets",
                    "protrusions",
                ]
                .iter()
                .any(|f| {
                    let at = format!("features.{f}");
                    d.at.strip_prefix(at.as_str())
                        .is_some_and(|r| r.starts_with('[') || r.starts_with('.'))
                })
        },
    },
    Exception {
        name: "areas",
        reason: "a plane and a pour are areas on their nets, the built-in interfaces `Plane` and \
                 `Pour` the board declares and joins by their `.copper` (P9 4.8; \
                 physical-decisions-log.md, Areas), so each is an interface of the design on its \
                 net; the old road's were the process's members (`.inner1.net`, `.top.net`)",
        ports: &[
            "four_layer",
            "six_layer",
            "ten_layer",
            "outline_and_pours",
            RP2350,
            EASYDUINO,
            ORBIT,
        ],
        matches: |d| {
            d.at.starts_with("interfaces[")
                && d.old.is_none()
                && d.new.as_ref().is_some_and(|n| {
                    matches!(n["type_name"].as_str(), Some("Plane" | "Pour"))
                })
        },
    },
    Exception {
        name: "the port's switch",
        reason: "std-next's `Switch` is a generic with no provider (std-next/GAPS.md, example \
                 ports batch 4), where today's was a part with no part number: the port writes \
                 the one it fits, `TactSwitch`, which provides it; rp2350_minimal's own \
                 `TactileSwitch` provides it too, and lists it, as easyduino_esp32s3's \
                 `XunpuTs1088` does",
        ports: &[ENCLOSURE, RP2350, EASYDUINO, ORBIT],
        matches: |d| {
            (is_field(&d.at, "parts", "kind")
                && text(&d.old) == Some("Switch")
                && text(&d.new) == Some("TactSwitch"))
                || (d.at.starts_with("parts[")
                    && d.at.ends_with("].provides[0]")
                    && d.old.is_none()
                    && text(&d.new) == Some("Switch"))
        },
    },
    Exception {
        name: "default kind",
        reason: "a part that states no `.kind` is an `Ic` (12 4.1.3; the seam's open question \
                 5, design 6.2), where the old path's had none: the example's invented parts, \
                 its own ICs and transistors (easyduino_esp32s3's), and the port's switch, \
                 since std-next's `Switch` states no kind and `PartKind` has no switch",
        ports: &[ENCLOSURE, CHARGER, BENCH, RP2350, EASYDUINO, ORBIT],
        matches: |d| {
            is_field(&d.at, "parts", "declared_kind") && d.old.is_none() && text(&d.new) == Some("ic")
        },
    },
    Exception {
        name: "stated package",
        reason: "a part's footprint is its `.package` (13 4.6.1), so std's test point, coax \
                 jack and USB-C receptacle state theirs (`D1.5mm`, the jack's and the \
                 receptacle's pin table), where the old path took the kind's row of \
                 `kicad.toml` and wrote none",
        ports: &[ENCLOSURE, TWO_BUCK],
        matches: |d| {
            is_field(&d.at, "parts", "package")
                && d.old == Some(Value::Null)
                && text(&d.new).is_some_and(|p| {
                    matches!(p, "D1.5mm" | "SMA_Amphenol_132134" | "GCT_USB4125_6P")
                })
        },
    },
    Exception {
        name: "power flow from the DC elements",
        reason: "a power pin's flow comes from its part's DC element (the seam's choice, \
                 design 4.5 and open question 9, logged under the seam in \
                 checker-open-questions.md): a regulator takes on its input and gives on its \
                 output, a receptacle gives on its VBUS. The old path read the rails' stated \
                 currents, and the example states none on the regulator's or the receptacle's",
        ports: &[ENCLOSURE, CHARGER, RP2350, EASYDUINO],
        matches: |d| {
            d.at.starts_with("parts[")
                && d.at.ends_with("].power_flow")
                && d.old == Some(Value::Null)
                && matches!(text(&d.new), Some("takes" | "gives"))
        },
    },
    Exception {
        name: "role's pin kind",
        reason: "an I2C target's `sda` is `open_drain` by its role (std-next step 5, `I2c`; the \
                 role's narrowing replaces the row's kind, std-next/GAPS.md), where the old \
                 path kept the row's `bidirectional`",
        ports: &[ENCLOSURE, ORBIT],
        matches: |d| {
            d.at.starts_with("parts[")
                && d.at.ends_with("].kind")
                && d.at.contains("].pins[")
                && text(&d.old) == Some("bidirectional")
                && text(&d.new) == Some("open_drain")
        },
    },
    Exception {
        name: "the pull-ups' levels",
        reason: "`I2cPullups` joins `.bus.levels.reference ~ .supply` (checker-open-questions.md, \
                 the pull-ups' levels), so the bus's levels' rail is an interface on the \
                 supply's nets and a port of the module",
        ports: &[ENCLOSURE],
        matches: |d| {
            d.old.is_none()
                && (d.at == "interfaces[pullups.bus.levels.reference]"
                    || d.at.starts_with("modules[pullups].ports.bus.levels.reference."))
        },
    },
    Exception {
        name: "the head's draw",
        reason: "the port states the sensor head's draw on its plug's pins, with a `==` that is \
                 a relation note; the example states it as `.supply.current` (12 4.2.5)",
        ports: &[ENCLOSURE],
        matches: |d| {
            is_note(&d.at, None)
                && d.old.is_none()
                && d.new.as_ref().is_some_and(|n| {
                    n["kind"] == "relation"
                        && n["text"].as_str().is_some_and(|t| t.starts_with(".plug."))
                })
        },
    },
    Exception {
        name: "pours",
        reason: "the four-layer process's pours and planes are areas (`Pour`, `Plane`, P9 4.8), \
                 which are being built (std-next/GAPS.md, step 10): the port states none",
        ports: &[CHARGER],
        matches: |d| d.at.starts_with("features.pours[") && d.new.is_none(),
    },
    Exception {
        name: "the programming pads' footprint",
        reason: "std-next's `ProgrammingPads6` fixes its `.package` and pin table (`TC2030-NL`); \
                 the example narrowed it to a package of its own `kicad.toml`, the footprint \
                 with `connect` pads, which is the physical file's (design 1.3)",
        ports: &[CHARGER],
        matches: |d| {
            is_field(&d.at, "parts", "package")
                && text(&d.old) == Some("TC2030-NL-connect")
                && text(&d.new) == Some("TC2030-NL")
        },
    },
    Exception {
        name: "six digits",
        reason: "a relation's result is written to six significant digits, as page 01 writes \
                 a number (`netsmith_semantics::display`), the old path's to four: 35 mV over \
                 7.07 mohm is 4.9505 A",
        ports: &[CHARGER, ORBIT],
        matches: |d| {
            is_note(&d.at, Some("result"))
                && matches!((text(&d.old), text(&d.new)),
                    (Some(o), Some(n)) if o.split(" = ").next() == n.split(" = ").next())
        },
    },
    Exception {
        name: "the offered bus",
        reason: "the RP2350A offers its QSPI bus as an interface (`offer .qspi: Qspi`, 07b), \
                 which the board joins to the flash's (`.mcu.qspi ~ .flash.qspi`), so it is an \
                 interface of the design; the example named each pin's function \
                 (`.function &= QSPI_SCLK`). The same for the ESP32-S3 module's UART0 \
                 (`offer .uart0: Uart`), joined line by line to the bridge's, and the \
                 STM32F030C8's USART1 and I2C1 (checker-open-questions.md, example ports batch 6)",
        ports: &[RP2350, EASYDUINO, ORBIT],
        matches: |d| {
            matches!(
                d.at.as_str(),
                "interfaces[mcu.qspi]"
                    | "interfaces[mcu.uart0]"
                    | "interfaces[mcu.usart1]"
                    | "interfaces[mcu.i2c1]"
            )
                && d.old.is_none()
        },
    },
    Exception {
        name: "pin functions",
        reason: "a pin's function is the line an offer puts on it, by its path (`qspi.io3`, \
                 07b), not today's function name (`QSPI_SD3`); the example's `.function &= \
                 GPIO` on GPIO26 to GPIO29 has no spelling in the reset (07b cuts `fn`), and a \
                 pin no line is put on has no function. The ESP32-S3 module's `U0TXD` and \
                 `U0RXD` are `uart0.tx` and `uart0.rx`; the STM32F030C8's `USART1_TX` and \
                 `I2C1_SCL` are `usart1.tx` and `i2c1.scl`, and its oscillator and debug \
                 functions (`OSC_IN`, `SWDIO`) have no offer: the board joins those pins directly",
        ports: &[RP2350, EASYDUINO, ORBIT],
        matches: |d| {
            d.at.starts_with("parts[")
                && d.at.ends_with("].function")
                && (text(&d.old) == Some("GPIO") && d.new == Some(Value::Null)
                    || text(&d.old)
                        .and_then(|o| o.strip_prefix("QSPI_"))
                        .is_some_and(|_| text(&d.new).is_some_and(|n| n.starts_with("qspi.")))
                    || matches!(
                        (text(&d.old), text(&d.new)),
                        (Some("U0TXD"), Some("uart0.tx")) | (Some("U0RXD"), Some("uart0.rx"))
                    )
                    || matches!(
                        text(&d.old),
                        Some("OSC_IN" | "OSC_OUT" | "OSC32_IN" | "OSC32_OUT" | "SWDIO" | "SWCLK")
                    ) && d.new == Some(Value::Null)
                    || matches!(
                        (text(&d.old), text(&d.new)),
                        (Some("USART1_TX"), Some("usart1.tx"))
                            | (Some("USART1_RX"), Some("usart1.rx"))
                            | (Some("I2C1_SCL"), Some("i2c1.scl"))
                            | (Some("I2C1_SDA"), Some("i2c1.sda"))
                    ))
        },
    },
    Exception {
        name: "the receptacle's shell",
        reason: "the receptacle provides std-next's `UsbCSinkReceptacle`, whose shell is its \
                 pin `.shell`, so the example's `.shield` row is that pin (the example joined \
                 `.shell ~ .shield` in the part; checker-open-questions.md, example ports \
                 batch 6)",
        ports: &[EASYDUINO],
        matches: |d| {
            d.at.starts_with("parts[")
                && d.at.contains("].pins[")
                && d.at.ends_with("].name")
                && text(&d.old) == Some("shield")
                && text(&d.new) == Some("shell")
        },
    },
    Exception {
        name: "a tail's own doc",
        reason: "a group's tail copy gets its own doc note, at its own path (`en_100n[1]`; \
                 `notes.rs`), where the old path's bank of two had one, on its first member",
        ports: &[EASYDUINO],
        matches: |d| {
            is_note(&d.at, None)
                && d.old.is_none()
                && d.new.as_ref().is_some_and(|n| {
                    n["kind"] == "doc"
                        && n["path"]
                            .as_str()
                            .is_some_and(|p| p.ends_with(']') && !p.ends_with("[0]"))
                })
        },
    },
    Exception {
        name: "the slide switch's name",
        reason: "a type name is UpperCamelCase (02), so the example's `HroK3_1270` is \
                 `HroK31270` (checker-open-questions.md, example ports batch 6)",
        ports: &[ORBIT],
        matches: |d| {
            is_field(&d.at, "parts", "kind")
                && text(&d.old) == Some("HroK3_1270")
                && text(&d.new) == Some("HroK31270")
        },
    },
    Exception {
        name: "a part's own relation",
        reason: "a relation note is each `==` the source writes (`notes.rs`), the project's own \
                 parts' too: the MCP73831's `.charge_current == 1000V / .rprog`, which the old \
                 path left out",
        ports: &[ORBIT],
        matches: |d| {
            is_note(&d.at, None)
                && d.old.is_none()
                && d.new.as_ref().is_some_and(|n| {
                    n["kind"] == "relation"
                        && n["at"]["file"].as_str() == Some("src/mcp73831.nsm")
                })
        },
    },
    Exception {
        name: "the buck-boost's rail",
        reason: "the TPS63802 is the example's own part and states no DC element (std-next has \
                 no buck-boost IC, std-next/GAPS.md), and +3.3V's voltage is worked out from the \
                 divider (`.vout.voltage == .divider.vout`), so nothing holds it and it is not \
                 held from outside (an equated voltage is the board's own, `graph/alias.rs`): \
                 it is no rail net",
        ports: &[ORBIT],
        matches: |d| d.at.starts_with("features.rail_nets["),
    },
    Exception {
        name: "the buck's IC doc",
        reason: "std-next's `Buck` writes no doc comment on its `.ic`; today's says `The IC, a \
                 part that provides BuckIc.`",
        ports: &[TWO_BUCK],
        matches: |d| {
            is_note(&d.at, None)
                && d.new.is_none()
                && d.old.as_ref().is_some_and(|o| {
                    o["kind"] == "doc"
                        && o["text"] == "The IC, a part that provides `BuckIc`."
                })
        },
    },
    Exception {
        name: "the bench's resistor",
        reason: "the 1.2 Mohm resistor of the battery divider is the port's own part \
                 (`BenchResistor`): the old pick was a generic E24 row that no catalog has \
                 (every pick is a real row, 08 4.3.5; checker-open-questions.md, example ports \
                 batch 3)",
        ports: &[BENCH],
        matches: |d| {
            is_field(&d.at, "parts", "kind")
                && text(&d.old) == Some("Resistor")
                && text(&d.new) == Some("BenchResistor")
        },
    },
    Exception {
        name: "power flow of a part with no DC statement",
        reason: "a power pin's flow is the DC analysis's (`graph.rs`), and the bench's invented \
                 `Ldo8` states no DC element, so it is a boundary (07 4.2.4) whose output's \
                 current is not evaluated; the old path read the flow off its rail",
        ports: &[BENCH],
        matches: |d| {
            d.at.starts_with("parts[")
                && d.at.ends_with("].power_flow")
                && text(&d.old) == Some("gives")
                && d.new == Some(Value::Null)
        },
    },
];

/// Whether `d` is a difference of the currents: under one of [`CURRENTS`].
fn is_current(d: &Diff) -> bool {
    CURRENTS
        .iter()
        .any(|c| d.at.starts_with(&format!("features.{c}")))
}

/// The differences the currents are expected to have (design 6.2).
const CURRENT_EXCEPTIONS: &[Exception] = &[
    Exception {
        name: "current source",
        reason: "a net's current is the DC analysis's, said in its own words, not the old \
                 solver's sum of the rails' draws (design 4.7)",
        ports: &[
            "led",
            "linear_regulator",
            "buck_converter",
            "led_panel",
            "two_boards",
            ENCLOSURE,
            CHARGER,
            "four_layer",
            "six_layer",
            "ten_layer",
            "outline_and_pours",
        ],
        matches: |d| is_field(&d.at, "features.net_currents", "source"),
    },
    Exception {
        name: "current from",
        reason: "every net's current comes from the DC analysis (`analysis`), none from a sum of \
                 stated draws (design 4.7)",
        ports: &[
            "led",
            "linear_regulator",
            "buck_converter",
            "led_panel",
            "two_boards",
            ENCLOSURE,
            CHARGER,
            "four_layer",
            "six_layer",
            "ten_layer",
            "outline_and_pours",
        ],
        matches: |d| is_field(&d.at, "features.net_currents", "from"),
    },
    Exception {
        name: "pin currents equal to their net's",
        reason: "a pin's current is listed only when it is below its net's; led's two pins each \
                 carry the whole net's current, which adds nothing (design 4.7)",
        ports: &["led", "led_panel", "two_boards"],
        matches: |d| d.at == "features.pin_currents" && d.new.is_none(),
    },
    Exception {
        name: "the header's branch",
        reason: "the port states the output's draw on the header's pins, not on its rail (Z0), \
                 so the analysis finds the header's ground pin below GND's current and lists it \
                 (and buck_converter's 3V3 pin, which the inductor's current comes in beside); \
                 enclosure_sensor's head draws through its plug, both of whose pins are listed",
        ports: &[
            "linear_regulator",
            "buck_converter",
            ENCLOSURE,
            "four_layer",
            "six_layer",
            "ten_layer",
            "outline_and_pours",
        ],
        matches: |d| d.at == "features.branch_currents" && d.old.is_none(),
    },
    Exception {
        name: "the rails' least track",
        reason: "std-next's `Rail` has no `.min_track`: it waits for the layout spec \
                 (std-next/GAPS.md, The layout spec; `std-next/sources.nsm`), so the example's \
                 0.4 mm on VIN and GND and 0.3 mm on 3V3 are not stated, and the nets are sized \
                 for their currents alone",
        ports: &["outline_and_pours"],
        matches: |d| d.at.starts_with("features.net_widths[") && d.new.is_none(),
    },
    Exception {
        name: "the catch diode's share",
        reason: "std-next states no current for the LMR16006Y's catch diode (std-next/GAPS.md, \
                 step 7: the analysis sees its cathode at the switch node's average and gives it \
                 none), where the old sum added its (1 - D) x IOUT, 376 mA, to GND and the \
                 switch node: their currents are the inductor's, and their copper narrower",
        ports: &["buck_converter"],
        matches: |d| {
            let net = |n: &str| {
                ["current", "least_width", "vias"]
                    .iter()
                    .any(|f| d.at == format!("features.net_currents[{n}].{f}"))
                    || d.at == format!("features.net_widths[{n}][1]")
            };
            net("GND") || net("net-reg.ic.boost.b")
        },
    },
    Exception {
        name: "the divider's output",
        reason: "the DC analysis works the input's and the divider's current out at the output \
                 the divider sets (3.436 V at most), where the old sum took the rail's stated \
                 3.465 V: within 1 %",
        ports: &["buck_converter"],
        matches: |d| {
            ["12V", "3V3", "net-reg.ic.fb"].iter().any(|n| {
                ["current", "least_width"]
                    .iter()
                    .any(|f| d.at == format!("features.net_currents[{n}].{f}"))
            })
        },
    },
    Exception {
        name: "the buck's pin currents",
        reason: "a pin is listed below its net's current, on a net no current enters from \
                 outside (the seam's rule, currents.rs): with the catch diode's share gone the \
                 inductor carries all of the switch node's current and the bootstrap capacitor \
                 and the diode none; the bottom resistor carries the feedback net's; 3V3 is the \
                 board's rail; and SHDN's net, which carries nothing, lists no current",
        ports: &["buck_converter"],
        matches: |d| {
            d.at.starts_with("features.pin_currents[")
                || (d.at == "features.net_currents[net-reg.ic.shdn_pullup.b]"
                    && d.new.is_none())
        },
    },
    Exception {
        name: "the current through the mate",
        reason: "the regulator board states no 50 mA (the example's `.output.current`): the LED \
                 board's draw comes through the mate's contacts, so 3V3 carries the LED's 16.8 mA \
                 and GND its return, not the old sum's 50 mA and 66.8 mA. GND's is 26.4 mA, the \
                 return and the regulator's ground pin, which the analysis bounds as the \
                 difference of two ranges, +/-9.5 mA (checker-open-questions.md, DC analysis: \
                 mates and fuses)",
        ports: &["two_boards"],
        matches: |d| {
            ["3V3", "GND"].iter().any(|n| {
                ["current", "least_width"]
                    .iter()
                    .any(|f| d.at == format!("features.net_currents[{n}].{f}"))
            })
        },
    },
    Exception {
        name: "the I2C pull-ups' lines",
        reason: "the DC analysis gives a line no part drives no voltage (std-next/GAPS.md, \
                 step 5, `PullUp`): the I2C pull-ups' currents are not evaluated, so their lines \
                 list none and 3V3 and GND leave out their 0.745 mA each, where the old sum \
                 added them. They add instead the write-protect pull-up's 0.35 mA through the \
                 closed switch (a resistor at DC, std-next step 7), which the old sum did not \
                 know: both are lower bounds, 114.7 mA against 115.9 mA",
        ports: &[ENCLOSURE],
        matches: |d| {
            ["3V3", "GND"].iter().any(|n| {
                ["current", "least_width"]
                    .iter()
                    .any(|f| d.at == format!("features.net_currents[{n}].{f}"))
            }) || (["net-mcu.i2c.scl", "net-mcu.i2c.sda"]
                .iter()
                .any(|n| d.at == format!("features.net_currents[{n}]"))
                && d.new.is_none())
                || (d.at == "features.net_currents[net-mcu.wp]" && d.old.is_none())
        },
    },
    Exception {
        name: "pin currents on a rail",
        reason: "a pin is listed below its net's current only on a net no current enters from \
                 outside (the seam's rule, currents.rs): the LEDs' and the resistors' pins are \
                 on 3V3 and GND, the regulator's rails, or carry their net's whole current; the \
                 I2C lines carry none the analysis evaluates (`the I2C pull-ups' lines`); and the \
                 write-protect pin is below the 0.35 mA of its net",
        ports: &[ENCLOSURE],
        matches: |d| d.at.starts_with("features.pin_currents["),
    },
    Exception {
        name: "the microcontroller's driven pins",
        reason: "the DC analysis takes a pin the STM32G071's part file lists as `bidirectional` \
                 as one that may drive low or high (07 4.2.8), over every value of its ranges: \
                 so the thermistors at their least resistance (6.42 mA each), the LED (2.68 mA) \
                 and the protector's enable divider carry what a driven pin puts through them, \
                 and those pins are listed below their nets' currents. +3.3V adds the two \
                 thermistors' pull-ups, 0.345 mA each. The old sum knew only stated draws",
        ports: &[CHARGER],
        matches: |d| {
            let driven = [
                "net-led.cathode",
                "net-mcu.pa15",
                "net-mcu.pa4",
                "net-mcu.pb0",
                "net-mcu.pb2",
                "net-mcu.pb3",
                "net-mcu.pb4",
            ];
            ["current", "least_width"]
                .iter()
                .any(|f| d.at == format!("features.net_currents[+3.3V].{f}"))
                || (driven
                    .iter()
                    .any(|n| d.at == format!("features.net_currents[{n}]"))
                    && d.old.is_none())
                || (d.at.starts_with("features.pin_currents[")
                    && d.old.is_none()
                    && d.new
                        .as_ref()
                        .and_then(|n| n["net"].as_str())
                        .is_some_and(|n| driven.contains(&n)))
        },
    },
    Exception {
        name: "a net that carries nothing",
        reason: "a net that carries nothing lists no current (the seam's rule, currents.rs), as \
                 the buck's SHDN: the TPS55288's MODE pin and its resistor to ground, where the \
                 old analysis gave its floor of 1 pA",
        ports: &[CHARGER],
        matches: |d| {
            (d.at == "features.net_currents[net-converter.mode]"
                || d.at == "features.pin_currents[converter.mode]")
                && d.new.is_none()
        },
    },
    Exception {
        name: "the analysis's last digits",
        reason: "the comparator's reference divider carries 21.8909 uA on both paths; the DC \
                 analysis's solve differs from the old one's in the eighth digit",
        ports: &[CHARGER],
        matches: |d| {
            ["current", "least_width"].iter().any(|f| {
                d.at == format!("features.net_currents[net-comparator.in_b_pos].{f}")
                    && matches!((d.old.as_ref().and_then(Value::as_f64),
                        d.new.as_ref().and_then(Value::as_f64)),
                        (Some(o), Some(n)) if ((o - n) / o).abs() < 1e-7)
            })
        },
    },
    Exception {
        name: "the test points' boundary",
        reason: "std-next's `TestPoint` has a `passive` pin and no DC statement, so it is a \
                 boundary (07 4.2.4): every net with a test point (VIN, 5V, 3V3, 3V3A, GND, \
                 VIN_RAW) has a current that is not evaluated, and so has every regulator that \
                 feeds one. Its pin is an `input` by 07 4.2.9, which draws none, but with it the \
                 search stops before its first try on the 3.3 V stage (#1845; \
                 checker-open-questions.md, example ports batch 3). The other nets' currents \
                 are the old path's but for their words",
        ports: &[TWO_BUCK],
        matches: is_current,
    },
    Exception {
        name: "the bench's rails",
        reason: "the bench states each regulator's load as its rail's `.current`, which in the \
                 reset is what enters the board through the rail (12 4.2.5), not a load on it, \
                 and its invented ICs state no DC element (07 4.2.4): the old sum of the rails' \
                 draws has no analysis behind it. A driven pin (`.pgood`, the amplifier's \
                 outputs) is low or high (07 4.2.8), so its pull-up's current is new, and the \
                 divider's own 1.2 Mohm part moves its node's by 4e-7",
        ports: &[BENCH],
        matches: is_current,
    },
    Exception {
        name: "the RP2350's boundary",
        reason: "the RP2350A, its flash and the board's own parts state no DC element, so each \
                 is a boundary (07 4.2.4) and no current on +3V3 or the flash's select is \
                 evaluated; the old path summed the select's pull-up alone as a lower bound",
        ports: &[RP2350],
        matches: is_current,
    },
    Exception {
        name: "ORBIT's boundary",
        reason: "the STM32F030C8, the CP2102, the TPS63802 and the MCP73831 are the example's \
                 own parts and state no DC element, so each is a boundary (07 4.2.4), and \
                 +3.3V is held by nothing (`the buck-boost's rail`): no current on +3.3V, the \
                 I2C lines, the regulator's feedback and power-good or the user button's node \
                 is evaluated; the old path summed the pull-ups and the divider",
        ports: &[ORBIT],
        matches: is_current,
    },
    Exception {
        name: "the Easyduino's boundary",
        reason: "the ESP32-S3 module, the CP2102N, the SS8050s and the DevKitC headers are the \
                 example's own parts and state no DC element (std-next has no NPN transistor, \
                 std-next/GAPS.md), so each is a boundary (07 4.2.4) and no current on VBUS or \
                 EN is evaluated; the old path summed the parts it knew as a lower bound",
        ports: &[EASYDUINO],
        matches: is_current,
    },
];

/// Holds every port's differences to `exceptions`: each difference is one of them, and each
/// is a difference on every port it names.
fn holds(currents: bool, exceptions: &[Exception]) {
    let mut failures = Vec::new();
    for &(module, name, stem) in PORTS {
        if NO_DESIGN.contains(&stem) {
            continue;
        }
        let diffs = differences(module, name, stem, currents);
        failures.extend(unexpected(stem, &diffs, exceptions));
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// What of `diffs`, the differences of the port `stem`, `exceptions` do not hold: a difference
/// none of them is, or is on this port, and an exception of this port that is no difference.
fn unexpected(stem: &str, diffs: &[Diff], exceptions: &[Exception]) -> Vec<String> {
    let mut failures = Vec::new();
    for d in diffs {
        // The first exception of this port that it is, else the first of any port.
        let mut of = exceptions.iter().filter(|e| (e.matches)(d));
        match of.clone().find(|e| e.ports.contains(&stem)).or_else(|| of.next()) {
            Some(e) if e.ports.contains(&stem) => {}
            Some(e) => failures.push(format!("{stem}: {d} is `{}`, not expected here", e.name)),
            None => failures.push(format!("{stem}: a new difference: {d}")),
        }
    }
    for e in exceptions.iter().filter(|e| e.ports.contains(&stem)) {
        if !diffs.iter().any(|d| (e.matches)(d)) {
            failures.push(format!(
                "{stem}: `{}` no longer differs; take it out of the list ({})",
                e.name, e.reason
            ));
        }
    }
    failures
}

#[test]
fn every_port_is_the_old_paths_design_but_for_the_named_differences() {
    holds(false, EXCEPTIONS);
}

/// The currents and their widths, which W4's `currents.rs` fills (design 4.7): equal to the old
/// path's within [`TOLERANCE`], but for their words.
#[test]
fn the_currents_are_the_old_paths() {
    holds(true, CURRENT_EXCEPTIONS);
}

/// The designators of `examples/<stem>.lock.toml`, by path: the `"<path>" = "<refdes>"` lines
/// under its `[<unit>.designators]` header.
fn example_designators(stem: &str) -> BTreeMap<String, String> {
    let path = manifest_dir().join(format!("../../examples/{stem}.lock.toml"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let mut out = BTreeMap::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with('[') {
            inside = line.ends_with(".designators]");
        } else if let (true, Some((path, refdes))) = (inside, line.split_once(" = ")) {
            out.insert(path.trim_matches('"').to_string(), refdes.trim_matches('"').to_string());
        }
    }
    out
}

/// Every port's designators, with none held, are its example's lock's, a system's included and
/// a port with no design file to compare (`NO_DESIGN`). A group of one keeps its index in the
/// path (`reg.input_cap[0]`, the design seam's open question 7), where the old lock's bank of
/// one was the bare member.
#[test]
fn the_designators_are_the_old_locks() {
    let mut failures = Vec::new();
    for &(module, name, stem) in PORTS {
        let mut example = example_designators(stem);
        // The holes and fiducials the physical file adds wait for it (`physical parts`).
        let design = manifest_dir().join(format!("../../examples/{stem}.design.json"));
        for d in design_file::read(&design).into_iter().flatten() {
            for p in d.parts.iter().filter(|p| PHYSICAL_KINDS.contains(&p.kind.as_str())) {
                example.remove(&p.path);
            }
        }
        let done = resolve_port(module, name, stem);
        let realized = realize(port_set(stem), done, &Held::new(), None)
            .unwrap_or_else(|e| panic!("{stem}: {:?}", messages(&e)));
        let new: BTreeMap<String, String> = realized
            .into_iter()
            .flat_map(|r| r.designators)
            .map(|(path, refdes)| match path.strip_suffix("[0]") {
                Some(bare) if example.contains_key(bare) => (bare.to_string(), refdes),
                _ => (path, refdes),
            })
            .collect();
        if new != example {
            failures.push(format!("{stem}: old {example:?}\n new {new:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_new_difference_and_a_stale_exception_fail() {
    let (module, name, stem) = PORTS[0];
    let (_, old, new) = designs(module, name, stem).remove(0);
    // A designator changed is a difference no exception names.
    let mut moved = new.clone();
    moved["parts"][0]["refdes"] = Value::from("D9");
    let diffs = differences_of(old.clone(), moved, false);
    assert_eq!(
        unexpected(stem, &diffs, EXCEPTIONS),
        [format!("{stem}: a new difference: parts[0].refdes: old \"D1\" new \"D9\"")]
    );
    // With every value put back as the old path wrote it, the `value` exception is stale.
    let mut same = new;
    for (i, part) in old["parts"].as_array().expect("parts").iter().enumerate() {
        same["parts"][i]["value"] = part["value"].clone();
    }
    let diffs = differences_of(old, same, false);
    let failures = unexpected(stem, &diffs, EXCEPTIONS);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("`value` no longer differs"), "{failures:?}");
}
