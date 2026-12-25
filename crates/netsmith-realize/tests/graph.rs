//! What the graph says (design 4.5, W2): the power flow of power pins, the rail nets, the
//! interface instances and the module instances.

use netsmith_core::{InterfaceInstance, ModuleInstance, Part, PowerFlow};

use crate::common::{fixtures, ports, resolve_board, resolve_port, resolve_with};
use crate::nets::{CAP, realized, realized_or_not};

/// Each power flow a part's pins have, `path.pin`.
fn flows(parts: &[Part]) -> Vec<(String, PowerFlow)> {
    parts
        .iter()
        .flat_map(|p| {
            p.pins
                .iter()
                .filter_map(move |q| q.power_flow.map(|f| (format!("{}.{}", p.path, q.name), f)))
        })
        .collect()
}

#[test]
fn a_regulators_output_gives_its_input_takes_and_its_ground_has_none() {
    let done = resolve_port("ports::linear_regulator", "RegulatorExample", "linear_regulator");
    let r = realized(ports(), done);
    assert_eq!(
        flows(&r.design.parts),
        vec![
            ("stage.regulator.vin.pos".to_string(), PowerFlow::Takes),
            ("stage.regulator.vout.pos".to_string(), PowerFlow::Gives),
        ]
    );
}

/// A load whose pins no DC element names, drawing `current` through its rail. Invented.
fn load(current: &str) -> String {
    format!(
        "
import proof::sources::Rail

/// A load with no DC statement. Invented.
part Zdraw {{
    .vdd: Rail
    .vdd.current &= {current}
    pins {{
        .vdd.pos  power  \"VDD\"  \"1\"
        .vdd.neg  power  \"GND\"  \"2\"
    }}
    order (.mpn) {{
        \"ZDRAW-1\"  source \"invented for netsmith's design-stage tests\"
    }}
}}

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .l: Zdraw
    .l.vdd ~ .s
}}
"
    )
}

#[test]
fn a_power_pin_above_its_ground_takes_by_its_current() {
    let (checked, done) = resolve_with(&load("100mA..500mA"), "T");
    let r = realized(&checked, &done);
    assert_eq!(
        flows(&r.design.parts),
        vec![("l.vdd.pos".to_string(), PowerFlow::Takes)]
    );
}

#[test]
fn a_current_of_either_sign_settles_no_flow() {
    let (checked, done) = resolve_with(&load("-1mA..1mA"), "T");
    let r = realized(&checked, &done);
    assert_eq!(flows(&r.design.parts), vec![]);
}

#[test]
fn the_rail_nets_are_the_nets_of_the_held_pairs() {
    let done = resolve_port("ports::linear_regulator", "RegulatorExample", "linear_regulator");
    let r = realized(ports(), done);
    let g = &r.design;
    assert_eq!(g.features.rail_nets, ["3V3", "GND", "VIN"]);
    let done = resolve_port("ports::led", "LedExample", "led");
    let r = realized(ports(), done);
    let g = &r.design;
    assert_eq!(g.features.rail_nets, ["GND", "VCC"]);
}

#[test]
fn a_bucks_rail_is_its_output_and_not_its_switch_node() {
    // The TPS54202 holds its switch node (`.sw`, on the bootstrap capacitor's `b`); the module
    // equates its `.vout` to it, past the inductor: that is the rail.
    let done = resolve_board("fx::boards::buck_tps", "BuckTps");
    let r = realized(fixtures(), &done);
    assert_eq!(r.design.features.rail_nets, ["3V3", "GND", "VIN"]);
}

/// A board's pair of nets that a mate's contacts link to the regulator board's output (06
/// 4.7.3) is held where that output is: the LED board of `two_boards` lists its 3V3 and GND,
/// as the old path did.
#[test]
fn a_rail_a_mate_carries_is_a_rail_on_both_boards() {
    let done = resolve_port("ports::two_boards", "TwoBoards", "two_boards");
    let r = crate::nets::realized_or_not(ports(), done).unwrap_or_else(|e| panic!("{e:?}"));
    let rails: Vec<(&str, &[String])> = r
        .iter()
        .map(|r| (r.design.name.as_str(), r.design.features.rail_nets.as_slice()))
        .collect();
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        rails,
        [
            ("PowerBoard", s(&["3V3", "GND", "VIN"]).as_slice()),
            ("LedBoard", s(&["3V3", "GND"]).as_slice()),
        ]
    );
}

/// A board's rail behind a fuse is fed through it (07 4.2.7), not held, and is a rail: the
/// old path listed every rail of the board (`power_manifold_charger`'s `VIN`, behind its fuse).
#[test]
fn a_rail_behind_a_fuse_is_a_rail() {
    let src = format!(
        "{CAP}
/// A fuse at DC: a resistor. Invented.
part Zfuse {{
    .designator ?= \"F\"
    pins {{
        .a  passive  \"A\"  \"1\"
        .b  passive  \"B\"  \"2\"
    }}
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
    order (.mpn, .resistance) {{
        \"ZFUSE-1\" 50mohm  source \"invented for netsmith's design-stage tests\"
    }}
}}

board T {{
    .supply: Rail {{ .voltage &= 5V; .pos.net &= \"VIN\" }}
    .out: Rail {{ .pos.net &= \"VFUSED\" }}
    .supply.neg ~ .out.neg
    .supply.pos ~> .fuse ~> .out.pos
    .fuse: Zfuse
    .c1: Zcap
    .out.pos ~> .c1 ~> .out.neg
}}
"
    );
    let (checked, done) = resolve_with(&src, "T");
    let r = realized(&checked, &done);
    assert_eq!(r.design.features.rail_nets, ["GND", "VFUSED", "VIN"]);
}

#[test]
fn a_net_between_passive_parts_is_no_rail() {
    let src = format!(
        "{CAP}
board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .c1: Zcap
    .c2: Zcap
    .s.pos ~> .c1 ~> .c2 ~> .s.neg
}}
"
    );
    let (checked, done) = resolve_with(&src, "T");
    let r = realized(&checked, &done);
    let g = &r.design;
    assert_eq!(g.features.rail_nets, ["GND", "net-c1.a"]);
}

/// Each interface as its path, its type and its members, `name=net`.
fn interface_list(list: &[InterfaceInstance]) -> Vec<String> {
    list.iter()
        .map(|i| {
            let members: Vec<String> = i
                .members
                .iter()
                .map(|m| format!("{}={}", m.name, m.net))
                .collect();
            format!("{} {} {}", i.path, i.type_name, members.join(","))
        })
        .collect()
}

/// Each module as its path, its type and its ports, `name=net`.
fn module_list(list: &[ModuleInstance]) -> Vec<String> {
    list.iter()
        .map(|i| {
            let ports: Vec<String> = i
                .ports
                .iter()
                .map(|m| format!("{}={}", m.name, m.net))
                .collect();
            format!("{} {} {}", i.path, i.type_name, ports.join(","))
        })
        .collect()
}

#[test]
fn the_interfaces_and_modules_are_on_the_nets_their_pins_are_on() {
    let done = resolve_port("ports::status_indicator", "IndicatorExample", "status_indicator");
    let r = realized(ports(), done);
    let g = &r.design;
    // Each net is named after its part pin whose path sorts first (05 4.5.4): a header's
    // contact, before the module's parts.
    let (v, line) = (
        "net-power_in.mating.contacts[0]",
        "net-enable_in.mating.contacts[0]",
    );
    let rail = format!("Rail pos={v},neg=GND");
    assert_eq!(
        interface_list(&g.interfaces),
        [
            format!("enable_in.mating Mating contacts[0]={line},contacts[1]=GND"),
            format!("power_3v3 {rail}"),
            format!("power_in.mating Mating contacts[0]={v},contacts[1]=GND"),
            format!("status_enable Logic line={line}"),
            format!("status_enable.reference {rail}"),
            format!("status_indicator.enable Logic line={line}"),
            format!("status_indicator.enable.reference {rail}"),
            format!("status_indicator.power {rail}"),
        ]
    );
    assert_eq!(
        module_list(&g.modules),
        [format!(
            "status_indicator StatusIndicator enable.line={line},enable.reference.neg=GND,\
             enable.reference.pos={v},power.neg=GND,power.pos={v}"
        )]
    );
}

#[test]
fn a_parts_own_interfaces_are_listed_and_a_module_gives_its_ports_by_path() {
    let done = resolve_port("ports::linear_regulator", "RegulatorExample", "linear_regulator");
    let r = realized(ports(), done);
    let g = &r.design;
    assert_eq!(
        interface_list(&g.interfaces),
        [
            "input Rail pos=VIN,neg=GND",
            "output Rail pos=3V3,neg=GND",
            "power_in.mating Mating contacts[0]=VIN,contacts[1]=GND",
            "power_out.mating Mating contacts[0]=3V3,contacts[1]=GND",
            "stage.regulator.vin Rail pos=VIN,neg=GND",
            "stage.regulator.vout Rail pos=3V3,neg=GND",
            "stage.vin Rail pos=VIN,neg=GND",
            "stage.vout Rail pos=3V3,neg=GND",
        ]
    );
    assert_eq!(
        module_list(&g.modules),
        ["stage LdoStage vin.neg=GND,vin.pos=VIN,vout.neg=GND,vout.pos=3V3"]
    );
}

#[test]
fn a_member_board_is_written_from_itself_and_an_offer_on_its_lines_pins() {
    let done = resolve_board("src::boards::pair", "Pair");
    let got = realized_or_not(fixtures(), &done)
        .unwrap_or_else(|e| panic!("{:?}", crate::common::messages(&e)));
    let (host, sensor) = (&got[0].design, &got[1].design);
    // The offer's lines are on the pins they are put on, with the pull-ups; the second
    // offer, which nothing uses, is not listed. Each is named after its part pin whose path
    // sorts first (05 4.5.4), the pin the line is put on.
    let sda = "net-mcu.p00";
    let scl = "net-mcu.p01";
    let pins = |name: &str| {
        host.nets
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.pins.len())
    };
    assert_eq!((pins(sda), pins(scl)), (Some(2), Some(2)));
    let host_ifs = interface_list(&host.interfaces);
    assert!(
        host_ifs.contains(&format!("mcu.twim0 I2c sda={sda},scl={scl}")),
        "{host_ifs:#?}"
    );
    assert!(
        !host_ifs.iter().any(|i| i.starts_with("mcu.twim1")),
        "{host_ifs:#?}"
    );
    // Each board has its own ground, and no name starts with the board's member.
    for g in [host, sensor] {
        assert!(g.nets.iter().any(|n| n.name == "GND"));
        assert!(
            g.nets
                .iter()
                .all(|n| !n.name.starts_with("net-host") && !n.name.starts_with("net-sensor")),
            "{:?}",
            crate::nets::net_list(g)
        );
    }
    assert_eq!(
        interface_list(&sensor.interfaces)[0],
        "bus I2c sda=net-t.i2c.sda,scl=net-t.i2c.scl"
    );
}
