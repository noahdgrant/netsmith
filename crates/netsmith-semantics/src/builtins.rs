//! The built-ins (page 12): the built-in members of each kind of definition and of every pin,
//! the built-in enums (`AssemblyMode`, `PinKind`, `PartKind`) and `Process`, the names of the
//! built-in functions and questions, and the table of DC elements.
//!
//! - [`install`] puts the built-in enums and `Pin` (the members of every pin, 12 2.2) into the
//!   program before any module's items. `Pin` has no module.
//! - [`PRELUDE`] is the built-ins written in the language: `Process` with its members, the
//!   stackup's types and the process's enums (P9). The checker reads it as one more module,
//!   [`PRELUDE_MODULE`], which no import names and whose names every file knows
//!   ([`prelude_named`]); [`find_prelude`] records its definitions in `Program::builtins`.
//! - [`members`] is what every part has (12 2.1); a generic has it too (open question 13).
//! - [`dc_element`] is the list of DC elements and their operands (open question 3; 14 2).

use crate::check::Cx;
use crate::ids::{DefId, EnumId};
use crate::imports::Named;
use crate::ir::{
    DcElement, Def, DefKind, Enum, Member, Origin, Program, QTy, Question, Ty, Value, Variant,
};
use crate::source::{At, ModulePath};
use crate::units::Dim;

/// The rule of a built-in member declared (12 4.1.1).
pub const BUILTIN_DECLARED: &str = "12-builtin-declared";

/// The type of a built-in member, before the program's ids are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuiltinTy {
    Text,
    Bool,
    Current,
    /// A length (P3 3.1: `.height`, `.standoff`, `.pin_protrusion`).
    Length,
    AssemblyMode,
    PartKind,
    PinKind,
    /// `.pin`: a pin of the part (07b 7.2). In the table it is a [`Ty::Pin`]; the offer that
    /// carries the line knows which part.
    PartPin,
}

/// A built-in member (page 12, 2): its name, its type and its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BuiltinMember {
    pub name: &'static str,
    pub ty: BuiltinTy,
    /// The default of 12 2.1, as written there: a text, `true`, a variant's name, or a length
    /// in millimetres (`0mm`).
    pub default: Option<&'static str>,
    /// It behaves as an `optional` member (page 04 4.5): a part fact that is not given is
    /// unknown, never zero (P3 3.1.2).
    pub optional: bool,
}

const fn member(name: &'static str, ty: BuiltinTy, default: Option<&'static str>) -> BuiltinMember {
    BuiltinMember {
        name,
        ty,
        default,
        optional: false,
    }
}

impl BuiltinMember {
    /// Whether it is a part fact of P3 3.1 (`.height`, `.standoff`, `.pin_protrusion`).
    pub fn is_part_fact(&self) -> bool {
        self.ty == BuiltinTy::Length
    }
}

/// A built-in member that behaves as an `optional` one (P3 3.1.2).
const fn optional(name: &'static str, ty: BuiltinTy) -> BuiltinMember {
    BuiltinMember {
        name,
        ty,
        default: None,
        optional: true,
    }
}

/// On every part (12 2.1).
const PART: &[BuiltinMember] = &[
    member("designator", BuiltinTy::Text, Some("U")),
    member("mpn", BuiltinTy::Text, None),
    member("manufacturer", BuiltinTy::Text, None),
    member("package", BuiltinTy::Text, None),
    member("assembly", BuiltinTy::AssemblyMode, Some("Fab")),
    member("fitted", BuiltinTy::Bool, Some("true")),
    member("kind", BuiltinTy::PartKind, Some("Ic")),
    member("label", BuiltinTy::Text, Some("{.mpn}")),
    // The part facts of P3 3.1: the body's top above its face, where the body starts above
    // it, and how far through-hole pins come out of the far face. A height or a protrusion
    // that is not given is unknown, never zero (P3 3.1.2).
    optional("height", BuiltinTy::Length),
    member("standoff", BuiltinTy::Length, Some("0mm")),
    optional("pin_protrusion", BuiltinTy::Length),
];

/// On every pin (12 2.2).
const PIN: &[BuiltinMember] = &[
    member("net", BuiltinTy::Text, None),
    member("current", BuiltinTy::Current, None),
    member("pin", BuiltinTy::PartPin, None),
    member("kind", BuiltinTy::PinKind, None),
];

const ASSEMBLY_MODE: &[&str] = &["Fab", "Consigned", "Hand", "None"];
const PIN_KIND: &[&str] = &[
    "Power",
    "Input",
    "Output",
    "Bidirectional",
    "TriState",
    "OpenDrain",
    "Passive",
    "NoConnect",
];
const PART_KIND: &[&str] = &[
    "Resistor",
    "Capacitor",
    "Inductor",
    "FerriteBead",
    "Fuse",
    "Led",
    "Diode",
    "Transistor",
    "Crystal",
    "Ic",
    "BuckIc",
    "Connector",
    "MountingHole",
    "PlatedHole",
    "Fiducial",
    "TestPoint",
    "Label",
    "Logo",
];

/// The built-ins written in the language (P9): `Process`, `HdiProcess`, `Stackup`,
/// `DielectricLayer`, `Ply`, `PlyKind`, `Finish` and `MaskColour`; and the areas, `Plane` and
/// `Pour`, with `Layer` and `PadConnection` (P9 4.8).
pub const PRELUDE: &str = include_str!("builtins.nsm");

/// The name a message gives the file of [`PRELUDE`].
pub const PRELUDE_FILE: &str = "<built-in>/process.nsm";

/// The module of [`PRELUDE`]: a path no file and no import can spell.
pub fn prelude_path() -> ModulePath {
    ModulePath(vec!["<built-in>".to_string()])
}

/// Which area a definition is (P9 4.8): a `Plane` or a `Pour`, or what provides one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Plane,
    Pour,
}

/// The area the definition `def` is, if it is one: the built-in `Plane` or `Pour`, or a
/// definition that provides one.
pub fn area_of(p: &Program, def: DefId) -> Option<Area> {
    let is = |b: Option<DefId>| b.is_some_and(|b| def == b || crate::provides::provides(p, def, b));
    if is(p.builtins.plane) {
        Some(Area::Plane)
    } else if is(p.builtins.pour) {
        Some(Area::Pour)
    } else {
        None
    }
}

/// The names [`PRELUDE`] defines, which every file knows without an import (13 4.3.1).
pub(crate) const PRELUDE_NAMES: &[&str] = &[
    "Process",
    "HdiProcess",
    "Stackup",
    "DielectricLayer",
    "Ply",
    "PlyKind",
    "Finish",
    "MaskColour",
    "Layer",
    "PadConnection",
    "Plane",
    "Pour",
];

/// What a built-in name of [`PRELUDE`] is, once the items are known.
pub(crate) fn prelude_named(cx: &Cx, name: &str) -> Option<Named> {
    if !PRELUDE_NAMES.contains(&name) {
        return None;
    }
    let module = cx.items.module(&prelude_path())?;
    cx.items.defined(module, name).map(|(named, _)| named)
}

/// Records the definitions and enums of [`PRELUDE`] in `Program::builtins`, after the items.
pub(crate) fn find_prelude(cx: &mut Cx) {
    let def = |cx: &Cx, name| match prelude_named(cx, name) {
        Some(Named::Def(d)) => Some(d),
        _ => None,
    };
    let enum_ = |cx: &Cx, name| match prelude_named(cx, name) {
        Some(Named::Enum(e)) => Some(e),
        _ => None,
    };
    let b = crate::ir::Builtins {
        process: def(cx, "Process"),
        hdi_process: def(cx, "HdiProcess"),
        ply_kind: enum_(cx, "PlyKind"),
        finish: enum_(cx, "Finish"),
        mask_colour: enum_(cx, "MaskColour"),
        layer: enum_(cx, "Layer"),
        pad_connection: enum_(cx, "PadConnection"),
        plane: def(cx, "Plane"),
        pour: def(cx, "Pour"),
        module: cx.items.module(&prelude_path()),
        ..cx.program.builtins.clone()
    };
    cx.program.builtins = b;
}

/// Puts the built-in enums and `Pin` into the program, and their ids into
/// `Program::builtins`.
pub(crate) fn install(cx: &mut Cx) {
    let p = &mut cx.program;
    p.builtins.assembly_mode = Some(add_enum(p, "AssemblyMode", ASSEMBLY_MODE));
    p.builtins.pin_kind = Some(add_enum(p, "PinKind", PIN_KIND));
    p.builtins.part_kind = Some(add_enum(p, "PartKind", PART_KIND));

    let pin = DefId::new(p.defs.len());
    let mut def = Def::new("Pin", DefKind::Interface, None, At::builtin());
    def.members = PIN
        .iter()
        .map(|b| Member::new(b.name, ty(p, b.ty), Origin::BuiltIn))
        .collect();
    p.defs.push(def);
    p.builtins.pin = Some(pin);
}

fn add_enum(p: &mut Program, name: &str, variants: &[&str]) -> EnumId {
    let id = EnumId::new(p.enums.len());
    p.enums.push(Enum {
        name: name.to_string(),
        module: None,
        at: At::builtin(),
        doc: None,
        fields: Vec::new(),
        variants: variants
            .iter()
            .map(|v| Variant {
                name: v.to_string(),
                at: At::builtin(),
                doc: None,
                values: Vec::new(),
            })
            .collect(),
    });
    id
}

/// The built-in members every definition of `kind` has: a part's (12 2.1), which a generic
/// has too (open question 13). The other kinds have none.
pub(crate) fn members(kind: DefKind) -> &'static [BuiltinMember] {
    match kind {
        DefKind::Part | DefKind::Generic => PART,
        _ => &[],
    }
}

/// The type of a built-in member in `p`.
pub(crate) fn ty(p: &Program, t: BuiltinTy) -> Ty {
    let e = |id: Option<EnumId>| id.map_or(Ty::Error, Ty::Enum);
    match t {
        BuiltinTy::Text => Ty::Text,
        BuiltinTy::Bool => Ty::Bool,
        BuiltinTy::Current => Ty::Quantity(QTy::of(Dim::AMPERE)),
        BuiltinTy::Length => Ty::Quantity(QTy::of(Dim::METRE)),
        BuiltinTy::AssemblyMode => e(p.builtins.assembly_mode),
        BuiltinTy::PartKind => e(p.builtins.part_kind),
        BuiltinTy::PinKind => e(p.builtins.pin_kind),
        BuiltinTy::PartPin => Ty::Pin,
    }
}

/// The default of a part's built-in member (12 2.1), as a value of `p`: `.designator` is
/// `"U"`, `.fitted` is `true`, `.assembly` is `AssemblyMode::Fab`, `.standoff` is `0mm`. `None` for a name that is
/// not a built-in member of a part, or one with no default.
///
/// The checker states no default: the stages after it give a part's built-in member this
/// value where the source leaves it unstated.
pub fn default_of(p: &Program, name: &str) -> Option<Value> {
    let b = PART.iter().find(|b| b.name == name)?;
    let d = b.default?;
    let variant = |e: Option<EnumId>| {
        let e = e?;
        Some(Value::Variant(e, p.enum_(e).variant_named(d)?))
    };
    match b.ty {
        BuiltinTy::Text => Some(Value::Text(d.to_string())),
        BuiltinTy::Bool => Some(Value::Bool(d == "true")),
        BuiltinTy::AssemblyMode => variant(p.builtins.assembly_mode),
        BuiltinTy::PartKind => variant(p.builtins.part_kind),
        BuiltinTy::Length => {
            let mm: f64 = d.strip_suffix("mm")?.parse().ok()?;
            Some(Value::Range(crate::consts::ConstRange::single(mm / 1000.0)))
        }
        _ => None,
    }
}

/// The built-in functions and aggregates (pages 04, 10 and 11), by name; the questions are
/// [`Question::named`]'s.
const FUNCTIONS: &[&str] = &[
    // page 11
    "min", "max", "nominal", "abs", "sqrt", "ln", "exp",   // page 04
    "given", // page 10: the aggregates
    "count", "sum", "any", "all",
];

/// Whether `name` is a built-in function or question (pages 10 and 11).
pub(crate) fn is_function(name: &str) -> bool {
    FUNCTIONS.contains(&name) || Question::named(name).is_some()
}

/// An operand of a DC element: its name, and whether it may be left out.
pub type DcOperand = (&'static str, bool);

const RESISTOR: &[DcOperand] = &[
    ("from", false),
    ("to", false),
    ("resistance", false),
    ("current", true),
    ("drop", true),
];
const DIODE: &[DcOperand] = &[
    ("anode", false),
    ("cathode", false),
    ("forward_voltage", false),
    ("current", true),
];
const MOS: &[DcOperand] = &[
    ("gate", false),
    ("drain", false),
    ("source", false),
    ("threshold", false),
    ("on_resistance", false),
];
const LINEAR_REGULATOR: &[DcOperand] = &[
    ("input", false),
    ("output", false),
    ("quiescent", true),
    ("enable", true),
    ("enable_threshold", true),
    ("enable_delay", true),
    ("soft_start", true),
    ("reverse_drop", true),
    ("reverse_max_current", true),
];
const SWITCHING_REGULATOR: &[DcOperand] = &[
    ("input", false),
    ("output", false),
    ("efficiency", false),
    ("catch", true),
    ("enable", true),
    ("enable_threshold", true),
    ("enable_delay", true),
    ("soft_start", true),
    ("reverse_drop", true),
    ("reverse_max_current", true),
];
/// A regulator and a load switch also take page 14's timing operands, all optional but a load
/// switch's `enable`.
const LOAD_SWITCH: &[DcOperand] = &[
    ("input", false),
    ("output", false),
    ("enable", false),
    ("on_resistance", false),
    ("enable_threshold", true),
    ("enable_delay", true),
    ("soft_start", true),
    ("reverse_drop", true),
    ("reverse_max_current", true),
];
const SOURCE: &[DcOperand] = &[("rail", false), ("on", true), ("rise", true)];
const OPEN: &[DcOperand] = &[("a", false), ("b", false)];

/// The DC element of a name, and its operands in order: each name, and whether it is optional
/// (open question 3; 14 2). [`terminals`] names those a chain passes through.
pub fn dc_element(name: &str) -> Option<(DcElement, &'static [DcOperand])> {
    Some(match name {
        "resistor" => (DcElement::Resistor, RESISTOR),
        "diode" => (DcElement::Diode, DIODE),
        "nmos" => (DcElement::Nmos, MOS),
        "pmos" => (DcElement::Pmos, MOS),
        "linear_regulator" => (DcElement::LinearRegulator, LINEAR_REGULATOR),
        "switching_regulator" => (DcElement::SwitchingRegulator, SWITCHING_REGULATOR),
        "load_switch" => (DcElement::LoadSwitch, LOAD_SWITCH),
        "source" => (DcElement::Source, SOURCE),
        "open" => (DcElement::Open, OPEN),
        _ => return None,
    })
}

/// The operands a chain enters and leaves an element by (07 4.2.2), in that order: a source's
/// rail; a MOS switch's drain and source the way its current runs, `drain` then `source` for
/// `nmos` and `source` then `drain` for `pmos` (its gate is in no chain); and the first two
/// operands of the rest.
pub fn terminals(element: DcElement) -> &'static [&'static str] {
    match element {
        DcElement::Source => &["rail"],
        DcElement::Nmos => &["drain", "source"],
        DcElement::Pmos => &["source", "drain"],
        DcElement::Resistor => &["from", "to"],
        DcElement::Diode => &["anode", "cathode"],
        DcElement::Open => &["a", "b"],
        DcElement::LinearRegulator | DcElement::SwitchingRegulator | DcElement::LoadSwitch => {
            &["input", "output"]
        }
    }
}
