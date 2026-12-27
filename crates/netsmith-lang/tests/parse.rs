//! The physical file's statements and values: what each parses to, how it prints back, and the
//! errors.

use netsmith_lang::ast::*;
use netsmith_lang::parse;

fn names(idents: &[Ident]) -> Vec<&str> {
    idents.iter().map(|i| i.name.as_str()).collect()
}

/// Parse `physical for T { .x &= <expr> }` and return the right-hand side.
fn expr(src: &str) -> Expr {
    let file = parse(&format!("physical for T {{\n    .x &= {src}\n}}\n")).unwrap();
    match file.physicals[0].items[0].clone() {
        Item::Constraint(c) => c.rhs,
        other => panic!("expected a constraint, got {other:?}"),
    }
}

/// Canonical text of an expression after a parse.
fn canon(src: &str) -> String {
    expr(src).to_source()
}

fn err(src: &str) -> (String, usize, usize) {
    let e = parse(src).unwrap_err();
    let (line, col) = e.line_col(src);
    (e.message, line, col)
}

#[test]
fn units_tolerances_and_ranges() {
    assert_eq!(canon("5V +/- 5%"), "5V +/- 5%");
    assert_eq!(canon("5V ± 5%"), "5V +/- 5%");
    assert_eq!(canon("1.8V..2.2V"), "1.8V..2.2V");
    assert_eq!(canon("1kohm +/- 1%"), "1kohm +/- 1%");
    assert_eq!(canon("0x1A"), "0x1A");
}

#[test]
fn a_range_may_have_values_at_its_ends_and_prints_back_so() {
    // The grammar always read an expression at each end (ADR 0066 gives the meaning).
    let Expr::Range { lo, hi, .. } = expr("0A .. .max_supply_current") else {
        panic!("range")
    };
    assert!(matches!(lo.as_deref(), Some(Expr::Number(..))));
    assert!(matches!(hi.as_deref(), Some(Expr::Path(..))));
    // The printer puts a space where a path with a leading dot follows `..`, so the text is
    // not read as `...`, and the printed text parses to the same tree.
    assert_eq!(
        canon("0A..  .max_supply_current"),
        "0A.. .max_supply_current"
    );
    assert_eq!(canon(".min..max"), ".min..max");
    assert_eq!(canon(".lo .. .hi - 1uA"), ".lo.. .hi - 1uA");
    for src in [
        "0A.. .max_supply_current",
        ".lo.. .hi - 1uA",
        "(.a..  .b) * 2",
    ] {
        let once = canon(src);
        assert_eq!(canon(&once), once, "{src}");
    }
    // Inside parentheses an end may wrap to the next line after `..`; outside them a line
    // that ends at `..` leaves the end open (see `a_range_may_have_an_open_end`).
    assert_eq!(canon("(0A..\n    .max)"), "(0A.. .max)");
    // A range is still the loosest operator: arithmetic binds inside each end.
    let Expr::Range { hi, .. } = expr("0A .. .a + .b") else {
        panic!("range")
    };
    assert!(matches!(hi.as_deref(), Some(Expr::Binary { op: BinOp::Add, .. })));
}

#[test]
fn a_range_may_have_an_open_end() {
    let Expr::Range { lo, hi, .. } = expr("1.6mm..") else {
        panic!("range")
    };
    assert!(matches!(lo.as_deref(), Some(Expr::Number(..))) && hi.is_none());
    let Expr::Range { lo, hi, .. } = expr("..5mm") else {
        panic!("range")
    };
    assert!(lo.is_none() && matches!(hi.as_deref(), Some(Expr::Number(..))));
    // The ends print back as written, and the printed text parses to the same tree.
    for (src, shown) in [
        ("1.6mm..", "1.6mm.."),
        ("..5mm", "..5mm"),
        ("..  .max", ".. .max"),
        (".min..", ".min.."),
        ("-1V..", "-1V.."),
        ("..-1V", "..-1V"),
        ("1V +/- 5%..", "1V +/- 5%.."),
        ("(1mm..) + 1mm", "(1mm..) + 1mm"),
    ] {
        assert_eq!(canon(src), shown, "{src}");
        assert_eq!(canon(shown), shown, "{src}");
    }
    // A line that ends at `..` ends the range: the next line is the next statement.
    let source = "physical for B {\n    .a &= 1mm..\n    .b &= ..2mm\n}\n";
    let file = parse(source).expect("parses");
    assert_eq!(file.to_source(), source);
}

#[test]
fn precedence() {
    // `+` binds looser than `*`.
    let Expr::Binary {
        op: BinOp::Add,
        rhs,
        ..
    } = expr("a + b * c")
    else {
        panic!("add")
    };
    assert!(matches!(*rhs, Expr::Binary { op: BinOp::Mul, .. }));
    // The tolerance applies to the whole sum.
    let Expr::Tolerance { center, .. } = expr("a + b +/- 1%") else {
        panic!("tolerance")
    };
    assert!(matches!(*center, Expr::Binary { op: BinOp::Add, .. }));
    // A range is the loosest of all.
    let Expr::Range { lo, .. } = expr("1V +/- 5%..2V") else {
        panic!("range")
    };
    assert!(matches!(lo.as_deref(), Some(Expr::Tolerance { .. })));
    assert!(matches!(expr("-x"), Expr::Neg(..)));
    // Subtraction is left-associative: (a - b) - c.
    let Expr::Binary { lhs, .. } = expr("a - b - c") else {
        panic!("sub")
    };
    assert!(matches!(*lhs, Expr::Binary { op: BinOp::Sub, .. }));
}

#[test]
fn names_with_and_without_a_leading_dot() {
    let Expr::Path(local) = expr(".supply.voltage") else {
        panic!()
    };
    let Expr::Path(outer) = expr("supply.voltage") else {
        panic!()
    };
    assert!(local.leading_dot && !outer.leading_dot);
    assert_eq!(names(&local.segments), names(&outer.segments));
}

#[test]
fn statements_wrap_after_operators_and_inside_parentheses() {
    let wrapped =
        "physical for T {\n    .a &=\n        .b +\n        .c\n    .x == (1mm -\n        2mm)\n}\n";
    let flat = "physical for T {\n    .a &= .b + .c\n    .x == (1mm - 2mm)\n}\n";
    assert_eq!(
        parse(wrapped).unwrap().to_source(),
        parse(flat).unwrap().to_source()
    );
}

#[test]
fn semicolons_separate_statements_on_one_line() {
    let file = parse("physical for T { .a: R; .b: R }").unwrap();
    assert_eq!(file.physicals[0].items.len(), 2);
}

#[test]
fn comments_are_ignored() {
    let with = "// top\nphysical for T { // here\n    .a: R // there\n    // alone\n    .b: R\n}\n";
    let without = "physical for T {\n    .a: R\n    .b: R\n}\n";
    assert_eq!(
        parse(with).unwrap().to_source(),
        parse(without).unwrap().to_source()
    );
}

#[test]
fn comparison_operators() {
    let file =
        parse("physical for T {\n    .a >= 1mm\n    .b <= 2mm\n    .c == 3mm\n    .e &= 5mm\n}\n").unwrap();
    let ops: Vec<_> = file.physicals[0]
        .items
        .iter()
        .map(|i| match i {
            Item::Constraint(c) => c.op,
            _ => panic!(),
        })
        .collect();
    assert_eq!(ops, [CmpOp::Ge, CmpOp::Le, CmpOp::EqEq, CmpOp::Narrow]);
}

#[test]
fn a_default_is_its_own_operator_and_prints_back_as_written() {
    let src = "enclosure M {\n    .w: Length\n    .name: String\n    .w ?= 1.2mm +/- 5%\n    .name ?= \"x\"\n    .a ?= .b * 2\n    .c ?= 1mm..2mm\n}\n";
    let file = parse(src).unwrap();
    let ops: Vec<_> = file.definitions[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Constraint(c) => Some(c.op),
            _ => None,
        })
        .collect();
    assert_eq!(ops, [CmpOp::Default; 4]);
    assert_eq!(file.to_source(), src);
    // `?=` and `&=` are different statements: neither prints as the other.
    assert!(!file.to_source().contains("&="));
}

#[test]
fn a_default_needs_a_value_and_the_statement_error_lists_the_operator() {
    let err = parse("physical for T {\n    .a ?=\n}\n").unwrap_err();
    assert!(err.message.contains("expected"), "{}", err.message);
    // The message for a statement that is not one lists `?=` among the operators.
    let err = parse("physical for T {\n    .a 5\n}\n").unwrap_err();
    assert!(err.message.contains("`?=`"), "{}", err.message);
}

#[test]
fn nested_decls_and_qualified_types() {
    let src = "physical for T {\n    .a: std::Thing {\n        .b: Inner {\n            .c &= 1V\n        }\n    }\n}\n";
    assert_eq!(parse(src).unwrap().to_source(), src);
}

#[test]
fn errors_say_where_and_what() {
    let (msg, line, col) = err("physical for T {\n    .a: R\n");
    assert!(msg.contains("never closed"), "{msg}");
    assert_eq!((line, col), (1, 16));

    let (msg, line, col) = err("physical for T {\n    .x &=\n}\n");
    assert!(msg.contains("expected a value, found `}`"), "{msg}");
    assert_eq!((line, col), (3, 1));

    let (msg, line, _) = err("physical for T {\n    5V\n}\n");
    assert!(msg.contains("expected `:`"), "{msg}");
    assert_eq!(line, 2);

    let (msg, ..) = err("physical for T { .a: R .b: R }");
    assert!(msg.contains("end of line or `;`"), "{msg}");

    let (msg, ..) = err("physical for T {\n    .x == \"abc\n}\n");
    assert!(msg.contains("string is never closed"), "{msg}");

    let (msg, ..) = err("fn main() {}");
    assert!(msg.contains("expected `import`, `enclosure`"), "{msg}");
    // A circuit definition is not a physical file's.
    let (msg, ..) = err("board B {}");
    assert!(msg.contains("expected `import`, `enclosure` or `physical for`"), "{msg}");

    let (msg, ..) = err("physical for T {\n    (.a) : R\n}\n");
    assert!(msg.contains("expected a name before `:`"), "{msg}");
}

#[test]
fn rendered_errors_underline_the_source() {
    let src = "physical for T {\n    .x &=\n}\n";
    let e = parse(src).unwrap_err();
    let text = e.render("led.nsm", src);
    assert!(text.contains("--> led.nsm:3:1"), "{text}");
    assert!(text.contains("3 | }"), "{text}");
    assert!(text.contains("^"), "{text}");
}

#[test]
fn an_empty_file_has_nothing_in_it() {
    let file = parse("  \n// only a comment\n").unwrap();
    assert!(file.imports.is_empty() && file.definitions.is_empty() && file.physicals.is_empty());
}

#[test]
fn a_dot_after_a_space_starts_a_new_name_instead_of_continuing_the_path() {
    // `.a .b` is two names, not the path `a.b`.
    let (msg, ..) = err("physical for T {\n    .x == .a .b\n}\n");
    assert!(msg.contains("end of line or `;`"), "{msg}");
    let file = parse("physical for T {\n    .x == .a.b\n}\n").unwrap();
    let Item::Constraint(c) = &file.physicals[0].items[0] else {
        panic!()
    };
    let Expr::Path(p) = &c.rhs else { panic!() };
    assert_eq!(names(&p.segments), ["a", "b"]);
}

#[test]
fn there_is_no_plain_equals() {
    for src in [
        "physical for T {\n    .x = 5V\n}\n",
        "physical for T {\n    .x = .a.b * 2\n}\n",
    ] {
        let (msg, line, col) = err(src);
        assert_eq!(
            msg,
            "there is no `=`: use `&=` to narrow a value, or `==` for an equation that must hold",
        );
        assert_eq!((line, col), (2, 8), "{src}");
    }
}

#[test]
fn a_circuit_statement_is_not_a_physical_files() {
    // A join, a `dc` element and a load after `at` are the circuit's: the parser stops at them.
    for (src, found) in [
        ("physical for T {\n    .a ~ .b\n}\n", "unexpected character `~`"),
        ("physical for T {\n    .a.x &= 1mm at 2mA\n}\n", "found `at`"),
        ("physical for T {\n    .c: 2 x Capacitor\n}\n", "expected a type name, found `2`"),
        ("physical for T {\n    .x &= min(.a)\n}\n", "found `(`"),
    ] {
        let (msg, line, _) = err(src);
        assert!(msg.contains(found), "{src}: {msg}");
        assert_eq!(line, 2, "{src}");
    }
}
