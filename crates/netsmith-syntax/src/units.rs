//! The spellings of units and SI prefixes (page 01). The lexer reads the spelling after a
//! number; it converts nothing, which is a later stage's.

/// An SI prefix before a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prefix {
    Femto,
    Pico,
    Nano,
    Micro,
    Milli,
    Kilo,
    Mega,
    Giga,
    Tera,
}

impl Prefix {
    pub fn from_char(c: char) -> Option<Prefix> {
        Some(match c {
            'f' => Prefix::Femto,
            'p' => Prefix::Pico,
            'n' => Prefix::Nano,
            'u' => Prefix::Micro,
            'm' => Prefix::Milli,
            'k' => Prefix::Kilo,
            'M' => Prefix::Mega,
            'G' => Prefix::Giga,
            'T' => Prefix::Tera,
            _ => return None,
        })
    }

    pub fn spelling(self) -> char {
        match self {
            Prefix::Femto => 'f',
            Prefix::Pico => 'p',
            Prefix::Nano => 'n',
            Prefix::Micro => 'u',
            Prefix::Milli => 'm',
            Prefix::Kilo => 'k',
            Prefix::Mega => 'M',
            Prefix::Giga => 'G',
            Prefix::Tera => 'T',
        }
    }
}

/// A unit of page 01's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unit {
    Volt,
    Ampere,
    Ohm,
    Siemens,
    Watt,
    Second,
    Kelvin,
    DegC,
    Farad,
    Henry,
    Coulomb,
    Joule,
    Hertz,
    Metre,
    Percent,
    Ppm,
    /// `deg`, the unit of an `Angle` (the physical side's question 3).
    Degree,
}

impl Unit {
    /// The unit spelled exactly `s`, with no prefix.
    pub fn from_spelling(s: &str) -> Option<Unit> {
        Some(match s {
            "V" => Unit::Volt,
            "A" => Unit::Ampere,
            "ohm" => Unit::Ohm,
            "S" => Unit::Siemens,
            "W" => Unit::Watt,
            "s" => Unit::Second,
            "K" => Unit::Kelvin,
            "degC" => Unit::DegC,
            "F" => Unit::Farad,
            "H" => Unit::Henry,
            "C" => Unit::Coulomb,
            "J" => Unit::Joule,
            "Hz" => Unit::Hertz,
            "m" => Unit::Metre,
            "%" => Unit::Percent,
            "ppm" => Unit::Ppm,
            "deg" => Unit::Degree,
            _ => return None,
        })
    }

    pub fn spelling(self) -> &'static str {
        match self {
            Unit::Volt => "V",
            Unit::Ampere => "A",
            Unit::Ohm => "ohm",
            Unit::Siemens => "S",
            Unit::Watt => "W",
            Unit::Second => "s",
            Unit::Kelvin => "K",
            Unit::DegC => "degC",
            Unit::Farad => "F",
            Unit::Henry => "H",
            Unit::Coulomb => "C",
            Unit::Joule => "J",
            Unit::Hertz => "Hz",
            Unit::Metre => "m",
            Unit::Percent => "%",
            Unit::Ppm => "ppm",
            Unit::Degree => "deg",
        }
    }

    /// `degC`, `%`, `ppm` and `deg` take no prefix (page 01).
    pub fn takes_prefix(self) -> bool {
        !matches!(self, Unit::DegC | Unit::Percent | Unit::Ppm | Unit::Degree)
    }
}

/// A unit as written after a number: an optional prefix and the unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitSpelling {
    pub prefix: Option<Prefix>,
    pub unit: Unit,
}

impl UnitSpelling {
    pub fn spelling(self) -> String {
        let mut s = String::new();
        if let Some(p) = self.prefix {
            s.push(p.spelling());
        }
        s.push_str(self.unit.spelling());
        s
    }
}

/// What a suffix after a number is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Suffix {
    /// A unit, with or without a prefix.
    Unit(UnitSpelling),
    /// A prefix on a unit that takes none (`5mdegC`): the unit, and the error.
    NoPrefixAllowed(Unit),
    /// A prefix alone (`10k`).
    PrefixOnly(Prefix),
    /// Not a unit.
    Unknown,
}

/// Reads `s` as a unit spelling. An exact unit is taken before a prefix, so `m` is the metre
/// and `mm` the millimetre.
pub fn read_suffix(s: &str) -> Suffix {
    if let Some(unit) = Unit::from_spelling(s) {
        return Suffix::Unit(UnitSpelling { prefix: None, unit });
    }
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return Suffix::Unknown;
    };
    let Some(prefix) = Prefix::from_char(first) else {
        return Suffix::Unknown;
    };
    let rest = chars.as_str();
    if rest.is_empty() {
        return Suffix::PrefixOnly(prefix);
    }
    match Unit::from_spelling(rest) {
        Some(unit) if unit.takes_prefix() => Suffix::Unit(UnitSpelling {
            prefix: Some(prefix),
            unit,
        }),
        Some(unit) => Suffix::NoPrefixAllowed(unit),
        None => Suffix::Unknown,
    }
}

/// Whether the identifier `s` spells a unit, with or without a prefix. Used to catch
/// `3.3 V`, a space between a number and its unit.
pub fn is_unit_spelling(s: &str) -> bool {
    matches!(read_suffix(s), Suffix::Unit(_))
}
