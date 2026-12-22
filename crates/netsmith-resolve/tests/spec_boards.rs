//! The spec's example boards, solved (P11; design 6): 04 `Panel`, 05 `Indicator`, 07 `Probe`
//! (with `.out` joined, elaboration's finding), 08 `Indicator` and 14 `Logger`'s case, each
//! read from its page and resolved beside the proof and the fixtures as the module `fx::t`.
//!
//! An example names what the proof does not have (`Led`, page 14's parts): each test imports
//! the fixtures' stand-ins (`fx::parts`, invented and marked so), and any edit it makes to the
//! block keeps the block's lines, so a message's line is the page's line in the block. What a
//! test asserts is what the page says the solver does.

use netsmith_elaborate::model::SlotId;
use netsmith_resolve::Resolved;
use netsmith_resolve::messages::slot_path;
use netsmith_resolve::model::Iv;
use netsmith_semantics::{Checked, Severity};

use crate::common::{LOGGER_BACKUP, resolve_with, spec_dir};

/// The ```nsm block of `page` that holds the line `marker`.
fn block(page: &str, marker: &str) -> String {
    let path = spec_dir().join(page);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let mut code: Option<String> = None;
    for line in text.lines() {
        match &mut code {
            None if line.trim() == "```nsm" => code = Some(String::new()),
            None => {}
            Some(c) if line.trim() == "```" => {
                if c.lines().any(|l| l.trim_end() == marker) {
                    return c.clone();
                }
                code = None;
            }
            Some(c) => {
                c.push_str(line);
                c.push('\n');
            }
        }
    }
    panic!("no block of {page} holds `{marker}`");
}

/// `text` with `from` replaced by `to`, which must be there and keep the lines.
fn edit(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the block has no `{from}`");
    assert_eq!(from.lines().count(), to.lines().count(), "an edit keeps the lines");
    text.replace(from, to)
}

/// The errors of a resolve, with their rule codes.
fn errors(done: &Resolved) -> Vec<(String, &'static str)> {
    done.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// The `.mpn` of every pick, in the order of the board's orders.
fn mpns(done: &Resolved) -> Vec<&str> {
    done.picks.iter().map(|p| p.mpn.as_str()).collect()
}

/// The outer bound of the slot at `path` (`.led.current`).
fn value(checked: &Checked, done: &Resolved, path: &str) -> Iv {
    let board = &done.elaborated.board;
    let slot = (0..board.slots.len())
        .map(SlotId::new)
        .find(|&s| slot_path(&checked.program, board, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    done.values[slot.index()].outer
}

/// Whether `iv` lies inside `lo..hi`.
fn inside(iv: Iv, lo: f64, hi: f64) -> bool {
    lo <= iv.lo && iv.hi <= hi
}

// ---------------------------------------------------------------------------------------------
// 04 Panel
// ---------------------------------------------------------------------------------------------

/// Page 04's example: "The solver picks `.r` in each lamp so that the chain's current ... lies
/// inside the lamp's `.current` for every value of all three": the dim lamp's default, 2 mA to
/// 3 mA, and the bright lamp's own, 6 mA to 9 mA.
#[test]
fn page_04_panel() {
    let code = block("04-relations.md", "board Panel {");
    let src = format!(
        "{code}\nimport proof::sources::Rail\nimport proof::passive::Resistor\nimport fx::parts::Led\n"
    );
    let (checked, done) = resolve_with(&src, "Panel");
    assert_eq!(errors(&done), []);
    assert!(done.judged.ok);
    assert_eq!(done.picks.len(), 4, "{:?}", mpns(&done));
    let dim = value(&checked, &done, ".dim.led.current");
    assert!(inside(dim, 2e-3, 3e-3), "{dim:?}");
    let bright = value(&checked, &done, ".bright.led.current");
    assert!(inside(bright, 6e-3, 9e-3), "{bright:?}");
    // The two lamps pick different resistors for their currents.
    let r = |lamp: &str| {
        let i = done.elaborated.board.inst_at(lamp).expect("the lamp's resistor");
        done.picks
            .iter()
            .find(|p| done.elaborated.board.orders[p.order.index()].insts.contains(&i))
            .map(|p| p.mpn.clone())
            .expect("a pick")
    };
    assert_ne!(r("dim.r"), r("bright.r"));
}

// ---------------------------------------------------------------------------------------------
// 05 Indicator, 08 Indicator
// ---------------------------------------------------------------------------------------------

/// Page 05's example: "the LED's current window picks the resistor and the board writes no
/// equation". With no colour asked, the LED is the first row by preference.
#[test]
fn page_05_indicator() {
    let code = block("05-connections.md", "board Indicator {");
    let src = format!(
        "{code}\nimport proof::sources::Rail\nimport proof::passive::Resistor\nimport fx::parts::Led\n"
    );
    let (checked, done) = resolve_with(&src, "Indicator");
    assert_eq!(errors(&done), []);
    assert_eq!(done.picks.len(), 2, "{:?}", mpns(&done));
    let current = value(&checked, &done, ".led.current");
    assert!(inside(current, 5e-3, 15e-3), "{current:?}");
}

/// Page 08's example: "The solver picks a row of `led.csv` that is red and a row of
/// `resistor.csv` such that ... the current stays inside 5 mA to 15 mA", the one the project
/// prefers, and the lock records the two rows.
#[test]
fn page_08_indicator() {
    let code = block("08-catalogs.md", "board Indicator {");
    let src = format!(
        "{code}\nimport proof::sources::Rail\nimport proof::passive::Resistor\nimport fx::parts::{{Color, Led}}\n"
    );
    let (checked, done) = resolve_with(&src, "Indicator");
    assert_eq!(errors(&done), []);
    // KT-0603R is the red LED of the `basic` class; 120 ohm the first resistor that holds.
    assert_eq!(mpns(&done), ["KT-0603R", "0603WAF1200T5E"]);
    let current = value(&checked, &done, ".led.current");
    assert!(inside(current, 5e-3, 15e-3), "{current:?}");
    let locked: Vec<(&str, &str)> = done
        .lock
        .picks
        .iter()
        .map(|(k, p)| (k.as_str(), p.mpn.as_str()))
        .collect();
    assert_eq!(locked, [("led", "KT-0603R"), ("r1", "0603WAF1200T5E")]);
}

// ---------------------------------------------------------------------------------------------
// 07 Probe
// ---------------------------------------------------------------------------------------------

/// Page 07's example, with its output joined to a rail of the board's own, `.out` (the
/// owner's fix of the page; added here while the page lacks it). "The package
/// narrowing leaves one order code": the DFN row, whose output is 3.3 V +/- 2 %.
#[test]
fn page_07_probe() {
    let code = block("07-pin-tables.md", "board Probe {");
    // The owner fixed the page (2026-12-22): once it has `.out`, it is read as written.
    let code = if code.contains(".out: Rail") {
        code
    } else {
        edit(
            &code,
            "    .u.sense ~ .u.vout.pos\n",
            "    .u.sense ~ .u.vout.pos; .out: Rail; .u.vout ~ .out\n",
        )
    };
    let src = format!("{code}\nimport proof::sources::Rail\n");
    let (checked, done) = resolve_with(&src, "Probe");
    assert_eq!(errors(&done), []);
    assert!(done.judged.ok);
    assert_eq!(mpns(&done), ["LDO9-33-DFN"]);
    let out = value(&checked, &done, ".out.voltage");
    assert!(inside(out, 3.3 * 0.98 - 1e-9, 3.3 * 1.02 + 1e-9), "{out:?}");
}

// ---------------------------------------------------------------------------------------------
// 14 Logger
// ---------------------------------------------------------------------------------------------

/// Page 14's example: "In `backup` the DC analysis feeds the 3.3 V rail from the cell, and the
/// regulator's input from behind, through its body diode. Then it judges every check again",
/// and the monitor's input check "fails in `backup` with the case's name".
///
/// The stand-ins are the fixtures' (`fx::parts`): `Zreg33` for `Ldo<Ap2112>`, whose body diode
/// is its `reverse_drop`. The sketch's `// ...` stands for the rest of the board: its line
/// declares `.load` and `.backup`, a load on the rail, the monitor's supply, and the divider
/// through which the monitor senses the USB input.
#[test]
fn page_14_logger() {
    let code = block("14-cases-and-time.md", "board Logger {");
    let code = edit(
        &code,
        "    .reg: Ldo<Ap2112>",
        "    .reg: Zreg33     ",
    );
    let code = edit(
        &code,
        "    // ...\n",
        "    .load: Rail { .pos.net &= \"3V3\" }; .sink: Zload; .load ~ .sink.vdd; .backup: Zdiode; \
         .cell.rail.neg ~ .load.neg; .load ~ .mon.vdd; \
         .mon_top: Resistor { .mpn &= \"0402WGF4702TCE\" }; \
         .mon_bottom: Resistor { .mpn &= \"0402WGF2202TCE\" }; \
         .usb.vbus.pos ~> .mon_top ~> .mon.det.line ~> .mon_bottom ~> .usb.vbus.neg\n",
    );
    let src = format!(
        "{code}\nimport proof::sources::Rail\nimport proof::passive::Resistor\n\
         import fx::parts::{{CoinCell, SupplyMonitor, UsbPower, Zdiode, Zload, Zreg33}}\n"
    );
    let (_, done) = resolve_with(&src, "Logger");
    // The base state holds: the regulator feeds the rail and the monitor reads the input high.
    // In `backup` the monitor's input settles between its thresholds.
    assert_eq!(errors(&done), [(LOGGER_BACKUP.to_string(), "09-check")]);
    assert_eq!(done.cases.len(), 1);
    assert!(done.cases[0].dc.off_nets.is_empty(), "{:?}", done.cases[0].dc.off_nets);
}
