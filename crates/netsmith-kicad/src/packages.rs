//! The package table: what KiCad draws a part with, found from the part's definition name,
//! its built-in `.kind` and its `.package` (design-stage seam, section 3; spec page 13, 4.6.1).
//!
//! The reset language has no `kicad.toml`. A part's footprint comes from its `.package`, and
//! KiCad's names appear only here, in the exporter. The lookup has three levels:
//! - **the definition and the package**, where KiCad draws one kind in one package two ways: a
//!   Schottky and a Zener are both diodes, and an N and a P channel MOSFET both transistors.
//!   The definition's name is `Part.kind`, std's data (open question 4), not a member Rust reads;
//! - **the kind and the package**, because KiCad's libraries split one size by kind: a 0603
//!   resistor, capacitor, LED, inductor and fuse are five footprints with different pads;
//! - **the package alone**, for a package that fits any kind (`SOT-23-5`, most ICs).
//!
//! A header's or socket's package names its arrangement as KiCad's footprint does
//! (`PinHeader_1x04_P2.54mm`), so the key tells the headers apart.
//!
//! The rows are made from `std/kicad.toml`, and a test holds them to it (`tests/packages.rs`).
//! Nothing calls the table yet: the pipeline switches to it when the old path goes, and
//! `kicad.toml` goes then.
//!
//! There is no default row: a part of the reset language states its package (page 07, 4.1.2),
//! and a part with none has no footprint.

use netsmith_core::PartKind;
use netsmith_core::PartKind::{
    Capacitor, Connector, Crystal, Diode, FerriteBead, Fiducial, Fuse, Inductor, Led, MountingHole,
    PlatedHole, Resistor, TestPoint,
};

/// One row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageRow {
    /// The definition the row is for (`Part.kind`, the definition's name: design-seam open
    /// question 4), where KiCad draws one kind in one package two ways: a Schottky and a
    /// Zener are both diodes. `None` for a row of a kind or of the package alone.
    pub name: Option<&'static str>,
    /// The part kind the row is for, or `None` for a row of the package alone, which answers
    /// any kind that has no row of its own in the package.
    pub kind: Option<PartKind>,
    /// The package, as `.package` settles it: `0603`, `SOT-23-5`.
    pub package: &'static str,
    /// The KiCad footprint id: `Resistor_SMD:R_0603_1608Metric`.
    pub footprint: &'static str,
    /// The KiCad symbol id that draws the part, or `None` for a part netsmith draws as a box
    /// from its pin table (ADR 0097).
    pub symbol: Option<&'static str>,
    /// Where the symbol names a pin differently from the pin table: the table's name and the
    /// symbol's.
    pub pin_names: &'static [(&'static str, &'static str)],
}

/// The row that answers a part of definition `name` and `kind` in `package`, the first of:
/// 1. the row of the definition and the package;
/// 2. the row of the kind and the package;
/// 3. the row of the package alone.
///
/// `None` when none exists.
pub fn package_row(name: &str, kind: PartKind, package: &str) -> Option<&'static PackageRow> {
    let find = |keep: &dyn Fn(&PackageRow) -> bool| {
        PACKAGE_ROWS
            .iter()
            .find(|row| row.package == package && keep(row))
    };
    find(&|row| row.name == Some(name))
        .or_else(|| find(&|row| row.name.is_none() && row.kind == Some(kind)))
        .or_else(|| find(&|row| row.name.is_none() && row.kind.is_none()))
}

const AB: &[(&str, &str)] = &[("A", "1"), ("B", "2")];
const SHELL: &[(&str, &str)] = &[("SHELL", "SHIELD")];
const PINS: &[(&str, &str)] = &[
    ("P1", "Pin_1"),
    ("P2", "Pin_2"),
    ("P3", "Pin_3"),
    ("P4", "Pin_4"),
    ("P5", "Pin_5"),
    ("P6", "Pin_6"),
    ("P7", "Pin_7"),
    ("P8", "Pin_8"),
    ("P9", "Pin_9"),
    ("P10", "Pin_10"),
    ("P11", "Pin_11"),
    ("P12", "Pin_12"),
    ("P13", "Pin_13"),
    ("P14", "Pin_14"),
    ("P15", "Pin_15"),
    ("P16", "Pin_16"),
    ("P17", "Pin_17"),
    ("P18", "Pin_18"),
    ("P19", "Pin_19"),
    ("P20", "Pin_20"),
];

/// The first `n` pins of a header, `P1` to `Pin_1` and on.
const fn pins(n: usize) -> &'static [(&'static str, &'static str)] {
    PINS.split_at(n).0
}

const fn of(
    kind: PartKind,
    package: &'static str,
    footprint: &'static str,
    symbol: &'static str,
    pin_names: &'static [(&'static str, &'static str)],
) -> PackageRow {
    PackageRow {
        name: None,
        kind: Some(kind),
        package,
        footprint,
        symbol: Some(symbol),
        pin_names,
    }
}

const fn any(
    package: &'static str,
    footprint: &'static str,
    symbol: Option<&'static str>,
) -> PackageRow {
    PackageRow {
        name: None,
        kind: None,
        package,
        footprint,
        symbol,
        pin_names: &[],
    }
}

const fn named(
    name: &'static str,
    package: &'static str,
    footprint: &'static str,
    symbol: &'static str,
) -> PackageRow {
    PackageRow {
        name: Some(name),
        kind: None,
        package,
        footprint,
        symbol: Some(symbol),
        pin_names: &[],
    }
}

/// Every row, one per key. `tests/packages.rs` checks that no key is listed twice.
pub const PACKAGE_ROWS: &[PackageRow] = &[
    of(
        Resistor,
        "0402",
        "Resistor_SMD:R_0402_1005Metric",
        "Device:R",
        &[],
    ),
    of(
        Resistor,
        "0603",
        "Resistor_SMD:R_0603_1608Metric",
        "Device:R",
        &[],
    ),
    of(
        Resistor,
        "0805",
        "Resistor_SMD:R_0805_2012Metric",
        "Device:R",
        &[],
    ),
    of(
        Capacitor,
        "0402",
        "Capacitor_SMD:C_0402_1005Metric",
        "Device:C",
        &[],
    ),
    of(
        Capacitor,
        "0603",
        "Capacitor_SMD:C_0603_1608Metric",
        "Device:C",
        &[],
    ),
    of(
        Capacitor,
        "0805",
        "Capacitor_SMD:C_0805_2012Metric",
        "Device:C",
        &[],
    ),
    of(
        Capacitor,
        "1206",
        "Capacitor_SMD:C_1206_3216Metric",
        "Device:C",
        &[],
    ),
    of(
        Capacitor,
        "1210",
        "Capacitor_SMD:C_1210_3225Metric",
        "Device:C",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D5.0mm_P2.00mm",
        "Capacitor_THT:CP_Radial_D5.0mm_P2.00mm",
        "Device:C_Polarized",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D6.3mm_P2.50mm",
        "Capacitor_THT:CP_Radial_D6.3mm_P2.50mm",
        "Device:C_Polarized",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D8.0mm_P3.50mm",
        "Capacitor_THT:CP_Radial_D8.0mm_P3.50mm",
        "Device:C_Polarized",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D10.0mm_P5.00mm",
        "Capacitor_THT:CP_Radial_D10.0mm_P5.00mm",
        "Device:C_Polarized",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D12.5mm_P5.00mm",
        "Capacitor_THT:CP_Radial_D12.5mm_P5.00mm",
        "Device:C_Polarized",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D16.0mm_P7.50mm",
        "Capacitor_THT:CP_Radial_D16.0mm_P7.50mm",
        "Device:C_Polarized",
        &[],
    ),
    of(
        Capacitor,
        "Radial_D16.0mm_P7.50mm_Tap",
        "netsmith:CP_Radial_D16.0mm_P7.50mm_Tap",
        "Device:C_Polarized_Tap",
        &[],
    ),
    of(
        Led,
        "0402",
        "LED_SMD:LED_0402_1005Metric",
        "Device:LED",
        &[],
    ),
    of(
        Led,
        "0603",
        "LED_SMD:LED_0603_1608Metric",
        "Device:LED",
        &[],
    ),
    of(
        Led,
        "0805",
        "LED_SMD:LED_0805_2012Metric",
        "Device:LED",
        &[],
    ),
    of(Diode, "SOD-123", "Diode_SMD:D_SOD-123", "Device:D", &[]),
    of(Diode, "SOD-323", "Diode_SMD:D_SOD-323", "Device:D", &[]),
    of(Diode, "SMA", "Diode_SMD:D_SMA", "Device:D", &[]),
    of(Diode, "SMB", "Diode_SMD:D_SMB", "Device:D", &[]),
    of(Diode, "SMC", "Diode_SMD:D_SMC", "Device:D", &[]),
    // The diodes KiCad draws with a glyph of their own, by definition.
    named(
        "Schottky",
        "SOD-123",
        "Diode_SMD:D_SOD-123",
        "Device:D_Schottky",
    ),
    named(
        "Schottky",
        "SOD-323",
        "Diode_SMD:D_SOD-323",
        "Device:D_Schottky",
    ),
    named("Schottky", "SMA", "Diode_SMD:D_SMA", "Device:D_Schottky"),
    named("Schottky", "SMB", "Diode_SMD:D_SMB", "Device:D_Schottky"),
    named("Schottky", "SMC", "Diode_SMD:D_SMC", "Device:D_Schottky"),
    named("Zener", "SOD-123", "Diode_SMD:D_SOD-123", "Device:D_Zener"),
    named("Zener", "SOD-323", "Diode_SMD:D_SOD-323", "Device:D_Zener"),
    named("Zener", "SMA", "Diode_SMD:D_SMA", "Device:D_Zener"),
    named("Zener", "SMB", "Diode_SMD:D_SMB", "Device:D_Zener"),
    named("Tvs", "SOD-123", "Diode_SMD:D_SOD-123", "Device:D_Zener"),
    named("Tvs", "SOD-323", "Diode_SMD:D_SOD-323", "Device:D_Zener"),
    named("Tvs", "SMA", "Diode_SMD:D_SMA", "Device:D_Zener"),
    named("Tvs", "SMB", "Diode_SMD:D_SMB", "Device:D_Zener"),
    named("Tvs", "SMC", "Diode_SMD:D_SMC", "Device:D_Zener"),
    named(
        "TvsBidirectional",
        "SOD-123",
        "Diode_SMD:D_SOD-123",
        "Device:D_TVS",
    ),
    named(
        "TvsBidirectional",
        "SOD-323",
        "Diode_SMD:D_SOD-323",
        "Device:D_TVS",
    ),
    named("TvsBidirectional", "SMA", "Diode_SMD:D_SMA", "Device:D_TVS"),
    named("TvsBidirectional", "SMB", "Diode_SMD:D_SMB", "Device:D_TVS"),
    named("TvsBidirectional", "SMC", "Diode_SMD:D_SMC", "Device:D_TVS"),
    of(
        Inductor,
        "0402",
        "Inductor_SMD:L_0402_1005Metric",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "0603",
        "Inductor_SMD:L_0603_1608Metric",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "0805",
        "Inductor_SMD:L_0805_2012Metric",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "1210",
        "Inductor_SMD:L_1210_3225Metric",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "SLF7045",
        "Inductor_SMD:L_TDK_SLF7045",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "FNR4020S",
        "Inductor_SMD:L_Changjiang_FNR4020S",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "FNR5040S",
        "Inductor_SMD:L_Changjiang_FNR5040S",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "FNR6028S",
        "Inductor_SMD:L_Changjiang_FNR6028S",
        "Device:L",
        AB,
    ),
    of(
        Inductor,
        "FNR8040S",
        "Inductor_SMD:L_Changjiang_FNR8040S",
        "Device:L",
        AB,
    ),
    of(
        FerriteBead,
        "0402",
        "Inductor_SMD:L_0402_1005Metric",
        "Device:FerriteBead",
        &[],
    ),
    of(
        FerriteBead,
        "0603",
        "Inductor_SMD:L_0603_1608Metric",
        "Device:FerriteBead",
        &[],
    ),
    of(
        FerriteBead,
        "0805",
        "Inductor_SMD:L_0805_2012Metric",
        "Device:FerriteBead",
        &[],
    ),
    of(
        FerriteBead,
        "1206",
        "Inductor_SMD:L_1206_3216Metric",
        "Device:FerriteBead",
        &[],
    ),
    of(
        Crystal,
        "2012",
        "Crystal:Crystal_SMD_2012-2Pin_2.0x1.2mm",
        "Device:Crystal",
        AB,
    ),
    of(
        Crystal,
        "3215",
        "Crystal:Crystal_SMD_3215-2Pin_3.2x1.5mm",
        "Device:Crystal",
        AB,
    ),
    of(
        Crystal,
        "5032",
        "Crystal:Crystal_SMD_5032-2Pin_5.0x3.2mm",
        "Device:Crystal",
        AB,
    ),
    // The four-pad crystal is drawn from its pin table: no two-pin symbol fits it.
    PackageRow {
        name: None,
        kind: Some(Crystal),
        package: "3225",
        footprint: "Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm",
        symbol: None,
        pin_names: &[],
    },
    of(
        Fuse,
        "0603",
        "Fuse:Fuse_0603_1608Metric",
        "Device:Fuse",
        &[],
    ),
    of(
        Fuse,
        "1206",
        "Fuse:Fuse_1206_3216Metric",
        "Device:Fuse",
        &[],
    ),
    of(
        Connector,
        "SMA_Amphenol_132134",
        "netsmith:SMA_Amphenol_132134_Vertical",
        "Connector:Conn_Coaxial",
        &[("SIGNAL", "In"), ("SHIELD", "Ext")],
    ),
    of(
        Connector,
        "GCT_USB4125_6P",
        "netsmith:USB_C_Receptacle_GCT_USB4125_6P_TopMnt_Horizontal",
        "Connector:USB_C_Receptacle_PowerOnly_6P",
        SHELL,
    ),
    of(
        Connector,
        "GCT_USB4105_16P",
        "netsmith:USB_C_Receptacle_GCT_USB4105_16P_TopMnt_Horizontal",
        "Connector:USB_C_Receptacle_USB2.0_16P",
        SHELL,
    ),
    of(
        Connector,
        "HRO_TYPE-C-31-M-12",
        "netsmith:USB_C_Receptacle_HRO_TYPE-C-31-M-12",
        "Connector:USB_C_Receptacle_USB2.0_16P",
        SHELL,
    ),
    of(
        Connector,
        "TC2030-NL",
        "netsmith:Tag-Connect_TC2030-IDC-NL_2x03_P1.27mm_Vertical",
        "Connector_Generic:Conn_02x03_Odd_Even",
        pins(6),
    ),
    // A transistor's channel is its definition's: the kind alone draws it from its pin table.
    named(
        "NMosfet",
        "SOT-23",
        "Package_TO_SOT_SMD:SOT-23",
        "Transistor_FET:Q_NMOS_GSD",
    ),
    named(
        "PMosfet",
        "SOT-23",
        "Package_TO_SOT_SMD:SOT-23",
        "Transistor_FET:Q_PMOS_GSD",
    ),
    // Headers and sockets, by arrangement: the package is named as KiCad names the footprint.
    of(
        Connector,
        "PinHeader_1x02_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical",
        "Connector_Generic:Conn_01x02",
        pins(2),
    ),
    of(
        Connector,
        "PinHeader_1x04_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical",
        "Connector_Generic:Conn_01x04",
        pins(4),
    ),
    of(
        Connector,
        "PinHeader_1x08_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_1x08_P2.54mm_Vertical",
        "Connector_Generic:Conn_01x08",
        pins(8),
    ),
    of(
        Connector,
        "PinHeader_1x10_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_1x10_P2.54mm_Vertical",
        "Connector_Generic:Conn_01x10",
        pins(10),
    ),
    of(
        Connector,
        "PinHeader_2x03_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_2x03_P2.54mm_Vertical",
        "Connector_Generic:Conn_02x03_Odd_Even",
        pins(6),
    ),
    of(
        Connector,
        "PinHeader_2x05_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_2x05_P2.54mm_Vertical",
        "Connector_Generic:Conn_02x05_Odd_Even",
        pins(10),
    ),
    of(
        Connector,
        "PinHeader_2x10_P2.54mm",
        "Connector_PinHeader_2.54mm:PinHeader_2x10_P2.54mm_Vertical",
        "Connector_Generic:Conn_02x10_Odd_Even",
        pins(20),
    ),
    of(
        Connector,
        "PinSocket_1x02_P2.54mm",
        "Connector_PinSocket_2.54mm:PinSocket_1x02_P2.54mm_Vertical",
        "Connector:Conn_01x02_Socket",
        pins(2),
    ),
    of(
        Connector,
        "PinSocket_1x04_P2.54mm",
        "Connector_PinSocket_2.54mm:PinSocket_1x04_P2.54mm_Vertical",
        "Connector:Conn_01x04_Socket",
        pins(4),
    ),
    of(
        Connector,
        "PinSocket_1x08_P2.54mm",
        "Connector_PinSocket_2.54mm:PinSocket_1x08_P2.54mm_Vertical",
        "Connector:Conn_01x08_Socket",
        pins(8),
    ),
    of(
        Connector,
        "PinSocket_1x10_P2.54mm",
        "Connector_PinSocket_2.54mm:PinSocket_1x10_P2.54mm_Vertical",
        "Connector:Conn_01x10_Socket",
        pins(10),
    ),
    of(
        MountingHole,
        "M3",
        "MountingHole:MountingHole_3.2mm_M3",
        "Mechanical:MountingHole",
        &[],
    ),
    of(
        MountingHole,
        "M2",
        "MountingHole:MountingHole_2.2mm_M2",
        "Mechanical:MountingHole",
        &[],
    ),
    of(
        PlatedHole,
        "M3",
        "MountingHole:MountingHole_3.2mm_M3_Pad",
        "Mechanical:MountingHole_Pad",
        &[],
    ),
    of(
        PlatedHole,
        "M2",
        "MountingHole:MountingHole_2.2mm_M2_Pad",
        "Mechanical:MountingHole_Pad",
        &[],
    ),
    of(
        Fiducial,
        "1mm",
        "Fiducial:Fiducial_1mm_Mask2mm",
        "Mechanical:Fiducial",
        &[],
    ),
    of(
        TestPoint,
        "D1.0mm",
        "TestPoint:TestPoint_Pad_D1.0mm",
        "Connector:TestPoint",
        &[("TP", "1")],
    ),
    of(
        TestPoint,
        "D1.5mm",
        "TestPoint:TestPoint_Pad_D1.5mm",
        "Connector:TestPoint",
        &[("TP", "1")],
    ),
    of(
        TestPoint,
        "D2.0mm",
        "TestPoint:TestPoint_Pad_D2.0mm",
        "Connector:TestPoint",
        &[("TP", "1")],
    ),
    // The packages that fit any kind: ICs and transistors drawn from their pin tables, and the
    // parts whose package says what they are.
    any("SOT-23", "Package_TO_SOT_SMD:SOT-23", None),
    any("SOT-223", "Package_TO_SOT_SMD:SOT-223-3_TabPin2", None),
    any("SOT-23-5", "Package_TO_SOT_SMD:SOT-23-5", None),
    any("TSOT-23-5", "Package_TO_SOT_SMD:SOT-23-5", None),
    any("SOT-23-6", "Package_TO_SOT_SMD:SOT-23-6", None),
    any(
        "SOT-353_SC-70-5",
        "Package_TO_SOT_SMD:SOT-353_SC-70-5",
        None,
    ),
    any(
        "UDC20(18)",
        "netsmith:UDC-QFN-18-2EP_3x4mm_P0.5mm_ExpPadAA",
        None,
    ),
    any("SOIC-8", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", None),
    any(
        "B3U-1000P",
        "netsmith:SW_SPST_Omron_B3U-1000P",
        Some("Switch:SW_SPST"),
    ),
    any(
        "CK_RS282G05A3",
        "netsmith:SW_SPST_CK_RS-282G05A3-SM",
        Some("Switch:SW_SPST"),
    ),
    any(
        "JST_PH_S2B-PH-K_1x02_P2.00mm_Horizontal",
        "Connector_JST:JST_PH_S2B-PH-K_1x02_P2.00mm_Horizontal",
        Some("Device:Battery_Cell"),
    ),
    any(
        "Coin_D20.0mm_Tabs_P15.00mm",
        "netsmith:BatteryCell_Coin_D20.0mm_Tabs_P15.00mm",
        Some("Device:Battery_Cell"),
    ),
];
