//! Values, ranges, units and type names as messages print them: `3.3V`, `0W..`, `ohm`,
//! `Voltage over Temperature`.
//!
//! - A number is printed with an SI prefix on a unit that takes one (`100kohm`, `2.5ns`), to
//!   six significant digits with the trailing zeros dropped, and never in exponent form,
//!   which the language has none of.
//! - A `Temperature` is printed in kelvin and in Celsius, `233.15K (-40degC)`, and a
//!   `TemperatureDifference` in kelvin (01 4.4). [`literal`] prints a value as source writes
//!   it instead, a temperature in `degC` only, for a message that suggests what to write.
//! - A dimension with no name is printed as a unit expression (`V/s`, `K/W`), the type a
//!   source writes for it.

use crate::consts::ConstRange;
use crate::ids::DefId;
use crate::ir::{Base, Count, DefKind, Place, Program, Step, TExpr, TExprKind, Ty, Value};
use crate::units::{BASE_SYMBOLS, DEGC_ZERO, Dim, QTy, TempKind, type_name};

/// The units a message names a dimension by, in the order a unit expression is looked for,
/// and whether each takes a prefix when a value is printed.
const SYMBOLS: &[(&str, Dim, bool)] = &[
    ("V", Dim::VOLT, true),
    ("A", Dim::AMPERE, true),
    ("ohm", Dim::OHM, true),
    ("S", Dim::SIEMENS, true),
    ("W", Dim::WATT, true),
    ("s", Dim::SECOND, true),
    ("F", Dim::FARAD, true),
    ("H", Dim::HENRY, true),
    ("C", Dim::COULOMB, true),
    ("J", Dim::JOULE, true),
    ("Hz", Dim::HERTZ, true),
    ("m", Dim::METRE, true),
    ("K", Dim::KELVIN, false),
    ("deg", Dim::DEGREE, false),
];

/// The prefixes a printed value may take, from the largest.
const PREFIXES: &[(&str, f64)] = &[
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("", 1.0),
    ("m", 1e-3),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
    ("f", 1e-15),
];

/// A quantity's unit, as a message names it: `V`, `ohm`, `V/s`; `K` for a temperature, and
/// nothing for a `Number`.
pub fn unit(q: QTy) -> String {
    let d = q.dim;
    if d.is_number() {
        return String::new();
    }
    if let Some(&(s, _, _)) = SYMBOLS.iter().find(|(_, u, _)| *u == d) {
        return s.to_string();
    }
    for &(s, u, _) in SYMBOLS {
        for n in 2..=4 {
            if u.checked_pow(n) == Some(d) {
                return format!("{s}^{n}");
            }
        }
        if Dim::NUMBER.checked_div(u) == Some(d) {
            return format!("1/{s}");
        }
    }
    for &(a, ua, _) in SYMBOLS {
        for &(b, ub, _) in SYMBOLS {
            if ua.checked_div(ub) == Some(d) {
                return format!("{a}/{b}");
            }
        }
    }
    for (i, &(a, ua, _)) in SYMBOLS.iter().enumerate() {
        for &(b, ub, _) in &SYMBOLS[i..] {
            if ua.checked_mul(ub) == Some(d) {
                return format!("{a}*{b}");
            }
        }
    }
    base_units(d)
}

/// A dimension in the SI bases: `kg*m^2/s^3/A`.
fn base_units(d: Dim) -> String {
    let factor = |i: usize, e: i8| {
        if e == 1 {
            BASE_SYMBOLS[i].to_string()
        } else {
            format!("{}^{e}", BASE_SYMBOLS[i])
        }
    };
    let up: Vec<String> = (0..d.exps.len())
        .filter(|&i| d.exps[i] > 0)
        .map(|i| factor(i, d.exps[i]))
        .collect();
    let down: Vec<String> = (0..d.exps.len())
        .filter(|&i| d.exps[i] < 0)
        .map(|i| factor(i, -d.exps[i]))
        .collect();
    let mut s = if up.is_empty() {
        "1".to_string()
    } else {
        up.join("*")
    };
    for f in down {
        s.push('/');
        s.push_str(&f);
    }
    s
}

/// A quantity's unit in a sentence: its [`unit`], or `a Number` (`a tolerance on a Voltage
/// is in V or a Number`).
pub fn unit_words(q: QTy) -> String {
    if q.is_number() {
        "a Number".to_string()
    } else {
        unit(q)
    }
}

/// A quantity type's name: `Voltage`, `TemperatureDifference`, or its unit expression,
/// `V/s`.
pub fn qty(q: QTy) -> String {
    type_name(q).map_or_else(|| unit(q), str::to_string)
}

/// A quantity type's name with its article: `a Resistance`, `an Energy`, `a V/s`.
pub fn ty_words(q: QTy) -> String {
    with_article(&qty(q))
}

/// A name with its article: `a Resistance`, `an Energy`, `an interface`.
pub(crate) fn with_article(name: &str) -> String {
    format!("{} {name}", article(name))
}

/// A kind of definition with its article: `a part`, `an interface`.
pub(crate) fn kind_words(kind: DefKind) -> String {
    with_article(kind.word())
}

/// The article of a name: `an` before a vowel, `a` before anything else.
pub(crate) fn article(name: &str) -> &'static str {
    if name.starts_with(|c: char| "AEIOUaeiou".contains(c)) {
        "an"
    } else {
        "a"
    }
}

/// A number to six significant digits, with no exponent: `3.135`, `0.05`, `-40`.
pub fn number(x: f64) -> String {
    let r = round(x);
    if r == 0.0 {
        return "0".to_string();
    }
    format!("{r}")
}

fn round(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    format!("{x:.5e}").parse().unwrap_or(x)
}

/// One value of a quantity, with its unit: `3.3V`, `100kohm`, `0.05`, `5K`.
fn single(x: f64, q: QTy) -> String {
    let u = unit(q);
    let prefixed = SYMBOLS.iter().any(|&(s, d, p)| p && d == q.dim && s == u);
    if !prefixed || x == 0.0 || !x.is_finite() {
        return format!("{}{u}", number(x));
    }
    let x = round(x);
    let (mut i, _) = PREFIXES
        .iter()
        .enumerate()
        .find(|(_, (_, f))| x.abs() >= *f)
        .unwrap_or((PREFIXES.len() - 1, &PREFIXES[0]));
    let mut m = round(x / PREFIXES[i].1);
    if m.abs() >= 1000.0 && i > 0 {
        i -= 1;
        m = round(x / PREFIXES[i].1);
    }
    format!("{}{}{u}", number(m), PREFIXES[i].0)
}

/// One value in Celsius: `-40degC`.
fn celsius(kelvin: f64) -> String {
    format!("{}degC", number(kelvin - DEGC_ZERO))
}

/// The ends of a range, each printed by `end`: `a..b`, `a..`, `..b`, or `a` when they are
/// equal.
fn ends(r: &ConstRange, end: impl Fn(f64) -> String) -> String {
    match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if lo == hi => end(lo),
        (lo, hi) => format!(
            "{}..{}",
            lo.map(&end).unwrap_or_default(),
            hi.map(&end).unwrap_or_default()
        ),
    }
}

/// A range of a quantity: `3V..1V`, `0W..`, `3.3V`. A temperature is printed in kelvin and
/// in Celsius: `233.15K..398.15K (-40degC..125degC)`.
pub fn range(r: &ConstRange, q: QTy) -> String {
    let kelvin = ends(r, |x| single(x, q));
    if q.temp == TempKind::Point {
        format!("{kelvin} ({})", ends(r, celsius))
    } else {
        kelvin
    }
}

/// A range as a source writes it: a temperature in `degC` (`85degC`, `-40degC..125degC`),
/// anything else as [`range`] prints it.
pub fn literal(r: &ConstRange, q: QTy) -> String {
    if q.temp == TempKind::Point {
        ends(r, celsius)
    } else {
        ends(r, |x| single(x, q))
    }
}

/// A value of type `ty`.
pub fn value(program: &Program, v: &Value, ty: &Ty) -> String {
    let ty = match ty {
        Ty::Optional(t) => t,
        t => t,
    };
    match (v, ty) {
        (Value::Range(r), Ty::Quantity(q)) => range(r, *q),
        (Value::Range(r), _) => range(r, QTy::NUMBER),
        (Value::Bool(b), _) => b.to_string(),
        (Value::Text(t), _) => format!("{t:?}"),
        (Value::Variant(e, var), _) => {
            let e = program.enum_(*e);
            format!("{}::{}", e.name, e.variants[var.index()].name)
        }
        (Value::Variants(e, vars), _) => {
            let e = program.enum_(*e);
            let names: Vec<&str> = vars
                .iter()
                .map(|v| e.variants[v.index()].name.as_str())
                .collect();
            format!("{}::{{{}}}", e.name, names.join(", "))
        }
        (Value::Curve(kind, points), ty) => {
            let (y, x) = match ty {
                Ty::Curve { y, x } => match **y {
                    Ty::Quantity(q) => (q, *x),
                    _ => (QTy::NUMBER, *x),
                },
                _ => (QTy::NUMBER, QTy::NUMBER),
            };
            let word = match kind {
                crate::ir::CurveKind::Steps => "steps",
                crate::ir::CurveKind::Linear => "linear",
            };
            let points: Vec<String> = points
                .iter()
                .map(|(px, py)| format!("{}: {}", literal(px, x), literal(py, y)))
                .collect();
            format!("{word} {{ {} }}", points.join(", "))
        }
    }
}

/// A type's name: `Voltage`, `Resistor`, `4 x Capacitor`, `Voltage over Temperature`. A type
/// parameter is printed by its index (`T0`): [`ty_in`] names it.
pub fn ty(program: &Program, ty: &Ty) -> String {
    write_ty(program, None, ty)
}

/// A type's name, written inside the definition `def`, whose type parameters it names.
pub fn ty_in(program: &Program, def: DefId, ty: &Ty) -> String {
    write_ty(program, Some(def), ty)
}

fn write_ty(program: &Program, def: Option<DefId>, t: &Ty) -> String {
    match t {
        Ty::Quantity(q) => qty(*q),
        Ty::Bool => "Bool".to_string(),
        Ty::Text => "Text".to_string(),
        Ty::Enum(e) => program.enum_(*e).name.clone(),
        Ty::EnumSet(e) => format!("{{{}}}", program.enum_(*e).name),
        Ty::Pin => "Pin".to_string(),
        Ty::PartPin(d) => format!("a pin of {}", program.def(*d).name),
        Ty::Inst { def: d, args } => {
            let name = program.def(*d).name.clone();
            if args.is_empty() {
                name
            } else {
                let args: Vec<String> = args.iter().map(|a| write_ty(program, def, a)).collect();
                format!("{name}<{}>", args.join(", "))
            }
        }
        Ty::Param(p) => def
            .and_then(|d| program.def(d).params.get(p.index()))
            .map_or_else(|| format!("T{}", p.index()), |p| p.name.clone()),
        Ty::Group { elem, count } => {
            let elem = write_ty(program, def, elem);
            match count {
                Count::Fixed(n) => format!("{n} x {elem}"),
                Count::Range { lo, hi: Some(hi) } => format!("{lo}..{hi} x {elem}"),
                Count::Range { lo, hi: None } => format!("{lo}.. x {elem}"),
                Count::Member(place) => format!("{} x {elem}", path(program, place)),
            }
        }
        // A name, as every type's is: a sentence gives it its article (`a set of Pin`).
        Ty::Set(elem) => format!("set of {}", write_ty(program, def, elem)),
        Ty::Curve { y, x } => format!("{} over {}", write_ty(program, def, y), qty(*x)),
        Ty::Optional(inner) => format!("{} optional", write_ty(program, def, inner)),
        Ty::Error => "?".to_string(),
    }
}

/// A place as a message names it: `.supply.width`, `c.bulk[_]`.
fn path(program: &Program, place: &Place) -> String {
    let mut s = match &place.base {
        Base::Block => String::new(),
        Base::Outer(_) | Base::Binder(_) | Base::Value(_) => "_".to_string(),
    };
    for step in &place.steps {
        match step {
            Step::Member(d, m) => {
                s.push('.');
                s.push_str(&program.member(*d, *m).name);
            }
            Step::Field(e, f) => {
                s.push('.');
                s.push_str(&program.enum_(*e).fields[*f].name);
            }
            Step::Index(_) => s.push_str("[_]"),
        }
    }
    s
}

/// A place's path as written from its base: `.u.spi1.sclk`.
pub(crate) fn place_text(program: &Program, base: &Base, steps: &[Step]) -> String {
    let s = steps_text(program, steps);
    match base {
        Base::Outer(_) => s.trim_start_matches('.').to_string(),
        _ => s,
    }
}

/// A place's steps as written: `.u.serial[0].tx` (an index that is not a constant is `[_]`).
pub(crate) fn steps_text(program: &Program, steps: &[Step]) -> String {
    let mut s = String::new();
    for step in steps {
        match step {
            Step::Member(d, m) => {
                s.push('.');
                s.push_str(&program.member(*d, *m).name);
            }
            Step::Field(e, f) => {
                s.push('.');
                s.push_str(&program.enum_(*e).fields[*f].name);
            }
            Step::Index(e) => s.push_str(&index_text(e)),
        }
    }
    s
}

fn index_text(e: &TExpr) -> String {
    match &e.kind {
        TExprKind::Const(Value::Range(ConstRange {
            lo: Some(x),
            hi: Some(y),
        })) if x == y => {
            format!("[{}]", number(*x))
        }
        _ => "[_]".to_string(),
    }
}

/// The text of a path through its member or field step `cut` (counted from 0) of `total`:
/// `.a.b[0].c` cut at 1 is `.a.b[0]`. The whole path when it cannot be cut.
pub(crate) fn cut_path(snippet: &str, cut: usize, total: usize) -> String {
    let text = snippet.trim();
    let mut depth = 0i32;
    let mut dots = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '.' if depth == 0 => dots.push(i),
            _ => {}
        }
    }
    // A bare first name (an outer block's member) has no dot of its own.
    let bare = total.saturating_sub(dots.len());
    match (cut + 1).checked_sub(bare).and_then(|n| dots.get(n)) {
        Some(&end) => text[..end].to_string(),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_takes_one_article() {
        // Review 2, finding 21: "an a set of Pin" and "a interface" were printed.
        let program = Program::default();
        let set = Ty::Set(Box::new(Ty::Pin));
        assert_eq!(with_article(&ty(&program, &set)), "a set of Pin");
        assert_eq!(kind_words(DefKind::Interface), "an interface");
        assert_eq!(kind_words(DefKind::Part), "a part");
    }
}
