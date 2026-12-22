//! The package table: what KiCad draws a part with, found from the part's built-in `.kind` and
//! `.package` (design-stage seam, section 3; spec page 13, 4.6.1).
//!
//! The reset language has no `kicad.toml`. A part's footprint comes from its `.package`, and
//! KiCad's names appear only here, in the exporter. The key is `(PartKind, package)`, because
//! KiCad's libraries split one size by kind: a 0603 resistor, capacitor, LED, inductor and fuse
//! are five footprints with different pads. A package that fits any kind (`SOT-23-5`, most ICs)
//! has a row with no kind, which answers when no row of the part's kind does.
//!
//! The rows are made from `std/kicad.toml` and a test holds them to it
//! (`tests/packages.rs`). Where that file splits rows by a type name the key does not see,
//! the table answers what the key can: a diode in `SOD-123` is drawn as a diode, whatever the
//! type's own glyph was. Nothing calls the table yet: the pipeline switches to it when the old
//! path goes, and `kicad.toml` goes then.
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

/// The row that answers a part of `kind` in `package`: the row of the kind and the package,
/// else the row of the package alone. `None` when neither exists.
pub fn package_row(kind: PartKind, package: &str) -> Option<&'static PackageRow> {
    PACKAGE_ROWS
        .iter()
        .find(|row| row.kind == Some(kind) && row.package == package)
        .or_else(|| {
            PACKAGE_ROWS
                .iter()
                .find(|row| row.kind.is_none() && row.package == package)
        })
}

const AB: &[(&str, &str)] = &[("A", "1"), ("B", "2")];
const SHELL: &[(&str, &str)] = &[("SHELL", "SHIELD")];
const SIX: &[(&str, &str)] = &[
    ("P1", "Pin_1"),
    ("P2", "Pin_2"),
    ("P3", "Pin_3"),
    ("P4", "Pin_4"),
    ("P5", "Pin_5"),
    ("P6", "Pin_6"),
];

const fn of(
    kind: PartKind,
    package: &'static str,
    footprint: &'static str,
    symbol: &'static str,
    pin_names: &'static [(&'static str, &'static str)],
) -> PackageRow {
    PackageRow {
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
        kind: None,
        package,
        footprint,
        symbol,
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
        SIX,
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
