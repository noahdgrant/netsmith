//! The driver (design 1.1): one design per board, named after it, with as many sourcings,
//! origins and designators as parts, and the caller's process; a system gives one per member
//! board; a resolve with an error is not realized. The work it counts is what the design holds,
//! so a stub stage that makes nothing counts nothing.

use netsmith_core::design_file;
use netsmith_realize::{Held, Realized, Work};

use crate::common::{
    each_port, errors, manifest_dir, messages, realize_board, realize_board_with, realize_port,
};

/// What every realized board holds, whatever the packages fill.
fn holds_together(r: &Realized) {
    let parts = r.design.parts.len();
    assert_eq!(r.sourcing.len(), parts, "{}", r.design.name);
    assert_eq!(r.origins.len(), parts, "{}", r.design.name);
    assert_eq!(r.designators.len(), parts, "{}", r.design.name);
    for (part, sourcing) in r.design.parts.iter().zip(&r.sourcing) {
        assert_eq!(part.refdes, sourcing.refdes);
    }
    assert_eq!(r.design.validate(), Ok(()), "{}", r.design.name);
    let pins: usize = r.design.parts.iter().map(|p| p.pins.len()).sum();
    let counted = Work {
        parts: parts as u64,
        pins: pins as u64,
        nets: r.work.nets,
        copies: r.work.copies,
    };
    assert_eq!(r.work, counted, "{}", r.design.name);
    assert!(r.work.nets >= r.design.nets.len() as u64, "{}", r.design.name);
}

each_port!(mod a_board_is_one_design_named_after_it = one_design_named_after_it);

fn one_design_named_after_it((module, name, stem): (&str, &str, &str)) {
    let (done, realized) = realize_port(module, name, stem);
    let realized = realized.unwrap_or_else(|e| panic!("{name}: {:?}", messages(&e)));
    // A ported system is one design per member board (`a_system_is_one_design_per_member_board`).
    if let Some(system) = &done.elaborated.system {
        assert_eq!(realized.len(), system.boards.len(), "{name}");
        realized.iter().for_each(holds_together);
        return;
    }
    assert_eq!(realized.len(), 1, "{name}");
    assert_eq!(realized[0].design.name, name);
    assert_eq!(realized[0].design.process, None);
    holds_together(&realized[0]);
}

#[test]
fn the_process_is_the_callers() {
    let path = manifest_dir().join("../../examples/led.design.json");
    let designs = design_file::read(&path).expect("the committed design reads");
    let process = designs[0].process.clone().expect("the example has a process");
    let (_, realized) = realize_board_with("ports::led", "LedExample", &Held::new(), Some(&process));
    let realized = realized.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(realized[0].design.process.as_ref(), Some(&process));
}

#[test]
fn a_system_is_one_design_per_member_board() {
    let (_, realized) = realize_board("src::boards::pair", "Pair");
    let realized = realized.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    let names: Vec<&str> = realized.iter().map(|r| r.design.name.as_str()).collect();
    assert_eq!(names, ["Host", "Sensor"]);
    for r in &realized {
        holds_together(r);
    }
}

#[test]
fn a_resolve_with_an_error_is_not_realized() {
    let (done, realized) = realize_board("fx::boards::logger", "Logger");
    let expected = errors(&done);
    assert!(!expected.is_empty(), "page 14's Logger has its error");
    assert_eq!(messages(&realized.expect_err("it is not realized")), expected);
}
