//! The statement kinds of `src/parse/statements.rs` that are not parsed yet: each reports one
//! error and the parser goes on after it. Replace a case with real tests when its kind is
//! parsed.

use crate::common::file_errors;
use netsmith_syntax::{parse_file, print};

fn stub(statement: &str, kind: &str) {
    let src = format!("module M {{\n    {statement}\n    .after: Voltage\n}}\nmodule N {{}}");
    assert_eq!(file_errors(&src), [format!("not parsed yet: {kind}")], "{statement}");
    let printed = print::file(&parse_file(&src).0);
    assert_eq!(
        printed,
        "(module M { <error>; (decl .after: Voltage) })\n(module N {})",
        "{statement}"
    );
}

#[test]
fn joins_and_chains() {
    stub(".a ~ .b", "a join");
    stub(".header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }", "a join");
    stub(".supply.pos ~> .r1 ~> .led ~> .supply.neg", "a chain");
    stub(
        ".v.pos ~> 2 x Capacitor {\n        .capacitance &= 1uF\n    } ~> .v.neg",
        "a chain",
    );
}

#[test]
fn checks_and_accepts() {
    stub(
        "check .a <= .b\n        else error \"{self}: too high\"",
        "check",
    );
    stub("accept .reg.no_dcr_limit \"checked by hand\"", "accept");
}

#[test]
fn conditionals_loops_and_cases() {
    stub(
        "if given(.x) {\n        .y <= .x\n    }\n    else if .c {\n    } else {\n    }",
        "if",
    );
    stub(
        "match .enable {\n        Enable::Tied => { .ic.en ~ .vin.pos }\n        Enable::External => {}\n    }",
        "match",
    );
    stub("for e in ends(.bus) {\n        .r >= e.x\n    }", "for");
    stub("case backup {\n        .usb.on &= false\n    }", "case");
    stub("unused .u.en", "unused");
}
