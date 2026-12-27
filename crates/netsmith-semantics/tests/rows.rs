//! Every row of the spec's rules tables, with its owner: the test file of the package that
//! checks it (section 4 of `docs/research/checker-design.md`), or the later stage that
//! reports it. `rules_tables.rs` holds this list to the tables: a row with no owner, an owner
//! with no row, and an owning file that does not hold its message all fail there.
//!
//! A row is known by its page and its message, the table's third column as
//! `common::table_rows` reads it.

/// Who reports a row's error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// A checker package's test file, `tests/<name>.rs`, which tests the row with its message.
    Test(&'static str),
    /// The parser already reports it; the checker passes it through as a `syntax` diagnostic.
    /// `src` is the page's example, as a fragment, or as the body of a part when `in_part`.
    Parser { src: &'static str, in_part: bool },
    /// Elaboration: one board's instance tree.
    Elaborate,
    Solve,
    /// The checks after the solve.
    Judge,
    /// The design stage.
    Design,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub page: &'static str,
    pub message: &'static str,
    pub owner: Owner,
}

const fn row(page: &'static str, message: &'static str, owner: Owner) -> Row {
    Row {
        page,
        message,
        owner,
    }
}

use Owner::{Design, Elaborate, Judge, Parser, Solve, Test};

/// The test files that own rows, by package (section 4 of the design).
pub const TEST_FILES: &[&str] = &[
    "p01_values",      // WP2
    "p02_naming",      // WP1
    "p13_imports",     // WP1
    "p02_members",     // WP3
    "p12_builtins",    // WP3
    "p01_typed",       // WP4
    "p03_enums",       // WP4
    "p04_types",       // WP4
    "p11_expressions", // WP4
    "p06_definitions", // WP5
    "p05_connections", // WP6
    "p04_relations",   // WP7
    "p11_statements",  // WP7
    "p07_tables",      // WP8
    "p14_dc",          // WP8
    "p11_functions",   // WP9
    "p09_checks",      // WP10
    "p10_questions",   // WP11
    "p14_time",        // WP11
    "p07b_offers",     // WP12
    "p14_cases",       // WP13
    "p08_catalogs",    // WP14
    "p12_process",     // P9
];

/// Every row, in the order of the pages and their tables.
pub const ROWS: &[Row] = &[
    // 01-values.md
    row("01-values.md", r#"the low end of the range is above the high end: 3V..1V"#, Test("p01_values")),
    row("01-values.md", r#"a Voltage and a Current cannot be added"#, Test("p01_values")),
    row("01-values.md", r#".resistance holds ohm, but this value is A"#, Test("p01_typed")),
    row("01-values.md", r#"unknown unit 'parsec'"#, Parser { src: r#".x &= 3parsec"#, in_part: false }),
    row("01-values.md", r#"write 'ohm'"#, Parser { src: r#".x &= 10kΩ"#, in_part: false }),
    row("01-values.md", r#"a tolerance is a difference of temperatures: write it in kelvin (85degC +/- 5K)"#, Test("p01_values")),
    row("01-values.md", r#"cannot add two temperatures; a temperature plus a difference (in K) is a temperature"#, Test("p01_values")),
    row("01-values.md", r#".temp_max holds a Temperature, but this value is a TemperatureDifference"#, Test("p01_typed")),
    row("01-values.md", r#"ohm*F is a Time: write Time"#, Test("p01_values")),
    row("01-values.md", r#"cannot give a tolerance to a range with an open end"#, Test("p01_values")),
    row("01-values.md", r#"a tolerance needs numbers; to bound a member, write a relation"#, Test("p01_typed")),
    row("01-values.md", r#"degC takes no prefix"#, Parser { src: r#".x &= 5mdegC"#, in_part: false }),
    row("01-values.md", r#"the divisor 0A..1A includes zero"#, Test("p01_values")),
    row("01-values.md", r#"write the unit right after the number: 3.3V"#, Parser { src: r#".x &= 3.3 V"#, in_part: false }),
    // 02-members.md
    row("02-members.md", r#"`resitance` is not a member of this Resistor; did you mean `.resistance`?"#, Test("p02_members")),
    row("02-members.md", r#"`r1` is not defined in any enclosing block; write `.r1` for a member of this block"#, Test("p02_members")),
    row("02-members.md", r#"`r` is already declared in this block"#, Test("p02_members")),
    row("02-members.md", r#"a use cannot add members to `Resistor`; declare `.extra` in this block, beside `.r`"#, Test("p02_members")),
    row("02-members.md", r#"a member name is lower_snake_case: `.max_voltage`"#, Parser { src: r#".MaxVoltage: Voltage"#, in_part: false }),
    row("02-members.md", r#"`.decoupling` is a group of 4, `[0]` to `[3]`"#, Test("p02_members")),
    row("02-members.md", r#"`.bulk` may have only 1 member; name `[0]`, or narrow its count to 3.."#, Test("p02_members")),
    row("02-members.md", r#"`.decoupling` is a group of 4, not one member: state it in the group's block, or name one of `[0]` to `[3]`"#, Test("p02_members")),
    row("02-members.md", r#"a group's count is a whole number of at least 1"#, Test("p02_members")),
    row("02-members.md", r#"the members of `.decoupling` are one part; declare a member of its own for one that differs"#, Test("p04_types")),
    row("02-members.md", r#"an index on the left of a relation is a number written out, as in `.rails[0]`; this one is worked out"#, Test("p04_types")),
    // 03-enums.md
    row("03-enums.md", r#"AssemblyMode has no variant `Hnad`; its variants are Fab, Consigned, Hand and None; did you mean `Hand`?"#, Test("p03_enums")),
    row("03-enums.md", r#"`Red` is not a member here; a variant of Color is written `Color::Red`"#, Test("p03_enums")),
    row("03-enums.md", r#"`.assembly` holds an AssemblyMode; write `AssemblyMode::Hand`"#, Test("p03_enums")),
    row("03-enums.md", r#"`.color` holds a Color, but `Dielectric::X7R` is a Dielectric"#, Test("p03_enums")),
    row("03-enums.md", r#"variants have no order; compare them with == or in"#, Test("p03_enums")),
    row("03-enums.md", r#"`Dielectric::X5R` gives no `.temp_max`; every variant gives every field"#, Test("p03_enums")),
    row("03-enums.md", r#"a variant's field is a constant"#, Test("p03_enums")),
    row("03-enums.md", r#"an enum's field is a value, not a pin or a part"#, Test("p03_enums")),
    row("03-enums.md", r#"contradiction on `.classes`: it is already {B, C}; a set member is stated once"#, Elaborate),
    row("03-enums.md", r#"write true or false"#, Parser { src: r#".fitted &= Bool::true"#, in_part: false }),
    // 04-relations.md
    row("04-relations.md", r#"there is no '='; to say what .x may be write '&=', to say what it is write '=='"#, Parser { src: r#".x = 5V"#, in_part: false }),
    row("04-relations.md", r#"contradiction on `.v`: 3.3V (line 4) and 5V (line 9) do not overlap"#, Elaborate),
    row("04-relations.md", r#".out works out to 3V..3.6V, which is not inside 3.135V..3.465V"#, Solve),
    row("04-relations.md", r#".r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW"#, Solve),
    row("04-relations.md", r#".supply.voltage has two defaults, at line 5 and line 10; keep one, and state the other with &="#, Test("p04_relations")),
    row("04-relations.md", r#".voltage holds V, but this value is A"#, Test("p04_types")),
    row("04-relations.md", r#"only a value may be optional; a pin that may float says so in its pin table"#, Test("p04_relations")),
    row("04-relations.md", r#"only a value, or a generic's part member, may be optional"#, Test("p04_relations")),
    row("04-relations.md", r#"this reads .max_dcr, which is optional: say what happens when it is not given (`if given(.max_dcr) { ... }`, `.max_dcr else ...`, or a check)"#, Test("p04_relations")),
    row("04-relations.md", r#".dcr is not optional, so it is always given once stated; declare it `optional` if a datasheet may leave it out"#, Test("p04_relations")),
    // 05-connections.md
    row("05-connections.md", r#"`.supply` is a Rail and `.r1.a` is a pin: name the Rail's pin, `.supply.pos`"#, Test("p05_connections")),
    row("05-connections.md", r#"these have no partner: `.header.gpio5` (did you mean `{ .gpio5 ~ .io5 }`?), `.chip.io5`; pair them in `{ }`, or leave them out with `except`"#, Test("p05_connections")),
    row("05-connections.md", r#"two Rails join whole, pin by pin; a map is for ports of different kinds"#, Test("p05_connections")),
    row("05-connections.md", r#"`.u1` (Mcu) has no DC statement, so a chain cannot pass through it; join its pins with `~`"#, Test("p05_connections")),
    row("05-connections.md", r#"`.decoupling` is a group; in a chain it stands alone between two pins, each member in parallel"#, Test("p05_connections")),
    row("05-connections.md", r#"only a board names a net: name it where the board uses this module"#, Test("p05_connections")),
    row("05-connections.md", r#"these pins are one net but name it differently: `A` on `.supply.pos`, `B` on `.r.a`"#, Elaborate),
    row("05-connections.md", r#"`.reg.ic` is a part inside the module `Buck`; a join reaches only its ports"#, Test("p05_connections")),
    row("05-connections.md", r#"`.u.en` is joined to nothing; join it, mark it unused, or its pin table says whether it may float"#, Elaborate),
    row("05-connections.md", r#"two nets are named GND: .a.neg's and .b.neg's; join them or rename one"#, Elaborate),
    // 06-definitions.md
    row("06-definitions.md", r#"`Inner` is a board: a board is used only in a system"#, Test("p06_definitions")),
    row("06-definitions.md", r#"a part holds no parts; put the datasheet's application circuit in its support section, or make this a module"#, Test("p06_definitions")),
    row("06-definitions.md", r#"`.max_frequency` is declared by CoaxReceptacle, which this part provides; do not declare it again"#, Test("p06_definitions")),
    row("06-definitions.md", r#"BuckIc's `.catch` is a part every provider carries; declare it in the support section"#, Test("p06_definitions")),
    row("06-definitions.md", r#"BuckIc's `.catch` is a Diode, and Zener does not provide it"#, Test("p06_definitions")),
    row("06-definitions.md", r#"a generic holds pins, values, interfaces and relations, and `.r` is a Resistor (part); each provider holds its own circuit"#, Test("p06_definitions")),
    row("06-definitions.md", r#"CoaxReceptacle's `.signal` is passive, but this part's is output"#, Test("p06_definitions")),
    row("06-definitions.md", r#"G is provided by parts (AcmeMicroCoax) and by modules (CoaxStage); a generic's providers are of one kind"#, Test("p06_definitions")),
    row("06-definitions.md", r#"no part in scope provides CoaxReceptacle"#, Test("p06_definitions")),
    row("06-definitions.md", r#"no provider of BuckConverter works for .reg: ..."#, Solve),
    row("06-definitions.md", r#"`Rail` is an interface: a part joins one, and provides only a generic"#, Test("p06_definitions")),
    row("06-definitions.md", r#"Buck's Ic must provide BuckIc, and Resistor does not"#, Test("p06_definitions")),
    row("06-definitions.md", r#"`en` is not in BuckIc, the bound of Ic; a module reaches only its bound's members"#, Test("p02_members")),
    row("06-definitions.md", r#"a system joins a board's ports and its connectors' mating; `.a.stage` is inside the board"#, Test("p06_definitions")),
    row("06-definitions.md", r#"A contains itself (A > A)"#, Test("p06_definitions")),
    // 07-pin-tables.md
    row("07-pin-tables.md", r#"`.en` is declared at line 4; a row declares its pin, so drop the declaration"#, Test("p07_tables")),
    row("07-pin-tables.md", r#""SOT-23" has two tables (lines 10 and 18)"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`.en` is input in "DFN-8-EP" and bidirectional in "SOT-23-5"; a pin has one kind"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`.u.en` (EN, input) is joined to nothing; join it, or mark it unused"#, Elaborate),
    row("07-pin-tables.md", r#"`.u.nc` is a no-connect pin and must stay open"#, Elaborate),
    row("07-pin-tables.md", r#"`.c` is not a pin of this part"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"the resistor's resistance is a Resistance, and `.current` is a Current"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`.vout` is given twice by DC statements"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`catch:` names `.boost`, a Capacitor; a catch diode is a part with a `dc diode` statement"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`catch:` names `.catch`, a tail of 1..2 parts; a regulator has one catch diode"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`.catch` is the catch diode of two switching regulators (lines 12 and 15); give each its own"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"`.hdr.p1.current` reads `.cell.rail.pos.current` of the DC analysis, which reads it back"#, Solve),
    row("07-pin-tables.md", r#"the DC statement already says .drop == .current * .resistance; drop this line"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"every order code states its source"#, Parser { src: r#"order (.mpn, .package) { "LDO9-33-SOT" "SOT-23-5" }"#, in_part: true }),
    row("07-pin-tables.md", r#"`.vout.voltage` holds V, but this cell is text"#, Test("p07_tables")),
    row("07-pin-tables.md", r#""LDO9-33-SOT" is in two rows"#, Test("p07_tables")),
    row("07-pin-tables.md", r#"no order code of Ldo9 fits: ..."#, Solve),
    row("07-pin-tables.md", r#""SOT-89" has no pin table in P"#, Test("p07_tables")),
    // 07b-pin-functions.md
    row("07b-pin-functions.md", r#"no row of Zmcu is in a pool Analgo; did you mean Analog?"#, Test("p07b_offers")),
    row("07b-pin-functions.md", r#"the Spi of `.spi1` has a line `.miso` that no pin is offered for"#, Test("p07b_offers")),
    // Open question 10: one error with page 10's row; reported in page 10's wording, by the
    // same test (`a_line_put_on_a_pin_it_is_not_offered_on`).
    row("07b-pin-functions.md", r#"`.u.p00` does not offer spi1.sclk; it is offered on `.u.pa5`"#, Test("p07b_offers")),
    row("07b-pin-functions.md", r#"a line is put on a pin by narrowing its `.pin`: `.u.spi1.sclk.pin &= .u.pa5`"#, Test("p07b_offers")),
    row("07b-pin-functions.md", r#"a line is put on a pin by narrowing its `.pin`: `.status.pin &= .u.pa0`"#, Test("p07b_offers")),
    row("07b-pin-functions.md", r#"only a part offers pins"#, Test("p07b_offers")),
    row("07b-pin-functions.md", r#".pa5 carries `.spi1.sclk` (line 12) and `.uart0.tx` (line 14); a pin carries one line"#, Elaborate),
    row("07b-pin-functions.md", r#"the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ..."#, Solve),
    row("07b-pin-functions.md", r#"SERIAL0 runs as a UART or an I2C master, not both"#, Judge),
    row("07b-pin-functions.md", r#"a line's kind is the interface's; drop 'output'"#, Parser { src: r#"offer .uart0: Uart { .tx output on .pa2 }"#, in_part: true }),
    row("07b-pin-functions.md", r#"`.uart0` is one Uart: join it (`.u.uart0 ~ ...`)"#, Test("p07b_offers")),
    // 08-catalogs.md
    row("08-catalogs.md", r#"resistor.csv line 2: every row states its source"#, Test("p08_catalogs")),
    row("08-catalogs.md", r#"resistor.csv line 2, resistance: `10k` has no unit; write `10kohm`"#, Test("p08_catalogs")),
    row("08-catalogs.md", r#"resistor.csv line 3: `max_power` is empty, and `.max_power` is not optional"#, Test("p08_catalogs")),
    row("08-catalogs.md", r#"resistor.csv line 4: max_power -1W is outside what Resistor states (0W..)"#, Test("p08_catalogs")),
    row("08-catalogs.md", r#"UNI-ROYAL 0402WGF1001TCE is in resistor.csv line 2 and catalogs/resistor.csv line 7"#, Test("p08_catalogs")),
    row("08-catalogs.md", r#"resistor.csv: `tolerance` is not a column of Resistor's order header"#, Test("p08_catalogs")),
    row("08-catalogs.md", r#"no row of led fits .led: the nearest, KT-0603R, fails because .led.current ..."#, Solve),
    row("08-catalogs.md", r#"catalogs/my-parts.csv is not a catalog of any part in scope"#, Test("p08_catalogs")),
    // 09-check.md
    row("09-check.md", r#"a check's condition is true or false; .voltage is a Voltage"#, Test("p09_checks")),
    row("09-check.md", r#"write error, warning or note before the message"#, Parser { src: r#"check .a <= .b else "too high""#, in_part: false }),
    row("09-check.md", r#"`.volatge` is not a member; did you mean `.voltage`?"#, Test("p09_checks")),
    row("09-check.md", r#"the message opens { at column 7 and does not close it"#, Parser { src: r#"check .a <= .b else error "rated {.temp_max""#, in_part: false }),
    row("09-check.md", r#"the part already has a check named `margin` (line 12)"#, Test("p09_checks")),
    row("09-check.md", r#"the part has two checks named `margin`, from G (line 3) and from H (line 7); an instance has one check of a name"#, Test("p09_checks")),
    row("09-check.md", r#"`.reg` (Buck) has no check named `no_dcr`; it has `no_dcr_limit`"#, Test("p09_checks")),
    row("09-check.md", r#"`solder_temp` is an error, which cannot be accepted; change the design"#, Test("p09_checks")),
    row("09-check.md", r#"give the reason for accepting it as text"#, Parser { src: r#"accept .reg.no_dcr_limit"#, in_part: false }),
    // 10-circuit-questions.md
    row("10-circuit-questions.md", r#"a set holds one type: `.r1` is a Resistor and `.c1` a Capacitor"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"`.r1` is one Resistor, not a set; an aggregate runs over a group, a set or a question's answer"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"a Capacitance and a Voltage cannot be added"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"any asks a question of each member; c.capacitance is a Capacitance"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"`check` begins a statement, so it cannot be a bound name; choose another name"#, Parser { src: r#".x == sum(check in .caps: check.capacitance)"#, in_part: false }),
    row("10-circuit-questions.md", r#"`c` is already bound by the `for` on line 8"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"a for states rules for each member; join a group with a chain instead (page 05)"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"parts_on looks for a type; `.r1` is a member"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"ends asks what is joined to an interface; `.r1` is a part"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"give the pin the voltage is measured against: voltage(.a, .b)"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"`Mcu` has no DC statement, so it is in no chain"#, Test("p10_questions")),
    row("10-circuit-questions.md", r#"`.u.pa0` does not offer uart1.tx; it is offered on `.u.pa2` and `.u.pb6`"#, Test("p07b_offers")),
    // 11-functions.md
    row("11-functions.md", r#"an if gives a value in both cases: add else"#, Parser { src: r#".e == if .x > 1V then 2"#, in_part: false }),
    row("11-functions.md", r#"this `<=` compares only the else branch: write `(if c then a else b) <= x`, or `else (b <= x)`"#, Parser { src: r#"if .c then 2 else 1 <= .x"#, in_part: false }),
    row("11-functions.md", r#"arms are separated by a new line or `;`, not `,`"#, Parser { src: r#".e == match .d { A => 1, B => 2 }"#, in_part: false }),
    row("11-functions.md", r#"the branches of an if have one type: a Voltage and a Current"#, Test("p11_expressions")),
    row("11-functions.md", r#"the match does not cover Dielectric::X5R, Dielectric::X7R"#, Test("p11_expressions")),
    row("11-functions.md", r#"a join's condition must be known before the solve; `.led.current` is the solver's"#, Test("p11_statements")),
    row("11-functions.md", r#"`.reg.control` exists only when `.reg.enable` is `Enable::External`, and it is `Tied`"#, Elaborate),
    row("11-functions.md", r#"the match does not cover Enable::External; write `Enable::External => {}` if it states nothing"#, Test("p11_statements")),
    row("11-functions.md", r#"the square root of a Resistance has no unit; `sqrt` takes a square, like `.l * .c`"#, Test("p11_expressions")),
    row("11-functions.md", r#"`.max_voltage` is a Voltage over Temperature; it is read at a Temperature, not a Voltage"#, Test("p11_expressions")),
    row("11-functions.md", r#"the points of a curve rise: 70degC comes before 85degC"#, Test("p11_expressions")),
    row("11-functions.md", r#"a function reads only its arguments; pass .vin.voltage as one"#, Test("p11_functions")),
    row("11-functions.md", r#"`f` calls itself; a function is a formula, not a loop"#, Test("p11_functions")),
    row("11-functions.md", r#"`max` is a built-in function"#, Test("p02_naming")),
    // 12-built-ins.md
    row("12-built-ins.md", r#"every part has `.designator`; narrow it or give it a default, do not declare it"#, Test("p12_builtins")),
    row("12-built-ins.md", r#"`.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn"#, Solve),
    row("12-built-ins.md", r#"`.capacitence` is not a member; did you mean `.capacitance`?"#, Test("p09_checks")),
    row("12-built-ins.md", r#"the language has no attributes: write .kind ?= PartKind::Capacitor"#, Parser { src: r#"#[kind(capacitor)]"#, in_part: false }),
    row("12-built-ins.md", r#"`.kind` holds a PartKind; write `PartKind::Capacitor`"#, Test("p03_enums")),
    row("12-built-ins.md", r#"an area is copper of the board, which no part backs: state `.ground` in a module or a board"#, Test("p12_process")),
    // 13-imports-and-files.md
    row("13-imports-and-files.md", r#"there is no module `src::powr`; did you mean `src::power`?"#, Test("p13_imports")),
    row("13-imports-and-files.md", r#"`std::parts::passive` has no `Resistors`; did you mean `Resistor`?"#, Test("p13_imports")),
    row("13-imports-and-files.md", r#"`X` is already imported from `a` (line 2)"#, Test("p13_imports")),
    row("13-imports-and-files.md", r#"import Resistor, then write `.r: Resistor`"#, Parser { src: r#".r: std::parts::passive::Resistor"#, in_part: false }),
    row("13-imports-and-files.md", r#"`Resistor` is not imported; it is in `std::parts::passive`"#, Test("p13_imports")),
    row("13-imports-and-files.md", r#"a doc comment goes on the line before what it documents"#, Parser { src: "/// documents nothing\n\n.r: Resistor", in_part: false }),
    row("13-imports-and-files.md", r#"netsmith cannot generate "ODD-PKG"; add footprints/ODD-PKG.kicad_mod"#, Design),
    row("13-imports-and-files.md", r#"the resistor family has two project files; keep one"#, Test("p08_catalogs")),
    row("13-imports-and-files.md", r#"netsmith.toml: `environment` is gone; declare the environment in the board (.env: Environment)"#, Test("p13_imports")),
    // 14-cases-and-time.md
    row("14-cases-and-time.md", r#"only a board states a case: it names a state of the board's supplies"#, Test("p14_cases")),
    row("14-cases-and-time.md", r#"a case holds narrowings only; a join is the same in every case"#, Test("p14_cases")),
    row("14-cases-and-time.md", r#"the case `x` narrows nothing"#, Test("p14_cases")),
    row("14-cases-and-time.md", r#"the board already has a case named `backup` (line 30)"#, Test("p14_cases")),
    row("14-cases-and-time.md", r#"up_at asks about a pin's net; `.io` is a module: write `.io.vout.pos`"#, Test("p14_time")),
    row("14-cases-and-time.md", r#"a part that blocks reverse current passes none; give reverse_drop, or leave both out"#, Test("p14_dc")),
];
