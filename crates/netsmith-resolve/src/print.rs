//! An S-expression print of a [`Resolved`], one fact a line, for tests and snapshots (the gate,
//! design 6 P11): what the resolve chose, as the lock it writes; each count; every slot with a
//! number; the operating point of the base state and of each case; each net's time; each
//! label; the judge's findings; and the diagnostics.
//!
//! Every reference is printed by what it names: a slot or a pin by its path (`.reg.vout.voltage`),
//! a net by its name, a range as page 01 writes it. A range whose bounds do not meet prints
//! what it reaches after it: `(value .p 0W..30mW (reaches 0W..25mW))`; one with no point
//! reached, `(reaches none)`. A slot nothing bounds is left out. What the resolve counted
//! (`Work`) is not printed: the gate's `measured` test prints it.
//!
//! ```text
//! (resolved BuckSupply
//!   (lock
//!     [BuckSupply.picks]
//!     "reg.divider.rtop" = "0603WAF6802T5E"
//!     ...)
//!   (count .reg.output_cap 2)
//!   (value .reg.vout.voltage 3.2V..3.4V)
//!   (voltage VIN GND 10.8V..13.2V)
//!   (current .reg.ic.vin.pos -1A..0A)
//!   (case backup (off 3V3) ...)
//!   (finding Error fails (case backup) "...")
//!   (diagnostic Note 09-check "..."))
//! ```

use std::fmt::Write;

use netsmith_elaborate::messages::member_path;
use netsmith_elaborate::model::{Board, NetId};
use netsmith_semantics::Program;
use netsmith_semantics::ir::{QTy, Ty};
use netsmith_semantics::units::{Dim, TempKind};

use crate::eval::exact::meets;
use crate::messages::{pin_path, range, slot_path};
use crate::model::{Bounds, DcResult, Iv, Outcome, Resolved, SourceLock, TimeAnswer};

/// The resolve, one fact a line.
pub fn resolved(program: &Program, r: &Resolved) -> String {
    let b = &r.elaborated.board;
    let name = program.def(b.def).name.clone();
    let mut out = format!("(resolved {name}\n");
    let mut line = |s: String| {
        out.push_str("  ");
        out.push_str(&s);
        out.push('\n');
    };

    let mut lock = SourceLock::default();
    lock.boards.insert(name.clone(), r.lock.clone());
    let text = crate::write_lock(&lock);
    let mut s = String::from("(lock");
    for l in text.lines().filter(|l| !l.is_empty()) {
        let _ = write!(s, "\n    {l}");
    }
    s.push(')');
    line(s);

    for (&c, &n) in &r.counts {
        let var = &b.counts[c.index()];
        line(format!(
            "(count {} {n})",
            member_path(program, b, var.owner, var.member)
        ));
    }
    for (i, v) in r.values.iter().enumerate() {
        if v.outer == Iv::ENTIRE && v.inner.is_none() {
            continue;
        }
        let s = netsmith_elaborate::model::SlotId::new(i);
        let q = slot_qty(&b.slot(s).ty);
        line(format!(
            "(value {} {})",
            slot_path(program, b, s),
            bounds(*v, q)
        ));
    }
    dc(program, b, &r.dc, &mut line, "");
    for c in &r.cases {
        let case = &b.cases[c.case.index()];
        let off: String =
            c.dc.off_nets
                .iter()
                .map(|&n| format!(" {}", net(b, n)))
                .collect();
        line(format!("(case {} (off{off}))", case.name));
        dc(program, b, &c.dc, &mut line, &format!("{} ", case.name));
    }
    for (&n, t) in &r.times {
        let what = match t {
            TimeAnswer::Given(v) => bounds(*v, of(Dim::SECOND)),
            TimeAnswer::NotGiven(why) => format!("(not given {why:?})"),
        };
        line(format!("(time {} {what})", net(b, n)));
    }
    for (&i, label) in &r.labels {
        line(format!(
            "(label {} {label:?})",
            crate::messages::inst_path(b, i)
        ));
    }
    for f in &r.judged.findings {
        let outcome = match &f.outcome {
            Outcome::Fails => "fails".to_string(),
            Outcome::NotEvaluated { why, .. } => format!("(not-evaluated {why:?})"),
            Outcome::Accepted { reason, .. } => format!("(accepted {reason:?})"),
            Outcome::NothingToAccept => "nothing-to-accept".to_string(),
        };
        let case = f
            .case
            .map(|c| format!(" (case {})", b.cases[c.index()].name))
            .unwrap_or_default();
        line(format!(
            "(finding {:?} {outcome}{case} {:?})",
            f.severity, f.message
        ));
    }
    line(format!("(ok {})", r.judged.ok));
    for d in &r.diagnostics {
        line(format!(
            "(diagnostic {:?} {} {:?})",
            d.severity, d.rule, d.message
        ));
    }
    // The last line closes the list.
    out.pop();
    out.push_str(")\n");
    out
}

/// An operating point's voltages and pin currents, each line after `prefix` (a case's name).
fn dc(program: &Program, b: &Board, dc: &DcResult, line: &mut impl FnMut(String), prefix: &str) {
    for (&(p, n), v) in &dc.voltages {
        line(format!(
            "({prefix}voltage {} {} {})",
            net(b, p),
            net(b, n),
            bounds(*v, of(Dim::VOLT))
        ));
    }
    for (&pin, v) in &dc.pin_currents {
        line(format!(
            "({prefix}current {} {})",
            pin_path(program, b, pin),
            bounds(*v, of(Dim::AMPERE))
        ));
    }
}

fn net(b: &Board, n: NetId) -> String {
    b.net(n).name.text().to_string()
}

fn of(dim: Dim) -> QTy {
    QTy {
        dim,
        temp: TempKind::None,
    }
}

fn slot_qty(ty: &Ty) -> QTy {
    match ty {
        Ty::Quantity(q) => *q,
        Ty::Optional(t) => slot_qty(t),
        _ => of(Dim::NUMBER),
    }
}

/// A range, and what it reaches where that is less.
fn bounds(v: Bounds, q: QTy) -> String {
    let outer = range(v.outer, q);
    match v.inner {
        Some(i) if meets(v.outer, i) => outer,
        Some(i) => format!("{outer} (reaches {})", range(i, q)),
        None => format!("{outer} (reaches none)"),
    }
}
