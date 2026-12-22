//! The printed form of a definition (`print.rs`): everything a definition holds, so a test
//! can pin the program the checker lowers.

use netsmith_semantics::ir::{Def, Program};
use netsmith_semantics::{Checked, ids::DefId, print};

use crate::common::fragment;

fn printed(p: &Program, name: &str) -> String {
    let i = p.defs.iter().position(|d: &Def| d.name == name).expect(name);
    print::def(p, DefId::new(i))
}

fn clean(src: &str) -> Checked {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    checked
}

const SRC: &str = r#"
part Resistor {
    .a: Pin passive
    .b: Pin passive
    .resistance: Resistance
    dc resistor(from: .a, to: .b, resistance: .resistance)
    order (.mpn, .resistance) {
        "R1" 10kohm source "datasheet" lcsc "C1" basic
    }
}
part Chip {
    pins {
        .vin power "VIN" "1" abs_max 6V from .gnd in App
        .gnd power "GND" "2"
        .en input "EN" "3" in App "EN0"
    }
    .fast: Bool
    offer .gpio: Pin bidirectional on App
    support {
        .rt: Resistor
    }
    if .fast {
        .speed: Frequency
    }
    check named: .fast else note "fast is {.fast}"
}
interface Rail {
    .pos: Pin power
    .neg: Pin power
}
board B {
    .u: Chip
    .r: Rail
    case low {
        .u.fast &= false
    }
}
"#;

#[test]
fn a_part_prints_its_tables_support_checks_and_branches() {
    let checked = clean(SRC);
    let p = &checked.program;
    let chip = printed(p, "Chip");
    for part in [
        "(member .rt Resistor support)",
        "(member .speed (q s^-1) (arms 0.0))",
        "(check named note .fast (text \"fast is \" .fast))",
        "(support (decl .rt))",
        "(pins (table (row .vin \"VIN\" (\"1\") (pin power (abs_max 6) (from .gnd)) (in App))",
        "(row .en \"EN\" (\"3\") (pin input) (in App=\"EN0\"))",
        "(pools (App .vin .en))",
        "(branches (0))",
    ] {
        assert!(chip.contains(part), "{part} is not in {chip}");
    }
    let resistor = printed(p, "Resistor");
    for part in [
        "(dc (Resistor (from .a) (resistance .resistance) (to .b)))",
        "(order (.mpn .resistance) (row \"R1\" 10000 \"datasheet\" (lcsc \"C1\" basic)))",
        "(dc-terminals Resistor Resistor .a .b)",
    ] {
        assert!(resistor.contains(part), "{part} is not in {resistor}");
    }
}

#[test]
fn a_board_prints_its_cases() {
    let checked = clean(SRC);
    let b = printed(&checked.program, "B");
    assert!(b.contains("(case low (&= .u.fast false))"), "{b}");
}
