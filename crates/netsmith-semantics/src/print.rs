//! The program as S-expressions, for tests: a test asserts a definition's members, a
//! resolved place or a lowered statement by its printed form.
//!
//! - A definition is `(part Capacitor (provides Part) (params ...) members... body...)`, then
//!   what else it holds, each only when it has some: `(support ...)`, `(case NAME ...)`,
//!   `(pins ...)`, `(pools ...)`, `(offers ...)`, `(dc ...)`, `(order ...)`,
//!   `(dc-terminals ...)`, `(branches ...)`, `(binders ...)` and `(inherits ...)`. A check is
//!   printed where it is placed, with its message.
//! - A member is `(member .name TYPE own optional support (pin KIND ...) (takes OFFER)
//!   (arms B.A ...) (from ORIGIN))`, each part only when it holds.
//! - A place is its member names, `.supply.pos`, with `[INDEX]`, `^1.` for an outer block
//!   and `$NAME.` for a binder.
//! - A quantity type prints its exponents, `(q kg^1 m^2 s^-3 A^-1 K^0)`, until `display.rs`
//!   names it.

use crate::consts::ConstRange;
use crate::ids::DefId;
use crate::ir::{
    Base, Count, Def, Link, OfferPlacement, OrderRows, Origin, PinFacts, Place, Program, QArg, QTy,
    Step, Stmt, TExpr, TExprKind, TempKind, Template, TemplatePiece, Ty, Value,
};

const BASES: [&str; crate::units::BASES] = ["kg", "m", "s", "A", "K", "deg"];

/// Every definition of the program, one per line, in the order of `Program::defs`.
pub fn program(p: &Program) -> String {
    (0..p.defs.len())
        .map(|i| def(p, DefId::new(i)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A definition, its members and its body.
pub fn def(p: &Program, id: DefId) -> String {
    let d = p.def(id);
    let mut parts = vec![d.kind.word().to_string(), d.name.clone()];
    if !d.params.is_empty() {
        let params: Vec<String> = d
            .params
            .iter()
            .map(|t| match t.bound {
                Some(b) => format!("{}: {}", t.name, p.def(b).name),
                None => format!("{}: ?", t.name),
            })
            .collect();
        parts.push(format!("(params {})", params.join(" ")));
    }
    if !d.provides.is_empty() {
        let names: Vec<&str> = d.provides.iter().map(|&g| p.def(g).name.as_str()).collect();
        parts.push(format!("(provides {})", names.join(" ")));
    }
    for m in &d.members {
        let mut s = format!("(member .{} {}", m.name, ty(p, &m.ty));
        if m.own {
            s.push_str(" own");
        }
        if m.optional {
            s.push_str(" optional");
        }
        if m.support {
            s.push_str(" support");
        }
        if let Some(pin) = &m.pin {
            s.push_str(&format!(" {}", facts(p, pin)));
        }
        if let Some(t) = &m.takes {
            s.push_str(&format!(" (takes {})", place(p, t)));
        }
        if !m.arms.is_empty() {
            let arms: Vec<String> = m
                .arms
                .iter()
                .map(|a| format!("{}.{}", a.branch.index(), a.arm))
                .collect();
            s.push_str(&format!(" (arms {})", arms.join(" ")));
        }
        match &m.origin {
            Origin::Declared(_) => {}
            Origin::PinRow(_) => s.push_str(" (from pins)"),
            Origin::Offer(_) => s.push_str(" (from offer)"),
            Origin::Inherited { from, member } => s.push_str(&format!(
                " (from {}.{})",
                p.def(*from).name,
                p.member(*from, *member).name
            )),
            Origin::BuiltIn => s.push_str(" (from built-in)"),
        }
        s.push(')');
        parts.push(s);
    }
    for st in &d.body {
        parts.push(stmt(p, d, st));
    }
    parts.extend(held(p, d));
    format!("({})", parts.join(" "))
}

/// What a definition holds beside its members and body, each only when it has some.
fn held(p: &Program, d: &Def) -> Vec<String> {
    let mut out = Vec::new();
    let mut list = |head: &str, items: Vec<String>| {
        if !items.is_empty() {
            out.push(format!("({head} {})", items.join(" ")));
        }
    };
    let stmts = |b: &[Stmt]| b.iter().map(|s| stmt(p, d, s)).collect::<Vec<_>>();
    if let Some(support) = &d.support {
        list("support", stmts(support));
    }
    for c in &d.cases {
        let mut items = vec![c.name.clone()];
        items.extend(stmts(&c.body));
        list("case", items);
    }
    let tables: Vec<String> = d
        .pins
        .iter()
        .map(|t| {
            let mut items: Vec<String> = t.packages.iter().map(|k| format!("{k:?}")).collect();
            for r in &t.rows {
                let pads: Vec<String> = r.pads.iter().map(|k| format!("{k:?}")).collect();
                let pools: Vec<String> = r
                    .pools
                    .iter()
                    .map(|(pool, name)| match name {
                        Some(n) => format!("{}={n:?}", d.pools[pool.index()].name),
                        None => d.pools[pool.index()].name.clone(),
                    })
                    .collect();
                items.push(format!(
                    "(row {} {:?} ({}) {} (in {}))",
                    place(p, &r.pin),
                    r.name,
                    pads.join(" "),
                    facts(p, &r.facts),
                    pools.join(" ")
                ));
            }
            format!("(table {})", items.join(" "))
        })
        .collect();
    list("pins", tables);
    let pools = d
        .pools
        .iter()
        .map(|pool| {
            let mut items = vec![pool.name.clone()];
            items.extend(pool.pins.iter().map(|m| format!(".{}", d.member(*m).name)));
            format!("({})", items.join(" "))
        })
        .collect();
    list("pools", pools);
    let offers = d
        .offers
        .iter()
        .map(|o| {
            let on = match &o.placement {
                OfferPlacement::Pool(pool) => format!("(pool {})", d.pools[pool.index()].name),
                OfferPlacement::Lines(lines) => {
                    let lines: Vec<String> = lines
                        .iter()
                        .map(|(line, pins)| {
                            let mut items = vec![place(p, line)];
                            items.extend(pins.iter().map(|m| format!(".{}", d.member(*m).name)));
                            format!("({})", items.join(" "))
                        })
                        .collect();
                    format!("(lines {})", lines.join(" "))
                }
            };
            format!("(.{} {on})", d.member(o.member).name)
        })
        .collect();
    list("offers", offers);
    let dc =
        d.dc.iter()
            .map(|s| {
                let mut items = vec![format!("{:?}", s.element)];
                items.extend(
                    s.operands
                        .iter()
                        .map(|(name, pl)| format!("({name} {})", place(p, pl))),
                );
                format!("({})", items.join(" "))
            })
            .collect();
    list("dc", dc);
    if let Some(order) = &d.order {
        let mut items = vec![format!(
            "({})",
            order
                .columns
                .iter()
                .map(|c| place(p, c))
                .collect::<Vec<_>>()
                .join(" ")
        )];
        match &order.rows {
            OrderRows::Catalog(family) => items.push(format!("(from {family:?})")),
            OrderRows::Inline(rows) => {
                for r in rows {
                    let mut cells: Vec<String> = r
                        .cells
                        .iter()
                        .map(|c| c.as_ref().map_or("?".into(), |v| value(p, v)))
                        .collect();
                    cells.push(format!("{:?}", r.source));
                    for sup in &r.suppliers {
                        cells.push(match &sup.class {
                            Some(class) => format!("({} {:?} {class})", sup.supplier, sup.code),
                            None => format!("({} {:?})", sup.supplier, sup.code),
                        });
                    }
                    items.push(format!("(row {})", cells.join(" ")));
                }
            }
        }
        list("order", items);
    }
    if let Some(t) = &d.dc_terminals {
        let mut items = vec![p.def(t.from).name.clone(), format!("{:?}", t.element)];
        items.extend(t.terminals.iter().map(|pl| place(p, pl)));
        list("dc-terminals", items);
    }
    let branches = d
        .branches
        .iter()
        .enumerate()
        .map(|(i, b)| match b.parent {
            Some(a) => format!("({i} in {}.{})", a.branch.index(), a.arm),
            None => format!("({i})"),
        })
        .collect();
    list("branches", branches);
    let binders = d
        .binders
        .iter()
        .enumerate()
        .map(|(i, b)| {
            format!(
                "(${i} {} {:?} {})",
                name_or_blank(&b.name),
                b.kind,
                ty(p, &b.ty)
            )
        })
        .collect();
    list("binders", binders);
    let inherits = d
        .inherited
        .iter()
        .map(|((g, gm), m)| {
            format!(
                "({}.{} .{})",
                p.def(*g).name,
                p.member(*g, *gm).name,
                d.member(*m).name
            )
        })
        .collect();
    list("inherits", inherits);
    out
}

fn name_or_blank(name: &str) -> &str {
    if name.is_empty() { "_" } else { name }
}

/// A pin's facts: `(pin KIND may_float must_join (abs_min R) (abs_max R) (from PLACE))`.
fn facts(p: &Program, f: &PinFacts) -> String {
    let mut s = format!("(pin {}", f.kind.map_or("_", |k| k.word()));
    if f.may_float {
        s.push_str(" may_float");
    }
    if f.must_join {
        s.push_str(" must_join");
    }
    if let Some(r) = &f.abs_min {
        s.push_str(&format!(" (abs_min {})", range(r)));
    }
    if let Some(r) = &f.abs_max {
        s.push_str(&format!(" (abs_max {})", range(r)));
    }
    if let Some(from) = &f.from {
        s.push_str(&format!(" (from {})", place(p, from)));
    }
    s.push(')');
    s
}

fn range(r: &ConstRange) -> String {
    let end = |x: Option<f64>| x.map_or("_".into(), |x| x.to_string());
    if r.lo == r.hi && r.lo.is_some() {
        end(r.lo)
    } else {
        format!("{}..{}", end(r.lo), end(r.hi))
    }
}

/// A message or a label: `(text "a " .x " b" self)`.
pub fn template(p: &Program, t: &Template) -> String {
    let pieces: Vec<String> = t
        .pieces
        .iter()
        .map(|piece| match piece {
            TemplatePiece::Text(s) => format!("{s:?}"),
            TemplatePiece::Expr(e) => expr(p, e),
            TemplatePiece::SelfRef => "self".into(),
        })
        .collect();
    format!("(text {})", pieces.join(" "))
}

/// A type.
pub fn ty(p: &Program, t: &Ty) -> String {
    match t {
        Ty::Quantity(q) => qty(*q),
        Ty::Bool => "Bool".into(),
        Ty::Text => "Text".into(),
        Ty::Enum(e) => p.enum_(*e).name.clone(),
        Ty::EnumSet(e) => format!("{{{}}}", p.enum_(*e).name),
        Ty::Pin => "Pin".into(),
        Ty::PartPin(d) => format!("(pin-of {})", p.def(*d).name),
        Ty::Inst { def, args } if args.is_empty() => p.def(*def).name.clone(),
        Ty::Inst { def, args } => {
            let args: Vec<String> = args.iter().map(|a| ty(p, a)).collect();
            format!("{}<{}>", p.def(*def).name, args.join(", "))
        }
        Ty::Param(i) => format!("(param {})", i.index()),
        Ty::Group { elem, count } => {
            let n = match count {
                Count::Fixed(n) => n.to_string(),
                Count::Range { lo, hi: Some(hi) } => format!("{lo}..{hi}"),
                Count::Range { lo, hi: None } => format!("{lo}.."),
                Count::Member(place) => self::place(p, place),
            };
            format!("({n} x {})", ty(p, elem))
        }
        Ty::Set(e) => format!("(set {})", ty(p, e)),
        Ty::Curve { y, x } => format!("({} over {})", ty(p, y), qty(*x)),
        Ty::Optional(e) => format!("(optional {})", ty(p, e)),
        Ty::Error => "?".into(),
    }
}

fn qty(q: QTy) -> String {
    let mut s = String::from("(q");
    for (name, e) in BASES.iter().zip(q.dim.exps) {
        if e != 0 {
            s.push_str(&format!(" {name}^{e}"));
        }
    }
    match q.temp {
        TempKind::None => {}
        TempKind::Point => s.push_str(" point"),
        TempKind::Difference => s.push_str(" difference"),
    }
    s.push(')');
    s
}

/// A place: `.supply.pos`, `^1.r.a`, `$c.capacitance`, `.decoupling[0].a`.
pub fn place(p: &Program, pl: &Place) -> String {
    let mut s = match &pl.base {
        Base::Block => String::new(),
        Base::Outer(n) => format!("^{n}"),
        Base::Binder(b) => format!("${}", b.index()),
        Base::Value(e) => format!("({})", expr(p, e)),
    };
    for step in &pl.steps {
        match step {
            Step::Member(d, m) => {
                s.push('.');
                s.push_str(&p.member(*d, *m).name);
            }
            Step::Field(e, f) => {
                s.push('.');
                s.push_str(&p.enum_(*e).fields[*f].name);
            }
            Step::Index(e) => s.push_str(&format!("[{}]", expr(p, e))),
        }
    }
    s
}

/// A typed expression.
pub fn expr(p: &Program, e: &TExpr) -> String {
    let list = |items: &[&TExpr]| {
        items
            .iter()
            .map(|e| expr(p, e))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match &e.kind {
        TExprKind::Const(v) => value(p, v),
        TExprKind::Place(pl) => place(p, pl),
        TExprKind::Neg(a) => format!("(- {})", expr(p, a)),
        TExprKind::Not(a) => format!("(not {})", expr(p, a)),
        TExprKind::Bin(op, a, b) => format!("({} {})", op.spelling(), list(&[a, b])),
        TExprKind::Range(lo, hi) => format!(
            "(.. {} {})",
            lo.as_deref().map_or("_".into(), |e| expr(p, e)),
            hi.as_deref().map_or("_".into(), |e| expr(p, e))
        ),
        TExprKind::Tolerance(a, b) => format!("(+/- {})", list(&[a, b])),
        TExprKind::Else(a, b) => format!("(else {})", list(&[a, b])),
        TExprKind::Given(pl) => format!("(given {})", place(p, pl)),
        TExprKind::Math(f, args) => {
            format!(
                "({f:?} {})",
                args.iter()
                    .map(|a| expr(p, a))
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        }
        TExprKind::Question(q, args) => {
            let args: Vec<String> = args
                .iter()
                .map(|a| match a {
                    QArg::Expr(e) => expr(p, e),
                    QArg::Type(t) => ty(p, t),
                })
                .collect();
            format!("({} {})", q.name(), args.join(" "))
        }
        TExprKind::Aggregate {
            kind,
            binder,
            set,
            filter,
            body,
        } => format!(
            "({kind:?} ${} {} {} {})",
            binder.index(),
            expr(p, set),
            filter.as_deref().map_or("_".into(), |e| expr(p, e)),
            expr(p, body)
        ),
        TExprKind::Curve(kind, points) => {
            let points: Vec<String> = points
                .iter()
                .map(|(x, y)| format!("({})", list(&[x, y])))
                .collect();
            format!("({kind:?} {})", points.join(" "))
        }
        TExprKind::CurveRead(c, x) => format!("(read {})", list(&[c, x])),
        TExprKind::If(c, a, b) => format!("(if {})", list(&[c, a, b])),
        TExprKind::Match(s, arms) => {
            let arms: Vec<String> = arms
                .iter()
                .map(|(vs, x)| format!("({} {})", variants(p, &s.ty, vs), expr(p, x)))
                .collect();
            format!("(match {} {})", expr(p, s), arms.join(" "))
        }
        TExprKind::Set(items) => format!(
            "(set {})",
            items
                .iter()
                .map(|a| expr(p, a))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        TExprKind::Call(f, args) => format!(
            "({} {})",
            p.function(*f).name,
            args.iter()
                .map(|a| expr(p, a))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        TExprKind::Template(t) => template(p, t),
        TExprKind::Error => "?".into(),
    }
}

/// A constant.
pub fn value(p: &Program, v: &Value) -> String {
    let end = |x: Option<f64>| x.map_or("_".into(), |x| x.to_string());
    match v {
        Value::Range(r) if r.lo == r.hi && r.lo.is_some() => end(r.lo),
        Value::Range(r) => format!("{}..{}", end(r.lo), end(r.hi)),
        Value::Bool(b) => b.to_string(),
        Value::Text(t) => format!("{t:?}"),
        Value::Variant(e, var) => {
            let e = p.enum_(*e);
            format!("{}::{}", e.name, e.variants[var.index()].name)
        }
        Value::Variants(e, vars) => {
            let e = p.enum_(*e);
            let names: Vec<&str> = vars
                .iter()
                .map(|v| e.variants[v.index()].name.as_str())
                .collect();
            format!("{}::{{{}}}", e.name, names.join(", "))
        }
        Value::Curve(kind, points) => {
            let points: Vec<String> = points
                .iter()
                .map(|(x, y)| format!("({} {})", range(x), range(y)))
                .collect();
            format!("({kind:?} {})", points.join(" "))
        }
    }
}

/// The variants of a `match` arm, by the scrutinee's enum: `(A B)`.
fn variants(p: &Program, scrutinee: &Ty, vs: &[crate::ids::VariantId]) -> String {
    let names: Vec<String> = match scrutinee {
        Ty::Enum(e) | Ty::EnumSet(e) => {
            let e = p.enum_(*e);
            vs.iter()
                .map(|v| e.variants[v.index()].name.clone())
                .collect()
        }
        Ty::Optional(inner) => return variants(p, inner, vs),
        _ => vs.iter().map(|v| v.index().to_string()).collect(),
    };
    format!("({})", names.join(" "))
}

/// A statement of the definition `d`.
pub fn stmt(p: &Program, d: &Def, s: &Stmt) -> String {
    let block = |b: &[Stmt]| {
        b.iter()
            .map(|s| stmt(p, d, s))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match s {
        Stmt::Decl { member, block: b } if b.is_empty() => {
            format!("(decl .{})", d.member(*member).name)
        }
        Stmt::Decl { member, block: b } => {
            format!("(decl .{} {})", d.member(*member).name, block(b))
        }
        Stmt::Relation(r) => format!(
            "({} {} {})",
            r.op.spelling(),
            expr(p, &r.left),
            expr(p, &r.right)
        ),
        Stmt::Join(j) => {
            let pairs: Vec<String> = j
                .pairs
                .iter()
                .map(|(a, b)| format!("({} {})", place(p, a), place(p, b)))
                .collect();
            format!(
                "(~ {} {}{} (pairs {}))",
                place(p, &j.left),
                place(p, &j.right),
                if j.whole { " whole" } else { "" },
                pairs.join(" ")
            )
        }
        Stmt::Chain(c) => {
            let links: Vec<String> = c
                .links
                .iter()
                .map(|l| match l {
                    Link::Pin(pl) | Link::Part(pl) | Link::Group(pl) => place(p, pl),
                    Link::Inline(m) => format!("(inline .{})", d.member(*m).name),
                })
                .collect();
            format!("(~> {})", links.join(" "))
        }
        Stmt::Check(i) => {
            let c = &d.checks[*i];
            format!(
                "(check {} {} {} {})",
                c.name.as_deref().unwrap_or("_"),
                c.severity.word(),
                expr(p, &c.cond),
                template(p, &c.message)
            )
        }
        Stmt::Accept(a) => format!("(accept {} {})", place(p, &a.target), a.check),
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        } => format!(
            "(if {} ({}) ({}))",
            expr(p, cond),
            block(then),
            block(otherwise)
        ),
        Stmt::Match {
            scrutinee, arms, ..
        } => {
            let arms: Vec<String> = arms
                .iter()
                .map(|(vs, b)| format!("({} {})", variants(p, &scrutinee.ty, vs), block(b)))
                .collect();
            format!("(match {} {})", expr(p, scrutinee), arms.join(" "))
        }
        Stmt::For { binder, set, body } => format!(
            "(for ${} {} ({}))",
            binder.index(),
            expr(p, set),
            block(body)
        ),
        Stmt::Unused(places) => format!(
            "(unused {})",
            places
                .iter()
                .map(|pl| place(p, pl))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    }
}
