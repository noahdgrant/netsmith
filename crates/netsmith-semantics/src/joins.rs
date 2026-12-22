//! Joins (page 05, 4.1–4.3): pin to pin, whole interfaces of one kind, ports of different
//! kinds matched by name with a map and `except`. The checker computes the pairs.
//!
//! - Two pins are one pair (4.1.1); a pin against an interface or a part is an error (4.1.2).
//! - Two interfaces of one definition join whole (4.2): every pin at every depth pairs with the
//!   pin of its name, leaving out each member declared `own` and all that is in it. A map or
//!   `except` on them is an error.
//! - Two ports of different definitions join by name (4.3): each pin and interface of the left
//!   to the member of its name on the right, as one `~` each would, after the map's pairs and
//!   less `except`. The join is strict: a port with no partner is an error, which names the
//!   ports left over on both sides and suggests a map pair for a near name.
//! - Values do not join (4.3.4). A group joins a group of the same type, as one pair; two
//!   counts the design fixes must be one (12 4.3.2).
//!
//! Awaiting the owner's review (no table row gives these messages): a value joined, a group
//! joined to what is not a group of its type, two groups of different counts joined, and a
//! map or `except` naming a member deeper than one level.

use netsmith_syntax::ast::{self, ExprKind, PathSegment};

use crate::body::Lower;
use crate::diag::Diagnostic;
use crate::display;
use crate::expr;
use crate::ids::{DefId, MemberId};
use crate::ir::{Count, DefKind, Join, Origin, Place, Program, Step, Stmt, TExprKind, Ty};
use crate::paths;
use crate::source::At;
use crate::suggest::did_you_mean;

/// A pin joined to an interface or a part (05 4.1.2).
pub const PIN_AGAINST_INTERFACE: &str = "05-pin-against-interface";
/// A port with no partner in a join by name (05 4.3.3).
pub const NO_PARTNER: &str = "05-no-partner";
/// A map or `except` on two interfaces of one kind (05 4.3.2).
pub const MAP_SAME_KIND: &str = "05-map-same-kind";
/// A value joined (05 4.3.4; awaiting the owner's wording).
pub const JOIN_VALUE: &str = "05-join-value";
/// A group joined to what is not a group of its type (awaiting the owner's wording).
pub const JOIN_GROUP: &str = "05-join-group";
/// A map or `except` naming a member deeper than one level (05 4.3.2; awaiting the owner's
/// wording).
pub const MAP_DEPTH: &str = "05-map-depth";

/// What a place is, for a join or a chain.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Pin,
    /// A group of pins.
    PinGroup,
    Interface(DefId),
    /// A part, a module, a generic or a board.
    Thing(DefId),
    /// A group of something other than pins: its element.
    Group(Ty),
    Value,
    /// A type that did not resolve.
    Error,
}

/// The shape of `ty`, a type written in `ctx` (whose parameters a [`Ty::Param`] names: a
/// parameter is its bound).
pub fn shape(program: &Program, ctx: Option<DefId>, ty: &Ty) -> Shape {
    match ty {
        Ty::Pin | Ty::PartPin(_) => Shape::Pin,
        Ty::Inst { def, .. } => match program.def(*def).kind {
            DefKind::Interface => Shape::Interface(*def),
            _ => Shape::Thing(*def),
        },
        Ty::Param(p) => match ctx
            .and_then(|d| program.def(d).params.get(p.index()))
            .and_then(|p| p.bound)
        {
            Some(bound) => match program.def(bound).kind {
                DefKind::Interface => Shape::Interface(bound),
                _ => Shape::Thing(bound),
            },
            None => Shape::Error,
        },
        Ty::Group { elem, .. } => match shape(program, ctx, elem) {
            Shape::Pin => Shape::PinGroup,
            Shape::Error => Shape::Error,
            _ => Shape::Group((**elem).clone()),
        },
        Ty::Optional(inner) => shape(program, ctx, inner),
        Ty::Error => Shape::Error,
        _ => Shape::Value,
    }
}

/// `place` one step further, to the member `m` of `def`, its type arguments `args` put in.
pub(crate) fn extend(
    program: &Program,
    place: &Place,
    def: DefId,
    m: MemberId,
    args: &[Ty],
) -> Place {
    let mut steps = place.steps.clone();
    steps.push(Step::Member(def, m));
    Place {
        base: place.base.clone(),
        steps,
        ty: paths::subst(&program.member(def, m).ty, args),
        at: place.at,
    }
}

/// Whether a member of an interface, a part or a module is a port a join pairs: a pin, an
/// interface or a group of either, not `own`, not in `support` and not built in.
pub fn is_port(program: &Program, def: DefId, m: MemberId) -> bool {
    let member = program.member(def, m);
    if member.own || member.support || member.origin == Origin::BuiltIn {
        return false;
    }
    match shape(program, Some(def), &member.ty) {
        Shape::Pin | Shape::PinGroup | Shape::Interface(_) => true,
        Shape::Group(elem) => matches!(shape(program, Some(def), &elem), Shape::Interface(_)),
        _ => false,
    }
}

/// The ports of a type, by name, in the order declared.
fn ports(
    program: &Program,
    ctx: Option<DefId>,
    ty: &Ty,
) -> Option<(DefId, Vec<Ty>, Vec<MemberId>)> {
    let m = paths::members_of(program, ctx, ty)?;
    let ids = (0..program.def(m.def).members.len())
        .map(MemberId::new)
        .filter(|&id| is_port(program, m.def, id))
        .collect();
    Some((m.def, m.args, ids))
}

/// `.a ~ .b`: a `Stmt::Join` with its pairs.
pub(crate) fn lower_join(lw: &mut Lower<'_>, stmt: &ast::Join, out: &mut Vec<Stmt>) {
    let left = side(lw, &stmt.left);
    let right = side(lw, &stmt.right);
    let (Some(left), Some(right)) = (left, right) else {
        return;
    };
    let lname = expr::snippet(lw, lw.at(stmt.left.span));
    let rname = expr::snippet(lw, lw.at(stmt.right.span));
    let at = lw.at(stmt.span);
    let mut found = Found::default();
    let whole = pair(
        lw,
        At::new(at.file, stmt.span),
        (&left, &lname),
        (&right, &rname),
        Some((stmt.map.as_ref(), stmt.except.as_ref())),
        &mut found,
    );
    out.push(Stmt::Join(Join {
        left,
        right,
        pairs: found.pairs,
        whole,
        interfaces: found.interfaces,
        at,
    }));
}

/// A side of a join: a path, or a value's member (`board(T).x`).
fn side(lw: &mut Lower<'_>, e: &ast::Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Paren(inner) => side(lw, inner),
        ExprKind::Path(p) => paths::lower_path(lw, p),
        _ => match expr::lower_expr(lw, e).kind {
            TExprKind::Place(p) => Some(p),
            _ => None,
        },
    }
}

type Written<'p> = (&'p Place, &'p str);

/// What pairing a join finds: its pin pairs, and the interfaces it joins whole.
#[derive(Default)]
struct Found {
    pairs: Vec<(Place, Place)>,
    interfaces: Vec<(Place, Place)>,
}

/// Pairs `l` with `r` as one `~` would, pushing the pin pairs and the interfaces joined whole;
/// whether they joined whole (two interfaces of one kind). `top` holds the map and `except` of the join as written: a pair
/// the checker found inside has none.
fn pair(
    lw: &mut Lower<'_>,
    at: At,
    (l, lname): Written<'_>,
    (r, rname): Written<'_>,
    top: Option<(Option<&ast::JoinMap>, Option<&ast::Except>)>,
    found: &mut Found,
) -> bool {
    let pairs = &mut found.pairs;
    let program = &lw.cx.program;
    let ls = shape(program, lw.def, &l.ty);
    let rs = shape(program, lw.def, &r.ty);
    match (&ls, &rs) {
        (Shape::Error, _) | (_, Shape::Error) => false,
        (Shape::Pin, Shape::Pin) => {
            pairs.push((l.clone(), r.clone()));
            false
        }
        (Shape::PinGroup, Shape::PinGroup) => {
            counts(lw, at, (l, lname), (r, rname));
            pairs.push((l.clone(), r.clone()));
            false
        }
        (Shape::Pin, Shape::Interface(d) | Shape::Thing(d)) => {
            pin_against(lw, at, rname, *d, lname);
            false
        }
        (Shape::Interface(d) | Shape::Thing(d), Shape::Pin) => {
            pin_against(lw, at, lname, *d, rname);
            false
        }
        (Shape::Interface(a), Shape::Interface(b)) if a == b => {
            if let Some((map, except)) = top
                && (map.is_some() || except.is_some())
            {
                let name = &lw.cx.program.def(*a).name;
                let message = format!(
                    "two {name}s join whole, pin by pin; a map is for ports of different kinds"
                );
                lw.cx.report(Diagnostic::error(MAP_SAME_KIND, at, message));
                return true;
            }
            whole(lw, l, r, found);
            true
        }
        (Shape::Interface(_) | Shape::Thing(_), Shape::Interface(_) | Shape::Thing(_)) => {
            by_name(lw, at, (l, lname), (r, rname), top, found);
            false
        }
        (Shape::Value, _) | (_, Shape::Value) => {
            let v = if ls == Shape::Value { lname } else { rname };
            let message =
                format!("`{v}` is a value: only pins and interfaces join; relate values with `==`");
            lw.cx.report(Diagnostic::error(JOIN_VALUE, at, message));
            false
        }
        (Shape::Group(a), Shape::Group(b)) if a == b => {
            counts(lw, at, (l, lname), (r, rname));
            pairs.push((l.clone(), r.clone()));
            false
        }
        _ => {
            let (g, o) = if matches!(ls, Shape::Group(_) | Shape::PinGroup) {
                (lname, rname)
            } else {
                (rname, lname)
            };
            let message = format!(
                "`{g}` is a group and `{o}` is not a group of its type: join one of its members, `{g}[0]`"
            );
            lw.cx.report(Diagnostic::error(JOIN_GROUP, at, message));
            false
        }
    }
}

/// Two groups join member `[i]` to member `[i]` (12 4.3.2), and the join is strict (05
/// 4.3.3): two counts the design fixes must be one. A count the solver picks or a member
/// gives is known only later.
fn counts(lw: &mut Lower<'_>, at: At, (l, lname): Written<'_>, (r, rname): Written<'_>) {
    let fixed = |ty: &Ty| match ty {
        Ty::Group {
            count: Count::Fixed(n),
            ..
        } => Some(*n),
        _ => None,
    };
    let (Some(a), Some(b)) = (fixed(&l.ty), fixed(&r.ty)) else {
        return;
    };
    if a == b {
        return;
    }
    let (long, short) = if a > b { (lname, b) } else { (rname, a) };
    let left_over: Vec<String> = (short..a.max(b))
        .map(|i| format!("`{long}[{i}]`"))
        .collect();
    let message = format!(
        "`{lname}` is a group of {a} and `{rname}` a group of {b}; a join pairs `[i]` with `[i]`, so these have no partner: {}",
        left_over.join(", ")
    );
    lw.cx.report(Diagnostic::error(NO_PARTNER, at, message));
}

/// `` `.supply` is a Rail and `.r1.a` is a pin: name the Rail's pin, `.supply.pos` ``
fn pin_against(lw: &mut Lower<'_>, at: At, pname: &str, def: DefId, pin: &str) {
    let program = &lw.cx.program;
    let d = program.def(def);
    let pin_name = pin.rsplit('.').next().unwrap_or(pin);
    let pins: Vec<&str> = d
        .members
        .iter()
        .filter(|m| {
            !m.support
                && m.origin != Origin::BuiltIn
                && shape(program, Some(def), &m.ty) == Shape::Pin
        })
        .map(|m| m.name.as_str())
        .collect();
    let chosen = pins
        .iter()
        .find(|&&p| p == pin_name)
        .or_else(|| pins.first())
        .copied();
    let message = match chosen {
        Some(p) => format!(
            "`{pname}` is a {0} and `{pin}` is a pin: name the {0}'s pin, `{pname}.{p}`",
            d.name
        ),
        None => format!(
            "`{pname}` is a {0} and `{pin}` is a pin: name one of the {0}'s pins",
            d.name
        ),
    };
    lw.cx
        .report(Diagnostic::error(PIN_AGAINST_INTERFACE, at, message));
}

/// Two interfaces of one definition: every pin at every depth with the pin of its name, and
/// each interface in them with the interface of its name.
fn whole(lw: &Lower<'_>, l: &Place, r: &Place, found: &mut Found) {
    found.interfaces.push((l.clone(), r.clone()));
    let program = &lw.cx.program;
    let Some((def, args, ids)) = ports(program, lw.def, &l.ty) else {
        return;
    };
    for m in ids {
        let lp = extend(program, l, def, m, &args);
        let rp = extend(program, r, def, m, &args);
        match shape(program, lw.def, &lp.ty) {
            Shape::Interface(_) => whole(lw, &lp, &rp, found),
            Shape::Error => {}
            _ => found.pairs.push((lp, rp)),
        }
    }
}

/// A member named in a map or `except`: one level deep, in the members of `ty`.
fn named_member(lw: &mut Lower<'_>, ty: &Ty, path: &ast::Path) -> Option<MemberId> {
    let PathSegment::Member(first) = path.segments.first()? else {
        return None;
    };
    if path.segments.len() > 1 || !path.dotted {
        let message = format!("a map names a member one level deep, `.{}`", first.name);
        lw.cx
            .report(Diagnostic::error(MAP_DEPTH, lw.at(path.span), message));
        return None;
    }
    match paths::member_step(lw, ty, first, true)? {
        (Step::Member(_, m), _) => Some(m),
        _ => None,
    }
}

/// Two ports of different definitions, by name (05 4.3).
fn by_name(
    lw: &mut Lower<'_>,
    at: At,
    (l, lname): Written<'_>,
    (r, rname): Written<'_>,
    top: Option<(Option<&ast::JoinMap>, Option<&ast::Except>)>,
    found: &mut Found,
) {
    let program = &lw.cx.program;
    let (Some((ldef, largs, lports)), Some((rdef, rargs, rports))) =
        (ports(program, lw.def, &l.ty), ports(program, lw.def, &r.ty))
    else {
        return;
    };
    let mut lleft: Vec<MemberId> = lports.clone();
    let mut rleft: Vec<MemberId> = rports.clone();
    let (map, except) = top.unwrap_or((None, None));
    let mut mapped = Vec::new();
    if let Some(map) = map {
        for p in &map.pairs {
            let x = named_member(lw, &l.ty, &p.left);
            let y = named_member(lw, &r.ty, &p.right);
            if let (Some(x), Some(y)) = (x, y) {
                lleft.retain(|&m| m != x);
                rleft.retain(|&m| m != y);
                mapped.push((x, y));
            }
        }
    }
    if let Some(except) = except {
        for path in &except.members {
            let Some(PathSegment::Member(name)) = path.segments.first() else {
                continue;
            };
            let program = &lw.cx.program;
            let in_l = program.def(ldef).member_named(&name.name);
            let in_r = program.def(rdef).member_named(&name.name);
            if path.segments.len() > 1 || !path.dotted {
                let message = format!("a map names a member one level deep, `.{}`", name.name);
                lw.cx
                    .report(Diagnostic::error(MAP_DEPTH, lw.at(path.span), message));
                continue;
            }
            if in_l.is_none() && in_r.is_none() {
                paths::member_step(lw, &l.ty, name, true);
                continue;
            }
            lleft.retain(|&m| Some(m) != in_l);
            rleft.retain(|&m| Some(m) != in_r);
        }
    }
    let program = &lw.cx.program;
    let mut by_names = Vec::new();
    let mut unmatched_l = Vec::new();
    for &m in &lleft {
        let name = &program.member(ldef, m).name;
        match rleft
            .iter()
            .copied()
            .find(|&n| &program.member(rdef, n).name == name)
        {
            Some(n) => by_names.push((m, n)),
            None => unmatched_l.push(m),
        }
    }
    let unmatched_r: Vec<MemberId> = rleft
        .iter()
        .copied()
        .filter(|n| !by_names.iter().any(|(_, b)| b == n))
        .collect();
    for (x, y) in mapped.into_iter().chain(by_names) {
        let program = &lw.cx.program;
        let lp = extend(program, l, ldef, x, &largs);
        let rp = extend(program, r, rdef, y, &rargs);
        let ln = format!("{lname}.{}", program.member(ldef, x).name);
        let rn = format!("{rname}.{}", program.member(rdef, y).name);
        pair(lw, at, (&lp, &ln), (&rp, &rn), None, found);
    }
    if unmatched_l.is_empty() && unmatched_r.is_empty() {
        return;
    }
    let program = &lw.cx.program;
    let rnames: Vec<&str> = unmatched_r
        .iter()
        .map(|&n| program.member(rdef, n).name.as_str())
        .collect();
    let mut items = Vec::new();
    for &m in &unmatched_l {
        let name = program.member(ldef, m).name.as_str();
        let near = if top.is_some() {
            partner(name, &rnames)
        } else {
            None
        };
        items.push(match near {
            Some(n) => format!("`{lname}.{name}` (did you mean `{{ .{name} ~ .{n} }}`?)"),
            None => format!("`{lname}.{name}`"),
        });
    }
    for n in &rnames {
        items.push(format!("`{rname}.{n}`"));
    }
    let message = format!(
        "these have no partner: {}; pair them in `{{ }}`, or leave them out with `except`",
        items.join(", ")
    );
    lw.cx.report(Diagnostic::error(NO_PARTNER, at, message));
}

/// A near name on the other side, for a map pair to suggest: a typo, or one name ending the
/// other (`gpio5` and `io5`).
fn partner<'a>(name: &str, others: &[&'a str]) -> Option<&'a str> {
    did_you_mean(name, others.iter().copied()).or_else(|| {
        others
            .iter()
            .copied()
            .find(|o| !o.is_empty() && (name.ends_with(o) || o.ends_with(name)))
    })
}

/// A type as a message inside `lw`'s definition names it.
pub(crate) fn ty_name(lw: &Lower<'_>, ty: &Ty) -> String {
    match lw.def {
        Some(d) => display::ty_in(&lw.cx.program, d, ty),
        None => display::ty(&lw.cx.program, ty),
    }
}
