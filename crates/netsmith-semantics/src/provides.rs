//! Providers (page 06, 4.4–4.5): conformance to the generic, the provider index, one kind
//! of provider per generic, "nothing provides", type arguments against their bounds.
//!
//! - **The index** lists, for every generic, each definition that provides it, directly or
//!   through a generic it provides, in the order the program holds them (std and the
//!   project's files in their listing order, 13 4.4.3). A generic is not a provider.
//! - **`provides`** is written by a part, a module, an interface or a generic, never a board
//!   or a system (4.4.1: a generic is not in its list, but 4.6.1 and 06 3 need `.process:
//!   TwoLayer`, a generic, to provide `Process`), and names a generic only. An interface
//!   provides only a generic of values, with no pins (4.2.3).
//! - **Conformance** (4.4.1, 4.4.4): a provider does not declare a member of its generic
//!   again, but for a part member (4.3.1), which a part fills in its support section with the
//!   member's type or one that provides it, and must fill when it is not `optional`; a pin row that gives a generic's pin is of the kind the generic states, and its
//!   absolute limits are at least as strict, against the same pin (07 4.1.6). A row that
//!   states none inherits the generic's (the owner, 2026-12-22).
//! - **One kind of provider** per generic (4.3.3), and a member of a generic type has at
//!   least one provider (4.3.2).
//! - **A type parameter's bound** is a generic (4.5.4).
//! - **A type argument** provides its parameter's bound (4.5.4): a definition that provides
//!   it, the bound itself, or a type parameter whose bound does.
//! - **A generic narrows a part's member** (a built-in, or one of `Part`'s) only when every
//!   provider is a part (open question 13).
//!
//! Awaiting the owner's wording (open question 22): `provides` written by a board or a
//! system, a bound that is not a generic, `provides` naming a part or a module,
//! an interface providing a generic with pins, a limit less strict than the generic's, and a
//! generic narrowing a part's member that a module or an interface provides.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_syntax::ast::{self, ExprKind, PathSegment, StmtKind};

use crate::check::{Asts, Cx};
use crate::consts::ConstRange;
use crate::diag::Diagnostic;
use crate::display;
use crate::ids::{DefId, MemberId};
use crate::ir::{Base, DefKind, Dim, Member, Origin, Place, Program, ProviderIndex, QTy, Step, Ty};
use crate::kinds::{self, each_stmt};
use crate::source::{At, FileId};

/// `provides` naming what is not a generic.
pub const NOT_A_GENERIC: &str = "06-provides-not-generic";
/// An interface providing a generic with pins (awaiting the owner's wording).
pub const INTERFACE_PROVIDES_PINS: &str = "06-interface-provides-pins";
/// A provider that declares the generic's member again.
pub const REDECLARED: &str = "06-provider-redeclares";
/// A part provider that leaves a generic's required part member empty (06 4.4.1).
pub const NOT_FILLED: &str = "06-member-not-filled";
/// A part provider that fills a generic's part member with a type that does not provide the
/// member's (06 4.4.1).
pub const FILL_NOT_PROVIDER: &str = "06-fill-not-provider";
/// A provider's pin of another kind than the generic's.
pub const PIN_KIND: &str = "06-provider-pin-kind";
/// A provider's absolute limit less strict than the generic's (awaiting the owner's wording).
pub const LIMITS: &str = "06-provider-limits";
/// A generic provided by more than one kind of definition.
pub const PROVIDER_KINDS: &str = "06-provider-kinds";
/// A member of a generic type that nothing provides.
pub const NOTHING_PROVIDES: &str = "06-nothing-provides";
/// A type argument that does not provide its parameter's bound.
pub const ARGUMENT_BOUND: &str = "06-argument-bound";
/// A board or a system that provides a generic (awaiting the owner's wording).
pub const CANNOT_PROVIDE: &str = "06-cannot-provide";
/// A type parameter whose bound is not a generic (awaiting the owner's wording).
pub const BOUND_NOT_GENERIC: &str = "06-bound-not-generic";
/// A generic narrowing a part's member while a provider is not a part (open question 13;
/// awaiting the owner's wording).
pub const GENERIC_PART_MEMBER: &str = "06-generic-part-member";

/// Whether `a` provides the generic `g`: directly, or through a generic it provides.
pub fn provides(program: &Program, a: DefId, g: DefId) -> bool {
    fn go(program: &Program, a: DefId, g: DefId, seen: &mut BTreeSet<DefId>) -> bool {
        if !seen.insert(a) {
            return false;
        }
        program.def(a).provides.iter().any(|&p| {
            p == g || (program.def(p).kind == DefKind::Generic && go(program, p, g, seen))
        })
    }
    go(program, a, g, &mut BTreeSet::new())
}

/// Builds `Program::providers` and checks every provider and type argument.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    cx.program.providers = index(&cx.program);
    let mut found = Vec::new();
    for i in 0..cx.program.defs.len() {
        let def = DefId::new(i);
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        let Some(d) = asts.definition(item) else {
            continue;
        };
        let file = asts.file_of(item);
        heads(cx, def, file, d, &mut found);
        redeclared(&cx.program, def, &mut found);
        if cx.program.def(def).kind == DefKind::Part {
            let inherit = rows(&cx.program, def, &mut found);
            let rows = &mut cx.program.defs[def.index()].pins;
            for ((t, r), max, limit, from) in inherit {
                let facts = &mut rows[t].rows[r].facts;
                if max {
                    facts.abs_max = Some(limit);
                } else {
                    facts.abs_min = Some(limit);
                }
                if facts.from.is_none() {
                    facts.from = Some(from);
                }
            }
        }
        if cx.program.def(def).kind == DefKind::Generic {
            part_members(&cx.program, def, file, d, &mut found);
        }
        uses(cx, def, &mut found);
    }
    kinds_of_providers(&cx.program, &mut found);
    for d in found {
        cx.report(d);
    }
}

/// Every generic's providers.
fn index(program: &Program) -> ProviderIndex {
    let mut providers: BTreeMap<DefId, Vec<DefId>> = BTreeMap::new();
    for (i, d) in program.defs.iter().enumerate() {
        if d.kind != DefKind::Generic {
            continue;
        }
        let g = DefId::new(i);
        let list: Vec<DefId> = (0..program.defs.len())
            .map(DefId::new)
            .filter(|&a| {
                let ad = program.def(a);
                ad.module.is_some() && ad.kind != DefKind::Generic && provides(program, a, g)
            })
            .collect();
        if !list.is_empty() {
            providers.insert(g, list);
        }
    }
    ProviderIndex { providers }
}

/// What a definition's head says it provides: generics only, and for an interface, a generic
/// of values only.
fn heads(cx: &Cx, def: DefId, file: FileId, d: &ast::Definition, out: &mut Vec<Diagnostic>) {
    let program = &cx.program;
    let this = program.def(def);
    for (p, param) in d.params.iter().zip(&this.params) {
        let Some(bound) = param.bound else {
            continue;
        };
        let bd = program.def(bound);
        if bd.kind != DefKind::Generic {
            out.push(Diagnostic::error(
                BOUND_NOT_GENERIC,
                At::new(file, p.bound.span),
                format!(
                    "a bound is a generic, and `{}` is {}: bound {} by a generic that {} provides",
                    bd.name,
                    display::kind_words(bd.kind),
                    param.name,
                    bd.name
                ),
            ));
        }
    }
    if !d.provides.is_empty() && matches!(this.kind, DefKind::Board | DefKind::System) {
        let first = &d.provides[0];
        out.push(Diagnostic::error(
            CANNOT_PROVIDE,
            At::new(file, first.span),
            format!(
                "{} provides no generic: only a part, a module, an interface or a generic provides one",
                display::kind_words(this.kind)
            ),
        ));
    }
    for name in &d.provides {
        let Some(&g) = this
            .provides
            .iter()
            .find(|&&g| program.def(g).name == name.name)
        else {
            continue;
        };
        let gd = program.def(g);
        let at = At::new(file, name.span);
        if gd.kind != DefKind::Generic {
            let verb = if gd.kind == DefKind::Interface {
                "joins"
            } else {
                "holds"
            };
            out.push(Diagnostic::error(
                NOT_A_GENERIC,
                at,
                format!(
                    "`{}` is {}: {} {verb} one, and provides only a generic",
                    gd.name,
                    display::kind_words(gd.kind),
                    display::kind_words(this.kind)
                ),
            ));
        } else if this.kind == DefKind::Interface && kinds::has_pins(program, g) {
            out.push(Diagnostic::error(
                INTERFACE_PROVIDES_PINS,
                at,
                format!(
                    "{} has pins, and an interface provides only a generic of values (such as a process); make {} a part or a module",
                    gd.name, this.name
                ),
            ));
        }
    }
}

/// The generic that declares a member at first: following `Origin::Inherited` back.
fn declarer(program: &Program, g: DefId, m: MemberId) -> DefId {
    match program.member(g, m).origin {
        Origin::Inherited { from, member } => declarer(program, from, member),
        _ => g,
    }
}

/// A member of a generic that the provider declares again; a part member (06 4.3.1) a part
/// fills, or leaves empty.
fn redeclared(program: &Program, def: DefId, out: &mut Vec<Diagnostic>) {
    let d = program.def(def);
    let mut seen = BTreeSet::new();
    for (&(g, gm), &own) in &d.inherited {
        if program.def(g).kind != DefKind::Generic || !d.provides.contains(&g) {
            continue;
        }
        let member = d.member(own);
        let theirs = program.member(g, gm);
        if d.kind == DefKind::Part && kinds::is_part_member(program, g, theirs) {
            if seen.insert(own) {
                fill(program, def, g, gm, member, out);
            }
            continue;
        }
        let at = match member.origin {
            Origin::Declared(at) | Origin::Offer(at) => at,
            _ => continue,
        };
        if theirs.origin == Origin::BuiltIn || !seen.insert(own) {
            continue;
        }
        let by = declarer(program, g, gm);
        out.push(Diagnostic::error(
            REDECLARED,
            at,
            format!(
                "`.{}` is declared by {}, which this {} provides; do not declare it again",
                member.name,
                program.def(by).name,
                d.kind.word()
            ),
        ));
    }
}

/// A part's member `member` for the part member `gm` of its generic `g` (06 4.4.1): declared
/// in its support section, of the member's type or one that provides it; or not declared, which
/// only an `optional` one may be. One declared outside the section is `kinds.rs`'s
/// (`06-part-holds-part`).
fn fill(
    program: &Program,
    def: DefId,
    g: DefId,
    gm: MemberId,
    member: &Member,
    out: &mut Vec<Diagnostic>,
) {
    let theirs = program.member(g, gm);
    let by = program.def(declarer(program, g, gm)).name.as_str();
    let at = match member.origin {
        Origin::Declared(at) | Origin::Offer(at) => at,
        _ => {
            if !theirs.optional {
                out.push(Diagnostic::error(
                    NOT_FILLED,
                    program.def(def).at,
                    format!(
                        "{by}'s `.{}` is a part every provider carries; declare it in the support section",
                        theirs.name
                    ),
                ));
            }
            return;
        }
    };
    let have = kinds::head(&member.ty);
    let circuit = have.is_some_and(|h| kinds::is_circuit(program, h));
    if !member.support {
        // A part or a module outside the section is `06-part-holds-part`; anything else
        // declares the generic's member again.
        if !circuit {
            out.push(Diagnostic::error(
                REDECLARED,
                at,
                format!(
                    "`.{}` is declared by {by}, which this part provides; do not declare it again",
                    member.name
                ),
            ));
        }
        return;
    }
    let Some(want) = kinds::head(&theirs.ty) else {
        return;
    };
    if member.ty == Ty::Error || have.is_some_and(|h| h == want || provides(program, h, want)) {
        return;
    }
    let named = match have {
        Some(h) => program.def(h).name.clone(),
        None => display::ty_in(program, def, &member.ty),
    };
    out.push(Diagnostic::error(
        FILL_NOT_PROVIDER,
        at,
        format!(
            "{by}'s `.{}` is {}, and {named} does not provide it",
            theirs.name,
            display::with_article(&program.def(want).name),
        ),
    ));
}

/// A limit a row inherits from its generic: the row (table, row), whether it is the
/// `abs_max`, the limit, and the pin it is against, in the part's terms.
type Inherited = ((usize, usize), bool, ConstRange, Place);

/// The pin rows of a part that give a generic's pin: its kind, and its absolute limits. Two
/// limits are compared only when they are against one pin: the generic's `from`, put in
/// the part's terms, is the row's. A row that states no limit inherits the generic's (the
/// owner, 2026-12-22): those are returned, for the caller to put in the row.
fn rows(program: &Program, def: DefId, out: &mut Vec<Diagnostic>) -> Vec<Inherited> {
    let this = program.def(def);
    // A limit is of a pin's voltage (07 4.1.1).
    let q = QTy::of(Dim::VOLT);
    let mut inherit = Vec::new();
    let all = this.pins.iter().enumerate().flat_map(|(t, table)| {
        table
            .rows
            .iter()
            .enumerate()
            .map(move |(r, row)| ((t, r), row))
    });
    for (index, row) in all {
        let Some((g, pin)) = generic_pin(program, this, &row.pin) else {
            continue;
        };
        let Some(facts) = &pin.pin else {
            continue;
        };
        let generic = &program.def(g).name;
        let written = display::steps_text(program, &row.pin.steps);
        if let (Some(kind), Some(ours)) = (facts.kind, row.facts.kind)
            && kind != ours
        {
            out.push(Diagnostic::error(
                PIN_KIND,
                row.kind_at,
                format!(
                    "{generic}'s `{written}` is {}, but this part's is {}",
                    kind.word(),
                    ours.word()
                ),
            ));
        }
        let limits = [
            (&row.facts.abs_max, &facts.abs_max, row.abs_max_at, true),
            (&row.facts.abs_min, &facts.abs_min, row.abs_min_at, false),
        ];
        for (ours, theirs, at, max) in limits {
            let Some(theirs) = theirs else {
                continue;
            };
            let word = if max { "abs_max" } else { "abs_min" };
            let stated = display::literal(theirs, q);
            let (Some(ours), Some(at)) = (ours, at) else {
                // A row that states no limit has the generic's.
                if let Some(from) = own_from(def, this, facts.from.as_ref()) {
                    inherit.push((index, max, *theirs, from));
                }
                continue;
            };
            match same_from(program, this, facts.from.as_ref(), row.facts.from.as_ref()) {
                From::Same => {}
                // `from` is missing or names no pin: `types.rs` says so.
                From::Unknown => continue,
                From::Other { theirs, ours } => {
                    out.push(Diagnostic::error(
                        LIMITS,
                        at,
                        format!(
                            "{generic}'s `{written}` has {word} {stated} from `{theirs}`, and this part's is from `{ours}`; a provider's limits are against the pin its generic's are"
                        ),
                    ));
                    continue;
                }
            }
            if !less_strict(ours, theirs, max) {
                continue;
            }
            out.push(Diagnostic::error(
                LIMITS,
                at,
                format!(
                    "{generic}'s `{written}` has {word} {stated}, and this part's {} is less strict; a provider's limits are at least as strict as its generic's",
                    display::literal(ours, q)
                ),
            ));
        }
    }
    inherit
}

/// The generic's `from` (written from the generic's block) in the part's terms.
fn own_from(def: DefId, this: &crate::ir::Def, theirs: Option<&Place>) -> Option<Place> {
    let theirs = theirs?;
    let (Step::Member(g, m), rest) = theirs.steps.split_first()? else {
        return None;
    };
    let own = *this.inherited.get(&(*g, *m))?;
    let mut steps = vec![Step::Member(def, own)];
    steps.extend(rest.iter().cloned());
    Some(Place {
        base: Base::Block,
        steps,
        ty: theirs.ty.clone(),
        at: theirs.at,
    })
}

/// Whether a generic's limits and a row's are against one pin.
enum From {
    Same,
    /// Against two pins, as written: the generic's `from`, and the row's.
    Other {
        theirs: String,
        ours: String,
    },
    /// Not known: a `from` is missing, or does not resolve.
    Unknown,
}

/// Whether a generic's limits and a row's are against one pin: the generic's `from` (written
/// from the generic's block) is the row's once its first member is put as the part's.
fn same_from(
    program: &Program,
    this: &crate::ir::Def,
    theirs: Option<&Place>,
    ours: Option<&Place>,
) -> From {
    let (Some(theirs), Some(ours)) = (theirs, ours) else {
        return From::Unknown;
    };
    let Some((Step::Member(g, m), rest)) = theirs.steps.split_first() else {
        return From::Unknown;
    };
    let Some(&own) = this.inherited.get(&(*g, *m)) else {
        return From::Unknown;
    };
    let same = match ours.steps.split_first() {
        Some((Step::Member(_, first), tail)) => *first == own && tail == rest,
        _ => false,
    };
    if same {
        From::Same
    } else {
        From::Other {
            theirs: display::steps_text(program, &theirs.steps),
            ours: display::steps_text(program, &ours.steps),
        }
    }
}

/// Whether the provider's limit `ours` lets more through than the generic's `theirs`.
fn less_strict(ours: &ConstRange, theirs: &ConstRange, max: bool) -> bool {
    if max {
        match (ours.hi.or(ours.lo), theirs.lo.or(theirs.hi)) {
            (Some(o), Some(t)) => o > t,
            _ => false,
        }
    } else {
        match (ours.lo.or(ours.hi), theirs.hi.or(theirs.lo)) {
            (Some(o), Some(t)) => o < t,
            _ => false,
        }
    }
}

/// The generic pin a pin row's place names, when its first member is one the part has from a
/// generic: the generic, and the pin's member (a member of the generic, or of an interface
/// it declares).
fn generic_pin<'p>(
    program: &'p Program,
    this: &crate::ir::Def,
    place: &Place,
) -> Option<(DefId, &'p Member)> {
    if place.base != Base::Block || place.ty != Ty::Pin {
        return None;
    }
    let (Step::Member(_, own), rest) = place.steps.split_first()? else {
        return None;
    };
    let Origin::Inherited { from, member } = this.member(*own).origin else {
        return None;
    };
    if program.def(from).kind != DefKind::Generic {
        return None;
    }
    let mut m = program.member(from, member);
    for step in rest {
        let Step::Member(d, id) = step else {
            return None;
        };
        m = program.member(*d, *id);
    }
    Some((from, m))
}

/// A generic that narrows a part's member (a built-in, or one it has from `Part`) while a
/// provider is not a part.
fn part_members(
    program: &Program,
    def: DefId,
    file: FileId,
    d: &ast::Definition,
    out: &mut Vec<Diagnostic>,
) {
    let this = program.def(def);
    let Some(&other) = program
        .providers
        .of(def)
        .iter()
        .find(|&&p| program.def(p).kind != DefKind::Part)
    else {
        return;
    };
    let mut lefts = Vec::new();
    each_stmt(&d.body, &mut |s| {
        if let StmtKind::Relation(r) = &s.kind
            && let ExprKind::Path(p) = &r.left.kind
            && p.dotted
            && let [PathSegment::Member(name)] = p.segments.as_slice()
        {
            lefts.push(name);
        }
    });
    for name in lefts {
        let Some(m) = this.member_named(&name.name) else {
            continue;
        };
        let part_member = match this.member(m).origin {
            Origin::BuiltIn => true,
            Origin::Inherited { from, .. } => Some(from) == program.builtins.part,
            _ => false,
        };
        if !part_member {
            continue;
        }
        let od = program.def(other);
        out.push(Diagnostic::error(
            GENERIC_PART_MEMBER,
            At::new(file, name.span),
            format!(
                "`.{}` is a part's member, and {} provides {} as {}; a generic narrows a part's member only when every provider is a part",
                name.name,
                od.name,
                this.name,
                display::kind_words(od.kind)
            ),
        ));
    }
}

/// The members a definition declares: of a generic nothing provides, and with type arguments
/// that do not provide their bounds.
fn uses(cx: &Cx, def: DefId, out: &mut Vec<Diagnostic>) {
    let program = &cx.program;
    for m in &program.def(def).members {
        let at = match m.origin {
            Origin::Declared(at) | Origin::Offer(at) => at,
            _ => continue,
        };
        if let Some(h) = kinds::head(&m.ty)
            && program.def(h).kind == DefKind::Generic
            && program.providers.of(h).is_empty()
        {
            out.push(Diagnostic::error(
                NOTHING_PROVIDES,
                at,
                format!("no part in scope provides {}", program.def(h).name),
            ));
        }
        arguments(program, def, &m.ty, at, out);
    }
}

/// Each type argument in `ty` against its parameter's bound.
fn arguments(program: &Program, ctx: DefId, ty: &Ty, at: At, out: &mut Vec<Diagnostic>) {
    match ty {
        Ty::Inst { def, args } => {
            let target = program.def(*def);
            for (i, arg) in args.iter().enumerate() {
                arguments(program, ctx, arg, at, out);
                let Some(param) = target.params.get(i) else {
                    continue;
                };
                let Some(bound) = param.bound else {
                    continue;
                };
                let ok = match arg {
                    Ty::Error => true,
                    Ty::Inst { def: a, .. } => *a == bound || provides(program, *a, bound),
                    Ty::Param(p) => program
                        .def(ctx)
                        .params
                        .get(p.index())
                        .and_then(|p| p.bound)
                        .is_none_or(|b| b == bound || provides(program, b, bound)),
                    _ => false,
                };
                if !ok {
                    out.push(Diagnostic::error(
                        ARGUMENT_BOUND,
                        at,
                        format!(
                            "{}'s {} must provide {}, and {} does not",
                            target.name,
                            param.name,
                            program.def(bound).name,
                            display::ty_in(program, ctx, arg)
                        ),
                    ));
                }
            }
        }
        Ty::Group { elem, .. } | Ty::Optional(elem) | Ty::Set(elem) => {
            arguments(program, ctx, elem, at, out)
        }
        _ => {}
    }
}

/// Every generic's providers are of one kind.
fn kinds_of_providers(program: &Program, out: &mut Vec<Diagnostic>) {
    const ORDER: [DefKind; 5] = [
        DefKind::Part,
        DefKind::Module,
        DefKind::Interface,
        DefKind::Board,
        DefKind::System,
    ];
    for (&g, list) in &program.providers.providers {
        let groups: Vec<(DefKind, Vec<&str>)> = ORDER
            .iter()
            .filter_map(|&k| {
                let names: Vec<&str> = list
                    .iter()
                    .filter(|&&p| program.def(p).kind == k)
                    .map(|&p| program.def(p).name.as_str())
                    .collect();
                (!names.is_empty()).then_some((k, names))
            })
            .collect();
        if groups.len() < 2 {
            continue;
        }
        let parts: Vec<String> = groups
            .iter()
            .map(|(k, names)| format!("by {}s ({})", k.word(), names.join(", ")))
            .collect();
        let (last, rest) = parts.split_last().expect("two kinds");
        let gd = program.def(g);
        let at = if gd.module.is_some() {
            gd.at
        } else {
            let second = groups[1].0;
            let p = list
                .iter()
                .copied()
                .find(|&p| program.def(p).kind == second)
                .expect("a provider of the kind");
            program.def(p).at
        };
        out.push(Diagnostic::error(
            PROVIDER_KINDS,
            at,
            format!(
                "{} is provided {} and {last}; a generic's providers are of one kind",
                gd.name,
                rest.join(", ")
            ),
        ));
    }
}
