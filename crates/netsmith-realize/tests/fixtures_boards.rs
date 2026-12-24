//! The fixture boards (design 6.3): every fixture board of elaboration (`src::boards::*`) and of
//! resolve (`fx::boards::*`) that resolves with no error is realized, passes
//! `Design::validate`, and is held to a committed snapshot of its designs,
//! `tests/snapshots/<module>.<Board>.design.json` (`src.boards.buck.BuckSupply`), written as
//! `netsmith_core::design_file` writes it. A run with `UPDATE_SNAPSHOTS=1` writes the snapshots
//! instead, and their diff is reviewed. A board that does not resolve has no snapshot, and the
//! list of those is held too.

use std::path::PathBuf;

use netsmith_core::{Design, PinKind, PowerFlow, design_file};
use netsmith_realize::Realized;

use crate::common::{BOARDS, errors, manifest_dir, messages, realize_board};


/// The snapshot of the board `name` of `module`.
fn snapshot(module: &str, name: &str) -> PathBuf {
    manifest_dir().join(format!(
        "tests/snapshots/{}.{name}.design.json",
        module.replace("::", ".")
    ))
}

/// The boards realized, by module and name; `None` for a board whose resolve has an error.
fn realized() -> Vec<(&'static str, &'static str, Option<Vec<Realized>>)> {
    BOARDS
        .iter()
        .map(|&(module, name)| {
            let (done, realized) = realize_board(module, name);
            if !done.is_ok() {
                return (module, name, None);
            }
            let realized =
                realized.unwrap_or_else(|e| panic!("{module}::{name}: {:?}", messages(&e)));
            (module, name, Some(realized))
        })
        .collect()
}

#[test]
fn every_fixture_board_that_resolves_is_its_snapshot() {
    let update = std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|v| v == "1");
    let mut stale = Vec::new();
    for (module, name, realized) in realized() {
        let Some(realized) = realized else { continue };
        let designs: Vec<Design> = realized.into_iter().map(|r| r.design).collect();
        for d in &designs {
            assert_eq!(d.validate(), Ok(()), "{module}::{name}: {}", d.name);
        }
        let text = design_file::to_json(&designs);
        let path = snapshot(module, name);
        if update {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
            std::fs::write(&path, &text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(old) if old == text => {}
            Ok(_) => stale.push(format!("{} differs", path.display())),
            Err(e) => stale.push(format!("{}: {e}", path.display())),
        }
    }
    assert!(
        stale.is_empty(),
        "{}\nrun with UPDATE_SNAPSHOTS=1 and review the diff",
        stale.join("\n")
    );
}

#[test]
fn only_page_14s_logger_does_not_resolve() {
    let not: Vec<(&str, &str)> = realized()
        .into_iter()
        .filter(|(_, _, r)| r.is_none())
        .map(|(m, n, _)| (m, n))
        .collect();
    // The logger's error is page 14's own (resolve's `spec_boards`): its I2C bus is held by
    // the pair's `Host` below instead.
    assert_eq!(not, [("fx::boards::logger", "Logger")]);
    let (done, _) = realize_board("fx::boards::logger", "Logger");
    assert_eq!(errors(&done).len(), 1);
}

/// The one design of the board `name` of `module`.
fn one(module: &str, name: &str) -> Design {
    let (_, realized) = realize_board(module, name);
    let mut realized = realized.unwrap_or_else(|e| panic!("{name}: {:?}", messages(&e)));
    assert_eq!(realized.len(), 1, "{name}");
    realized.remove(0).design
}

#[test]
fn the_indicator_is_two_parts_on_three_nets() {
    let d = one("fx::boards::indicator_led", "Indicator");
    assert_eq!((d.parts.len(), d.nets.len()), (2, 3));
}

#[test]
fn the_buck_on_a_tps54202_has_its_parts_with_pads_and_its_power_flow() {
    let d = one("fx::boards::buck_tps", "BuckTps");
    let module = d
        .modules
        .iter()
        .find(|m| m.type_name == "Buck<Tps54202>")
        .expect("the buck module");
    let inside: Vec<_> = d
        .parts
        .iter()
        .filter(|p| p.path.starts_with(&format!("{}.", module.path)))
        .collect();
    // The IC and its boost capacitor, the inductor, the divider's two resistors, and the six
    // input and three output capacitors the counts settle.
    assert_eq!(inside.len(), 14);
    for part in &inside {
        assert!(!part.pins.is_empty(), "{}", part.path);
        for pin in &part.pins {
            assert!(!pin.pads.is_empty(), "{}.{}", part.path, pin.name);
        }
    }
    let ic = inside
        .iter()
        .find(|p| p.kind == "Tps54202")
        .expect("the IC");
    let flow = |name: &str| {
        let pin = ic.pins.iter().find(|p| p.name == name).expect(name);
        assert_eq!(pin.kind, PinKind::Power, "{name}");
        pin.power_flow
    };
    assert_eq!(flow("vin.pos"), Some(PowerFlow::Takes));
    assert_eq!(flow("sw.pos"), Some(PowerFlow::Gives));
    assert_eq!(flow("vin.neg"), None);
}

#[test]
fn a_system_is_two_designs_each_numbered_from_one_with_the_i2c_bus_on_two_nets() {
    let (_, realized) = realize_board("src::boards::pair", "Pair");
    let realized = realized.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    let names: Vec<&str> = realized.iter().map(|r| r.design.name.as_str()).collect();
    assert_eq!(names, ["Host", "Sensor"]);
    for r in &realized {
        assert!(
            r.design.parts.iter().any(|p| p.refdes == "U1"),
            "{}: numbered from 1",
            r.design.name
        );
    }
    let host = &realized[0].design;
    // The bus at each end of the host: its own and the controller's, on the same two nets,
    // each net with a pull-up's pad and the controller's.
    let ends: Vec<_> = host
        .interfaces
        .iter()
        .filter(|i| i.type_name == "I2c")
        .collect();
    assert!(ends.len() >= 2, "{ends:?}");
    let nets: Vec<&str> = ends[0].members.iter().map(|m| m.net.as_str()).collect();
    assert_eq!(nets.len(), 2);
    assert_ne!(nets[0], nets[1]);
    for end in &ends {
        let theirs: Vec<&str> = end.members.iter().map(|m| m.net.as_str()).collect();
        assert_eq!(theirs, nets, "{}", end.path);
    }
    for name in &nets {
        let net = host.nets.iter().find(|n| n.name == *name).expect("the net");
        let kinds: Vec<&str> = net
            .pins
            .iter()
            .map(|p| {
                let part = host.parts.iter().find(|q| q.refdes == p.refdes).expect("a part");
                part.kind.as_str()
            })
            .collect();
        assert_eq!(kinds.len(), 2, "{name}");
        assert!(kinds.contains(&"CatalogResistor"), "{name}: {kinds:?}");
    }
}
