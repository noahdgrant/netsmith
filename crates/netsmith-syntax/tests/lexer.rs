//! The lexer: numbers and units, ranges, text and interpolation, comments (pages 01, 09, 13).

use crate::common::{expr, token_line, tokens};
use netsmith_syntax::token::TokenKind;
use netsmith_syntax::units::{Prefix, Unit, UnitSpelling};
use netsmith_syntax::{CommentKind, lint_offs, parse_fragment};

fn unit_of(src: &str) -> Option<UnitSpelling> {
    let (tokens, diags) = netsmith_syntax::tokens(src);
    assert!(diags.is_empty(), "{src}: {diags:?}");
    match &tokens[0].kind {
        TokenKind::Number(n) => n.unit,
        other => panic!("{src} is not a number: {other:?}"),
    }
}

fn spelled(prefix: Option<Prefix>, unit: Unit) -> Option<UnitSpelling> {
    Some(UnitSpelling { prefix, unit })
}

fn lex_errors(src: &str) -> Vec<String> {
    tokens(src).1
}

#[test]
fn numbers_take_the_unit_written_after_them() {
    assert_eq!(unit_of("100nF"), spelled(Some(Prefix::Nano), Unit::Farad));
    assert_eq!(unit_of("3.3V"), spelled(None, Unit::Volt));
    assert_eq!(unit_of("10kohm"), spelled(Some(Prefix::Kilo), Unit::Ohm));
    assert_eq!(unit_of("85degC"), spelled(None, Unit::DegC));
    assert_eq!(unit_of("10K"), spelled(None, Unit::Kelvin));
    assert_eq!(unit_of("1.2MHz"), spelled(Some(Prefix::Mega), Unit::Hertz));
    assert_eq!(unit_of("5%"), spelled(None, Unit::Percent));
    assert_eq!(unit_of("20ppm"), spelled(None, Unit::Ppm));
    assert_eq!(unit_of("90deg"), spelled(None, Unit::Degree));
    assert_eq!(unit_of("4.7uH"), spelled(Some(Prefix::Micro), Unit::Henry));
    assert_eq!(unit_of("2.5ns"), spelled(Some(Prefix::Nano), Unit::Second));
    assert_eq!(unit_of("1.6mm"), spelled(Some(Prefix::Milli), Unit::Metre));
    assert_eq!(unit_of("5mA"), spelled(Some(Prefix::Milli), Unit::Ampere));
    assert_eq!(unit_of("2S"), spelled(None, Unit::Siemens));
    assert_eq!(unit_of("3J"), spelled(None, Unit::Joule));
    assert_eq!(unit_of("1C"), spelled(None, Unit::Coulomb));
    assert_eq!(unit_of("62.5mW"), spelled(Some(Prefix::Milli), Unit::Watt));
    assert_eq!(unit_of("10pF"), spelled(Some(Prefix::Pico), Unit::Farad));
    assert_eq!(unit_of("1fF"), spelled(Some(Prefix::Femto), Unit::Farad));
    assert_eq!(unit_of("2GHz"), spelled(Some(Prefix::Giga), Unit::Hertz));
    assert_eq!(unit_of("1THz"), spelled(Some(Prefix::Tera), Unit::Hertz));
    assert_eq!(unit_of("4"), None);
    assert_eq!(unit_of("0.15"), None);
}

#[test]
fn lowercase_m_is_milli_and_uppercase_m_is_mega() {
    assert_eq!(unit_of("1mohm"), spelled(Some(Prefix::Milli), Unit::Ohm));
    assert_eq!(unit_of("1Mohm"), spelled(Some(Prefix::Mega), Unit::Ohm));
    assert_eq!(unit_of("1m"), spelled(None, Unit::Metre));
}

#[test]
fn a_number_keeps_its_digits_as_written() {
    let (tokens, _) = netsmith_syntax::tokens("0.8473 3.30V");
    let digits: Vec<String> = tokens
        .iter()
        .filter_map(|t| match &t.kind {
            TokenKind::Number(n) => Some(n.digits.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(digits, ["0.8473", "3.30"]);
}

#[test]
fn a_sign_on_a_literal_belongs_to_the_number() {
    assert_eq!(expr("-40degC"), "-40degC");
    assert_eq!(expr("-40degC..125degC"), "(.. -40degC 125degC)");
    assert_eq!(expr("- 40degC"), "-40degC");
    assert_eq!(expr("-(40degC)"), "(neg (paren 40degC))");
    assert_eq!(expr(".a - 40degC"), "(- .a 40degC)");
}

#[test]
fn second_spellings_of_units_are_refused_with_the_one_to_write() {
    assert_eq!(lex_errors("10kΩ"), ["write 'ohm'"]);
    assert_eq!(unit_of_lenient("10kΩ"), spelled(Some(Prefix::Kilo), Unit::Ohm));
    assert_eq!(lex_errors("4.7µF"), ["write 'u'"]);
    assert_eq!(lex_errors("4.7μF"), ["write 'u'"]);
    assert_eq!(lex_errors("3.3V ± 5%"), ["write '+/-'"]);
    assert_eq!(lex_errors("Ω"), ["write 'ohm'"]);
    assert_eq!(lex_errors("85°C"), ["write 'degC'"]);
}

fn unit_of_lenient(src: &str) -> Option<UnitSpelling> {
    match &netsmith_syntax::tokens(src).0[0].kind {
        TokenKind::Number(n) => n.unit,
        _ => None,
    }
}

#[test]
fn unknown_units_and_prefixes_are_refused() {
    assert_eq!(lex_errors("3parsec"), ["unknown unit 'parsec'"]);
    assert_eq!(lex_errors("5mdegC"), ["degC takes no prefix"]);
    assert_eq!(lex_errors("5k%"), ["% takes no prefix"]);
    assert_eq!(lex_errors("5uppm"), ["ppm takes no prefix"]);
    assert_eq!(
        lex_errors("10k"),
        ["`10k` has no unit: write the unit after the prefix, as in 10kohm"]
    );
    assert_eq!(
        lex_errors("5e3"),
        ["there is no exponent form: write a prefix with the unit (5e3 is 5k)"]
    );
    assert_eq!(
        lex_errors("0x1A"),
        ["there is no hex form: write the number in decimal"]
    );
}

#[test]
fn a_space_between_a_number_and_its_unit_is_refused() {
    assert_eq!(
        lex_errors("3.3 V"),
        ["write the unit right after the number: 3.3V"]
    );
    assert_eq!(
        lex_errors("10 kohm"),
        ["write the unit right after the number: 10kohm"]
    );
    // The two are read as one number, so the parser goes on.
    let (_, diags) = parse_fragment(".v &= 3.3 V");
    assert_eq!(diags.len(), 1);
    // A group's `x` is not a unit.
    assert_eq!(token_line("4 x Capacitor"), "4 x Capacitor");
}

#[test]
fn outside_text_and_comments_the_source_is_ascii() {
    assert_eq!(
        lex_errors(".a → .b"),
        ["`→` is not ASCII: outside text and comments, write ASCII only"]
    );
    assert!(lex_errors("\"10 kΩ, ±5 %, → µ\" // Ω µ ±").is_empty());
}

#[test]
fn ranges_lex_with_their_ends() {
    assert_eq!(token_line("0.4V..1.2V"), "0.4V .. 1.2V");
    assert_eq!(token_line("2mA..3mA"), "2mA .. 3mA");
    assert_eq!(token_line("1..8"), "1 .. 8");
    assert_eq!(token_line("..250mV"), ".. 250mV");
    assert_eq!(token_line("1.8V.."), "1.8V ..");
    // Spacing never changes meaning: `0A...x` is `0A .. .x`.
    assert_eq!(token_line("0A...x"), "0A .. . x");
    assert_eq!(token_line("0A .. .x"), "0A .. . x");
}

#[test]
fn operators_and_punctuation() {
    assert_eq!(
        token_line("&= ?= == != <= >= < > = => ~ ~> +/- + - * / ^ :: : , ; . .."),
        "&= ?= == != <= >= < > = => ~ ~> +/- + - * / ^ :: : , ; . .."
    );
    assert_eq!(token_line("V/s"), "V / s");
    assert_eq!(token_line("m^2"), "m ^ 2");
    assert_eq!(token_line(".'1'"), ". '1'");
    assert_eq!(token_line("Color::Red"), "Color :: Red");
}

#[test]
fn operators_that_do_not_exist_say_what_to_write() {
    assert_eq!(
        lex_errors("a & b"),
        ["there is no `&`: write `and`, or `&=` for a narrowing"]
    );
    assert_eq!(lex_errors("!a"), ["there is no `!`: write `not`"]);
    assert_eq!(
        lex_errors("#[kind(capacitor)]"),
        ["the language has no attributes: write .kind ?= PartKind::Capacitor"]
    );
    assert_eq!(
        lex_errors("#[kind(linear_regulator)]"),
        ["the language has no attributes: write .kind ?= PartKind::LinearRegulator"]
    );
    assert_eq!(
        lex_errors("#[role(bias)]"),
        ["the language has no attributes: what the tools read is a built-in member, such as `.kind ?= PartKind::Capacitor`"]
    );
}

#[test]
fn text_takes_its_escapes() {
    assert_eq!(
        token_line(r#""a \"b\" \\ \n \t""#),
        "\"a \"b\" \\ \n \t\""
    );
    assert_eq!(
        lex_errors(r#""a \q""#),
        ["unknown escape `\\q`: the escapes are \\\", \\\\, \\n and \\t"]
    );
}

#[test]
fn text_holds_expressions_in_braces() {
    assert_eq!(
        token_line(r#""{self} is rated {.temp_min}..{.temp_max}""#),
        "\"{self} is rated {. temp_min}..{. temp_max}\""
    );
    assert_eq!(token_line(r#""{{literal}} {.x}""#), "\"{literal} {. x}\"");
    // Inside braces is an expression, text included (page 09, 4.5.5).
    assert_eq!(
        token_line(r#""{.qualification else "not stated"}""#),
        "\"{. qualification else \"not stated\"}\""
    );
    // A set in braces inside the braces.
    assert_eq!(
        token_line(r#""{count({.a, .b})}""#),
        "\"{count ( { . a , . b } )}\""
    );
}

#[test]
fn an_unclosed_brace_in_text_names_its_column() {
    assert_eq!(
        lex_errors(r#""rated {.temp_max""#),
        ["the message opens { at column 7 and does not close it"]
    );
    assert_eq!(
        lex_errors("\"a }\""),
        ["a `}` in text is written `}}`"]
    );
}

#[test]
fn a_text_ends_on_its_line() {
    assert_eq!(
        lex_errors("\"open\n.x &= 1V"),
        ["this text is not closed: a text value ends with `\"` on its line"]
    );
}

#[test]
fn comments_are_kept_and_doc_comments_are_tokens() {
    let src = "//! The file.\n/// A doc.\n// plain\n//// four slashes\n.x: Voltage /// trailing\n";
    let (words, errors) = tokens(src);
    assert!(errors.is_empty());
    assert_eq!(
        words,
        ["//!The file.", "NL", "///A doc.", "NL", ".", "x", ":", "Voltage", "NL"]
    );
    let (f, _) = parse_fragment(src);
    let kinds: Vec<(CommentKind, &str)> = f
        .comments
        .iter()
        .map(|c| (c.kind, c.text.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (CommentKind::FileDoc, "The file."),
            (CommentKind::Doc, "A doc."),
            (CommentKind::Line, "plain"),
            (CommentKind::Line, "// four slashes"),
            (CommentKind::Line, "/ trailing"),
        ]
    );
}

#[test]
fn lint_comments_are_retrievable() {
    let src = ".x: Voltage\n.MaxVoltage: Voltage  // lint: off naming, unused-import\n// lint: off doc\n// lint: offset\n";
    let (f, _) = parse_fragment(src);
    let offs = lint_offs(&f.comments);
    assert_eq!(offs.len(), 2);
    assert_eq!(offs[0].line, 2);
    assert_eq!(offs[0].rules, ["naming", "unused-import"]);
    assert_eq!(offs[1].line, 3);
    assert_eq!(offs[1].rules, ["doc"]);
}

#[test]
fn every_token_has_its_span() {
    let src = ".supply.pos ~> .r1";
    let (tokens, _) = netsmith_syntax::tokens(src);
    let texts: Vec<&str> = tokens.iter().map(|t| t.span.text(src)).collect();
    assert_eq!(texts, [".", "supply", ".", "pos", "~>", ".", "r1", ""]);
    assert!(tokens[4].space_before);
    assert!(!tokens[2].space_before);
}
