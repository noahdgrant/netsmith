//! What the graph says (design 4.5, W2): the power flow of power pins, the rail nets, the
//! interface instances and the module instances, over the test's parts (`nets::table`).

use netsmith_core::{InterfaceInstance, ModuleInstance, Part, PowerFlow};
use netsmith_realize::graph_of;

use crate::common::{fixtures, messages, resolve_board, resolve_port, resolve_with};
use crate::nets::{CAP, graphed, parts, table};

/// Each power flow a part's pins have, `refdes.pin`.
fn flows(parts: &[Part]) -> Vec<(String, PowerFlow)> {
    parts
        .iter()
        .flat_map(|p| {
            p.pins
                .iter()
                .filter_map(move |q| q.power_flow.map(|f| (format!("{}.{}", p.refdes, q.name), f)))
        })
        .collect()
}

#[test]
fn a_regulators_output_gives_its_input_takes_and_its_ground_has_none() {
    let done = resolve_port("ports::linear_regulator", "RegulatorExample", "linear_regulator");
    let (g, parts) = graphed(fixtures(), &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    assert_eq!(
        flows(&parts),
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
    let (_, parts) = graphed(&checked, &done);
    assert_eq!(
        flows(&parts),
        vec![("l.vdd.pos".to_string(), PowerFlow::Takes)]
    );
}

#[test]
fn a_current_of_either_sign_settles_no_flow() {
    let (checked, done) = resolve_with(&load("-1mA..1mA"), "T");
    let (_, parts) = graphed(&checked, &done);
    assert_eq!(flows(&parts), vec![]);
}

#[test]
fn the_rail_nets_are_the_nets_of_the_held_pairs() {
    let done = resolve_port("ports::linear_regulator", "RegulatorExample", "linear_regulator");
    let (g, _) = graphed(fixtures(), &done);
    assert_eq!(g.rail_nets, ["3V3", "GND", "VIN"]);
    let done = resolve_port("ports::led", "LedExample", "led");
    let (g, _) = graphed(fixtures(), &done);
    assert_eq!(g.rail_nets, ["GND", "VCC"]);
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
    let (g, _) = graphed(&checked, &done);
    assert_eq!(g.rail_nets, ["GND", "net-c1.a"]);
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
    let (g, _) = graphed(fixtures(), &done);
    let (v, line) = (
        "net-status_indicator.bypass.a",
        "net-status_indicator.current_limit.a",
    );
    let rail = format!("Rail pos={v},neg=GND");
    assert_eq!(
        interface_list(&g.interfaces),
        [
            format!("power_3v3 {rail}"),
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
    let (g, _) = graphed(fixtures(), &done);
    assert_eq!(
        interface_list(&g.interfaces),
        [
            "input Rail pos=VIN,neg=GND",
            "output Rail pos=3V3,neg=GND",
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
    let checked = fixtures();
    let boards = &done.elaborated.system.as_ref().expect("a system").boards;
    let mut got = Vec::new();
    for &root in boards {
        let t = table(checked, &done, root);
        let mut p = parts(checked, &done, &t);
        let g = graph_of(checked, &done, root, &t, &mut p);
        assert_eq!(messages(&g.diagnostics), vec![]);
        got.push(g);
    }
    let (host, sensor) = (&got[0], &got[1]);
    // The offer's lines are on the pins they are put on, with the pull-ups; the second
    // offer, which nothing uses, is not listed.
    let sda = "net-pullups.sda_pullup.b";
    let scl = "net-pullups.scl_pullup.b";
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
