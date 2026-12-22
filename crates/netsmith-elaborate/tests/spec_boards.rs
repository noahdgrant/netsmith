//! The spec's example boards (EP8; design section 4): 05 `Indicator`, 07 `Probe`, 07b
//! `Logger`, 11 `Ldo` and 14 `Logger`, each read from its page and elaborated beside the
//! proof and the fixtures as the module `src::t`.
//!
//! An example names what the proof does not have (std's `Led`, `Uart`, `Spi`, the parts of a
//! sketch). Each test adds stand-ins for those after the block, and any edit it makes to the
//! block keeps the block's lines where they are, so a message's line is the page's line in
//! the block. What a test asserts is what the example shows; a diagnostic the example earns
//! (a pin it leaves open) is asserted with the reason.

use netsmith_elaborate::model::{InstKind, NetName, Slotted};
use netsmith_elaborate::{Choices, Elaborated, messages, print};
use netsmith_semantics::Checked;

use crate::common::{board_with, messages as found, spec_dir};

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

/// The printed board's lines that start with `what`, without the board's closing paren.
fn lines(checked: &Checked, done: &Elaborated, what: &str) -> Vec<String> {
    print::board(&checked.program, &done.board)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(what))
        .map(|l| {
            let open = l.matches('(').count();
            let close = l.matches(')').count();
            l[..l.len() - close.saturating_sub(open)].to_string()
        })
        .collect()
}

/// Each net as `name: pins`.
fn nets(checked: &Checked, done: &Elaborated) -> Vec<String> {
    let b = &done.board;
    b.nets
        .iter()
        .map(|n| {
            let pins: Vec<String> = n
                .pins
                .iter()
                .map(|&p| messages::pin_path(&checked.program, b, p))
                .collect();
            format!("{}: {}", n.name.text(), pins.join(" "))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// 05 Indicator
// ---------------------------------------------------------------------------------------------

/// Std's `Led`, a part the catalog picks, as the fixtures' `Zled` is.
const LED: &str = r#"
import proof::sources::Rail
import proof::passive::Resistor

part Led {
    .designator ?= "D"
    .forward_voltage: Voltage
    .current: Current
    .forward_voltage &= 1.8V..2.2V
    pins {
        .anode    passive  "A"  "1"
        .cathode  passive  "K"  "2"
    }
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage,
             current: .current)
    order (.mpn, .package) {
        "LED-RED" "0603"  source "invented for netsmith's elaboration tests"
    }
}
"#;

/// Page 05's example: "The chain makes three nets: `3V3`, the node between `.r1` and `.led`,
/// and the rail's ground, `GND`. It also says one current passes through `.r1` and `.led`."
#[test]
fn page_05_indicator() {
    let src = block("05-connections.md", "board Indicator {") + LED;
    let (checked, done) = board_with(&src, "Indicator", &Choices::none());
    assert_eq!(found(&done), []);
    assert_eq!(
        nets(&checked, &done),
        [
            "3V3: .supply.pos .r1.a",
            "GND: .supply.neg .led.cathode",
            "net-led.anode: .led.anode .r1.b",
        ]
    );
    assert!(matches!(done.board.nets[0].name, NetName::Given(..)));
    assert!(matches!(done.board.nets[1].name, NetName::Default(..)));
    assert_eq!(
        lines(&checked, &done, "(chain"),
        ["(chain . .supply.pos (part .r1 .r1.a .r1.b) (part .led .led.anode .led.cathode) .supply.neg)"]
    );
    // Each part's DC model relates its current to the rail's voltage.
    assert_eq!(lines(&checked, &done, "(dc").len(), 2);
}

// ---------------------------------------------------------------------------------------------
// 07 Probe
// ---------------------------------------------------------------------------------------------

/// Page 07's example. The package narrowing leaves one order code, `.vout.neg` is an alias of
/// `.vin.neg`, `.en` is joined through the board's rail, and `.nc` stays open.
///
/// The example's board uses `.u` for its enable and package only: it joins `.u.sense` to
/// `.u.vout.pos` and nothing else to them. "Joined" means another part's pin or a rail the
/// board declares is on the net (07 4.1.5), so both are joined to nothing, and elaboration
/// says so. That is the example's fault, not elaboration's: a board that used the output
/// would join `.u.vout` to a rail of its own (`.out: Rail`, `.u.vout ~ .out`), and then
/// nothing is reported (the second half of this test).
#[test]
fn page_07_probe() {
    // The page's board joins `.u.vout` to `.out` (decided 2026-12-22), so it builds clean.
    let code = block("07-pin-tables.md", "board Probe {");
    let src = format!("{code}\nimport proof::sources::Rail\n");
    let (checked, done) = board_with(&src, "Probe", &Choices::none());
    assert_eq!(found(&done), []);
    assert_eq!(
        lines(&checked, &done, "(pin .u.vout.neg"),
        ["(pin .u.vout.neg alias .u.vin.neg (net 1))"]
    );
    assert!(
        nets(&checked, &done).contains(&"VIN: .input.pos .u.vin.pos .u.en".to_string()),
        "{:?}",
        nets(&checked, &done)
    );

    // Without the output join, the regulator's output and its sense pin are joined to nothing.
    let bare = edit(&code, "    .u.vout ~ .out\n", "    // no output join\n");
    let src = format!("{bare}\nimport proof::sources::Rail\n");
    let (_, done) = board_with(&src, "Probe", &Choices::none());
    assert_eq!(
        found(&done),
        [
            (
                "`.u.vout.pos` (OUT, power) is joined to nothing; join it, or mark it unused".to_string(),
                "07-pin-unjoined"
            ),
            (
                "`.u.sense` (SENSE, input) is joined to nothing; join it, or mark it unused".to_string(),
                "07-pin-unjoined"
            ),
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// 07b Logger
// ---------------------------------------------------------------------------------------------

/// Std's `Uart` and `Spi`, and the board's `Zflash`, `Tmp117` and divider.
///
/// The page joins the offered `.u.spi1` whole to `.flash.spi`, places only its three bus
/// lines, and joins the flash's `.spi.cs` to a GPIO: so an SPI's chip select is `own`, each
/// end's own. A whole join leaves it out, and an offer has no line for it.
const LOGGER_07B: &str = r#"
import proof::sources::Rail
import proof::bus::{I2c, I2cRole}
import proof::passive::Resistor

enum UartRole { Dte; Dce }

interface Uart {
    .tx: Pin output
    .rx: Pin input
    .role: UartRole own
}

enum SpiRole { Master; Slave }

interface Spi {
    .sclk: Pin passive
    .miso: Pin passive
    .mosi: Pin passive
    .cs: Pin passive own
    .role: SpiRole own
}

/// A SPI flash. Invented.
part Zflash {
    .vdd: Rail
    .spi: Spi { .role &= SpiRole::Slave }
    pins {
        .vdd.pos   power    "VCC"  "8"
        .vdd.neg   power    "GND"  "4"
        .spi.sclk  passive  "CLK"  "6"
        .spi.miso  passive  "DO"   "2"
        .spi.mosi  passive  "DI"   "5"
        .spi.cs    passive  "CS"   "1"
    }
    order (.mpn, .package) {
        "ZFLASH-8" "SOIC-8"  source "invented for netsmith's elaboration tests"
    }
}

/// A temperature sensor on I2C, powered from its bus's reference. Invented.
part Tmp117 {
    .vdd: Rail
    .i2c: I2c { .role &= I2cRole::Target }
    .i2c.levels.reference ~ .vdd
    pins {
        .vdd.pos  power  "V+"   "5"
        .vdd.neg  power  "GND"  "3"
        .i2c.sda  passive "SDA" "6"
        .i2c.scl  passive "SCL" "1"
    }
    order (.mpn, .package) {
        "TMP117-STAND-IN" "WSON-6"  source "invented for netsmith's elaboration tests"
    }
}

/// A divider of two resistors from the supply, its middle a port.
module Divider {
    .supply: Rail
    .mid: Pin
    .top: Resistor
    .bottom: Resistor
    .supply.pos ~> .top ~> .mid
    .mid ~> .bottom ~> .supply.neg
}
"#;

/// Page 07b's example: "The tool puts `.twim0`'s two lines, `.flash_cs` and `.battery` on four
/// different pins of the pools they name". So the SPI's lines are on its own pins, the two
/// takers and the I2C controller's lines take from the pools, and `.uart0` is not used.
///
/// The sketch joins nothing to the flash's and the sensor's supplies, and declares no
/// `.divider`: the stand-ins' supplies are joined to `.supply`, and `.divider` is declared on
/// the line that uses it.
#[test]
fn page_07b_logger() {
    let code = block("07b-pin-functions.md", "board Logger {");
    let code = edit(
        &code,
        "    .supply ~ .u.vdd\n",
        "    .supply ~ .u.vdd; .supply ~ .flash.vdd; .supply ~ .sensor.vdd\n",
    );
    let code = edit(
        &code,
        "    .battery ~ .divider.mid\n",
        "    .battery ~ .divider.mid; .divider: Divider; .supply ~ .divider.supply\n",
    );
    let src = code + LOGGER_07B;
    let (checked, done) = board_with(&src, "Logger", &Choices::none());
    assert_eq!(found(&done), []);
    let offers = lines(&checked, &done, "(offer");
    assert_eq!(
        offers,
        [
            "(offer .u.gpio used (lines 0 10))",
            "(offer .u.adc used (lines 1 11))",
            "(offer .u.net_gpio unused (lines 2))",
            "(offer .u.uart0 unused (lines 3 4))",
            "(offer .u.twim0 used (lines 5 6))",
            "(offer .u.spi1 used (lines 7 8 9))",
        ]
    );
    let all = lines(&checked, &done, "(line");
    assert!(all.contains(&"(line 10 .flash_cs (pin .flash_cs.pin) (candidates .u.p00 .u.p01 .u.p02 .u.p03))".to_string()), "{all:#?}");
    assert!(all.contains(&"(line 11 .battery (pin .battery.pin) (candidates .u.p02 .u.p03))".to_string()), "{all:#?}");
    // The SPI's lines are on its own pins, which nothing else may take.
    assert!(all.iter().any(|l| l.starts_with("(line 7 .u.spi1.sclk ") && l.ends_with("(candidates .u.pa5))")), "{all:#?}");
    // The part's check reads `used` as constants: the serial unit runs as I2C only.
    let checks: Vec<String> = done
        .board
        .checks
        .iter()
        .filter(|c| done.board.inst(c.inst).path.dotted() == ".u")
        .map(|c| print::expr(&checked.program, &done.board, &c.cond))
        .collect();
    assert!(checks.iter().any(|c| c.contains("(count ") && c.contains("false true")), "{checks:?}");
}

// ---------------------------------------------------------------------------------------------
// 11 Ldo
// ---------------------------------------------------------------------------------------------

/// A board that uses page 11's `Ldo`, as the module the page writes, with the fixtures'
/// `LdoIc` and `Zldo`. `enable` is the line that states `.reg.enable`, or nothing.
fn ldo_board(enable: &str) -> String {
    let code = block("11-functions.md", "module Ldo<Ic: LdoIc> {");
    format!(
        "{code}
import proof::sources::Rail
import proof::env::Environment
import src::ldo::{{LdoIc, Zldo}}

board Ldos {{
    .input: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= \"VIN\" }}
    .out: Rail
    .reg: Ldo<Zldo>
    .input ~ .reg.vin
    .reg.vout ~ .out
    .input ~ .reg.ic.vin
    .reg.ic.vout ~ .out
{enable}}}
"
    )
}

/// Page 11's example: `.enable ?= Enable::Tied` decides the `match` before the solve, so the
/// `Tied` arm's join holds and `.control` does not exist; a board that narrows `.enable` to
/// `External` has `.control`, and joins the IC's enable through it.
///
/// The page's `Ldo` joins none of its IC's rails to its own (the page shows the `match`), so
/// the board joins `.reg.ic.vin` and `.reg.ic.vout` itself (05 4.6.1: a pin of a part passed
/// as a type argument).
#[test]
fn page_11_ldo() {
    let (checked, done) = board_with(&ldo_board(""), "Ldos", &Choices::none());
    assert_eq!(found(&done), []);
    let b = &done.board;
    let reg = b.inst_at("reg").expect(".reg");
    let control = checked
        .program
        .def(b.inst(reg).def)
        .member_named("control")
        .expect("Ldo's .control");
    assert!(matches!(b.inst(reg).member(control), Slotted::Absent(_)));
    assert!(
        nets(&checked, &done).contains(&"VIN: .input.pos .reg.vin.pos .reg.ic.vin.pos .reg.ic.en".to_string()),
        "{:?}",
        nets(&checked, &done)
    );

    let src = ldo_board("    .reg.enable &= Enable::External\n    .reg.control ~ .input.pos\n");
    let (checked, done) = board_with(&src, "Ldos", &Choices::none());
    assert_eq!(found(&done), []);
    let b = &done.board;
    let reg = b.inst_at("reg").expect(".reg");
    assert!(matches!(b.inst(reg).member(control), Slotted::Pin(_)));
    assert!(
        nets(&checked, &done).contains(&"VIN: .input.pos .reg.vin.pos .reg.ic.vin.pos .reg.ic.en .reg.control".to_string()),
        "{:?}",
        nets(&checked, &done)
    );
    // The board reaches `.reg.control` through the arm the narrowing takes.
    assert_eq!(b.inst(reg).kind, InstKind::Module);
}

// ---------------------------------------------------------------------------------------------
// 14 Logger
// ---------------------------------------------------------------------------------------------

/// The sketch's parts: a USB input and a coin cell that are sources, the regulator's IC, a
/// supply monitor, and the diode the cell feeds the rail through. Each is invented.
const LOGGER_14: &str = r#"
import proof::sources::Rail
import src::ldo::{Ldo, LdoIc}

part UsbPower {
    .vbus: Rail
    .on: Bool
    dc source(rail: .vbus, on: .on)
    pins {
        .vbus.pos  power  "VBUS"  "1"
        .vbus.neg  power  "GND"   "5"
    }
    order (.mpn, .package) {
        "USB-B-STAND-IN" "USB-MICRO-B"  source "invented for netsmith's elaboration tests"
    }
}

part CoinCell {
    .rail: Rail
    dc source(rail: .rail)
    pins {
        .rail.pos  power  "+"  "1"
        .rail.neg  power  "-"  "2"
    }
    order (.mpn, .package) {
        "CR2032-STAND-IN" "CR2032"  source "invented for netsmith's elaboration tests"
    }
}

part Ap2112 provides LdoIc {
    .dropout &= ..400mV
    .quiescent_current &= 55uA..80uA
    .vout.voltage &= 3.3V +/- 2%
    pins "SOT-23-5" {
        .vin.pos   power  "VIN"  "1"
        .vin.neg   power  "GND"  "2"
        .en        input  "EN"   "3"
        .vout.pos  power  "VOUT" "5"
    }
    order (.mpn, .package) {
        "AP2112-STAND-IN" "SOT-23-5"  source "invented for netsmith's elaboration tests"
    }
}

part SupplyMonitor {
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
    }
    order (.mpn, .package) {
        "MON-STAND-IN" "SOT-23"  source "invented for netsmith's elaboration tests"
    }
}

part Schottky {
    .forward_voltage: Voltage
    .current: Current
    .forward_voltage &= 0.2V..0.4V
    pins {
        .anode    passive  "A"  "1"
        .cathode  passive  "K"  "2"
    }
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage,
             current: .current)
    order (.mpn, .package) {
        "SCHOTTKY-STAND-IN" "SOD-323"  source "invented for netsmith's elaboration tests"
    }
}
"#;

/// Page 14's example: the case `backup` states `.usb.on &= false` apart from the base flow
/// (14 4.1.2), so the base keeps the USB source's `.on` open, and the case holds its one
/// narrowing.
///
/// The sketch's `// ...` stands for the rest of the board: its line declares `.load` and
/// `.backup`, powers the monitor and joins the grounds.
#[test]
fn page_14_logger() {
    let code = block("14-cases-and-time.md", "board Logger {");
    let code = edit(
        &code,
        "    // ...\n",
        "    .load: Rail; .backup: Schottky; .cell.rail.neg ~ .load.neg; .load ~ .mon.vdd\n",
    );
    let src = code + LOGGER_14;
    let (checked, done) = board_with(&src, "Logger", &Choices::none());
    assert_eq!(found(&done), []);
    assert_eq!(done.board.cases.len(), 1);
    let case = &done.board.cases[0];
    assert_eq!(case.name, "backup");
    assert_eq!(case.narrowings.len(), 1);
    let r = &done.board.relations[case.narrowings[0].index()];
    assert_eq!(r.written.text, ".usb.on &= false");
    // The base flow leaves `.usb.on` to the solver: the case does not state it.
    let on = (0..done.board.slots.len())
        .map(netsmith_elaborate::model::SlotId::new)
        .find(|&s| messages::slot_path(&checked.program, &done.board, s) == ".usb.on")
        .expect(".usb.on");
    let class = done.board.class(done.board.slot(on).class);
    assert_eq!(class.narrowed, None);
    assert_eq!(
        lines(&checked, &done, "(dc .usb "),
        ["(dc .usb Source (on .usb.on) (rail (rail .usb.vbus.pos .usb.vbus.neg)))"]
    );
    // The cell feeds the regulator's output through the diode, in series.
    assert_eq!(
        lines(&checked, &done, "(chain . .cell"),
        ["(chain . .cell.rail.pos (part .backup .backup.anode .backup.cathode) .reg.vout.pos)"]
    );
}
