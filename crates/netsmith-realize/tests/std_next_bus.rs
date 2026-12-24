//! The new std's `std::logic` and `std::bus` (`std-next/logic.nsm`, `std-next/bus.nsm`): a
//! board for each definition, checked, resolved and realized through the reset stages, as
//! `std_next.rs` does for the files before them.

use netsmith_core::PinKind;
use netsmith_realize::Held;
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::{Origin, Outcome};
use netsmith_semantics::Severity;

use crate::common::{errors, messages, realize_with_std, resolve_with_std};

const T: &str = "T";

/// A finding: its severity, its check's name (empty for an unnamed check or a relation), its
/// message and its outcome (`fails`, `not evaluated`, `accepted`, `nothing to accept`).
type Found = (Severity, String, String, &'static str);

/// What the board `T` finds: each check's or relation's finding.
fn found(done: &Resolved) -> Vec<Found> {
    let board = &done.elaborated.board;
    done.judged
        .findings
        .iter()
        .map(|f| {
            let name = match f.origin {
                Origin::Check(c) => board.checks[c.index()].name.clone().unwrap_or_default(),
                _ => String::new(),
            };
            let outcome = match f.outcome {
                Outcome::Fails => "fails",
                Outcome::NotEvaluated { .. } => "not evaluated",
                Outcome::Accepted { .. } => "accepted",
                Outcome::NothingToAccept => "nothing to accept",
            };
            (f.severity, name, f.message.clone(), outcome)
        })
        .collect()
}

/// The board `T` of `src` resolved and realized: the messages of what failed (the resolve's
/// errors, then the realize's), and every finding.
fn built(src: &str) -> (Vec<String>, Vec<Found>) {
    let done = resolve_with_std(src, T).1;
    let mut failed: Vec<String> = errors(&done).into_iter().map(|(m, _)| m).collect();
    if failed.is_empty()
        && let Err(e) = realize_with_std(src, T, &Held::new())
    {
        failed.extend(messages(&e).into_iter().map(|(m, _)| m));
    }
    (failed, found(&done))
}

/// What of `found` fails with `severity`, by its check's name and its message.
fn failing(found: &[Found], severity: Severity) -> Vec<(String, String)> {
    found
        .iter()
        .filter(|f| f.0 == severity && f.3 == "fails")
        .map(|f| (f.1.clone(), f.2.clone()))
        .collect()
}

/// Asserts the board builds with no error, and gives its findings.
fn builds(src: &str) -> Vec<Found> {
    let (failed, found) = built(src);
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(failing(&found, Severity::Error).is_empty(), "{found:#?}");
    found
}

/// Asserts the board fails, one of its errors saying `words`.
fn refused(src: &str, words: &str) {
    let (failed, found) = built(src);
    let all: Vec<String> = failed
        .into_iter()
        .chain(failing(&found, Severity::Error).into_iter().map(|f| f.1))
        .collect();
    assert!(all.iter().any(|m| m.contains(words)), "no error says {words:?}: {all:#?}");
}

/// The kinds of the pins of the part `part` of the realized board `src`, by the pin's name.
fn kinds(src: &str, part: &str) -> Vec<(String, PinKind)> {
    let realized = realize_with_std(src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let p = realized[0]
        .design
        .parts
        .iter()
        .find(|p| p.path == part)
        .unwrap_or_else(|| panic!("no part {part}"));
    p.pins.iter().map(|q| (q.name.clone(), q.kind)).collect()
}

/// A part of the test's own with a supply, a set of `members` and the rows of `pins` after the
/// supply's, in a package of its own.
fn chip(name: &str, members: &str, pins: &str) -> String {
    format!(
        r#"
part {name} {{
    .vdd: Rail
    {members}
    pins "TEST-8" {{
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
        {pins}
    }}
    order (.mpn, .manufacturer, .package) {{
        "{name}-1" "Test" "TEST-8" source "a part of this test"
    }}
}}
"#
    )
}

// std::logic

/// `Logic`: a receiver reads the level its driver settles at. A 3.3 V input whose `vih` is
/// 0.7 of its supply is refused a driver at 1.8 V, and reads one at 3.3 V.
#[test]
fn a_logic_input_reads_the_level_its_driver_gives() {
    let board = |driver: &str| {
        format!(
            "import std::sources::Rail\nimport std::logic::Logic\n{}{}\nboard T {{\n    .low: Rail {{ .voltage &= {driver} }}\n    .high: Rail {{ .voltage &= 3.3V +/- 5% }}\n    .drv: Drv\n    .rx: Rx\n    .low ~ .drv.vdd\n    .high ~ .rx.vdd\n    .low.neg ~ .high.neg\n    .drv.out ~ .rx.en.line\n}}\n",
            chip("Drv", "", ".out  output  \"OUT\"  \"3\""),
            chip(
                "Rx",
                ".en: Logic\n    .en.reference ~ .vdd\n    .en.vil &= 0.3 * .vdd.voltage\n    .en.vih &= 0.7 * .vdd.voltage",
                ".en.line  input  \"EN\"  \"3\"",
            ),
        )
    };
    builds(&board("3.3V +/- 5%"));
    refused(&board("1.8V +/- 5%"), "which it reads as neither low");
}

/// `Levels`: a bus end that states a swing and no output levels drives to its ends.
#[test]
fn a_swing_gives_the_unloaded_levels() {
    let src = format!(
        "import std::sources::Rail\nimport std::logic::Levels\n{}\nboard T {{\n    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}\n    .m: Module\n    .supply ~ .m.vdd\n    check .m.lv.voh == 1.8V else error \"voh {{.m.lv.voh}}\"\n    check .m.lv.vol == 0V else error \"vol {{.m.lv.vol}}\"\n}}\n",
        chip(
            "Module",
            ".lv: Levels\n    .lv.reference ~ .vdd\n    .lv.swing &= 0V..1.8V",
            "",
        )
    );
    builds(&src);
}

// std::bus: I2C

/// An I2C controller and a target on a 3.3 V bus, with `extra` added to the target.
fn i2c_parts(target: &str) -> String {
    let levels = ".i2c.levels.reference ~ .vdd\n    .i2c.levels.vil &= 0.3 * .vdd.voltage\n    .i2c.levels.vih &= 0.7 * .vdd.voltage\n    .i2c.levels.vol &= 0V..0.4V\n    .i2c.capacitance &= 10pF";
    format!(
        "{}{}",
        chip(
            "Mcu",
            &format!(
                ".i2c: I2c {{ .role &= I2cRole::Controller }}\n    {levels}\n    .i2c.sink_current &= 3mA"
            ),
            ".i2c.sda  bidirectional  \"SDA\"  \"3\"\n        .i2c.scl  bidirectional  \"SCL\"  \"4\"",
        ),
        chip(
            "Sensor",
            &format!(".i2c: I2c {{ .role &= I2cRole::Target }}\n    {levels}\n    {target}"),
            ".i2c.sda  open_drain  \"SDA\"  \"3\"\n        .i2c.scl  input  \"SCL\"  \"4\"",
        ),
    )
}

/// A board with the two ends of [`i2c_parts`] and `pullups`, with the pull-ups on `supply`.
fn i2c_board(target: &str, supply: &str, pullups: &str) -> String {
    format!(
        r#"
import std::sources::Rail
import std::bus::{{I2c, I2cPullups, I2cRole}}
{}
board T {{
    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}
    .pull_supply: Rail {{ .voltage &= {supply}; .pos.net &= "PULL" }}
    .pull_supply.neg ~ .supply.neg
    .bus: I2c {{ .frequency &= 400kHz }}
    .mcu: Mcu
    .sensor: Sensor
    .pullups: I2cPullups {{ {pullups} }}
    .supply ~ .mcu.vdd
    .supply ~ .sensor.vdd
    .pull_supply ~ .pullups.supply
    .mcu.i2c ~ .bus
    .sensor.i2c ~ .bus
    .pullups.bus ~ .bus
}}
"#,
        i2c_parts(target)
    )
}

/// `I2c`, `I2cRole` and `I2cPullups`: the role makes both lines open drain (a target's clock an
/// input) whatever the row says; the pull-ups' rise time over every end's pins and the traces
/// is held to the 300 ns of fast mode; a resistance too low for the weakest driver to pull a
/// line to its `vol` is refused; an end that states no sink current is a named note; one
/// package holds both resistors.
#[test]
fn i2c_pullups_are_sized_from_every_end() {
    let traces = ".trace_capacitance &= 20pF..40pF";
    let ok = i2c_board(
        ".i2c.sink_current &= 3mA",
        "3.3V +/- 5%",
        &format!(".resistance &= 2.2kohm +/- 5%; {traces}"),
    );
    let found = builds(&ok);
    assert_eq!(failing(&found, Severity::Note).iter().filter(|f| f.0 == "no_sink_current").count(), 0);
    assert_eq!(
        kinds(&ok, "mcu"),
        [
            ("vdd.pos".to_string(), PinKind::Power),
            ("vdd.neg".to_string(), PinKind::Power),
            ("i2c.sda".to_string(), PinKind::OpenDrain),
            ("i2c.scl".to_string(), PinKind::OpenDrain),
        ]
    );
    assert_eq!(kinds(&ok, "sensor")[3], ("i2c.scl".to_string(), PinKind::Input));
    // 10 kohm and 40 pF to 60 pF rise in up to 530 ns.
    refused(
        &i2c_board(
            ".i2c.sink_current &= 3mA",
            "3.3V +/- 5%",
            &format!(".resistance &= 10kohm +/- 5%; {traces}"),
        ),
        "no row of resistor fits .pullups.sda_pullup",
    );
    // 680 ohm from 3.465 V is 5.1 mA, more than the 3 mA either end sinks.
    refused(
        &i2c_board(
            ".i2c.sink_current &= 3mA",
            "3.3V +/- 5%",
            ".resistance &= 680ohm +/- 5%",
        ),
        "no row of resistor fits .pullups.sda_pullup",
    );
    // `.package` holds both resistors to one package.
    let src = i2c_board("", "3.3V +/- 5%", ".resistance &= 2.2kohm +/- 5%; .package &= \"0603\"");
    let realized = realize_with_std(&src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let packages: Vec<_> = realized[0]
        .design
        .parts
        .iter()
        .filter(|p| p.path.starts_with("pullups."))
        .map(|p| p.package.as_deref())
        .collect();
    assert_eq!(packages, [Some("0603"), Some("0603")]);
    let found = builds(&i2c_board("", "3.3V +/- 5%", ".resistance &= 2.2kohm +/- 5%"));
    let notes: Vec<String> = failing(&found, Severity::Note).into_iter().map(|f| f.0).collect();
    assert!(notes.contains(&"no_sink_current".to_string()), "{found:#?}");
}

/// The lines' high is the pull-ups' supply: at 1.8 V it is below the 3.3 V ends' `vih`.
#[test]
fn i2c_pullups_give_the_ends_their_high() {
    refused(
        &i2c_board("", "1.8V +/- 5%", ".resistance &= 2.2kohm +/- 5%"),
        "may not read the lines high",
    );
}

// std::bus: the buses with roles

/// `Uart` and `UartRole`: a DTE and a DCE join with `~`, line by line, each line's kind its
/// role's. A DTE with no flow control has no `rts` or `cts`, so a DCE's `rts`, an input, is
/// left open and refused.
#[test]
fn a_uart_dte_joins_a_dce() {
    let board = |flow: &str| {
        format!(
            r#"
import std::sources::Rail
import std::bus::{{Uart, UartRole}}
{}{}
board T {{
    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}
    .mcu: Mcu
    .modem: Modem
    .supply ~ .mcu.vdd
    .supply ~ .modem.vdd
    .mcu.uart ~ .modem.uart
    .mcu.uart.baud &= 115.2kHz
}}
"#,
            chip(
                "Mcu",
                ".uart: Uart { .role &= UartRole::Dte }\n    .uart.levels.reference ~ .vdd",
                &format!(".uart.tx  bidirectional  \"TX\"  \"3\"\n        .uart.rx  bidirectional  \"RX\"  \"4\"{flow}"),
            ),
            chip(
                "Modem",
                ".uart: Uart { .role &= UartRole::Dce }\n    .uart.levels.reference ~ .vdd",
                ".uart.tx   bidirectional  \"TXD\"  \"3\"\n        .uart.rx   bidirectional  \"RXD\"  \"4\"\n        .uart.rts  bidirectional  \"RTS\"  \"5\"\n        .uart.cts  bidirectional  \"CTS\"  \"6\"",
            ),
        )
    };
    let src = board("\n        .uart.rts  bidirectional  \"RTS\"  \"5\"\n        .uart.cts  bidirectional  \"CTS\"  \"6\"");
    builds(&src);
    let kind = |part: &str| -> Vec<PinKind> {
        kinds(&src, part).into_iter().skip(2).map(|k| k.1).collect()
    };
    let dte = [PinKind::Output, PinKind::Input, PinKind::Output, PinKind::Input];
    assert_eq!(kind("mcu"), dte);
    assert_eq!(
        kind("modem"),
        [PinKind::Input, PinKind::Output, PinKind::Input, PinKind::Output]
    );
    refused(&board(""), "`.modem.uart.rts` (RTS, input) is joined to nothing");
}

/// A board of a master `Mcu` and a slave `Flash` of `slave`'s members and rows, of `iface`.
fn master_slave(iface: &str, roles: &str, master: (&str, &str), slave: (&str, &str), join: &str) -> String {
    format!(
        r#"
import std::sources::Rail
import std::bus::{{{iface}, {roles}}}
{}{}
board T {{
    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}
    .mcu: Mcu
    .flash: Flash
    .supply ~ .mcu.vdd
    .supply ~ .flash.vdd
    {join}
}}
"#,
        chip("Mcu", master.0, master.1),
        chip("Flash", slave.0, slave.1),
    )
}

/// `Spi`, `SpiRole` and `SpiMode`: a master and a slave join with `~` and the board joins the
/// slave's own select; a slave's MISO is a tri-state output; a slave with no MISO is refused.
#[test]
fn an_spi_master_drives_a_slave() {
    let master = (
        ".spi: Spi { .role &= SpiRole::Master }\n    .spi.levels.reference ~ .vdd\n    .spi.frequency <= 20MHz",
        ".spi.sclk  bidirectional  \"SCK\"  \"3\"\n        .spi.mosi  bidirectional  \"MOSI\"  \"4\"\n        .spi.miso  bidirectional  \"MISO\"  \"5\"\n        .cs  output  \"CS\"  \"6\"",
    );
    let slave = |miso: &str| {
        (
            ".spi: Spi { .role &= SpiRole::Slave; .mode &= SpiMode::Mode0 }\n    .spi.levels.reference ~ .vdd\n    .spi.frequency <= 10MHz",
            format!(".spi.sclk  input  \"CLK\"  \"3\"\n        .spi.mosi  input  \"DI\"  \"4\"\n        {miso}\n        .spi.cs  input  \"CS\"  \"6\""),
        )
    };
    let join = ".mcu.spi ~ .flash.spi\n    .mcu.cs ~ .flash.spi.cs\n    .mcu.spi.frequency &= 8MHz";
    let with_miso = slave(".spi.miso  output  \"DO\"  \"5\"");
    let src = master_slave("Spi", "SpiMode, SpiRole", (master.0, master.1), (with_miso.0, &with_miso.1), join);
    builds(&src);
    let kind = |part: &str| -> Vec<PinKind> { kinds(&src, part).into_iter().skip(2).map(|k| k.1).collect() };
    assert_eq!(kind("mcu"), [PinKind::Output, PinKind::Output, PinKind::Input, PinKind::Output]);
    assert_eq!(kind("flash"), [PinKind::Input, PinKind::Input, PinKind::TriState, PinKind::Input]);
    // The slave's 10 MHz is below the board's clock.
    refused(
        &master_slave(
            "Spi",
            "SpiMode, SpiRole",
            (master.0, master.1),
            (with_miso.0, &with_miso.1),
            &join.replace("8MHz", "16MHz"),
        ),
        "frequency",
    );
    let without = slave("");
    refused(
        &master_slave("Spi", "SpiMode, SpiRole", (master.0, master.1), (without.0, &without.1), join),
        "no MISO pin",
    );
}

/// `Qspi` and `QspiRole`: the data lines are bidirectional at both ends, and a slave reads a
/// select of its own.
#[test]
fn a_qspi_master_reads_its_flash() {
    let io = |a: &str| {
        format!(".qspi.sclk  {a}  \"CLK\"  \"3\"\n        .qspi.io0  bidirectional  \"IO0\"  \"4\"\n        .qspi.io1  bidirectional  \"IO1\"  \"5\"\n        .qspi.io2  bidirectional  \"IO2\"  \"6\"\n        .qspi.io3  bidirectional  \"IO3\"  \"7\"")
    };
    let master_pins = format!("{}\n        .qspi.cs  output  \"CS\"  \"8\"", io("output"));
    let slave_pins = format!("{}\n        .qspi.cs  input  \"CS\"  \"8\"", io("input"));
    let src = master_slave(
        "Qspi",
        "QspiRole",
        (".qspi: Qspi { .role &= QspiRole::Master }\n    .qspi.levels.reference ~ .vdd", &master_pins),
        (".qspi: Qspi { .role &= QspiRole::Slave }\n    .qspi.levels.reference ~ .vdd", &slave_pins),
        ".mcu.qspi ~ .flash.qspi\n    .mcu.qspi.cs ~ .flash.qspi.cs\n    .mcu.qspi.frequency &= 50MHz",
    );
    builds(&src);
    let kind = |part: &str| -> Vec<PinKind> { kinds(&src, part).into_iter().skip(2).map(|k| k.1).collect() };
    assert_eq!(kind("flash")[0], PinKind::Input);
    assert_eq!(kind("mcu")[1..5], [PinKind::Bidirectional; 4]);
}

/// `Swd` and `SwdRole`: a probe's connector with no role joins a target with no trace pin; a
/// target with no reset is refused.
#[test]
fn an_swd_target_needs_its_reset() {
    let target = |reset: &str| {
        chip(
            "Target",
            ".swd: Swd { .role &= SwdRole::Target }\n    .swd.levels.reference ~ .vdd",
            &format!(".swd.swdio  bidirectional  \"SWDIO\"  \"3\"\n        .swd.swclk  input  \"SWCLK\"  \"4\"\n        {reset}"),
        )
    };
    let board = |reset: &str| {
        format!(
            r#"
import std::sources::Rail
import std::bus::{{Swd, SwdRole}}
{}
part Pads {{
    .swd: Swd
    pins "PADS-3" {{
        .swd.swdio  passive  "1"  "1"
        .swd.swclk  passive  "2"  "2"
        .swd.reset  passive  "3"  "3"
    }}
    order (.mpn, .manufacturer, .package) {{
        "PADS-1" "Test" "PADS-3" source "a part of this test"
    }}
}}

board T {{
    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}
    .u: Target
    .pads: Pads
    .supply ~ .u.vdd
    .u.swd ~ .pads.swd
}}
"#,
            target(reset)
        )
    };
    let src = board(".swd.reset  input  \"NRST\"  \"5\"");
    builds(&src);
    assert_eq!(
        kinds(&src, "pads").into_iter().map(|k| k.1).collect::<Vec<_>>(),
        [PinKind::Passive; 3]
    );
    refused(&board(""), "no reset pin");
}

/// `Usb2` and `UsbRole`: a device's data lines are bidirectional, a receptacle that passes the
/// bus through keeps its rows' kinds, and the host side's `vbus` gives what the device draws.
#[test]
fn a_usb_device_draws_from_its_receptacle() {
    let src = r#"
import std::sources::Rail
import std::bus::{Usb2, UsbRole}

part Device {
    .usb: Usb2 { .role &= UsbRole::Device }
    .usb.vbus.current &= 100mA
    pins "TEST-4" {
        .usb.vbus.pos  power   "VBUS"  "1"
        .usb.vbus.neg  power   "GND"   "2"
        .usb.dp        passive "D+"    "3"
        .usb.dm        passive "D-"    "4"
    }
    order (.mpn, .manufacturer, .package) {
        "DEV-1" "Test" "TEST-4" source "a part of this test"
    }
}

part Receptacle {
    .usb: Usb2 { .role &= UsbRole::Passthrough }
    pins "USB-4" {
        .usb.vbus.pos  passive "VBUS"  "1"
        .usb.vbus.neg  passive "GND"   "2"
        .usb.dp        passive "D+"    "3"
        .usb.dm        passive "D-"    "4"
    }
    order (.mpn, .manufacturer, .package) {
        "USB-1" "Test" "USB-4" source "a part of this test"
    }
}

board T {
    .j: Receptacle
    .u: Device
    .j.usb ~ .u.usb
    .u.usb.vbus.voltage &= 5V +/- 5%
}
"#;
    builds(src);
    assert_eq!(kinds(src, "u")[2..], [("usb.dp".to_string(), PinKind::Bidirectional), ("usb.dm".to_string(), PinKind::Bidirectional)]);
    assert_eq!(kinds(src, "j")[2].1, PinKind::Passive);
}

/// `Sim`, `SimRole` and `SimClasses`: a card that works at classes B and C on a 3 V supply
/// builds; on 5 V it is in none of its classes; `io` is open drain at both ends.
#[test]
fn a_sim_card_works_in_one_of_its_classes() {
    let board = |vcc: &str| {
        format!(
            r#"
import std::sources::Rail
import std::bus::{{Sim, SimClasses, SimRole}}

part Card {{
    .sim: Sim {{ .role &= SimRole::Card; .classes &= SimClasses::BC }}
    .sim.levels.reference ~ .sim.vcc
    .sim.vcc.current &= 1mA
    pins "TEST-5" {{
        .sim.vcc.pos  power          "VCC"  "1"
        .sim.vcc.neg  power          "GND"  "2"
        .sim.rst      input          "RST"  "3"
        .sim.clk      input          "CLK"  "4"
        .sim.io       bidirectional  "I/O"  "5"
    }}
    order (.mpn, .manufacturer, .package) {{
        "CARD-1" "Test" "TEST-5" source "a part of this test"
    }}
}}

board T {{
    .vcc: Rail {{ .voltage &= {vcc} }}
    .card: Card
    .vcc ~ .card.sim.vcc
    .bus: Sim {{ .frequency &= 3.25MHz }}
    .card.sim ~ .bus
}}
"#
        )
    };
    let ok = board("3V +/- 3%");
    builds(&ok);
    assert_eq!(kinds(&ok, "card")[4].1, PinKind::OpenDrain);
    refused(&board("5V +/- 5%"), "inside none of its classes");
}

// std::bus: the resistors

/// `Can` and `CanTermination`: the termination's resistor is offered at 120 ohm and is rated
/// for the dominant level across it, 0 V to 3 V by default.
#[test]
fn a_can_bus_is_terminated_at_its_end() {
    let board = |term: &str| {
        format!(
            r#"
import std::bus::{{Can, CanTermination}}

part Plug {{
    .can: Can
    pins "PLUG-2" {{
        .can.canh  passive  "CANH"  "1"
        .can.canl  passive  "CANL"  "2"
    }}
    order (.mpn, .manufacturer, .package) {{
        "PLUG-1" "Test" "PLUG-2" source "a part of this test"
    }}
}}

board T {{
    .j: Plug
    .term: CanTermination {{ {term} }}
    .term.bus ~ .j.can
    check .j.can.impedance == 120ohm else error "impedance {{.j.can.impedance}}"
    check .term.resistor.resistance >= 118.8ohm and .term.resistor.resistance <= 121.2ohm
        else error "the termination is {{.term.resistor.resistance}}"
}}
"#
        )
    };
    let src = board("");
    builds(&src);
    let realized = realize_with_std(&src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let r = realized[0]
        .design
        .parts
        .iter()
        .find(|p| p.path == "term.resistor")
        .expect("the termination's resistor");
    assert_eq!(r.kind, "CatalogResistor");
    // 5 V across 120 ohm is 208 mW, more than any 0402 row's rating.
    refused(
        &board(".differential &= 0V..5V; .resistor.package &= \"0402\""),
        "the termination is",
    );
}

/// `PullUp` and `PullDown`: a pull-up on an open-drain line and a pull-down on a driven one,
/// each resistor's current the DC analysis's over the driver's states.
#[test]
fn a_pull_up_and_a_pull_down_hold_their_lines() {
    let src = format!(
        r#"
import std::sources::Rail
import std::bus::{{PullDown, PullUp}}
{}
board T {{
    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}
    .u: Chip
    .supply ~ .u.vdd
    .up: PullUp {{ .resistor.resistance &= 10kohm +/- 5% }}
    .down: PullDown {{ .resistor.resistance &= 100kohm +/- 5% }}
    .supply ~ .up.supply
    .supply ~ .down.reference
    .u.alert ~ .up.line
    .u.boot ~ .down.line
    check max(.up.resistor.current) <= 0.4mA else error "the pull-up carries {{.up.resistor.current}}"
    check max(.down.resistor.current) <= 40uA else error "the pull-down carries {{.down.resistor.current}}"
}}
"#,
        chip(
            "Chip",
            "",
            ".alert  open_drain  \"ALERT\"  \"3\"\n        .boot  output  \"BOOT\"  \"4\"",
        )
    );
    builds(&src);
}
