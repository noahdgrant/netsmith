//! A clamp across a rail bounds the rail's `.peak` (ADR 0146): the peak is the lower of the
//! peak that comes into the rail and the clamp's `.clamping_voltage`, or the clamping voltage
//! alone when none comes in.

use netsmith_check::*;

const HEAD: &str = "import std::parts::diode::{Tvs, TvsBidirectional}\nimport std::parts::passive::Fuse\nimport std::sources::Rail\n";

/// Every relation the checker derives for a rail's peak, as `peak = value`.
fn peaks(body: &str) -> Vec<String> {
    let src = format!("{HEAD}board B {{\n{body}\n}}\n");
    let c = check("t.nsm", &src, &Loader::std());
    assert!(c.is_ok(), "{}", c.render());
    let m = &c.board("B").unwrap().model;
    m.relations()
        .iter()
        .filter(|r| r.written.is_none())
        .map(|r| format!("{} = {}", m.show_expr(&r.lhs), m.show_expr(&r.rhs)))
        .filter(|s| s.split(" = ").next().is_some_and(|l| l.ends_with(".peak")))
        .collect()
}

#[test]
fn a_clamp_across_a_rail_with_nothing_coming_in_sets_its_peak() {
    let p = peaks("    .vout: Rail\n    .clamp: Tvs\n    .vout.pos ~> .clamp ~> .vout.neg");
    assert_eq!(p, ["vout.peak = clamp.clamping_voltage"]);
}

#[test]
fn a_clamp_joined_with_a_plain_connection_sets_it_too() {
    let p = peaks(
        "    .vout: Rail\n    .clamp: TvsBidirectional\n    .vout.pos ~ .clamp.a2\n    .vout.neg ~ .clamp.a1",
    );
    assert_eq!(p, ["vout.peak = clamp.clamping_voltage"]);
}

#[test]
fn the_peak_that_comes_in_along_a_chain_is_the_other_bound() {
    let p = peaks(
        "    .vin: Rail { .peak &= 40V }\n    .vout: Rail\n    .fuse: Fuse\n    .clamp: Tvs\n    \
         .vin.pos ~> .fuse ~> .vout.pos\n    .vout.pos ~> .clamp ~> .vout.neg",
    );
    assert_eq!(
        p,
        ["vout.peak = (the lower of vin.peak and clamp.clamping_voltage)"]
    );
}

#[test]
fn a_rail_upstream_with_no_peak_leaves_the_clamp_alone() {
    let p = peaks(
        "    .vin: Rail\n    .vout: Rail\n    .fuse: Fuse\n    .clamp: Tvs\n    \
         .vin.pos ~> .fuse ~> .vout.pos\n    .vout.pos ~> .clamp ~> .vout.neg",
    );
    assert_eq!(p, ["vout.peak = clamp.clamping_voltage"]);
}

#[test]
fn a_peak_a_clamp_sets_upstream_comes_in_too() {
    let p = peaks(
        "    .vin: Rail\n    .vout: Rail\n    .fuse: Fuse\n    .surge: Tvs\n    .clamp: Tvs\n    \
         .vin.pos ~> .surge ~> .vin.neg\n    .vin.pos ~> .fuse ~> .vout.pos\n    \
         .vout.pos ~> .clamp ~> .vout.neg",
    );
    assert_eq!(
        p,
        [
            "vin.peak = surge.clamping_voltage",
            "vout.peak = (the lower of vin.peak and clamp.clamping_voltage)",
        ]
    );
}

#[test]
fn two_clamps_across_one_rail_each_bound_it() {
    let p = peaks(
        "    .vout: Rail\n    .a: Tvs\n    .b: Tvs\n    .vout.pos ~> .a ~> .vout.neg\n    \
         .vout.pos ~> .b ~> .vout.neg",
    );
    assert_eq!(
        p,
        ["vout.peak = (the lower of a.clamping_voltage and b.clamping_voltage)"]
    );
}

#[test]
fn a_peak_the_design_gives_the_rail_stands() {
    for line in [
        "    .vout.peak &= 30V",
        "    .vout.peak == .clamp.clamping_voltage",
        "    .other: Rail { .peak &= 30V }\n    .other ~ .vout",
    ] {
        let p = peaks(&format!(
            "    .vout: Rail\n    .clamp: Tvs\n    .vout.pos ~> .clamp ~> .vout.neg\n{line}"
        ));
        assert!(p.is_empty(), "{line}: {p:?}");
    }
}
