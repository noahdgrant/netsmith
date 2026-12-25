//! P9: the judge (09; 07 4.1.6; 12 4.1.5; design 1.4). Every check judged over the finished
//! design, its message filled in, the values its condition reads listed, the accepts and the
//! warnings level applied, the pins' absolute limits judged against the operating point, and
//! each part's `.label` rendered.
//!
//! Messages of this package that await the owner's review (no rules-table row):
//! - `09-nothing-to-accept`: ``nothing to accept: `.c.no_dcr_limit` holds``;
//! - `09-accepted`, the note of an accepted finding: ``<the check's message>; accepted (line
//!   12): <the reason>``;
//! - `07-abs-limit`: ``.c.vdd.pos can reach 6.6V from .c.vdd.neg, above its absolute maximum
//!   of 6V``, and ``... can fall to -1V from ..., below its absolute minimum of -0.3V``;
//! - a value listed after a failed check, as a related note: `.c.rating is 4V`;
//! - why a check is not evaluated: ``.c.spare` is not given``, ``.x` has no value``, `it reads
//!   a value that is not given` (a board with no environment), ``.lim(.t)` may be read past
//!   the end of its curve``, and ``time_at(...)` is not given where its net may not reach the
//!   voltage``;
//! - `09-accept-not-settled`, an accept whose guard may be true or false: ``the accept of
//!   `.c.margin` is not settled: its guard may be true or false, so it accepts nothing``.
//!
//! std's `check given(board(Environment))` is in `Board`, which every board provides (06
//! 4.6.5, the owner's decision of 2026-12-22): it is judged once per board, with `{self}` the
//! board, so a board with no environment is noted once and not once for each part.
//!
//! The DC operating points are given by the tests ([`Table`]): the DC analysis over ranges
//! (P6) is built beside this package.

use netsmith_elaborate::model::{Board, NetId};
use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::internals::{
    ACCEPTED, LIMIT, NOT_KNOWN, NOT_SETTLED, NOTHING_TO_ACCEPT, assign_lines, judge_board, quantity_graph,
};
use netsmith_resolve::messages::{CHECK, pin_path};
use netsmith_resolve::model::{
    AtomBox, AtomPoint, Bounds, CaseResult, DcOracle, DcQ, DcResult, Iv, Judged, Outcome,
};
use netsmith_resolve::{Resolved, WarningLevel};
use netsmith_semantics::{Checked, Diagnostic, Severity};

use crate::common::{BOARDS, def, known_errors, project, resolve_with, with, with_resolved};

/// This package's rule codes.
pub const RULES: &[&str] = &[CHECK, LIMIT, ACCEPTED, NOTHING_TO_ACCEPT, NOT_SETTLED];

/// A DC operating point given by a test: what it states, and nothing else.
pub struct Table(pub DcResult);

impl DcOracle for Table {
    fn bounds(&mut self, q: DcQ, _: &AtomBox) -> Bounds {
        match q {
            DcQ::Voltage(a, b) => self
                .0
                .voltages
                .get(&(a, b))
                .copied()
                .or_else(|| {
                    self.0.voltages.get(&(b, a)).map(|v| Bounds {
                        outer: Iv {
                            lo: -v.outer.hi,
                            hi: -v.outer.lo,
                        },
                        inner: v.inner.map(|i| Iv {
                            lo: -i.hi,
                            hi: -i.lo,
                        }),
                    })
                })
                .unwrap_or(Bounds::UNKNOWN),
            DcQ::PinCurrent(p) => self
                .0
                .pin_currents
                .get(&p)
                .copied()
                .unwrap_or(Bounds::UNKNOWN),
            _ => Bounds::UNKNOWN,
        }
    }

    fn at(&mut self, _: DcQ, _: &AtomPoint) -> f64 {
        f64::NAN
    }
}

/// An exact voltage `lo..hi`.
pub fn volts(lo: f64, hi: f64) -> Bounds {
    Bounds {
        outer: Iv { lo, hi },
        inner: Some(Iv { lo, hi }),
    }
}

/// Elaborates the board `name` of the inline module `fx::t`, which must check clean.
pub fn inline(src: &str, name: &str) -> (Checked, Elaborated) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", name), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    (checked, done)
}

/// The net of the pin at `path` (`.p.sense`).
pub fn net(checked: &Checked, board: &Board, path: &str) -> NetId {
    let pin = (0..board.pins.len())
        .map(netsmith_elaborate::model::PinId::new)
        .find(|&p| pin_path(&checked.program, board, p) == path)
        .unwrap_or_else(|| panic!("no pin {path}"));
    board.pin(pin).net
}

/// The judge's pass over an elaborated board with the operating points `base` and `cases`
/// given, at the warnings level `warnings`.
pub fn judge(
    checked: &Checked,
    done: &Elaborated,
    warnings: WarningLevel,
    base: &DcResult,
    cases: &[CaseResult],
) -> (Judged, Vec<Diagnostic>) {
    let mut project = project(checked);
    project.prefs.warnings = warnings;
    let pins = assign_lines(&project, done).0;
    let graph = quantity_graph(&project, done, &pins).0;
    let mut dc = Table(base.clone());
    let (judged, diagnostics, _) = judge_board(
        &project,
        &done.board,
        &graph,
        &pins,
        &AtomBox::default(),
        &[],
        &mut dc,
        base,
        cases,
    );
    (judged, diagnostics)
}

/// The diagnostics' messages, severities and rules.
///
/// The note std gives a board with no environment is left out: most boards here state none,
/// and `a_board_with_no_environment_is_noted_once_as_the_boards` asserts it.
pub fn said(diagnostics: &[Diagnostic]) -> Vec<(String, Severity, &'static str)> {
    diagnostics
        .iter()
        .filter(|d| !d.message.ends_with(NO_ENVIRONMENT))
        .map(|d| (d.message.clone(), d.severity, d.rule))
        .collect()
}

/// The end of std's note on a board with no environment (`proof/env.nsm`, `Part`; the owner's
/// decision of 2026-12-22): `Margin states no environment, ...`.
pub const NO_ENVIRONMENT: &str =
    " states no environment, so the checks that read it are not judged";

fn s(text: &str) -> String {
    text.to_string()
}

/// Parts and boards of this file. Every part is invented.
const SRC: &str = r#"
import proof::sources::Rail
import proof::env::Industrial

/// A part with a rating, a named note, a named warning and an error over an optional member,
/// and an absolute maximum on its supply. Invented.
part Zchk {
    .temp_min &= -40degC
    .temp_max &= 85degC
    .vdd: Rail
    .max_dcr: Resistance optional
    .rating: Voltage
    .spare: Voltage optional

    pins {
        .vdd.pos  power  "VDD"  "1"  abs_max 6V from .vdd.neg
        .vdd.neg  power  "GND"  "2"
    }

    check no_dcr_limit: given(.max_dcr)
        else note "{self}: the datasheet gives no DC resistance limit; check it by hand"
    check margin: .vdd.voltage * 1.5 <= .rating
        else warning "{self} is rated {.rating}, less than 1.5 times {.vdd.voltage}"
    check .spare <= .rating
        else error "{self}: the spare {.spare} is above {.rating}"

    order (.mpn) {
        "ZCHK-1"  source "invented for netsmith's solver tests"
    }
}

/// A part whose message reads a member with no value. Invented.
part Zmsg {
    .temp_min &= -40degC
    .temp_max &= 85degC
    .vdd: Rail
    .nothing: Voltage

    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
    }

    check .vdd.voltage <= 3V
        else error "{self} runs at {.vdd.voltage} with {.nothing}"

    order (.mpn) {
        "ZMSG-1"  source "invented for netsmith's solver tests"
    }
}

/// A capacitor whose label is its row's capacitance and rating. Invented.
part Zcap {
    .temp_min &= -40degC
    .temp_max &= 85degC
    .designator ?= "C"
    .capacitance: Capacitance
    .max_voltage: Voltage
    .label ?= "{.capacitance} {.max_voltage}"

    pins {
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }

    order (.mpn, .capacitance, .max_voltage) {
        "ZCAP-1"  100nF  16V  source "invented for netsmith's solver tests"
    }

    dc open(a: .a, b: .b)
}

module Holder {
    .vdd: Rail
    .m: Zmsg
    .vdd ~ .m.vdd
}

board Margin {
    .s: Rail { .voltage &= 3.3V }
    .c: Zchk { .rating &= 4V }
    .s ~ .c.vdd
}

board Accepts {
    .s: Rail { .voltage &= 3.3V }
    .c: Zchk { .rating &= 4V }
    .s ~ .c.vdd
    accept .c.no_dcr_limit "checked by hand against the app note"
    accept .c.margin "the rail never leaves 3.3V"
}

board Stale {
    .env: Industrial
    .s: Rail { .voltage &= 3.3V }
    .c: Zchk { .rating &= 10V; .max_dcr &= 30mohm; .spare &= 1V }
    .s ~ .c.vdd
    accept .c.no_dcr_limit "checked by hand against the app note"
}

board Msg {
    .s: Rail { .voltage &= 3.3V +/- 5% }
    .h: Holder
    .s ~ .h.vdd
}

board Over {
    .s: Rail { .voltage &= 6.6V }
    .c: Zchk { .rating &= 20V; .max_dcr &= 30mohm }
    .s ~ .c.vdd
}

board Caps {
    .s: Rail { .voltage &= 3.3V }
    .c1: Zcap
    .c2: Zchk { .rating &= 10V; .max_dcr &= 30mohm }
    .s ~ .c2.vdd
    .s.pos ~> .c1 ~> .s.neg
}

/// Two boards, one with an environment: each provides `Board` (06 4.6.5).
system Duo {
    .bare: Caps
    .warm: Stale
}
"#;

fn board(name: &str) -> (Checked, Elaborated) {
    inline(SRC, name)
}

#[test]
fn a_failed_check_prints_its_message_at_its_severity_with_the_values_it_reads() {
    let (checked, done) = board("Margin");
    let (judged, diagnostics) = judge(
        &checked,
        &done,
        WarningLevel::Report,
        &DcResult::default(),
        &[],
    );
    assert_eq!(
        said(&diagnostics),
        vec![
            (
                s("Margin.c: the datasheet gives no DC resistance limit; check it by hand"),
                Severity::Note,
                CHECK
            ),
            (
                s("Margin.c is rated 4V, less than 1.5 times 3.3V"),
                Severity::Warning,
                CHECK
            ),
        ]
    );
    let margin = diagnostics.iter().find(|d| d.severity == Severity::Warning).unwrap();
    let related: Vec<&str> = margin.related.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(related, [".c.vdd.voltage is 3.3V", ".c.rating is 4V"]);
    let f = judged
        .findings
        .iter()
        .find(|f| f.message.starts_with("Margin.c is rated"))
        .unwrap();
    assert_eq!(
        f.values,
        vec![(s(".c.vdd.voltage"), s("3.3V")), (s(".c.rating"), s("4V"))]
    );
    assert_eq!(f.inst.dotted(), ".c");
    // A warning and a note fail nothing at the default level.
    assert!(judged.ok);
}

#[test]
fn self_is_the_board_and_the_path_and_expr_prints_a_range_with_its_unit_or_not_known() {
    let (checked, done) = board("Msg");
    let (judged, diagnostics) =
        judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    let message = format!("Msg.h.m runs at 3.135V..3.465V with {NOT_KNOWN}");
    assert_eq!(said(&diagnostics), vec![(message, Severity::Error, CHECK)]);
    assert!(!judged.ok);
}

#[test]
fn each_board_of_a_system_is_noted_once_when_it_states_no_environment() {
    // `Board`'s check is judged once per board, with `{self}` the board's instance (06 4.6.5).
    let (checked, done) = board("Duo");
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    let noted: Vec<(String, Severity, &str)> = diagnostics
        .iter()
        .filter(|d| d.message.ends_with(NO_ENVIRONMENT))
        .map(|d| (d.message.clone(), d.severity, d.rule))
        .collect();
    assert_eq!(
        noted,
        vec![(
            s("Duo.bare states no environment, so the checks that read it are not judged"),
            Severity::Note,
            CHECK
        )]
    );
}

#[test]
fn a_board_with_no_environment_is_noted_once_as_the_boards() {
    // `Caps` has two parts and no environment: std's note is the board's, once.
    let (checked, done) = board("Caps");
    let (judged, diagnostics) =
        judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    let noted: Vec<(String, Severity, &str)> = diagnostics
        .iter()
        .filter(|d| d.message.ends_with(NO_ENVIRONMENT))
        .map(|d| (d.message.clone(), d.severity, d.rule))
        .collect();
    assert_eq!(
        noted,
        vec![(
            s("Caps states no environment, so the checks that read it are not judged"),
            Severity::Note,
            CHECK
        )]
    );
    let f = judged
        .findings
        .iter()
        .find(|f| f.message.ends_with(NO_ENVIRONMENT))
        .unwrap();
    assert_eq!(f.inst.0, "");
    // `Stale` states one: no note.
    let (checked, done) = board("Stale");
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    assert!(
        !diagnostics.iter().any(|d| d.message.ends_with(NO_ENVIRONMENT)),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_check_of_an_optional_member_not_given_is_not_evaluated_and_listed() {
    let (checked, done) = board("Margin");
    let (judged, _) = judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    let whys: Vec<&str> = judged
        .findings
        .iter()
        .filter_map(|f| match &f.outcome {
            Outcome::NotEvaluated { why, .. } => Some(why.as_str()),
            _ => None,
        })
        .collect();
    assert!(whys.contains(&"`.c.spare` is not given"), "{whys:?}");
}

#[test]
fn std_s_temperature_checks_are_not_evaluated_on_a_board_with_no_environment() {
    let (checked, done) = board("Margin");
    let (judged, diagnostics) =
        judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    // `min(board(Environment).temperature) >= .temp_min` and its `max` twin, and the
    // qualification check, whose guard reads the environment.
    let none: Vec<&str> = judged
        .findings
        .iter()
        .filter_map(|f| match &f.outcome {
            Outcome::NotEvaluated { why, .. } if !why.contains("spare") => Some(why.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        none,
        [
            "it reads a value that is not given",
            "it reads a value that is not given",
            "`.c.qualification` is not given"
        ]
    );
    assert!(!diagnostics.iter().any(|d| d.message.contains("works down to")));
    // With an environment they are judged, and hold.
    let (checked, done) = board("Stale");
    let (judged, _) = judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    assert!(
        !judged
            .findings
            .iter()
            .any(|f| matches!(f.outcome, Outcome::NotEvaluated { .. })),
        "{:#?}",
        judged.findings
    );
}

#[test]
fn an_accepted_warning_and_note_are_listed_with_their_reason_and_fail_nothing() {
    let (checked, done) = board("Accepts");
    let (judged, diagnostics) =
        judge(&checked, &done, WarningLevel::Error, &DcResult::default(), &[]);
    let accepted: Vec<&str> = judged
        .findings
        .iter()
        .filter_map(|f| match &f.outcome {
            Outcome::Accepted { reason, .. } => Some(reason.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        accepted,
        ["checked by hand against the app note", "the rail never leaves 3.3V"]
    );
    let line = 1 + SRC[..SRC.find("accept .c.margin").unwrap()].matches('\n').count();
    assert!(said(&diagnostics).contains(&(
        format!(
            "Accepts.c is rated 4V, less than 1.5 times 3.3V; accepted (line {line}): the rail never leaves 3.3V"
        ),
        Severity::Note,
        ACCEPTED
    )), "{:#?}", said(&diagnostics));
    // Under `warnings: error` too.
    assert!(judged.ok);
}

#[test]
fn an_accept_whose_check_holds_is_nothing_to_accept() {
    let (checked, done) = board("Stale");
    let (judged, diagnostics) =
        judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    assert_eq!(
        said(&diagnostics),
        vec![(
            s("nothing to accept: `.c.no_dcr_limit` holds"),
            Severity::Warning,
            NOTHING_TO_ACCEPT
        )]
    );
    assert!(judged.ok);
}

#[test]
fn the_warnings_level_decides_what_a_warning_does_to_the_build() {
    let (checked, done) = board("Margin");
    let warning = |level| {
        let (judged, diagnostics) = judge(&checked, &done, level, &DcResult::default(), &[]);
        let d = diagnostics
            .iter()
            .find(|d| d.message.contains("less than 1.5 times"))
            .unwrap();
        (d.severity, judged.ok)
    };
    assert_eq!(warning(WarningLevel::Report), (Severity::Warning, true));
    assert_eq!(warning(WarningLevel::Prefer), (Severity::Warning, true));
    assert_eq!(warning(WarningLevel::Error), (Severity::Error, false));
}

#[test]
fn an_absolute_maximum_the_operating_point_passes_is_an_error() {
    let (checked, done) = board("Over");
    let b = &done.board;
    let (pos, neg) = (net(&checked, b, ".c.vdd.pos"), net(&checked, b, ".c.vdd.neg"));
    let mut base = DcResult::default();
    base.voltages.insert((pos, neg), volts(6.6, 6.6));
    let (judged, diagnostics) = judge(&checked, &done, WarningLevel::Report, &base, &[]);
    assert_eq!(
        said(&diagnostics),
        vec![(
            s(".c.vdd.pos can reach 6.6V from .c.vdd.neg, above its absolute maximum of 6V"),
            Severity::Error,
            LIMIT
        )]
    );
    assert!(!judged.ok);
    // Inside the limit it holds; with no operating point it is not judged.
    base.voltages.insert((pos, neg), volts(5.0, 5.5));
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &base, &[]);
    assert_eq!(said(&diagnostics), vec![]);
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    assert_eq!(said(&diagnostics), vec![]);
}

/// A part whose absolute limits are ranges. Invented.
const RANGED: &str = r#"
import proof::sources::Rail

part Zranged {
    .temp_min &= -40degC
    .temp_max &= 85degC
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"  abs_max 5.5V..6V abs_min -0.5V..-0.3V from .vdd.neg
        .vdd.neg  power  "GND"  "2"
    }
    order (.mpn) {
        "ZRANGED-1"  source "invented for netsmith's solver tests"
    }
}

board R {
    .s: Rail { .voltage &= 3.3V }
    .c: Zranged
    .s ~ .c.vdd
}
"#;

#[test]
fn a_ranged_absolute_limit_is_judged_at_its_strict_end() {
    // The owner's decision of 2026-12-22: the low end of a maximum, the high end of a minimum.
    let (checked, done) = inline(RANGED, "R");
    let b = &done.board;
    let (pos, neg) = (net(&checked, b, ".c.vdd.pos"), net(&checked, b, ".c.vdd.neg"));
    let mut base = DcResult::default();
    base.voltages.insert((pos, neg), volts(5.8, 5.8));
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &base, &[]);
    assert_eq!(
        said(&diagnostics),
        vec![(
            s(".c.vdd.pos can reach 5.8V from .c.vdd.neg, above its absolute maximum of 5.5V"),
            Severity::Error,
            LIMIT
        )]
    );
    base.voltages.insert((pos, neg), volts(-0.4, -0.4));
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &base, &[]);
    assert_eq!(
        said(&diagnostics),
        vec![(
            s(".c.vdd.pos can fall to -400mV from .c.vdd.neg, below its absolute minimum of -300mV"),
            Severity::Error,
            LIMIT
        )]
    );
    base.voltages.insert((pos, neg), volts(-0.3, 5.5));
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &base, &[]);
    assert_eq!(said(&diagnostics), vec![]);
}

#[test]
fn a_label_renders_its_row() {
    let (checked, done) = resolve_with(SRC, "Caps");
    let label = |path: &str| {
        let inst = done.elaborated.board.inst_at(path).unwrap();
        done.labels.get(&inst).cloned()
    };
    assert_eq!(label("c1").as_deref(), Some("100nF 16V"));
    // The built-in default, `"{.mpn}"`.
    assert_eq!(label("c2").as_deref(), Some("ZCHK-1"));
    let _ = checked;
}

fn mine(done: &Resolved) -> Vec<(String, Severity, &'static str)> {
    said(&done.diagnostics)
        .into_iter()
        .filter(|(_, severity, rule)| RULES.contains(rule) && *severity != Severity::Note)
        .collect()
}

/// No fixture board breaks a check, a limit or an accept, beside std's note that a part
/// states no temperature range, and page 14's `Logger` in its case `backup`.
#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for (module, name) in BOARDS {
        let found = with_resolved(module, name, mine);
        let known: Vec<(String, Severity, &str)> = known_errors(module, name)
            .into_iter()
            .map(|(m, r)| (m, Severity::Error, r))
            .collect();
        assert_eq!(found, known, "{name}");
    }
}


#[test]
fn a_check_that_reads_a_curve_past_its_end_is_not_evaluated() {
    // The rating is given up to 50degC, and the board runs to 100degC.
    let src = r#"
board T {
    .t: Temperature
    .t &= 0degC..100degC
    .lim: Voltage over Temperature
    .lim &= steps { 50degC: 5V }
    .v: Voltage
    .v &= 4V
    check .v <= .lim(.t) else error "over its rating"
}
"#;
    let (_, done) = resolve_with(src, "T");
    let found: Vec<(String, &Outcome)> = done
        .judged
        .findings
        .iter()
        .filter(|f| !f.message.ends_with(NO_ENVIRONMENT))
        .map(|f| (f.message.clone(), &f.outcome))
        .collect();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "over its rating");
    assert_eq!(
        found[0].1,
        &Outcome::NotEvaluated {
            waits: Vec::new(),
            why: "`.lim(.t)` may be read past the end of its curve".to_string()
        }
    );
}

/// A load switch IC between two rails, and a header that draws up to 500 mA from its output.
/// Invented.
const SWITCHED: &str = r#"
import proof::sources::Rail

/// A load switch IC. Invented.
part Zlsw {
    .in: Rail
    .out: Rail
    .in.neg ~ .out.neg
    .on_resistance: Resistance
    .on_resistance &= 0mohm..60mohm
    pins {
        .in.pos   power  "IN"   "1"
        .in.neg   power  "GND"  "2"
        .en       input  "EN"   "3"
        .out.pos  power  "OUT"  "4"
    }
    dc load_switch(input: .in, output: .out, enable: .en, on_resistance: .on_resistance)
    order (.mpn, .package) {
        "ZLSW-1" "SOT-23-5"  source "invented for netsmith's solver tests"
    }
}

/// A header with two pins and no DC statement. Invented.
part Zhdr {
    pins {
        .p1  passive  "1"  "1"
        .p2  passive  "2"  "2"
    }
    order (.mpn, .package) {
        "ZHDR-2" "HDR-1x2"  source "invented for netsmith's solver tests"
    }
}

board T {
    .input: Rail { .voltage &= 5V +/- 5% }
    .output: Rail
    .sw: Zlsw
    .input ~ .sw.in
    .sw.out ~ .output
    .sw.en ~ .input.pos
    .out: Zhdr
    .output.pos ~ .out.p1
    .output.neg ~ .out.p2
    .out.p1.current &= 0mA..500mA
    .out.p2.current == -.out.p1.current
    check min(.output.voltage) >= 5V else error "the output falls below 5V"
}
"#;

/// The findings of `done` that fail with an error.
fn failing(done: &Resolved) -> Vec<(String, Severity)> {
    done.judged
        .findings
        .iter()
        .filter(|f| f.outcome == Outcome::Fails && f.severity == Severity::Error)
        .map(|f| (f.message.clone(), f.severity))
        .collect()
}

/// Issue 1901: `min(x)` of a DC value is some value of it, which no point is known to reach, so
/// it has an outer bound alone; where that bound breaks a comparison everywhere, every value
/// breaks it, and the check fails (09 4.1). It was not evaluated, and so passed with no word.
/// The ends of a stated range fail as they did.
#[test]
fn a_check_whose_outer_bounds_break_it_everywhere_fails_with_no_point_reached() {
    let (_, done) = resolve_with(
        r#"
board T {
    .v: Voltage
    .v &= 4V..4.5V
    check min(.v) >= 5V else error "too low"
    check max(.v) <= 4V else error "too high"
    check min(.v) <= 4V else error "never low"
}
"#,
        "T",
    );
    assert_eq!(
        failing(&done),
        [
            ("too low".to_string(), Severity::Error),
            ("too high".to_string(), Severity::Error)
        ]
    );
    // A load switch's output, 4.75 V less 60 mohm at 500 mA at its lowest, is always below
    // 5 V.
    let (_, done) = resolve_with(SWITCHED, "T");
    assert_eq!(
        failing(&done),
        [("the output falls below 5V".to_string(), Severity::Error)]
    );
    assert!(!done.is_ok());
}

const GUARDED_ACCEPT: &str = r#"
import proof::sources::Rail

/// A part with a named warning on its supply. Invented.
part Zwarn {
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
    }
    check margin: .vdd.voltage <= 3V
        else warning "{self} runs above 3V"
    order (.mpn) {
        "ZWARN-1" source "invented"
    }
}

board T {
    .s: Rail { .voltage &= 3.1V..3.6V }
    .c: Zwarn
    .s ~ .c.vdd
    if .s.voltage > 3.3V {
        accept .c.margin "only on the bench"
    }
}
"#;

#[test]
fn an_accept_whose_guard_may_be_true_or_false_is_not_settled() {
    let (_, done) = resolve_with(GUARDED_ACCEPT, "T");
    let said = said(&done.diagnostics);
    assert!(
        said.contains(&(
            "T.c runs above 3V".to_string(),
            Severity::Warning,
            CHECK
        )),
        "{said:#?}"
    );
    assert!(
        said.contains(&(
            "the accept of `.c.margin` is not settled: its guard may be true or false, so it \
             accepts nothing"
                .to_string(),
            Severity::Warning,
            NOT_SETTLED
        )),
        "{said:#?}"
    );
    assert!(
        !done
            .judged
            .findings
            .iter()
            .any(|f| matches!(f.outcome, Outcome::Accepted { .. }))
    );
}
