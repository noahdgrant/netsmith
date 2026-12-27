//! An S-expression print of a [`Board`], one table row a line, for tests and snapshots.
//!
//! Every reference is printed by what it names: an instance, a pin or a slot by its path
//! (`.reg.ic.en`, design 1.2), a net by its index and name, a class by its index. A table
//! with no rows prints nothing.
//!
//! ```text
//! (board BuckSupply
//!   (inst . BuckSupply board)
//!   (inst .input Rail interface)
//!   (pin .input.pos port (net 0))
//!   (net 0 "VIN" given .input.pos .reg.vin.pos)
//!   (slot .input.voltage Voltage (class 3))
//!   ...)
//! ```
//!
//! This file belongs to EP0.

use std::fmt::Write;

use netsmith_semantics::ir::{AggKind, CurveKind, MathFn, Program, Ty};
use netsmith_semantics::{Severity, display};

use crate::choices::{ChoiceKey, ChoiceSlot};
use crate::messages::{inst_path, pin_path, slot_path};
use crate::model::{
    Answer, Board, BranchState, ChainLink, CountRef, Design, IExpr, IPiece, InstId, InstKind, Mult,
    NetName, Operand, OrderRowsRef, PinSource, Slotted, Why, Yields,
};

/// The board, one row a line.
pub fn board(program: &Program, b: &Board) -> String {
    let mut p = Printer {
        program,
        b,
        out: String::new(),
    };
    p.board();
    p.out
}

/// A whole run: the board as [`board`] prints it, then each open choice point (`(open
/// reg/Provider BuckConverter (candidates Buck))`) and, for a system, its boards, links and
/// carried ports. For the gate's snapshots.
pub fn elaborated(program: &Program, e: &crate::Elaborated) -> String {
    let b = &e.board;
    let mut p = Printer {
        program,
        b,
        out: String::new(),
    };
    p.board();
    for o in &e.open {
        let candidates: Vec<&str> = o.candidates.iter().map(|&d| p.def_name(d)).collect();
        let s = format!(
            "(open {} {} (candidates {}))",
            key(&o.key),
            p.def_name(o.generic),
            candidates.join(" ")
        );
        p.out.push_str(&s);
        p.out.push('\n');
    }
    if let Some(sys) = &e.system {
        let boards: Vec<String> = sys.boards.iter().map(|&i| p.inst(i)).collect();
        p.out
            .push_str(&format!("(system (boards {})\n", boards.join(" ")));
        for l in &sys.links {
            let mate = if l.mate { " mate" } else { "" };
            let s = format!("(link {} {}{mate})", p.pin(l.left), p.pin(l.right));
            p.line(s);
        }
        for c in &sys.carried {
            let s = format!("(carried {} {})", p.inst(c.left), p.inst(c.right));
            p.line(s);
        }
        p.out.push_str(")\n");
    }
    p.out
}

/// One expression, as [`board`] prints it.
pub fn expr(program: &Program, b: &Board, e: &IExpr) -> String {
    Printer {
        program,
        b,
        out: String::new(),
    }
    .expr(e)
}

/// One answer of a circuit question.
pub fn answer(program: &Program, b: &Board, a: &Answer) -> String {
    let p = Printer {
        program,
        b,
        out: String::new(),
    };
    match a {
        Answer::Expr(e) => p.expr(e),
        Answer::Insts(list) => {
            let items: Vec<String> = list
                .iter()
                .map(|(i, m)| format!("{}{}", inst_path(b, *i), p.mult(m)))
                .collect();
            format!("(insts {})", items.join(" "))
        }
        Answer::Inst(i) => inst_path(b, *i),
        Answer::Absent => "absent".to_string(),
        Answer::Pending(keys) => format!("(pending {})", keys_text(keys)),
        Answer::Unknown => "unknown".to_string(),
    }
}

/// A choice key as `reg/Provider` or `reg/Arg(0)`.
pub fn key(k: &ChoiceKey) -> String {
    match k.slot {
        ChoiceSlot::Provider => format!("{}/Provider", k.inst),
        ChoiceSlot::Arg(p) => format!("{}/Arg({})", k.inst, p.index()),
    }
}

fn keys_text(keys: &[ChoiceKey]) -> String {
    keys.iter().map(key).collect::<Vec<_>>().join(" ")
}

struct Printer<'a> {
    program: &'a Program,
    b: &'a Board,
    out: String,
}

impl Printer<'_> {
    fn line(&mut self, s: String) {
        let _ = writeln!(self.out, "  {s}");
    }

    fn def_name(&self, def: netsmith_semantics::ids::DefId) -> &str {
        &self.program.def(def).name
    }

    fn inst(&self, i: InstId) -> String {
        inst_path(self.b, i)
    }

    fn pin(&self, p: crate::model::PinId) -> String {
        pin_path(self.program, self.b, p)
    }

    fn slot(&self, s: crate::model::SlotId) -> String {
        slot_path(self.program, self.b, s)
    }

    fn ty(&self, ty: &Ty) -> String {
        display::ty(self.program, ty)
    }

    fn mult(&self, m: &Mult) -> String {
        if m.is_one() {
            String::new()
        } else {
            format!(" (tail {})", factors(m))
        }
    }

    fn board(&mut self) {
        let b = self.b;
        let head = format!("(board {}", self.def_name(b.def));
        let _ = writeln!(self.out, "{head}");
        for inst in &b.insts {
            let kind = match inst.kind {
                InstKind::Board => "board",
                InstKind::Module => "module",
                InstKind::Part => "part",
                InstKind::Interface => "interface",
                InstKind::Contract => "contract",
                InstKind::Offer => "offer",
                InstKind::Taker => "taker",
            };
            let mut s = format!("(inst {} {}", inst.path.dotted(), self.def_name(inst.def));
            if !inst.args.is_empty() {
                let args: Vec<String> = inst.args.iter().map(|a| self.ty(a)).collect();
                let _ = write!(s, "<{}>", args.join(", "));
            }
            let _ = write!(s, " {kind}");
            if let Some(g) = inst.stands_for {
                let _ = write!(s, " (stands-for {})", self.def_name(g));
            }
            if inst.support {
                s.push_str(" support");
            }
            s.push_str(&self.mult(&inst.mult));
            for (m, slotted) in inst.members.iter().enumerate() {
                let name = &self
                    .program
                    .member(inst.def, netsmith_semantics::ids::MemberId::new(m))
                    .name;
                match slotted {
                    Slotted::Absent(arm) => {
                        let _ = write!(s, " (absent .{name} {}:{})", arm.branch.index(), arm.arm);
                    }
                    Slotted::Undecided(arm) => {
                        let _ =
                            write!(s, " (undecided .{name} {}:{})", arm.branch.index(), arm.arm);
                    }
                    Slotted::Waiting(_) => {
                        let _ = write!(s, " (waiting .{name})");
                    }
                    Slotted::Group(g) => {
                        let count = match g.count {
                            CountRef::Fixed(n) => n.to_string(),
                            CountRef::Var(c) => format!("#{}", c.index()),
                            CountRef::Member(slot) => self.slot(slot),
                        };
                        let tail = if g.tail.is_some() { " tail" } else { "" };
                        let _ = write!(s, " (group .{name} {} {count}{tail})", g.explicit.len());
                    }
                    Slotted::NotGiven => {
                        let _ = write!(s, " (not-given .{name})");
                    }
                    Slotted::Inst(_) | Slotted::Pin(_) | Slotted::Value(_) => {}
                }
            }
            s.push(')');
            self.line(s);
        }
        for (i, pin) in b.pins.iter().enumerate() {
            let source = match &pin.source {
                PinSource::Row {
                    table,
                    row,
                    packages,
                } => {
                    let mut s = format!("row {table}:{row}");
                    if let Some(pk) = packages {
                        let list: Vec<String> = pk.iter().map(|p| format!("{p:?}")).collect();
                        let _ = write!(s, " (packages {})", list.join(" "));
                    }
                    s
                }
                PinSource::Alias(to) => format!("alias {}", self.pin(*to)),
                PinSource::Port => "port".to_string(),
                PinSource::Line(l) => format!("line {}", l.index()),
                PinSource::Contract => "contract".to_string(),
                PinSource::Area => "area".to_string(),
            };
            let path = self.pin(crate::model::PinId::new(i));
            let s = format!(
                "(pin {path} {source} (net {}){})",
                pin.net.index(),
                self.mult(&pin.mult)
            );
            self.line(s);
        }
        for (i, net) in b.nets.iter().enumerate() {
            let (name, how) = match &net.name {
                NetName::Given(n, _) => (n, "given"),
                NetName::Default(n, _) => (n, "default"),
                NetName::Derived(n) => (n, "derived"),
            };
            let pins: Vec<String> = net.pins.iter().map(|p| self.pin(*p)).collect();
            let boundary = if net.boundary { " boundary" } else { "" };
            self.line(format!(
                "(net {i} {name:?} {how}{boundary}{} {})",
                self.mult(&net.mult),
                pins.join(" ")
            ));
        }
        for (i, slot) in b.slots.iter().enumerate() {
            let optional = if slot.optional { " optional" } else { "" };
            let s = format!(
                "(slot {} {}{optional} (class {}){})",
                self.slot(crate::model::SlotId::new(i)),
                self.ty(&slot.ty),
                slot.class.index(),
                self.mult(&slot.mult)
            );
            self.line(s);
        }
        for (i, class) in b.classes.iter().enumerate() {
            let slots: Vec<String> = class.slots.iter().map(|s| self.slot(*s)).collect();
            let mut s = format!("(class {i} ({})", slots.join(" "));
            if let Some(v) = &class.narrowed {
                let ty = class
                    .slots
                    .first()
                    .map(|s| b.slot(*s).ty.clone())
                    .unwrap_or(Ty::Error);
                let _ = write!(s, " (narrowed {})", display::value(self.program, v, &ty));
            }
            if !class.narrowings.is_empty() {
                let list: Vec<String> = class
                    .narrowings
                    .iter()
                    .map(|r| format!("@{}", r.index()))
                    .collect();
                let _ = write!(s, " (narrowings {})", list.join(" "));
            }
            if let Some(d) = class.default {
                let _ = write!(s, " (default @{})", d.index());
            }
            if let Some(o) = class.from_order {
                let _ = write!(s, " (order {})", o.index());
            }
            let design = match &class.design {
                Design::Known(v) => {
                    let ty = class
                        .slots
                        .first()
                        .map(|s| b.slot(*s).ty.clone())
                        .unwrap_or(Ty::Error);
                    format!("(known {})", display::value(self.program, v, &ty))
                }
                Design::Either => "either".to_string(),
                Design::Pending(keys) => format!("(pending {})", keys_text(keys)),
            };
            let _ = write!(s, " {design})");
            self.line(s);
        }
        for c in &b.counts {
            let hi = c.hi.map(|h| h.to_string()).unwrap_or_default();
            let path = crate::messages::member_path(self.program, b, c.owner, c.member);
            let same = c
                .same_as
                .map(|s| format!(" (same #{})", s.index()))
                .unwrap_or_default();
            self.line(format!("(count {path} {}..{hi}{same})", c.lo));
        }
        for br in &b.branches {
            let state = match &br.state {
                BranchState::Undecided => "undecided".to_string(),
                BranchState::Taken(a) => format!("(taken {a})"),
                BranchState::Either => "either".to_string(),
                BranchState::Pending(keys) => format!("(pending {})", keys_text(keys)),
            };
            self.line(format!(
                "(branch {} {} {} {state})",
                self.inst(br.inst),
                self.def_name(br.def),
                br.branch.index()
            ));
        }
        for (i, r) in b.relations.iter().enumerate() {
            let mut s = format!(
                "(relation @{i} {} ({} {} {})",
                self.inst(r.written.scope),
                r.op.spelling(),
                self.expr(&r.left),
                self.expr(&r.right)
            );
            if let Some(g) = &r.guard {
                let _ = write!(s, " (guard {})", self.expr(g));
            }
            if let Some(c) = r.case {
                let _ = write!(s, " (case {})", c.index());
            }
            match &r.default {
                Some(Yields::GaveWay) => s.push_str(" gave-way"),
                Some(Yields::Unless(list)) => {
                    let list: Vec<String> =
                        list.iter().map(|r| format!("@{}", r.index())).collect();
                    let _ = write!(s, " (unless {})", list.join(" "));
                }
                Some(Yields::InForce) | None => {}
            }
            s.push(')');
            self.line(s);
        }
        for c in &b.checks {
            let severity = match c.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Note => "note",
            };
            let mut s = format!("(check {}", self.inst(c.inst));
            if let Some(n) = &c.name {
                let _ = write!(s, " {n}");
            }
            let _ = write!(s, " {severity} {}", self.expr(&c.cond));
            if let Some(g) = &c.guard {
                let _ = write!(s, " (guard {})", self.expr(g));
            }
            let _ = write!(s, " {})", self.pieces(&c.message));
            self.line(s);
        }
        for a in &b.accepts {
            let list: Vec<String> = a.checks.iter().map(|c| format!("!{}", c.index())).collect();
            let guard = a
                .guard
                .as_ref()
                .map(|g| format!(" (guard {})", self.expr(g)))
                .unwrap_or_default();
            self.line(format!(
                "(accept ({}){guard} {:?})",
                list.join(" "),
                a.reason
            ));
        }
        for c in &b.cases {
            let list: Vec<String> = c
                .narrowings
                .iter()
                .map(|r| format!("@{}", r.index()))
                .collect();
            self.line(format!(
                "(case {} {} {})",
                c.name,
                self.inst(c.inst),
                list.join(" ")
            ));
        }
        for d in &b.dc {
            let mut s = format!("(dc {} {:?}", self.inst(d.inst), d.element);
            for (name, op) in &d.operands {
                let v = match op {
                    Operand::Pin(p) => self.pin(*p),
                    Operand::Rail { pos, neg } => {
                        format!("(rail {} {})", self.pin(*pos), self.pin(*neg))
                    }
                    Operand::Value(slot) => self.slot(*slot),
                    Operand::Part(i) => format!("(part {})", self.inst(*i)),
                    Operand::Absent => "absent".to_string(),
                    Operand::Pending(keys) => format!("(pending {})", keys_text(keys)),
                };
                let _ = write!(s, " ({name} {v})");
            }
            s.push_str(&self.mult(&d.mult));
            s.push(')');
            self.line(s);
        }
        for o in &b.orders {
            let insts: Vec<String> = o.insts.iter().map(|i| self.inst(*i)).collect();
            let rows = match &o.rows {
                OrderRowsRef::Inline => "inline".to_string(),
                OrderRowsRef::Catalog(f) => format!("(catalog {f:?})"),
            };
            // Each instance's column slots, in the order of `insts`.
            let cols: Vec<String> = o
                .columns
                .iter()
                .map(|row| {
                    let row: Vec<String> = row
                        .iter()
                        .map(|c| c.map_or("-".to_string(), |c| self.slot(c)))
                        .collect();
                    format!("({})", row.join(" "))
                })
                .collect();
            let mut s = format!(
                "(order ({}) {} {rows} {}",
                insts.join(" "),
                self.def_name(o.table_of),
                cols.join(" ")
            );
            for (pin, pk) in &o.pin_packages {
                let list: Vec<String> = pk.iter().map(|p| format!("{p:?}")).collect();
                let _ = write!(s, " (only {} {})", self.pin(*pin), list.join(" "));
            }
            s.push(')');
            self.line(s);
        }
        for c in &b.chains {
            let links: Vec<String> = c
                .links
                .iter()
                .map(|l| match l {
                    ChainLink::Node(p) => self.pin(*p),
                    ChainLink::Part { inst, enter, leave } => {
                        format!(
                            "(part {} {} {})",
                            self.inst(*inst),
                            self.pin(*enter),
                            self.pin(*leave)
                        )
                    }
                    ChainLink::Parallel(list) => {
                        let l: Vec<String> = list.iter().map(|i| self.inst(*i)).collect();
                        format!("(parallel {})", l.join(" "))
                    }
                })
                .collect();
            self.line(format!(
                "(chain {} {})",
                self.inst(c.scope),
                links.join(" ")
            ));
        }
        for o in &b.offers {
            let path = crate::messages::member_path(self.program, b, o.part, o.member);
            let used = if o.used { "used" } else { "unused" };
            let lines: Vec<String> = o.lines.iter().map(|l| l.index().to_string()).collect();
            self.line(format!("(offer {path} {used} (lines {}))", lines.join(" ")));
        }
        for (i, l) in b.lines.iter().enumerate() {
            let cands: Vec<String> = l.candidates.iter().map(|p| self.pin(*p)).collect();
            let mut s = format!(
                "(line {i} {} (pin {}) (candidates {})",
                self.pin(l.node),
                self.slot(l.pin_slot),
                cands.join(" ")
            );
            if let Some((pins, _)) = &l.narrowed {
                let list: Vec<String> = pins.iter().map(|p| self.pin(*p)).collect();
                let _ = write!(s, " (narrowed {})", list.join(" "));
            }
            s.push(')');
            self.line(s);
        }
        for n in &b.not_evaluated {
            let why = match &n.why {
                Why::Count(slot) => format!("(count {})", self.slot(*slot)),
                Why::Index(slot) => format!("(index {})", self.slot(*slot)),
                Why::Question(q) => format!("(question {})", q.name()),
                Why::Pending(keys) => format!("(pending {})", keys_text(keys)),
            };
            self.line(format!("(not-evaluated {} {why})", self.inst(n.scope)));
        }
        if self.out.ends_with('\n') {
            self.out.pop();
        }
        self.out.push_str(")\n");
    }

    fn pieces(&self, pieces: &[IPiece]) -> String {
        let parts: Vec<String> = pieces
            .iter()
            .map(|p| match p {
                IPiece::Text(t) => format!("{t:?}"),
                IPiece::Expr(e) => format!("{{{}}}", self.expr(e)),
                IPiece::SelfPath(path) => format!("{{self {path}}}"),
            })
            .collect();
        format!("(message {})", parts.join(" "))
    }

    fn expr(&self, e: &IExpr) -> String {
        let list = |es: &[IExpr]| {
            es.iter()
                .map(|e| self.expr(e))
                .collect::<Vec<_>>()
                .join(" ")
        };
        match e {
            IExpr::Const(v) => display::value(self.program, v, &Ty::Error),
            IExpr::Slot(s) => self.slot(*s),
            IExpr::Count(c) => format!("#{}", c.index()),
            IExpr::Absent => "absent".to_string(),
            IExpr::Pin(p) => self.pin(*p),
            IExpr::Neg(x) => format!("(- {})", self.expr(x)),
            IExpr::Not(x) => format!("(not {})", self.expr(x)),
            IExpr::Bin(op, a, b) => {
                format!("({} {} {})", op.spelling(), self.expr(a), self.expr(b))
            }
            IExpr::Range(a, b) => format!(
                "(.. {} {})",
                a.as_ref()
                    .map(|x| self.expr(x))
                    .unwrap_or_else(|| "_".to_string()),
                b.as_ref()
                    .map(|x| self.expr(x))
                    .unwrap_or_else(|| "_".to_string())
            ),
            IExpr::Tolerance(a, b) => format!("(+/- {} {})", self.expr(a), self.expr(b)),
            IExpr::Else(a, b) => format!("(else {} {})", self.expr(a), self.expr(b)),
            IExpr::Given(x) => format!("(given {})", self.expr(x)),
            IExpr::Math(f, args) => format!("({} {})", math(*f), list(args)),
            IExpr::Curve(kind, points) => {
                let word = match kind {
                    CurveKind::Steps => "steps",
                    CurveKind::Linear => "linear",
                };
                let pts: Vec<String> = points
                    .iter()
                    .map(|(x, y)| format!("({} {})", self.expr(x), self.expr(y)))
                    .collect();
                format!("({word} {})", pts.join(" "))
            }
            IExpr::CurveRead(c, x) => format!("(at {} {})", self.expr(c), self.expr(x)),
            IExpr::If(c, a, b) => {
                format!("(if {} {} {})", self.expr(c), self.expr(a), self.expr(b))
            }
            IExpr::Match(s, arms) => {
                let arms: Vec<String> = arms
                    .iter()
                    .map(|(vs, e)| {
                        let vs: Vec<String> = vs.iter().map(|v| v.index().to_string()).collect();
                        format!("(({}) {})", vs.join(" "), self.expr(e))
                    })
                    .collect();
                format!("(match {} {})", self.expr(s), arms.join(" "))
            }
            IExpr::Agg { kind, terms, tail } => {
                let mut s = format!("({} ({})", agg(*kind), list(terms));
                if let Some((mult, body)) = tail {
                    let _ = write!(s, " (tail {} {})", factors(mult), self.expr(body));
                }
                s.push(')');
                s
            }
            IExpr::Voltage(a, b) => format!("(voltage net{} net{})", a.index(), b.index()),
            IExpr::UpAt(n) => format!("(up_at net{})", n.index()),
            IExpr::TimeAt(n, v) => format!("(time_at net{} {})", n.index(), self.expr(v)),
            IExpr::LineOn { line, pin } => format!("(line-on {} {})", line.index(), self.pin(*pin)),
            IExpr::Template(pieces) => self.pieces(pieces),
            IExpr::Pending(keys) => format!("(pending {})", keys_text(keys)),
            IExpr::Unknown => "unknown".to_string(),
        }
    }
}

/// A multiplicity's factors, the outermost first: `#0 1 #2 1`.
fn factors(m: &Mult) -> String {
    let list: Vec<String> = m
        .factors
        .iter()
        .map(|f| format!("#{} {}", f.count.index(), f.lo))
        .collect();
    list.join(" ")
}

fn math(f: MathFn) -> &'static str {
    match f {
        MathFn::Min => "min",
        MathFn::Max => "max",
        MathFn::Nominal => "nominal",
        MathFn::Abs => "abs",
        MathFn::Sqrt => "sqrt",
        MathFn::Ln => "ln",
        MathFn::Exp => "exp",
    }
}

fn agg(k: AggKind) -> &'static str {
    match k {
        AggKind::Count => "count",
        AggKind::Sum => "sum",
        AggKind::Min => "min",
        AggKind::Max => "max",
        AggKind::Any => "any",
        AggKind::All => "all",
    }
}
