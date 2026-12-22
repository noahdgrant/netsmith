//! Expressions: page 11's operators and their precedence, and every form of pages 01, 03, 04,
//! 10 and 11.

use crate::common::{errors, expr};

#[test]
fn product_binds_tighter_than_sum() {
    assert_eq!(expr("1 + 2 * 3"), "(+ 1 (* 2 3))");
    assert_eq!(expr("1 * 2 + 3"), "(+ (* 1 2) 3)");
    assert_eq!(expr(".a - .b - .c"), "(- (- .a .b) .c)");
    assert_eq!(
        expr(".vout / .vin / .fsw"),
        "(/ (/ .vout .vin) .fsw)"
    );
}

#[test]
fn negation_is_the_tightest() {
    assert_eq!(expr("-.a * .b"), "(* (neg .a) .b)");
    assert_eq!(expr(".a * -.b"), "(* .a (neg .b))");
    assert_eq!(expr("--.a"), "(neg (neg .a))");
    assert_eq!(expr("-.sw.current"), "(neg .sw.current)");
}

#[test]
fn ranges_and_tolerances_bind_looser_than_sums() {
    assert_eq!(expr(".a + .b .. .c * 2"), "(.. (+ .a .b) (* .c 2))");
    assert_eq!(expr("3.3V +/- 5%"), "(+/- 3.3V 5%)");
    assert_eq!(expr("100ohm +/- 5ohm"), "(+/- 100ohm 5ohm)");
    assert_eq!(expr("85degC +/- 5K"), "(+/- 85degC 5K)");
    assert_eq!(expr("12V * 2 +/- 1V"), "(+/- (* 12V 2) 1V)");
    assert_eq!(expr("0.4V..1.2V"), "(.. 0.4V 1.2V)");
}

#[test]
fn ranges_may_have_open_ends() {
    assert_eq!(expr("..5mm"), "(.. _ 5mm)");
    assert_eq!(expr("0.15mm.."), "(.. 0.15mm _)");
    assert_eq!(expr("..250mV"), "(.. _ 250mV)");
    assert_eq!(expr("1.8V.."), "(.. 1.8V _)");
    assert_eq!(expr("0A .. .max_current"), "(.. 0A .max_current)");
    assert_eq!(expr("0A...max_current"), "(.. 0A .max_current)");
    assert_eq!(expr("(1V..) + 2V"), "(+ (paren (.. 1V _)) 2V)");
    assert_eq!(expr("6V - (1V..)"), "(- 6V (paren (.. 1V _)))");
    assert_eq!(expr("(100ohm..) +/- 5%"), "(+/- (paren (.. 100ohm _)) 5%)");
}

#[test]
fn comparisons_bind_looser_than_ranges() {
    assert_eq!(expr(".a + 1V <= .b"), "(<= (+ .a 1V) .b)");
    assert_eq!(
        expr(".t in .temp_min .. .temp_max"),
        "(in .t (.. .temp_min .temp_max))"
    );
    assert_eq!(expr(".a != .b"), "(!= .a .b)");
    assert_eq!(expr(".a < .b"), "(< .a .b)");
    assert_eq!(expr(".a > .b"), "(> .a .b)");
    assert_eq!(expr(".a >= .b"), "(>= .a .b)");
    assert_eq!(expr(".a == .b"), "(== .a .b)");
    assert_eq!(expr("SimClass::B in .classes"), "(in SimClass::B .classes)");
}

#[test]
fn not_and_or_else_are_the_loosest_in_that_order() {
    assert_eq!(expr("not .a == .b"), "(not (== .a .b))");
    assert_eq!(expr("not .a and .b or .c"), "(or (and (not .a) .b) .c)");
    assert_eq!(expr(".a or .b and .c"), "(or .a (and .b .c))");
    assert_eq!(expr("not not .a"), "(not (not .a))");
    assert_eq!(
        expr("not (used(.a) and used(.b))"),
        "(not (paren (and (call used .a) (call used .b))))"
    );
    assert_eq!(expr(".max_dcr else 50mohm"), "(else .max_dcr 50mohm)");
    assert_eq!(expr(".a else .b or .c"), "(else .a (or .b .c))");
    assert_eq!(expr(".a else .b else .c"), "(else (else .a .b) .c)");
    assert_eq!(
        expr(".x else 10uA..1mA"),
        "(else .x (.. 10uA 1mA))"
    );
    assert_eq!(
        expr("given(.a) and given(.b)"),
        "(and (call given .a) (call given .b))"
    );
}

#[test]
fn if_gives_a_value() {
    assert_eq!(
        expr("if .vin.voltage > 5V then 2 else 1"),
        "(if (> .vin.voltage 5V) 2 1)"
    );
    assert_eq!(
        expr("if .a then 1 else if .b then 2 else 3"),
        "(if .a 1 (if .b 2 3))"
    );
    assert_eq!(
        expr("if board(Environment).life == Life::End then (.c else 1) else 1"),
        "(if (== (field (call board Environment) life) Life::End) (paren (else .c 1)) 1)"
    );
    assert_eq!(
        expr("2 * (if .c then 1V else 2V)"),
        "(* 2 (paren (if .c 1V 2V)))"
    );
}

#[test]
fn an_if_value_needs_else() {
    assert_eq!(
        errors(".x == if .x > 1V then 2"),
        ["an if gives a value in both cases: add else"]
    );
}

#[test]
fn match_gives_a_value() {
    assert_eq!(
        expr("match .dielectric {\n    Dielectric::C0G => 0%\n    Dielectric::{X5R, X7R} => 15%\n}"),
        "(match .dielectric (=> Dielectric::C0G 0%) (=> Dielectric::{X5R, X7R} 15%))"
    );
    assert_eq!(
        expr("match .d { Dielectric::C0G => 0%; Dielectric::X5R => 1% }"),
        "(match .d (=> Dielectric::C0G 0%) (=> Dielectric::X5R 1%))"
    );
}

#[test]
fn variants_and_sets() {
    assert_eq!(expr("Color::Red"), "Color::Red");
    assert_eq!(expr("Dielectric::{X5R, X7R}"), "Dielectric::{X5R, X7R}");
    assert_eq!(expr("{.uart0, .twim0}"), "{.uart0, .twim0}");
    assert_eq!(expr("{.a,\n    .b,\n}"), "{.a, .b}");
    assert_eq!(expr("{}"), "{}");
    assert_eq!(expr("true"), "true");
    assert_eq!(expr("false"), "false");
}

#[test]
fn curves() {
    assert_eq!(
        expr("steps { 70degC: 5.5V, 85degC: 4.2V }"),
        "(steps (70degC 5.5V) (85degC 4.2V))"
    );
    assert_eq!(
        expr("linear {\n    0V: 1,\n    5V: 0.5,\n}"),
        "(linear (0V 1) (5V 0.5))"
    );
    assert_eq!(
        expr("steps { 8mA: .vdd.voltage - 0.4V }"),
        "(steps (8mA (- .vdd.voltage 0.4V)))"
    );
}

#[test]
fn calls_and_questions() {
    assert_eq!(expr("min(.x)"), "(call min .x)");
    assert_eq!(expr("voltage(.a, .b)"), "(call voltage .a .b)");
    assert_eq!(
        expr("parts_on(.a, Capacitor)"),
        "(call parts_on .a Capacitor)"
    );
    assert_eq!(
        expr("board(Environment).temperature"),
        "(field (call board Environment) temperature)"
    );
    assert_eq!(
        expr("chain_start(Rail).peak"),
        "(field (call chain_start Rail) peak)"
    );
    assert_eq!(expr("parallel(a, b)"), "(call parallel a b)");
    assert_eq!(expr("up_at(.io.vout.pos)"), "(call up_at .io.vout.pos)");
    assert_eq!(expr("f()"), "(call f)");
    assert_eq!(expr("min(.a, .b,)"), "(call min .a .b)");
}

#[test]
fn a_member_called_with_a_value_reads_a_curve() {
    assert_eq!(
        expr(".max_voltage(board(Environment).temperature)"),
        "(apply .max_voltage (field (call board Environment) temperature))"
    );
    assert_eq!(
        expr(".esr(board(Environment).temperature else 25degC)"),
        "(apply .esr (else (field (call board Environment) temperature) 25degC))"
    );
    assert_eq!(
        expr(".capacitance * .bias_ratio(abs(.bias))"),
        "(* .capacitance (apply .bias_ratio (call abs .bias)))"
    );
    assert_eq!(expr("c.esr(t)"), "(apply c.esr t)");
}

#[test]
fn aggregates() {
    assert_eq!(
        expr("sum(c in .bulk: c.effective_capacitance)"),
        "(sum c .bulk c.effective_capacitance)"
    );
    assert_eq!(
        expr("sum(c in .bulk where c.fitted: c.capacitance)"),
        "(sum c .bulk (where c.fitted) c.capacitance)"
    );
    assert_eq!(
        expr("count(o in {.uart0, .twim0}: used(o))"),
        "(count o {.uart0, .twim0} (call used o))"
    );
    assert_eq!(expr("count(.decoupling)"), "(call count .decoupling)");
    assert_eq!(
        expr("any(c in .host.classes: .vcc.voltage in c.supply)"),
        "(any c .host.classes (in .vcc.voltage c.supply))"
    );
    assert_eq!(
        expr("sum(e in ends(.bus): e.capacitance else 10pF)"),
        "(sum e (call ends .bus) (else e.capacitance 10pF))"
    );
}

#[test]
fn an_aggregate_binds_a_bare_name() {
    assert_eq!(
        errors(".x == sum(.c in .bulk: .c)"),
        ["an aggregate binds a name to each member of a set: `sum(c in .bulk: c.capacitance)`"]
    );
}

#[test]
fn paths_indexes_and_bound_names() {
    assert_eq!(expr(".supply.pos.net"), ".supply.pos.net");
    assert_eq!(expr(".decoupling[2].a"), ".decoupling[2].a");
    assert_eq!(expr(".decoupling [2]"), ".decoupling[2]");
    assert_eq!(expr(".output_cap[0].esr_here"), ".output_cap[0].esr_here");
    assert_eq!(expr("c.x"), "c.x");
    assert_eq!(expr("e.levels.vol"), "e.levels.vol");
    assert_eq!(expr(".'1'"), ".'1'");
    assert_eq!(expr(".u.'12'.net"), ".u.'12'.net");
    assert_eq!(expr(".in"), ".in");
    assert_eq!(expr(".from.check"), ".from.check");
    assert_eq!(
        expr("f(x)[0]"),
        "(index (call f x) 0)"
    );
}

#[test]
fn text_with_expressions() {
    assert_eq!(
        expr(r#""{self} is rated {.temp_min}..{.temp_max}""#),
        r#""{self} is rated {.temp_min}..{.temp_max}""#
    );
    assert_eq!(
        expr(r#""{.qualification else "not stated"}""#),
        r#""{(else .qualification "not stated")}""#
    );
    assert_eq!(
        expr(r#""up by {max(up_at(.core.vout.pos))}""#),
        r#""up by {(call max (call up_at .core.vout.pos))}""#
    );
    assert_eq!(expr(r#""{{not}} {.x}""#), r#""{{not}} {.x}""#);
}

#[test]
fn a_bad_expression_in_text_is_an_error() {
    assert_eq!(
        errors(r#".label ?= "{.a .b}""#),
        ["expected `}` to close the expression in the text, found `.`"]
    );
    assert_eq!(
        errors(r#".label ?= "{}""#),
        ["empty braces in text: write `{{` and `}}` for braces"]
    );
}

#[test]
fn every_expression_has_its_span() {
    use netsmith_syntax::ast::{FragmentEntry, StmtKind};
    let src = ".x &= .a + 3.3V +/- 5%";
    let (f, _) = netsmith_syntax::parse_fragment(src);
    let FragmentEntry::Stmt(s) = &f.entries[0] else {
        panic!()
    };
    let StmtKind::Relation(r) = &s.kind else {
        panic!()
    };
    assert_eq!(r.left.span.text(src), ".x");
    assert_eq!(r.right.span.text(src), ".a + 3.3V +/- 5%");
    assert_eq!(r.op_span.text(src), "&=");
    assert_eq!(s.span.text(src), src);
}

/// `Bool::true` and `True` are second spellings of `true` (page 03).
#[test]
fn true_and_false_have_one_spelling() {
    for src in ["Bool::true", "Bool::false", "True", "False", "Bool::True"] {
        assert_eq!(
            errors(&format!(".fitted &= {src}")),
            ["write true or false"],
            "{src}"
        );
    }
    assert_eq!(expr("Bool::X"), "Bool::X");
}

/// `parse_expr` reads one expression, a catalog cell, and refuses text after it.
#[test]
fn one_expression_alone() {
    let (e, errors) = netsmith_syntax::parse_expr("linear { 0V: 1, 6.3V: 0.5 }");
    assert!(errors.is_empty(), "{errors:?}");
    assert!(matches!(e.kind, netsmith_syntax::ast::ExprKind::Curve { .. }));
    let (_, errors) = netsmith_syntax::parse_expr("1kohm 2kohm");
    assert_eq!(errors.len(), 1, "{errors:?}");
}
