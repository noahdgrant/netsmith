//! Page 01's value algebra (WP2): the rows of its rules table that `units` and `consts` decide,
//! the worked examples of 4.2 and 4.4, the dimensions of 11 4.2.3, and how `display` prints.

use netsmith_semantics::consts::{self, Const, ConstRange, eval, eval_const};
use netsmith_semantics::display;
use netsmith_semantics::ir::{Count, Program, Ty, Value};
use netsmith_semantics::units::{self, Dim, QTy, TempKind};
use netsmith_syntax::ast::{
    Block, ElseBranch, EnumMemberKind, Expr, FragmentEntry, ItemKind, PinFact, Stmt, StmtKind,
    Type, TypeKind,
};

use crate::common::{fragment, proof, spec_dir};

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

/// The expression of a fragment that is one expression alone.
fn expr(src: &str) -> Expr {
    let (frag, errors) = netsmith_syntax::parse_fragment(src);
    assert!(errors.is_empty(), "{src}: {errors:?}");
    match frag.entries.into_iter().next() {
        Some(FragmentEntry::Stmt(Stmt {
            kind: StmtKind::Expr(e),
            ..
        })) => e,
        other => panic!("{src} is not an expression: {other:?}"),
    }
}

/// The type of a fragment that is one declaration, `.tau: ohm*F`.
fn decl_type(src: &str) -> Type {
    let (frag, errors) = netsmith_syntax::parse_fragment(src);
    assert!(errors.is_empty(), "{src}: {errors:?}");
    match frag.entries.into_iter().next() {
        Some(FragmentEntry::Stmt(Stmt {
            kind: StmtKind::Decl(d),
            ..
        })) => d.ty,
        other => panic!("{src} is not a declaration: {other:?}"),
    }
}

fn unit_type(src: &str) -> Result<QTy, units::Refusal> {
    match decl_type(src).kind {
        TypeKind::Unit(u) => units::unit_expr(&u),
        other => panic!("{src} has no unit expression: {other:?}"),
    }
}

/// The constant of `src`, which must be one.
fn konst(src: &str) -> Const {
    match eval(&expr(src)) {
        Ok(Some(c)) => c,
        other => panic!("{src} is not a constant: {other:?}"),
    }
}

/// The range and type of the quantity `src`.
fn quantity(src: &str) -> (ConstRange, QTy) {
    konst(src)
        .as_quantity()
        .unwrap_or_else(|| panic!("{src} is not a quantity"))
}

/// The error of `src`: its message and rule.
fn refused(src: &str) -> (String, &'static str) {
    match eval_const(&expr(src)) {
        Err(e) => (e.message, e.rule),
        Ok(v) => panic!("{src} is not refused: {v:?}"),
    }
}

fn close(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
        (None, None) => true,
        _ => false,
    }
}

#[track_caller]
fn assert_range(src: &str, lo: Option<f64>, hi: Option<f64>, q: QTy) {
    let (r, t) = quantity(src);
    assert_eq!(t, q, "{src}");
    assert!(
        close(r.lo, lo) && close(r.hi, hi),
        "{src} is {r:?}, not {lo:?}..{hi:?}"
    );
}

fn named(name: &str) -> QTy {
    units::named_type(name).unwrap_or_else(|| panic!("{name} is a type"))
}

// ---------------------------------------------------------------------------------------------
// The rows of 01 4.5
// ---------------------------------------------------------------------------------------------

#[test]
fn the_low_end_is_above_the_high_end() {
    assert_eq!(
        refused("3V..1V"),
        (
            "the low end of the range is above the high end: 3V..1V".to_string(),
            consts::RULE_LOW_ABOVE_HIGH
        )
    );
}

#[test]
fn a_tolerance_below_zero_can_put_the_low_end_above_the_high_end() {
    // Review 2, finding 15: `x +/- t` is `x - t .. x + t` (01 2).
    assert_eq!(
        refused("1V +/- -1V"),
        (
            "the low end of the range is above the high end: 2V..0V".to_string(),
            consts::RULE_LOW_ABOVE_HIGH
        )
    );
    assert_eq!(refused("5V +/- -10%").1, consts::RULE_LOW_ABOVE_HIGH);
    // A tolerance below zero on a wide enough range narrows it.
    let v = named("Voltage");
    assert_range("(1V..5V) +/- -1V", Some(2.0), Some(4.0), v);
    // A tolerance in a Number moves each end by its own size, so a negative value widens too.
    assert_range("-5V +/- 10%", Some(-5.5), Some(-4.5), v);
    assert_range("(-1V..2V) +/- 10%", Some(-1.1), Some(2.2), v);
}

#[test]
fn a_curve_point_with_an_open_end() {
    // Review 2, finding 16: a point is a number (01 4.2 rule 4).
    let checked = fragment(
        "module M {\n    .m: Voltage over Temperature\n    .m &= steps { (70degC..): 5.5V }\n}\n",
    );
    let found: Vec<(String, &str)> = checked
        .diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect();
    assert_eq!(
        found,
        vec![(
            "a curve's point is a number, and `(70degC..)` has no high end".to_string(),
            consts::RULE_OPEN_END
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn a_sum_of_two_dimensions() {
    assert_eq!(
        refused("3V + 2mA"),
        (
            "a Voltage and a Current cannot be added".to_string(),
            units::RULE_ADD_DIMENSIONS
        )
    );
}

#[test]
fn a_tolerance_in_degc() {
    assert_eq!(
        refused("85degC +/- 5degC"),
        (
            "a tolerance is a difference of temperatures: write it in kelvin (85degC +/- 5K)"
                .to_string(),
            consts::RULE_TOLERANCE_DEGC
        )
    );
}

#[test]
fn a_sum_of_two_temperatures() {
    assert_eq!(
        refused("10degC + 20degC"),
        (
            "cannot add two temperatures; a temperature plus a difference (in K) is a temperature"
                .to_string(),
            units::RULE_ADD_TEMPERATURES
        )
    );
}

#[test]
fn a_unit_expression_for_a_dimension_with_a_name() {
    let e = unit_type(".tau: ohm*F").unwrap_err();
    assert_eq!(e.message, "ohm*F is a Time: write Time");
    assert_eq!(e.rule, units::RULE_UNIT_EXPR_NAMED);
}

#[test]
fn a_tolerance_on_a_range_with_an_open_end() {
    assert_eq!(
        refused("(100ohm..) +/- 5%"),
        (
            "cannot give a tolerance to a range with an open end".to_string(),
            consts::RULE_TOLERANCE_OPEN_END
        )
    );
}

#[test]
fn a_divisor_whose_range_includes_zero() {
    assert_eq!(
        refused("1V / (0A..1A)"),
        (
            "the divisor 0A..1A includes zero".to_string(),
            consts::RULE_DIVISOR_ZERO
        )
    );
}

#[test]
fn a_divisor_that_includes_zero_is_refused_beside_a_member() {
    let e = eval_const(&expr(".x / (..1A)")).unwrap_err();
    assert_eq!(e.message, "the divisor ..1A includes zero");
}

// ---------------------------------------------------------------------------------------------
// Messages with no row, awaiting the owner's review
// ---------------------------------------------------------------------------------------------

#[test]
fn messages_awaiting_review() {
    let v = QTy::of(Dim::VOLT);
    let a = QTy::of(Dim::AMPERE);
    let cases: Vec<(String, &str)> = vec![
        (
            refused("3V - 2mA").0,
            "a Current cannot be subtracted from a Voltage",
        ),
        (refused("3V + 2").0, "a Voltage and a Number cannot be added"),
        (
            refused("1V..2A").0,
            "the ends of a range have one type: a Voltage and a Current",
        ),
        (
            refused("85degC +/- 5%").0,
            "a tolerance on a temperature is a difference, not a Number: write it in kelvin, as in 85degC +/- 5K",
        ),
        (
            refused("3V +/- 5mA").0,
            "a tolerance on a Voltage is in V or a Number, and this is A",
        ),
        (
            refused("-(25degC)").0,
            "a temperature has no negative: write the sign on the number (-40degC), or negate a difference",
        ),
        (
            refused("5K - 25degC").0,
            "cannot subtract a temperature from a difference; a temperature minus a temperature is a difference",
        ),
        (
            refused("ln(2V)").0,
            "`ln` takes a Number, and this is a Voltage",
        ),
        (
            units::compare(v, a).unwrap_err().message,
            "cannot compare V and A",
        ),
        (
            units::compare(QTy::TEMPERATURE, QTy::TEMPERATURE_DIFFERENCE)
                .unwrap_err()
                .message,
            "cannot compare a Temperature and a TemperatureDifference",
        ),
        (
            unit_type(".slew: mV/s").unwrap_err().message,
            "a unit in a type takes no prefix: write V, not mV",
        ),
        (
            unit_type(".slew: parsec/s").unwrap_err().message,
            "unknown unit 'parsec'",
        ),
        (
            unit_type(".theta: degC/W").unwrap_err().message,
            "in a unit expression the temperature is a difference: write K, not degC",
        ),
        (
            unit_type(".ratio: V/V").unwrap_err().message,
            "V/V is a Number: write Number",
        ),
        (
            unit_type(".rise: W*K/W").unwrap_err().message,
            "W*K/W is a TemperatureDifference: write TemperatureDifference",
        ),
    ];
    for (got, want) in cases {
        assert_eq!(got, want);
    }
}

// ---------------------------------------------------------------------------------------------
// The worked examples of 4.2 and 4.4, and the rest of page 01's arithmetic
// ---------------------------------------------------------------------------------------------

#[test]
fn arithmetic_keeps_an_end_open() {
    let v = named("Voltage");
    assert_range("(1V..) + 2V", Some(3.0), None, v);
    assert_range("6V - (1V..)", None, Some(5.0), v);
    assert_range("..5mm", None, Some(0.005), named("Length"));
    assert_range("0.15mm..", Some(0.00015), None, named("Length"));
    assert_eq!(display::range(&quantity("(1V..) + 2V").0, v), "3V..");
    assert_eq!(display::range(&quantity("6V - (1V..)").0, v), "..5V");
}

#[test]
fn zero_times_an_open_end_is_zero() {
    let (r, q) = quantity("0V * (1A..)");
    assert_eq!(r, ConstRange::single(0.0));
    assert_eq!(q, named("Power"));
    assert_eq!(display::range(&r, q), "0W");
    assert_range("(0V..1V) * (1A..)", Some(0.0), None, named("Power"));
}

#[test]
fn celsius_is_kelvin_offset() {
    let t = named("Temperature");
    assert_range("-40degC..125degC", Some(233.15), Some(398.15), t);
    assert_range("0degC", Some(273.15), Some(273.15), t);
    assert_eq!(
        display::range(&quantity("-40degC..125degC").0, t),
        "233.15K..398.15K (-40degC..125degC)"
    );
}

#[test]
fn a_temperature_plus_a_difference_is_a_temperature() {
    let t = named("Temperature");
    assert_range("85degC +/- 5K", Some(353.15), Some(363.15), t);
    let (r, q) = quantity("85degC +/- 5K");
    assert_eq!(display::literal(&r, q), "80degC..90degC");
    assert_range("25degC + 10K", Some(308.15), Some(308.15), t);
    assert_range("25degC - 10K", Some(288.15), Some(288.15), t);
    assert_range("10K + 25degC", Some(308.15), Some(308.15), t);
}

#[test]
fn the_kinds_of_temperature_stay_apart() {
    let d = named("TemperatureDifference");
    assert_eq!(d, QTy::TEMPERATURE_DIFFERENCE);
    // A `K` literal is a difference (open question 5).
    assert_range("10K", Some(10.0), Some(10.0), d);
    assert_range("85degC - 25degC", Some(60.0), Some(60.0), d);
    assert_range("10K + 5K", Some(15.0), Some(15.0), d);
    assert_range("10K * 2", Some(20.0), Some(20.0), d);
    assert_range("10K / 2", Some(5.0), Some(5.0), d);
    assert_range("10K +/- 10%", Some(9.0), Some(11.0), d);
    // In a product or a quotient the temperature is a difference.
    assert_eq!(
        units::mul(QTy::TEMPERATURE, QTy::NUMBER),
        QTy::TEMPERATURE_DIFFERENCE
    );
    let tc = unit_type(".tc: ppm/K").unwrap();
    assert_eq!(units::mul(tc, QTy::TEMPERATURE_DIFFERENCE), QTy::NUMBER);
    assert_eq!(
        units::div(QTy::TEMPERATURE_DIFFERENCE, named("Power")).temp,
        TempKind::None
    );
    assert_eq!(display::range(&quantity("10K").0, d), "10K");
    assert_eq!(display::range(&quantity("25degC").0, named("Temperature")), "298.15K (25degC)");
}

#[test]
fn tolerances() {
    let v = named("Voltage");
    assert_range("3.3V +/- 5%", Some(3.135), Some(3.465), v);
    assert_eq!(display::range(&quantity("3.3V +/- 5%").0, v), "3.135V..3.465V");
    assert_range("100ohm +/- 5ohm", Some(95.0), Some(105.0), named("Resistance"));
    assert_range("12V +/- 5%", Some(11.4), Some(12.6), v);
}

#[test]
fn literals_in_si_units() {
    let cases = [
        ("3.3V", 3.3, "Voltage"),
        ("10kohm", 1e4, "Resistance"),
        ("100nF", 1e-7, "Capacitance"),
        ("4.7uH", 4.7e-6, "Inductance"),
        ("5mA", 5e-3, "Current"),
        ("2.5ns", 2.5e-9, "Time"),
        ("1.6mm", 1.6e-3, "Length"),
        ("20MHz", 2e7, "Frequency"),
        ("1mohm", 1e-3, "Resistance"),
        ("1Mohm", 1e6, "Resistance"),
        ("5%", 0.05, "Number"),
        ("20ppm", 2e-5, "Number"),
        ("4", 4.0, "Number"),
        ("2S", 2.0, "Conductance"),
        ("1W", 1.0, "Power"),
        ("3C", 3.0, "Charge"),
        ("3J", 3.0, "Energy"),
    ];
    for (src, x, ty) in cases {
        assert_range(src, Some(x), Some(x), named(ty));
    }
}

#[test]
fn products_make_new_dimensions() {
    assert_eq!(quantity("2mA * 1kohm").1, named("Voltage"));
    assert_eq!(quantity("1kohm * 1uF").1, named("Time"));
    assert_eq!(quantity("1V * 1A").1, named("Power"));
    assert_eq!(quantity("1 / 1s").1, named("Frequency"));
    assert_eq!(quantity("1W * 1s").1, named("Energy"));
    assert_eq!(quantity("1F * 1V").1, named("Charge"));
    assert_eq!(quantity("1 / 1ohm").1, named("Conductance"));
    assert_range("2V / (1A..2A)", Some(1.0), Some(2.0), named("Resistance"));
    assert_range("-(1V..2V)", Some(-2.0), Some(-1.0), named("Voltage"));
}

#[test]
fn an_end_that_is_a_range_counts_at_its_widest() {
    assert_range("(1V..2V)..(3V..4V)", Some(1.0), Some(4.0), named("Voltage"));
}

#[test]
fn what_is_not_a_constant() {
    for src in [".x", "0A .. .max_current", ".x +/- 1%", "1V < 2V", "\"a{.x}\""] {
        assert_eq!(eval_const(&expr(src)), Ok(None), "{src}");
    }
    assert_eq!(eval_const(&expr("true")), Ok(Some(Value::Bool(true))));
    assert_eq!(eval_const(&expr("not true or false")), Ok(Some(Value::Bool(false))));
    assert_eq!(
        eval_const(&expr("\"SOT-23-5\"")),
        Ok(Some(Value::Text("SOT-23-5".to_string())))
    );
}

#[test]
fn a_curve_of_constants() {
    let c = konst("steps { 70degC: 5.5V, 85degC: 4.2V }");
    assert_eq!(
        c.ty,
        Ty::Curve {
            y: Box::new(Ty::Quantity(named("Voltage"))),
            x: named("Temperature")
        }
    );
    assert_eq!(
        display::value(&Program::default(), &c.value, &c.ty),
        "steps { 70degC: 5.5V, 85degC: 4.2V }"
    );
}

// ---------------------------------------------------------------------------------------------
// Unit expressions and the named types
// ---------------------------------------------------------------------------------------------

#[test]
fn unit_expressions_are_types() {
    let vs = unit_type(".slew: V/s").unwrap();
    assert_eq!(vs, units::div(named("Voltage"), named("Time")));
    assert_eq!(display::qty(vs), "V/s");
    let kw = unit_type(".theta: K/W").unwrap();
    assert_eq!(kw.temp, TempKind::None);
    assert_eq!(display::qty(kw), "K/W");
    let ppm_k = unit_type(".tc: ppm/K").unwrap();
    assert_eq!(display::qty(ppm_k), "1/K");
    let area = unit_type(".area: m^2").unwrap();
    assert_eq!(display::qty(area), "m^2");
    // The same type as any other spelling of the dimension.
    assert_eq!(unit_type(".slew: A/F").unwrap(), vs);
}

#[test]
fn every_named_type_of_page_01() {
    let text = std::fs::read_to_string(spec_dir().join("01-values.md")).unwrap();
    for name in [
        "Voltage",
        "Current",
        "Resistance",
        "Conductance",
        "Power",
        "Time",
        "Temperature",
        "TemperatureDifference",
        "Capacitance",
        "Inductance",
        "Charge",
        "Energy",
        "Frequency",
        "Length",
        "Number",
    ] {
        assert!(text.contains(&format!("`{name}`")), "{name} is on page 01");
        assert_eq!(units::type_name(named(name)), Some(name));
    }
    assert_eq!(units::named_type("Bool"), None);
    assert_eq!(units::named_type("Text"), None);
    // A kelvin with no kind is a difference.
    assert_eq!(
        units::type_name(QTy {
            dim: Dim::KELVIN,
            temp: TempKind::None
        }),
        Some("TemperatureDifference")
    );
}

#[test]
fn square_roots_ln_and_exp() {
    let lc = units::mul(named("Inductance"), named("Capacitance"));
    assert_eq!(units::sqrt(lc), Some(named("Time")));
    assert_eq!(units::sqrt(QTy::NUMBER), Some(QTy::NUMBER));
    assert_eq!(units::sqrt(named("Resistance")), None);
    assert_eq!(units::sqrt(QTy::TEMPERATURE), None);
    let r = units::sqrt_refusal(named("Resistance"));
    assert_eq!(
        r.message,
        "the square root of a Resistance has no unit; `sqrt` takes a square, like `.l * .c`"
    );
    assert_eq!(r.rule, units::RULE_SQRT);
    assert_range("sqrt(4uH * 1uF)", Some(2e-6), Some(2e-6), named("Time"));
    assert_eq!(units::ln_exp("exp", QTy::NUMBER), Ok(QTy::NUMBER));
    assert_range("exp(0)", Some(1.0), Some(1.0), QTy::NUMBER);
    assert_range("min(1V..2V)", Some(1.0), Some(1.0), named("Voltage"));
    assert_range("max(1V..2V)", Some(2.0), Some(2.0), named("Voltage"));
    assert_range("nominal(3.3V +/- 5%)", Some(3.3), Some(3.3), named("Voltage"));
    assert_range("abs(-2V..1V)", Some(0.0), Some(2.0), named("Voltage"));
}

// ---------------------------------------------------------------------------------------------
// Display
// ---------------------------------------------------------------------------------------------

#[test]
fn values_print_with_prefixes() {
    let cases = [
        ("100kohm", "100kohm"),
        ("2.5ns", "2.5ns"),
        ("1.6mm", "1.6mm"),
        ("4.7uH", "4.7uH"),
        ("20MHz", "20MHz"),
        ("1000V", "1kV"),
        ("0.15mm..", "150um.."),
        ("5%", "0.05"),
        ("0W..", "0W.."),
        ("-3V..-1V", "-3V..-1V"),
    ];
    for (src, want) in cases {
        let (r, q) = quantity(src);
        assert_eq!(display::range(&r, q), want, "{src}");
    }
}

#[test]
fn units_and_type_names() {
    assert_eq!(display::unit(named("Resistance")), "ohm");
    assert_eq!(display::unit(QTy::NUMBER), "");
    assert_eq!(display::unit(QTy::TEMPERATURE), "K");
    assert_eq!(display::ty_words(named("Energy")), "an Energy");
    let p = Program::default();
    let v = Ty::Quantity(named("Voltage"));
    assert_eq!(display::ty(&p, &v), "Voltage");
    assert_eq!(
        display::ty(
            &p,
            &Ty::Curve {
                y: Box::new(v.clone()),
                x: named("Temperature")
            }
        ),
        "Voltage over Temperature"
    );
    assert_eq!(
        display::ty(
            &p,
            &Ty::Group {
                elem: Box::new(Ty::Pin),
                count: Count::Fixed(4)
            }
        ),
        "4 x Pin"
    );
    assert_eq!(
        display::ty(
            &p,
            &Ty::Group {
                elem: Box::new(Ty::Pin),
                count: Count::Range { lo: 1, hi: Some(8) }
            }
        ),
        "1..8 x Pin"
    );
    assert_eq!(display::ty(&p, &Ty::Optional(Box::new(v))), "Voltage optional");
    assert_eq!(
        display::value(&p, &Value::Range(ConstRange::new(Some(0.0), None)), &Ty::Quantity(named("Power"))),
        "0W.."
    );
}

// ---------------------------------------------------------------------------------------------
// The proof
// ---------------------------------------------------------------------------------------------

/// Every expression and type of the proof's files, folded and typed: none is refused.
#[test]
fn its_rules_are_quiet_on_the_proof() {
    let mut found = Walk::default();
    for f in proof().modules.values() {
        let (file, errors) = netsmith_syntax::parse_file(&f.text);
        assert!(errors.is_empty(), "{}: {errors:?}", f.name);
        for item in &file.items {
            match &item.kind {
                ItemKind::Definition(d) => found.block(&d.body),
                ItemKind::Enum(e) => {
                    for m in &e.members {
                        match &m.kind {
                            EnumMemberKind::Field(d) => found.ty(&d.ty),
                            EnumMemberKind::Variant { block: Some(b), .. } => found.block(b),
                            _ => {}
                        }
                    }
                }
                ItemKind::Fn(f) => {
                    found.ty(&f.ret);
                    f.params.iter().for_each(|p| found.ty(&p.ty));
                    found.expr(&f.body);
                }
                _ => {}
            }
        }
        assert!(found.refused.is_empty(), "{}: {:?}", f.name, found.refused);
    }
    // The walk reached the proof's constants and its unit expressions.
    assert!(found.constants >= 20, "{} constants", found.constants);
    assert!(units::RULES.len() >= 15);
}

#[derive(Default)]
struct Walk {
    constants: usize,
    refused: Vec<String>,
}

impl Walk {
    fn expr(&mut self, e: &Expr) {
        match eval(e) {
            Ok(Some(_)) => self.constants += 1,
            Ok(None) => {}
            Err(err) => self.refused.push(err.message),
        }
    }

    fn ty(&mut self, t: &Type) {
        match &t.kind {
            TypeKind::Unit(u) => {
                if let Err(r) = units::unit_expr(u) {
                    self.refused.push(r.message);
                }
            }
            TypeKind::Group { count, elem } => {
                self.expr(count);
                self.ty(elem);
            }
            TypeKind::Curve { y, x } => {
                self.ty(y);
                self.ty(x);
            }
            TypeKind::Pin { facts, .. } => self.facts(facts),
            TypeKind::Named { args, .. } => args.iter().for_each(|a| self.ty(a)),
            _ => {}
        }
    }

    fn facts(&mut self, facts: &[PinFact]) {
        for f in facts {
            if let PinFact::AbsMin(e) | PinFact::AbsMax(e) = f {
                self.expr(e);
            }
        }
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Decl(d) => {
                self.ty(&d.ty);
                if let Some(b) = &d.block {
                    self.block(b);
                }
            }
            StmtKind::Relation(r) => {
                self.expr(&r.left);
                self.expr(&r.right);
            }
            StmtKind::Check(c) => self.expr(&c.cond),
            StmtKind::If(i) => {
                let mut i = i;
                loop {
                    self.expr(&i.cond);
                    self.block(&i.then_block);
                    match &i.else_branch {
                        Some(ElseBranch::If(next)) => i = next,
                        Some(ElseBranch::Block(b)) => {
                            self.block(b);
                            break;
                        }
                        None => break,
                    }
                }
            }
            StmtKind::Match(m) => {
                self.expr(&m.scrutinee);
                m.arms.iter().for_each(|a| self.block(&a.block));
            }
            StmtKind::For(f) => {
                self.expr(&f.set);
                self.block(&f.body);
            }
            StmtKind::Case(c) => self.block(&c.body),
            StmtKind::Support(s) => self.block(&s.body),
            StmtKind::Offer(o) => {
                self.ty(&o.ty);
                if let Some(b) = &o.block {
                    self.block(b);
                }
            }
            StmtKind::Pins(t) => t.rows.iter().for_each(|r| self.facts(&r.facts)),
            StmtKind::Order(o) => {
                if let netsmith_syntax::ast::OrderBody::Rows(rows) = &o.body {
                    rows.iter().flat_map(|r| &r.cells).for_each(|c| self.expr(c));
                }
            }
            StmtKind::Dc(d) => d.operands.iter().for_each(|o| self.expr(&o.value)),
            StmtKind::Chain(c) => {
                for l in &c.links {
                    match l {
                        netsmith_syntax::ast::ChainLink::Expr(e) => self.expr(e),
                        netsmith_syntax::ast::ChainLink::Inline { ty, block, .. } => {
                            self.ty(ty);
                            if let Some(b) = block {
                                self.block(b);
                            }
                        }
                    }
                }
            }
            StmtKind::Expr(e) => self.expr(e),
            _ => {}
        }
    }
}

/// A prefix scales by its power of ten in one decimal parse, so two spellings of one value are
/// one number, the double nearest it: `0.47uH` is `470nH` (a product with `1e-6` and `1e-9`
/// gave them different last bits), and `8mA` is 0.008.
#[test]
fn two_spellings_of_one_value_are_one_number() {
    let lo = |src: &str| quantity(src).0.lo.expect("a low end");
    assert_eq!(lo("0.47uH"), lo("470nH"));
    assert_eq!(lo("0.47uH"), 4.7e-7);
    assert_eq!(lo("8mA"), 0.008);
    assert_eq!(lo("0.1uF"), lo("100nF"));
    assert_eq!(lo("2.2kohm"), 2200.0);
    assert_eq!(lo("30ppm"), 3e-5);
    assert_eq!(lo("5%"), 0.05);
}
