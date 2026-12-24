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

use std::fmt;

use netsmith_core::design_file;
use serde_json::Value;

use crate::common::{PORTS, manifest_dir, messages, ports, resolve_port};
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

/// The old design of the example `stem`, as JSON, and the new one, realized with the old one's
/// process, as `design_file` writes it: each file's one board.
fn designs(module: &str, name: &str, stem: &str) -> (Value, Value) {
    let path = manifest_dir().join(format!("../../examples/{stem}.design.json"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let old_designs = design_file::from_json(&text).expect("the committed design reads");
    assert_eq!(old_designs.len(), 1, "{stem}: one board");
    let process = old_designs[0].process.clone();
    let done = resolve_port(module, name, stem);
    let realized = realize(ports(), &done, &Held::new(), process.as_ref())
        .unwrap_or_else(|e| panic!("{stem}: {:?}", messages(&e)));
    let designs: Vec<_> = realized.into_iter().map(|r| r.design).collect();
    let new = design_file::to_json(&designs);
    let parse = |t: &str| {
        let mut v = serde_json::from_str::<Value>(t).expect("a design file is JSON");
        assert_eq!(v.as_array().map(Vec::len), Some(1), "{stem}: one board");
        v[0].take()
    };
    (parse(&text), parse(&new))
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

/// Takes the connectors' `Mating` interfaces out of `new`'s list, each as a difference
/// `interfaces[<path>]`: the old path's `Mating` had no contacts, so it listed none, and the
/// rest of the list is compared as it was.
fn matings(new: &mut Value, out: &mut Vec<Diff>) {
    let Some(list) = new["interfaces"].as_array_mut() else {
        return;
    };
    list.retain(|i| {
        if i["type_name"] != "Mating" {
            return true;
        }
        out.push(Diff {
            at: format!("interfaces[{}]", i["path"].as_str().unwrap_or_default()),
            old: None,
            new: Some(i.clone()),
        });
        false
    });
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

/// The differences of the example `stem`: with the currents left out (`currents` false) or
/// the currents alone.
fn differences(module: &str, name: &str, stem: &str, currents: bool) -> Vec<Diff> {
    let (old, new) = designs(module, name, stem);
    differences_of(old, new, currents)
}

/// The differences of `new` from `old`, as [`differences`] finds them.
fn differences_of(mut old: Value, mut new: Value, currents: bool) -> Vec<Diff> {
    let mut out = Vec::new();
    rename_nets(&mut old, &new, &mut out);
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
        diff("features", &old["features"], &new["features"], &mut out);
        return out;
    }
    matings(&mut new, &mut out);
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

const ALL: &[&str] = &["led", "linear_regulator", "status_indicator"];

fn text(v: &Option<Value>) -> Option<&str> {
    v.as_ref().and_then(Value::as_str)
}

/// Whether `at` is `<array>[<i>].<field>` for some index (`parts[2].value` is `parts`,
/// `value`).
fn is_field(at: &str, array: &str, field: &str) -> bool {
    at.strip_prefix(array)
        .and_then(|r| r.strip_prefix('['))
        .and_then(|r| r.split_once("]."))
        .is_some_and(|(i, f)| i.parse::<usize>().is_ok() && f == field)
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
        ports: ALL,
        matches: |d| d.at.starts_with("features.heights[") && d.new.is_none(),
    },
    Exception {
        name: "value",
        reason: "a part's value is its `.label` as std renders it (`330ohm`, `10uF 10V`), not the \
                 old catalog's label (12 4.1.5; gap S2)",
        ports: ALL,
        matches: |d| is_field(&d.at, "parts", "value"),
    },
    Exception {
        name: "header package",
        reason: "a header states its package (`PinHeader_1x02_P2.54mm`), where the old one took \
                 its kind's default row (07 4.1.2)",
        ports: ALL,
        matches: |d| {
            is_field(&d.at, "parts", "package")
                && d.old == Some(Value::Null)
                && text(&d.new).is_some_and(|p| p.starts_with("PinHeader_"))
        },
    },
    Exception {
        name: "header provides",
        reason: "a header provides `MatingConnector`, a `Connector` with a `.mating` (std \
                 step 8), and lists both generics, the nearest first",
        ports: ALL,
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
        ports: ALL,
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
                 is of the provider's definition (open question 4), and lists the std generic",
        ports: &["linear_regulator"],
        matches: |d| {
            (is_field(&d.at, "parts", "kind")
                && text(&d.old) == Some("LinearRegulator")
                && text(&d.new) == Some("CatalogLdo"))
                || (d.at.starts_with("parts[")
                    && d.at.ends_with("].provides[0]")
                    && d.old.is_none()
                    && text(&d.new) == Some("LdoIc"))
        },
    },
    Exception {
        name: "catalog provider kind",
        reason: "every family is a generic, and std's catalog is its provider part (the owner's \
                 decision of 2026-12-24): a catalog row's part is of the provider's definition \
                 (`CatalogResistor`, `CatalogLed`), and provides the family (`Resistor`, `Led`), \
                 which a tool reads",
        ports: ALL,
        matches: |d| {
            let family = |name: Option<&str>| {
                name.is_some_and(|n| matches!(n, "Resistor" | "Capacitor" | "Inductor" | "Led"))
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
                 (elaborate open question 6), not the old path's",
        ports: &["status_indicator"],
        matches: |d| text(&d.old).is_some_and(|o| d.at == format!("nets[{o}]")),
    },
    Exception {
        name: "note files",
        reason: "a note's file is the port's, under `ports/`, not the example's",
        ports: ALL,
        matches: |d| {
            is_note(&d.at, Some("at.file"))
                && matches!((text(&d.old), text(&d.new)),
                    (Some(o), Some(n)) if n.strip_prefix("ports/") == Some(o))
        },
    },
    Exception {
        name: "note lines",
        reason: "a note's line is the port's: the ports say what they change, in lines of their \
                 own",
        ports: ALL,
        matches: |d| is_note(&d.at, Some("at.line")),
    },
    Exception {
        name: "derived relation",
        reason: "a chain writes no relation: the DC analysis does the work the old checker's \
                 derived KVL relation did (design 4.6)",
        ports: &["led"],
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
                 and so gives no doc note; the example states `.output.current` on its rail",
        ports: &["linear_regulator"],
        matches: |d| {
            is_note(&d.at, None)
                && match (&d.old, &d.new) {
                    (Some(o), None) => o["kind"] == "doc" && o["path"] == "output",
                    (None, Some(n)) => {
                        n["kind"] == "relation"
                            && text(&Some(n["text"].clone()))
                                .is_some_and(|t| t.starts_with(".power_out."))
                    }
                    _ => false,
                }
        },
    },
];

/// The differences the currents are expected to have (design 6.2).
const CURRENT_EXCEPTIONS: &[Exception] = &[
    Exception {
        name: "current source",
        reason: "a net's current is the DC analysis's, said in its own words, not the old \
                 solver's sum of the rails' draws (design 4.7)",
        ports: &["led", "linear_regulator"],
        matches: |d| is_field(&d.at, "features.net_currents", "source"),
    },
    Exception {
        name: "current from",
        reason: "every net's current comes from the DC analysis (`analysis`), none from a sum of \
                 stated draws (design 4.7)",
        ports: &["led", "linear_regulator"],
        matches: |d| is_field(&d.at, "features.net_currents", "from"),
    },
    Exception {
        name: "pin currents equal to their net's",
        reason: "a pin's current is listed only when it is below its net's; led's two pins each \
                 carry the whole net's current, which adds nothing (design 4.7)",
        ports: &["led"],
        matches: |d| d.at == "features.pin_currents" && d.new.is_none(),
    },
    Exception {
        name: "the header's branch",
        reason: "the port states the output's draw on the header's pins, not on its rail (Z0), \
                 so the analysis finds the header's ground pin below GND's current and lists it",
        ports: &["linear_regulator"],
        matches: |d| d.at == "features.branch_currents" && d.old.is_none(),
    },
];

/// Holds every port's differences to `exceptions`: each difference is one of them, and each
/// is a difference on every port it names.
fn holds(currents: bool, exceptions: &[Exception]) {
    let mut failures = Vec::new();
    for &(module, name, stem) in PORTS {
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
        match exceptions.iter().find(|e| (e.matches)(d)) {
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

#[test]
fn a_new_difference_and_a_stale_exception_fail() {
    let (module, name, stem) = PORTS[0];
    let (old, new) = designs(module, name, stem);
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
