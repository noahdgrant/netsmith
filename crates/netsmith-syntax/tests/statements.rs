//! The statements of `src/parse/statements.rs`: joins, chains and the map join (page 05),
//! `check` and `accept` (page 09), `if` and `match` as statements (page 11), `for` (page 10),
//! `case` (page 14) and `unused` (page 05); their errors, and the recovery after each.

use crate::common::{errors, file, file_errors, stmt};
use netsmith_syntax::{parse_file, print};

/// `statement` in a module, followed by a declaration and a second module: the file's
/// errors, and the tree printed. The tree shows that the parser went on after the statement.
fn in_module(statement: &str) -> (Vec<String>, String) {
    let src = format!("module M {{\n    {statement}\n    .after: Voltage\n}}\nmodule N {{}}");
    let (f, _) = parse_file(&src);
    (file_errors(&src), print::file(&f))
}

/// The statement is one error, `message`, and the rest of the file parses.
fn one_error(statement: &str, message: &str) {
    let (errors, printed) = in_module(statement);
    assert_eq!(errors, [message], "{statement}");
    assert_eq!(
        printed,
        "(module M { <error>; (decl .after: Voltage) })\n(module N {})",
        "{statement}"
    );
}

// ---------------------------------------------------------------------------------------------
// Joins (page 05)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_join_joins_two_things() {
    assert_eq!(stmt(".r1.b ~ .led.anode"), "(~ .r1.b .led.anode)");
    assert_eq!(stmt(".supply ~ .reg.vin"), "(~ .supply .reg.vin)");
    assert_eq!(stmt(".a[2].x ~ e.line"), "(~ .a[2].x e.line)");
}

#[test]
fn a_join_of_ports_of_different_kinds_has_a_map_and_except() {
    assert_eq!(
        stmt(".header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }"),
        "(~ .header .chip (map (.gpio4 .io4)) (except .gnd .vdd))"
    );
    assert_eq!(
        stmt(".header ~ .chip { .gpio4 ~ .io4; .gpio5 ~ .io5 }"),
        "(~ .header .chip (map (.gpio4 .io4) (.gpio5 .io5)))"
    );
    assert_eq!(
        stmt(".header ~ .chip {\n    .gpio4 ~ .io4\n\n    .gpio5 ~ .io5\n} except {\n    .gnd\n    .vdd\n}"),
        "(~ .header .chip (map (.gpio4 .io4) (.gpio5 .io5)) (except .gnd .vdd))"
    );
    assert_eq!(
        stmt(".header ~ .chip except { .gnd }"),
        "(~ .header .chip (except .gnd))"
    );
    assert_eq!(stmt(".a ~ .b {}"), "(~ .a .b (map ))");
}

#[test]
fn a_join_continues_on_a_line_that_begins_with_the_operator() {
    assert_eq!(stmt(".supply\n    ~ .reg.vin"), "(~ .supply .reg.vin)");
}

#[test]
fn errors_of_joins() {
    one_error(
        ".a ~ .b ~ .c",
        "a join has two sides; join a third member in a join of its own",
    );
    one_error(
        ".a ~ .b ~> .c",
        "a join (`~`) and a chain (`~>`) are two statements; write each on its own line",
    );
    let (found, printed) = in_module(".a ~");
    assert_eq!(found, ["expected an expression, found the end of the line"]);
    assert_eq!(
        printed,
        "(module M { (~ .a <error>); (decl .after: Voltage) })\n(module N {})"
    );
    one_error(
        ".a ~ .b { .gpio4 .io4 }",
        "expected `~` and the member it is paired with, found `.`",
    );
    one_error(
        ".a ~ .b { .gpio4 ~ }",
        "expected the member it is paired with (`.gpio4 ~ .io4`), found `}`",
    );
    one_error(
        ".a ~ .b { gpio4 ~ .io4, .x ~ .y }",
        "expected a new line, `;` or `}` after the pair, found `,`",
    );
    one_error(
        ".a ~ .b { 4 ~ .io4 }",
        "expected a member of the left side and its partner (`.gpio4 ~ .io4`), found `4`",
    );
    one_error(
        ".a ~ .b except { .gnd, .vdd }",
        "the members of `except` are separated by spaces: `except { .gnd .vdd }`",
    );
    one_error(
        ".a ~ .b except .gnd",
        "expected `{` and the members left out (`except { .gnd .vdd }`), found `.`",
    );
    one_error(
        ".a ~ .b except { 3 }",
        "expected a member to leave out, or `}`, found `3`",
    );
    let (found, printed) = in_module(".a ~ .b { .x ~ .y } { .p ~ .q }");
    assert_eq!(
        found,
        ["expected the end of the statement (a new line or `;`), found `{`"]
    );
    assert_eq!(
        printed,
        "(module M { (~ .a .b (map (.x .y))); (decl .after: Voltage) })\n(module N {})"
    );
}

#[test]
fn an_unclosed_map_is_reported_at_its_brace() {
    assert_eq!(
        errors(".a ~ .b { .x ~ .y"),
        ["this `{` is not closed"]
    );
    assert_eq!(
        errors(".a ~ .b except { .x"),
        ["this `{` is not closed"]
    );
}

// ---------------------------------------------------------------------------------------------
// Chains (page 05)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_chain_joins_in_series() {
    assert_eq!(
        stmt(".supply.pos ~> .r1 ~> .led ~> .supply.neg"),
        "(~> .supply.pos .r1 .led .supply.neg)"
    );
    assert_eq!(
        stmt(".supply.pos ~> .decoupling ~> .supply.neg"),
        "(~> .supply.pos .decoupling .supply.neg)"
    );
    assert_eq!(
        stmt(".top\n    ~> .rtop\n    ~> .fb"),
        "(~> .top .rtop .fb)"
    );
}

#[test]
fn a_chain_holds_groups_written_in_it() {
    assert_eq!(
        stmt(".v.pos ~> 2 x Capacitor {\n    .capacitance &= 1uF\n} ~> .v.neg"),
        "(~> .v.pos (inline (x 2 Capacitor) { (&= .capacitance 1uF) }) .v.neg)"
    );
    assert_eq!(
        stmt(".v.pos ~> 1..8 x Capacitor ~> .v.neg"),
        "(~> .v.pos (inline (x (.. 1 8) Capacitor)) .v.neg)"
    );
    assert_eq!(
        stmt(".v.pos ~> .width x Resistor ~> .v.neg"),
        "(~> .v.pos (inline (x .width Resistor)) .v.neg)"
    );
    assert_eq!(
        stmt(".v.pos ~> n x Capacitor { .capacitance &= 100nF } ~> .v.neg"),
        "(~> .v.pos (inline (x n Capacitor) { (&= .capacitance 100nF) }) .v.neg)"
    );
}

#[test]
fn errors_of_chains() {
    one_error(
        ".a ~> .b ~ .c",
        "a chain (`~>`) and a join (`~`) are two statements; write each on its own line",
    );
    one_error(
        ".a ~> .r { .resistance &= 1kohm } ~> .b",
        "only a group written in the chain takes a block here: `.v.pos ~> 2 x Capacitor { ... } ~> .v.neg`",
    );
    one_error(".a ~> ~> .b", "expected an expression, found `~>`");
    one_error(".a ~>", "expected an expression, found the end of the line");
}

#[test]
fn an_error_inside_a_chains_group_keeps_the_chain() {
    let (errors, printed) = in_module(".a ~> 2 x Capacitor { .c &= } ~> .b");
    assert_eq!(errors, ["expected an expression, found `}`"]);
    assert_eq!(
        printed,
        "(module M { (~> .a (inline (x 2 Capacitor) { (&= .c <error>) }) .b); (decl .after: Voltage) })\n(module N {})"
    );
}

// ---------------------------------------------------------------------------------------------
// check and accept (page 09)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_check_has_a_condition_a_severity_and_a_message() {
    assert_eq!(
        stmt("check .a <= .b else error \"{self}: too high\""),
        "(check (<= .a .b) error \"{self}: too high\")"
    );
    assert_eq!(
        stmt("check connected(.sense, .vout.pos)\n    else error \"SENSE to OUT\""),
        "(check (call connected .sense .vout.pos) error \"SENSE to OUT\")"
    );
    assert_eq!(
        stmt("check given(.max_dcr)\n    else note \"no limit\""),
        "(check (call given .max_dcr) note \"no limit\")"
    );
    assert_eq!(
        stmt("check .dielectric in Dielectric::{C0G, X7R}\n    else warning \"X5R\""),
        "(check (in .dielectric Dielectric::{C0G, X7R}) warning \"X5R\")"
    );
}

#[test]
fn a_check_may_have_a_name() {
    assert_eq!(
        stmt("check no_dcr_limit: given(.max_dcr) else note \"by hand\""),
        "(check no_dcr_limit: (call given .max_dcr) note \"by hand\")"
    );
}

#[test]
fn a_checks_condition_stops_at_else() {
    // `or` binds inside the condition; the `else` is the check's, not a fallback.
    assert_eq!(
        stmt("check .a == 1 or .a == 2 else error \"m\""),
        "(check (or (== .a 1) (== .a 2)) error \"m\")"
    );
    // A fallback in the condition is written in parentheses; an `if` keeps its own `else`.
    assert_eq!(
        stmt("check (.q else 1) > 0 else error \"m\""),
        "(check (> (paren (else .q 1)) 0) error \"m\")"
    );
    assert_eq!(
        stmt("check (if .c then .a else .b) <= 1V else error \"m\""),
        "(check (<= (paren (if .c .a .b)) 1V) error \"m\")"
    );
    // The message's braces hold expressions, a fallback too.
    assert_eq!(
        stmt("check .x else error \"{.q else \"none\"}\""),
        "(check .x error \"{(else .q \"none\")}\")"
    );
}

#[test]
fn errors_of_checks() {
    one_error(
        "check .a <= .b else \"too high\"",
        "write error, warning or note before the message",
    );
    one_error(
        "check .a <= .b else fatal \"too high\"",
        "write error, warning or note before the message",
    );
    one_error(
        "check .a <= .b",
        "expected `else` and what a failure is (`else error \"...\"`), found the end of the line",
    );
    one_error(
        "check .a <= .b error \"m\"",
        "expected `else` and what a failure is (`else error \"...\"`), found `error`",
    );
    one_error(
        "check .a <= .b else error",
        "expected the check's message, as text, found the end of the line",
    );
    one_error(
        "check else error \"m\"",
        "expected an expression, found `else`",
    );
    let (found, printed) = in_module("check .a <= .b else error \"m\" \"n\"");
    assert_eq!(
        found,
        ["expected the end of the statement (a new line or `;`), found text"]
    );
    assert_eq!(
        printed,
        "(module M { (check (<= .a .b) error \"m\"); (decl .after: Voltage) })\n(module N {})"
    );
}

#[test]
fn an_accept_names_a_check_and_gives_a_reason() {
    assert_eq!(
        stmt("accept .reg.no_dcr_limit \"checked by hand\""),
        "(accept .reg.no_dcr_limit \"checked by hand\")"
    );
    assert_eq!(
        stmt("accept .reg.ic.no_dcr_limit \"30 mohm, see notes\""),
        "(accept .reg.ic.no_dcr_limit \"30 mohm, see notes\")"
    );
}

#[test]
fn errors_of_accepts() {
    one_error(
        "accept .reg.no_dcr_limit",
        "give the reason for accepting it as text",
    );
    one_error(
        "accept .reg.no_dcr_limit because",
        "give the reason for accepting it as text",
    );
    one_error(
        "accept \"reason\"",
        "expected the path to the check (`accept .reg.no_dcr_limit \"...\"`), found text",
    );
}

// ---------------------------------------------------------------------------------------------
// if (page 11)
// ---------------------------------------------------------------------------------------------

#[test]
fn an_if_holds_statements() {
    assert_eq!(
        stmt("if given(.max_dcr) {\n    .dcr <= .max_dcr\n}"),
        "(if (call given .max_dcr) { (<= .dcr .max_dcr) })"
    );
    assert_eq!(
        stmt("if .enable == Enable::External {\n    .control: Pin\n    .ic.en ~ .control\n} else {\n    .ic.en ~ .vin.pos\n}"),
        "(if (== .enable Enable::External) { (decl .control: Pin); (~ .ic.en .control) } else { (~ .ic.en .vin.pos) })"
    );
    assert_eq!(stmt("if .c {}"), "(if .c {})");
}

#[test]
fn an_if_chains_with_else_if() {
    assert_eq!(
        stmt("if .a { .x &= 1V } else if .b { .x &= 2V } else if .c {} else { .x &= 3V }"),
        "(if .a { (&= .x 1V) } else (if .b { (&= .x 2V) } else (if .c {} else { (&= .x 3V) })))"
    );
    // `else` on the next line continues the statement.
    assert_eq!(
        stmt("if .a {\n    .x &= 1V\n}\nelse {\n    .x &= 2V\n}"),
        "(if .a { (&= .x 1V) } else { (&= .x 2V) })"
    );
}

#[test]
fn an_if_holds_checks() {
    assert_eq!(
        stmt("if board(Environment).temperature > 85degC {\n    check .dielectric in Dielectric::{C0G, X7R}\n        else warning \"hot\"\n}"),
        "(if (> (field (call board Environment) temperature) 85degC) { (check (in .dielectric Dielectric::{C0G, X7R}) warning \"hot\") })"
    );
}

#[test]
fn an_if_that_gives_a_value_is_an_expression() {
    // In a fragment, an expression alone (page 11's example).
    assert_eq!(
        stmt("if .vin.voltage > 5V then 2 else 1"),
        "(if (> .vin.voltage 5V) 2 1)"
    );
    // As the left side of a relation: the else branch takes the rest of the expression, so the
    // value is written in parentheses.
    assert_eq!(
        stmt("(if .c then 2 else 1) <= .x"),
        "(<= (paren (if .c 2 1)) .x)"
    );
    assert_eq!(
        stmt("if .c then .a else .b"),
        "(if .c .a .b)"
    );
    // In a file, a value alone is not a statement.
    let (found, _) = in_module("if .c then 2 else 1");
    assert_eq!(
        found,
        ["expected a relation (`&=`, `==`, `<=`, `>=`, `?=`) or a join (`~`, `~>`) after this expression, found the end of the line"]
    );
    // An `if` value with no else.
    assert_eq!(
        errors("if .x > 1V then 2"),
        ["an if gives a value in both cases: add else"]
    );
}

#[test]
fn errors_of_ifs() {
    one_error(
        "if .c .x &= 1V",
        "expected `{` and the statements of the if, or `then` and its value, found `.`",
    );
    one_error(
        "if .c { .x &= 1V } else .x &= 2V",
        "expected `{` or `if` after `else`, found `.`",
    );
    one_error(
        "if .a {} else if .b .x &= 1V",
        "expected `{` and the statements of the if, or `then` and its value, found `.`",
    );
    let (errors, printed) = in_module("if { .x &= 1V }");
    assert_eq!(errors, ["expected the if's condition before its `{`"]);
    assert_eq!(
        printed,
        "(module M { (if <error> { (&= .x 1V) }); (decl .after: Voltage) })\n(module N {})"
    );
}

#[test]
fn an_error_inside_an_if_is_recovered_in_its_block() {
    let (errors, printed) =
        in_module("if .c {\n        .x = 1V\n        .y &= 2V\n    } else {\n        .z &= 3V\n    }");
    assert_eq!(
        errors,
        ["there is no '='; to say what .x may be write '&=', to say what it is write '=='"]
    );
    assert_eq!(
        printed,
        "(module M { (if .c { <error>; (&= .y 2V) } else { (&= .z 3V) }); (decl .after: Voltage) })\n(module N {})"
    );
}

// ---------------------------------------------------------------------------------------------
// match (page 11)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_match_holds_statements_by_variant() {
    assert_eq!(
        stmt("match .enable {\n    Enable::Tied => { .ic.en ~ .vin.pos }\n    Enable::External => {\n        .control: Pin\n        .ic.en ~ .control\n    }\n}"),
        "(match .enable (=> Enable::Tied { (~ .ic.en .vin.pos) }) (=> Enable::External { (decl .control: Pin); (~ .ic.en .control) }))"
    );
}

#[test]
fn a_matchs_arms_may_name_several_variants_and_be_separated_by_commas() {
    assert_eq!(
        stmt("match .d { Dielectric::{X5R, X7R} => { .x &= 1 }; Dielectric::C0G => {}; }"),
        "(match .d (=> Dielectric::{X5R, X7R} { (&= .x 1) }) (=> Dielectric::C0G {}))"
    );
    assert_eq!(
        stmt("match .d { V => {} }"),
        "(match .d (=> V {}))"
    );
    assert_eq!(stmt("match .d {}"), "(match .d )");
}

#[test]
fn a_match_that_gives_a_value_is_an_expression() {
    assert_eq!(
        stmt("match .dielectric {\n    Dielectric::C0G => 0%\n    Dielectric::{X5R, X7R} => 15%\n}"),
        "(match .dielectric (=> Dielectric::C0G 0%) (=> Dielectric::{X5R, X7R} 15%))"
    );
    assert_eq!(
        stmt("match .d { A => 1V; B => 2V } <= .x"),
        "(<= (match .d (=> A 1V) (=> B 2V)) .x)"
    );
    // Arms whose values are sets: a relation after the match says it is a value.
    assert_eq!(
        stmt("match .d { A => {.uart0}; B => {.twim0} } == .serial"),
        "(== (match .d (=> A {.uart0}) (=> B {.twim0})) .serial)"
    );
}

#[test]
fn errors_of_matches() {
    let (errors, printed) = in_module(
        "match .enable {\n        Enable::Tied { .x &= 1 }\n        Enable::External => {}\n    }",
    );
    assert_eq!(errors, ["expected `=>`, found `{`"]);
    assert_eq!(
        printed,
        "(module M { (match .enable (=> Enable::Tied {}) (=> Enable::External {})); (decl .after: Voltage) })\n(module N {})"
    );
    let (errors, printed) = in_module(
        "match .enable {\n        Enable::Tied => {}\n        Enable::External => .x &= 1\n    }",
    );
    assert_eq!(
        errors,
        ["an arm of a match that holds statements is a block: `V => { ... }`, or `V => {}` for nothing"]
    );
    assert_eq!(
        printed,
        "(module M { (match .enable (=> Enable::Tied {}) (=> Enable::External {})); (decl .after: Voltage) })\n(module N {})"
    );
    one_error(
        "match .enable",
        "expected `{` and the arms of the match, found the end of the line",
    );
}

// ---------------------------------------------------------------------------------------------
// for (page 10)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_for_states_rules_for_each_member() {
    assert_eq!(
        stmt("for e in ends(.bus) {\n    .r >= e.x\n    check e.y else error \"m\"\n}"),
        "(for e (call ends .bus) { (>= .r e.x); (check e.y error \"m\") })"
    );
    assert_eq!(
        stmt("for c in .input_cap { c.bias <= .vin.voltage }"),
        "(for c .input_cap { (<= c.bias .vin.voltage) })"
    );
    assert_eq!(
        stmt("for c in {.a, .b} {}"),
        "(for c {.a, .b} {})"
    );
}

#[test]
fn a_name_bound_by_for_may_not_be_a_statement_word() {
    let (found, printed) = in_module("for check in .caps { .x &= 1 }");
    assert_eq!(
        found,
        ["`check` begins a statement, so it cannot be a bound name; choose another name"]
    );
    assert_eq!(
        printed,
        "(module M { (for check .caps { (&= .x 1) }); (decl .after: Voltage) })\n(module N {})"
    );
    for word in ["if", "match", "for", "case", "unused", "accept", "pins", "dc"] {
        assert_eq!(
            errors(&format!("for {word} in .caps {{}}")),
            [format!(
                "`{word}` begins a statement, so it cannot be a bound name; choose another name"
            )],
        );
    }
}

#[test]
fn errors_of_fors() {
    one_error(
        "for .e in .caps {}",
        "expected a name for each member (`for e in ends(.bus) { ... }`), found `.`",
    );
    one_error(
        "for e of .caps {}",
        "expected `in` and the set (`for e in ends(.bus) { ... }`), found `of`",
    );
    one_error(
        "for e in .caps",
        "expected `{` and the rules for each member, found the end of the line",
    );
}

// ---------------------------------------------------------------------------------------------
// case (page 14) and unused (page 05)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_case_names_a_state_of_the_board() {
    assert_eq!(
        stmt("case backup {\n    .usb.on &= false\n}"),
        "(case backup { (&= .usb.on false) })"
    );
    assert_eq!(stmt("case x {}"), "(case x {})");
}

#[test]
fn errors_of_cases() {
    one_error(
        "case { .usb.on &= false }",
        "expected the case's name (`case backup { ... }`), found `{`",
    );
    one_error(
        "case backup .usb.on &= false",
        "expected `{` and the narrowings of the case, found `.`",
    );
}

#[test]
fn unused_names_what_stays_unused() {
    assert_eq!(stmt("unused .u.en"), "(unused .u.en)");
    assert_eq!(stmt("unused .u.en .u.gpio[3]"), "(unused .u.en .u.gpio[3])");
}

#[test]
fn errors_of_unused() {
    one_error(
        "unused",
        "expected the path of what stays unused (`unused .u.en`), found the end of the line",
    );
    one_error(
        "unused .a, .b",
        "expected another path, or the end of the statement, found `,`",
    );
}

// ---------------------------------------------------------------------------------------------
// In files
// ---------------------------------------------------------------------------------------------

#[test]
fn page_05s_example_parses() {
    assert_eq!(
        file("board Indicator {\n    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= \"3V3\" }\n    .led: Led { .current &= 5mA..15mA }\n    .r1: Resistor\n    .supply.pos ~> .r1 ~> .led ~> .supply.neg\n}\n"),
        "(board Indicator { (decl .supply: Rail { (&= .voltage (+/- 3.3V 5%)); (&= .pos.net \"3V3\") }); (decl .led: Led { (&= .current (.. 5mA 15mA)) }); (decl .r1: Resistor); (~> .supply.pos .r1 .led .supply.neg) })"
    );
}

#[test]
fn statements_separated_by_semicolons() {
    assert_eq!(
        file("module M { .a ~ .b; check .c else note \"n\"; unused .d; case k { .e &= 1 } }"),
        "(module M { (~ .a .b); (check .c note \"n\"); (unused .d); (case k { (&= .e 1) }) })"
    );
}

#[test]
fn every_error_of_a_file_of_statements_is_reported() {
    let src = r#"
module A {
    .a ~ .b ~ .c
    check .x <= 1V else "m"
    accept .r.limit
    if .c .x &= 1V
    for if in .s {}
    case { }
    unused
    .ok ~ .fine
}
module B { .x ~> .y }
"#;
    let (f, _) = parse_file(src);
    assert_eq!(
        file_errors(src),
        [
            "a join has two sides; join a third member in a join of its own",
            "write error, warning or note before the message",
            "give the reason for accepting it as text",
            "expected `{` and the statements of the if, or `then` and its value, found `.`",
            "`if` begins a statement, so it cannot be a bound name; choose another name",
            "expected the case's name (`case backup { ... }`), found `{`",
            "expected the path of what stays unused (`unused .u.en`), found the end of the line",
        ]
    );
    assert_eq!(
        print::file(&f),
        "(module A { <error>; <error>; <error>; <error>; (for if .s {}); <error>; <error>; (~ .ok .fine) })\n(module B { (~> .x .y) })"
    );
}
