//! A syntax tree as an S-expression, for tests: `(+ .a (* .b 2))`. Spans and doc comments are
//! left out; a statement with a doc comment is printed `(doc "..." stmt)`.

use crate::ast::*;

pub fn file(f: &File) -> String {
    let mut parts = Vec::new();
    if let Some(doc) = &f.doc {
        parts.push(format!("(file-doc {:?})", doc.text));
    }
    parts.extend(f.items.iter().map(item));
    parts.join("\n")
}

pub fn fragment(f: &Fragment) -> String {
    let mut parts = Vec::new();
    if let Some(doc) = &f.doc {
        parts.push(format!("(file-doc {:?})", doc.text));
    }
    for entry in &f.entries {
        parts.push(match entry {
            FragmentEntry::Item(i) => item(i),
            FragmentEntry::Stmt(s) => stmt(s),
        });
    }
    parts.join("\n")
}

fn with_doc(doc: &Option<Doc>, inner: String) -> String {
    match doc {
        Some(d) => format!("(doc {:?} {inner})", d.text),
        None => inner,
    }
}

pub fn item(i: &Item) -> String {
    let inner = match &i.kind {
        ItemKind::Import(imp) => {
            let module: Vec<&str> = imp.module.iter().map(|m| m.name.as_str()).collect();
            let names: Vec<&str> = imp.names.iter().map(|m| m.name.as_str()).collect();
            if imp.braced {
                format!("(import {} {{{}}})", module.join("::"), names.join(" "))
            } else {
                format!("(import {} {})", module.join("::"), names.join(" "))
            }
        }
        ItemKind::Definition(d) => {
            let mut s = format!("({} {}", d.kind.word(), d.name.name);
            if !d.params.is_empty() {
                let params: Vec<String> = d
                    .params
                    .iter()
                    .map(|p| format!("{}: {}", p.name.name, p.bound.name))
                    .collect();
                s.push_str(&format!(" <{}>", params.join(", ")));
            }
            if !d.provides.is_empty() {
                let names: Vec<&str> = d.provides.iter().map(|p| p.name.as_str()).collect();
                s.push_str(&format!(" provides ({})", names.join(" ")));
            }
            s.push(' ');
            s.push_str(&block(&d.body));
            s.push(')');
            s
        }
        ItemKind::Enum(e) => {
            let mut s = format!("(enum {}", e.name.name);
            for m in &e.members {
                s.push(' ');
                let inner = match &m.kind {
                    EnumMemberKind::Field(d) => decl(d),
                    EnumMemberKind::Variant { name, block: b } => match b {
                        Some(b) => format!("(variant {} {})", name.name, block(b)),
                        None => name.name.clone(),
                    },
                    EnumMemberKind::Error => "<error>".into(),
                };
                s.push_str(&with_doc(&m.doc, inner));
            }
            s.push(')');
            s
        }
        ItemKind::Fn(f) => {
            let params: Vec<String> = f
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name.name, ty(&p.ty)))
                .collect();
            format!(
                "(fn {} ({}) {} {})",
                f.name.name,
                params.join(", "),
                ty(&f.ret),
                expr(&f.body)
            )
        }
        ItemKind::Error => "<error>".into(),
    };
    with_doc(&i.doc, inner)
}

pub fn block(b: &Block) -> String {
    let stmts: Vec<String> = b.stmts.iter().map(stmt).collect();
    if stmts.is_empty() {
        "{}".into()
    } else {
        format!("{{ {} }}", stmts.join("; "))
    }
}

fn opt_block(b: &Option<Block>) -> String {
    match b {
        Some(b) => format!(" {}", block(b)),
        None => String::new(),
    }
}

fn paths(ps: &[Path]) -> String {
    ps.iter().map(path).collect::<Vec<_>>().join(" ")
}

pub fn decl(d: &Decl) -> String {
    format!(
        "(decl {}{}: {}{})",
        if d.name.quoted { ".'" } else { "." },
        if d.name.quoted {
            format!("{}'", d.name.name)
        } else {
            d.name.name.clone()
        },
        ty(&d.ty),
        opt_block(&d.block)
    )
}

pub fn stmt(s: &Stmt) -> String {
    let inner = match &s.kind {
        StmtKind::Decl(d) => decl(d),
        StmtKind::Relation(r) => {
            format!("({} {} {})", r.op.spelling(), expr(&r.left), expr(&r.right))
        }
        StmtKind::Join(j) => {
            let mut s = format!("(~ {} {}", expr(&j.left), expr(&j.right));
            if let Some(map) = &j.map {
                let pairs: Vec<String> = map
                    .pairs
                    .iter()
                    .map(|p| format!("({} {})", path(&p.left), path(&p.right)))
                    .collect();
                s.push_str(&format!(" (map {})", pairs.join(" ")));
            }
            if let Some(ex) = &j.except {
                s.push_str(&format!(" (except {})", paths(&ex.members)));
            }
            s.push(')');
            s
        }
        StmtKind::Chain(c) => {
            let links: Vec<String> = c
                .links
                .iter()
                .map(|l| match l {
                    ChainLink::Expr(e) => expr(e),
                    ChainLink::Inline {
                        ty: t, block: b, ..
                    } => {
                        format!("(inline {}{})", ty(t), opt_block(b))
                    }
                })
                .collect();
            format!("(~> {})", links.join(" "))
        }
        StmtKind::Check(c) => {
            let name = c
                .name
                .as_ref()
                .map(|n| format!("{}: ", n.name))
                .unwrap_or_default();
            let sev = match c.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Note => "note",
            };
            format!("(check {name}{} {sev} {})", expr(&c.cond), text(&c.message))
        }
        StmtKind::Accept(a) => format!("(accept {} {})", path(&a.path), text(&a.reason)),
        StmtKind::If(i) => if_stmt(i),
        StmtKind::Match(m) => {
            let arms: Vec<String> = m
                .arms
                .iter()
                .map(|a| format!("(=> {} {})", expr(&a.pattern), block(&a.block)))
                .collect();
            format!("(match {} {})", expr(&m.scrutinee), arms.join(" "))
        }
        StmtKind::For(f) => format!(
            "(for {} {} {})",
            f.binder.name,
            expr(&f.set),
            block(&f.body)
        ),
        StmtKind::Case(c) => format!("(case {} {})", c.name.name, block(&c.body)),
        StmtKind::Unused(u) => format!("(unused {})", paths(&u.paths)),
        StmtKind::Pins(t) => {
            let pkgs: Vec<String> = t.packages.iter().map(text).collect();
            let rows: Vec<String> = t.rows.iter().map(pin_row).collect();
            format!("(pins ({}) {})", pkgs.join(" "), rows.join(" "))
        }
        StmtKind::Order(o) => {
            let cols = paths(&o.columns);
            match &o.body {
                OrderBody::From(t) => format!("(order ({cols}) from {})", text(t)),
                OrderBody::Rows(rows) => {
                    let rows: Vec<String> = rows.iter().map(order_row).collect();
                    format!("(order ({cols}) {})", rows.join(" "))
                }
            }
        }
        StmtKind::Offer(o) => {
            let place = match &o.placement {
                OfferPlacement::Pool(p) => format!("on {}", p.name),
                OfferPlacement::Lines(lines) => {
                    let lines: Vec<String> = lines
                        .iter()
                        .map(|l| format!("({} on {})", path(&l.line), paths(&l.pins)))
                        .collect();
                    format!("(lines {})", lines.join(" "))
                }
            };
            format!(
                "(offer .{}: {}{} {place})",
                o.name.name,
                ty(&o.ty),
                opt_block(&o.block)
            )
        }
        StmtKind::Dc(d) => {
            let ops: Vec<String> = d
                .operands
                .iter()
                .map(|o| format!("{}: {}", o.name.name, expr(&o.value)))
                .collect();
            format!("(dc {} {})", d.element.name, ops.join(", "))
        }
        StmtKind::Support(s) => format!("(support {})", block(&s.body)),
        StmtKind::Expr(e) => expr(e),
        StmtKind::Error => "<error>".into(),
    };
    with_doc(&s.doc, inner)
}

fn if_stmt(i: &IfStmt) -> String {
    let mut s = format!("(if {} {}", expr(&i.cond), block(&i.then_block));
    match &i.else_branch {
        Some(ElseBranch::If(inner)) => s.push_str(&format!(" else {}", if_stmt(inner))),
        Some(ElseBranch::Block(b)) => s.push_str(&format!(" else {}", block(b))),
        None => {}
    }
    s.push(')');
    s
}

fn pin_fact(f: &PinFact) -> String {
    match f {
        PinFact::MayFloat(_) => "may_float".into(),
        PinFact::MustJoin(_) => "must_join".into(),
        PinFact::AbsMin(e) => format!("(abs_min {})", expr(e)),
        PinFact::AbsMax(e) => format!("(abs_max {})", expr(e)),
        PinFact::From(p) => format!("(from {})", path(p)),
    }
}

fn pin_row(r: &PinRow) -> String {
    let mut s = format!("(row {} {} {}", path(&r.pin), r.kind.word(), text(&r.name));
    for pad in &r.pads {
        s.push(' ');
        s.push_str(&text(pad));
    }
    for f in &r.facts {
        s.push(' ');
        s.push_str(&pin_fact(f));
    }
    if !r.pools.is_empty() {
        let pools: Vec<String> = r
            .pools
            .iter()
            .map(|p| match &p.name {
                Some(n) => format!("{} {}", p.pool.name, text(n)),
                None => p.pool.name.clone(),
            })
            .collect();
        s.push_str(&format!(" (in {})", pools.join(", ")));
    }
    s.push(')');
    s
}

fn order_row(r: &OrderRow) -> String {
    let mut parts: Vec<String> = r.cells.iter().map(expr).collect();
    if let Some(src) = &r.source {
        parts.push(format!("(source {})", text(src)));
    }
    for sup in &r.suppliers {
        let class = sup
            .class
            .as_ref()
            .map(|c| format!(" {}", c.name))
            .unwrap_or_default();
        parts.push(format!(
            "({} {}{class})",
            sup.supplier.name,
            text(&sup.code)
        ));
    }
    format!("(row {})", parts.join(" "))
}

pub fn ty(t: &Type) -> String {
    let mut s = match &t.kind {
        TypeKind::Named { name, args } => {
            if args.is_empty() {
                name.name.clone()
            } else {
                let args: Vec<String> = args.iter().map(ty).collect();
                format!("{}<{}>", name.name, args.join(", "))
            }
        }
        TypeKind::Unit(u) => {
            let mut s = String::new();
            for (i, f) in u.factors.iter().enumerate() {
                if i > 0 {
                    s.push(if f.divide { '/' } else { '*' });
                }
                s.push_str(&f.unit.name);
                if f.power != 1 {
                    s.push_str(&format!("^{}", f.power));
                }
            }
            s
        }
        TypeKind::Pin { kind, facts } => {
            let mut parts = vec!["Pin".to_string()];
            if let Some((k, _)) = kind {
                parts.push(k.word().into());
            }
            parts.extend(facts.iter().map(pin_fact));
            if parts.len() == 1 {
                "Pin".into()
            } else {
                format!("({})", parts.join(" "))
            }
        }
        TypeKind::Set(name) => format!("{{{}}}", name.name),
        TypeKind::Group { count, elem } => format!("(x {} {})", expr(count), ty(elem)),
        TypeKind::Curve { y, x } => format!("(over {} {})", ty(y), ty(x)),
        TypeKind::Offer(p) => format!("(offer {})", path(p)),
        TypeKind::Error => "<error>".into(),
    };
    if t.own.is_some() {
        s = format!("(own {s})");
    }
    if t.optional.is_some() {
        s = format!("(optional {s})");
    }
    s
}

pub fn path(p: &Path) -> String {
    let mut s = String::new();
    if p.dotted {
        s.push('.');
    }
    for (i, seg) in p.segments.iter().enumerate() {
        match seg {
            PathSegment::Member(id) => {
                if i > 0 {
                    s.push('.');
                }
                if id.quoted {
                    s.push_str(&format!("'{}'", id.name));
                } else {
                    s.push_str(&id.name);
                }
            }
            PathSegment::Index(e) => s.push_str(&format!("[{}]", expr(e))),
        }
    }
    s
}

pub fn text(t: &Text) -> String {
    let mut s = String::from("\"");
    for part in &t.parts {
        match part {
            TextPart::Str { value, .. } => {
                for c in value.chars() {
                    match c {
                        '"' => s.push_str("\\\""),
                        '\\' => s.push_str("\\\\"),
                        '\n' => s.push_str("\\n"),
                        '\t' => s.push_str("\\t"),
                        '{' => s.push_str("{{"),
                        '}' => s.push_str("}}"),
                        c => s.push(c),
                    }
                }
            }
            TextPart::Interp(e) => s.push_str(&format!("{{{}}}", expr(e))),
        }
    }
    s.push('"');
    s
}

fn quantity(q: &Quantity) -> String {
    format!(
        "{}{}{}",
        if q.negative { "-" } else { "" },
        q.digits,
        q.unit.map(|u| u.spelling()).unwrap_or_default()
    )
}

fn opt_expr(e: &Option<Box<Expr>>) -> String {
    e.as_ref().map_or_else(|| "_".into(), |e| expr(e))
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Quantity(q) => quantity(q),
        ExprKind::Text(t) => text(t),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Path(p) => path(p),
        ExprKind::TypeName(id) => id.name.clone(),
        ExprKind::Variant { enum_name, variant } => {
            format!("{}::{}", enum_name.name, variant.name)
        }
        ExprKind::VariantSet {
            enum_name,
            variants,
        } => {
            let vs: Vec<&str> = variants.iter().map(|v| v.name.as_str()).collect();
            format!("{}::{{{}}}", enum_name.name, vs.join(", "))
        }
        ExprKind::Set(items) => {
            let items: Vec<String> = items.iter().map(expr).collect();
            format!("{{{}}}", items.join(", "))
        }
        ExprKind::Curve { kind, points } => {
            let word = match kind {
                CurveKind::Steps => "steps",
                CurveKind::Linear => "linear",
            };
            let points: Vec<String> = points
                .iter()
                .map(|p| format!("({} {})", expr(&p.x), expr(&p.y)))
                .collect();
            format!("({word} {})", points.join(" "))
        }
        ExprKind::Unary { op, operand } => match op {
            UnaryOp::Neg => format!("(neg {})", expr(operand)),
            UnaryOp::Not => format!("(not {})", expr(operand)),
        },
        ExprKind::Binary {
            op, left, right, ..
        } => format!("({} {} {})", op.spelling(), expr(left), expr(right)),
        ExprKind::Range { low, high } => format!("(.. {} {})", opt_expr(low), opt_expr(high)),
        ExprKind::Tolerance { value, tolerance } => {
            format!("(+/- {} {})", expr(value), expr(tolerance))
        }
        ExprKind::Call { name, args } => {
            let mut s = format!("(call {}", name.name);
            for a in args {
                s.push(' ');
                s.push_str(&expr(a));
            }
            s.push(')');
            s
        }
        ExprKind::Aggregate(a) => {
            let filter = a
                .filter
                .as_ref()
                .map(|f| format!(" (where {})", expr(f)))
                .unwrap_or_default();
            format!(
                "({} {} {}{filter} {})",
                a.name.name,
                a.binder.name,
                expr(&a.set),
                expr(&a.body)
            )
        }
        ExprKind::Apply { callee, args } => {
            let mut s = format!("(apply {}", expr(callee));
            for a in args {
                s.push(' ');
                s.push_str(&expr(a));
            }
            s.push(')');
            s
        }
        ExprKind::Field { base, name } => format!("(field {} {})", expr(base), name.name),
        ExprKind::Index { base, index } => format!("(index {} {})", expr(base), expr(index)),
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => format!("(if {} {} {})", expr(cond), expr(then), expr(otherwise)),
        ExprKind::Match { scrutinee, arms } => {
            let arms: Vec<String> = arms
                .iter()
                .map(|a| format!("(=> {} {})", expr(&a.pattern), expr(&a.value)))
                .collect();
            format!("(match {} {})", expr(scrutinee), arms.join(" "))
        }
        ExprKind::Paren(inner) => format!("(paren {})", expr(inner)),
        ExprKind::Error => "<error>".into(),
    }
}
