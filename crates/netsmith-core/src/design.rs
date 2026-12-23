//! The design: its parts, nets and everything else, and the checks that hold it together.

use crate::{Features, InterfaceInstance, InterfaceMember, Net, Note, Part, Process};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Design {
    pub name: String,
    pub parts: Vec<Part>,
    pub nets: Vec<Net>,
    /// How the board is to be made, if it says. A board with no process can still be drawn
    /// as a schematic, but not laid out.
    pub process: Option<Process>,
    pub features: Features,
    /// The interface instances whose members are on the design's nets, by path. Empty for a
    /// design that does not know them (a netlist read from a file, a test's small design).
    pub interfaces: Vec<InterfaceInstance>,
    /// The source's own writing the drawing may show: doc comments and `==` relations, in
    /// source order. Empty for a design that does not know them (a netlist read from a file, a
    /// test's small design).
    pub notes: Vec<Note>,
    /// The module instances of the design, by path, in the order the source declares them
    /// (a module inside a module after it). The KiCad schematic draws each module instance of
    /// the board as a sheet of its own (issue #563). Empty for a design that does not know them
    /// (a netlist read from a file, a test's small design), which is drawn as one sheet.
    pub modules: Vec<ModuleInstance>,
}

/// A module instance of the design and the nets its own members are on: the pins and the
/// pins of the interfaces it declares itself (`.vin: Rail` gives `vin.pos` and `vin.neg`), not
/// those of its parts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModuleInstance {
    /// Where the instance is in the design, the path of its instance from the board:
    /// `stage`, or `power.ldo` for a module inside a module.
    pub path: String,
    /// The module definition it was made from: `LdoStage`.
    pub type_name: String,
    /// Its members that are on nets of the design, each named by its path inside the module
    /// (`vin.pos`), in the order the module declares them.
    pub ports: Vec<InterfaceMember>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DesignError {
    DuplicateRefdes(String),
    DuplicateNet(String),
    UnknownRefdes { net: String, refdes: String },
}

impl std::fmt::Display for DesignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateRefdes(r) => write!(f, "duplicate reference designator {r}"),
            Self::DuplicateNet(n) => write!(f, "duplicate net {n}"),
            Self::UnknownRefdes { net, refdes } => {
                write!(f, "net {net} refers to unknown part {refdes}")
            }
        }
    }
}

impl std::error::Error for DesignError {}

impl Design {
    pub fn validate(&self) -> Result<(), DesignError> {
        let mut refdes = HashSet::new();
        for p in &self.parts {
            if !refdes.insert(p.refdes.as_str()) {
                return Err(DesignError::DuplicateRefdes(p.refdes.clone()));
            }
        }
        let mut nets = HashSet::new();
        for n in &self.nets {
            if !nets.insert(n.name.as_str()) {
                return Err(DesignError::DuplicateNet(n.name.clone()));
            }
            for pin in &n.pins {
                if !refdes.contains(pin.refdes.as_str()) {
                    return Err(DesignError::UnknownRefdes {
                        net: n.name.clone(),
                        refdes: pin.refdes.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PinRef;

    fn part(refdes: &str) -> Part {
        Part {
            provides: Vec::new(),
            declared_kind: Some(crate::PartKind::Resistor),
            refdes: refdes.into(),
            kind: "Resistor".into(),
            value: "1k".into(),
            package: None,
            path: String::new(),
            pins: Vec::new(),
        }
    }

    #[test]
    fn a_connector_is_a_part_of_the_connector_kind() {
        let mut p = part("J1");
        p.kind = "MolexPicoBlade".into();
        p.declared_kind = None;
        assert!(!p.is_connector());
        p.declared_kind = Some(crate::PartKind::Connector);
        assert!(p.is_connector());
        // A name that starts like a connector's, or letters `J`, do not make one.
        let mut p = part("J2");
        p.kind = "HeaderBuffer".into();
        p.declared_kind = None;
        assert!(!p.is_connector());
    }

    #[test]
    fn artwork_is_a_part_of_the_label_or_the_logo_kind() {
        let mut p = part("G1");
        p.kind = "Label".into();
        assert!(!p.is_artwork(), "the name of a definition makes no artwork");
        for kind in [crate::PartKind::Label, crate::PartKind::Logo] {
            p.declared_kind = Some(kind);
            assert!(p.is_artwork(), "{kind:?}");
        }
        p.declared_kind = None;
        assert!(!p.is_artwork());
    }

    /// A buck IC `U1` whose pins `vin.pos`, `vin.neg` and `sw.pos` are on nets.
    fn buck(declared_kind: Option<crate::PartKind>, provides: &[&str]) -> Design {
        let pin = |name: &str, pad: &str| crate::PartPin {
            name: name.into(),
            datasheet: name.into(),
            kind: crate::PinKind::Power,
            pads: vec![pad.into()],
            function: None,
            power_flow: None,
        };
        let mut ic = part("U1");
        ic.kind = "MyBuck".into();
        ic.declared_kind = declared_kind;
        ic.provides = provides.iter().map(|p| p.to_string()).collect();
        ic.pins = vec![pin("vin.pos", "1"), pin("vin.neg", "2"), pin("sw.pos", "3")];
        let net = |name: &str, pad: &str| Net {
            name: name.into(),
            pins: vec![PinRef {
                refdes: "U1".into(),
                pin: pad.into(),
            }],
        };
        Design {
            modules: Vec::new(),
            name: "t".into(),
            parts: vec![ic],
            nets: vec![net("VIN", "1"), net("GND", "2"), net("SW", "3")],
            process: None,
            features: Features::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_switching_regulator_is_a_part_of_the_buck_ic_kind() {
        let found = crate::switching_regulators(&buck(Some(crate::PartKind::BuckIc), &[]));
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].sw.net.as_str(), found[0].vin.net.as_str()),
            ("SW", "VIN")
        );
        // The name of a generic it provides makes none.
        let by_name = buck(Some(crate::PartKind::Ic), &["BuckIc"]);
        assert!(crate::switching_regulators(&by_name).is_empty());
    }

    #[test]
    fn a_drilled_package_says_its_drill_and_its_plating() {
        assert_eq!(crate::drilled_package(2.375, false), "2.375mm drill");
        assert_eq!(crate::drilled_package(4.5, true), "4.5mm plated drill");
        assert_eq!(
            crate::drill_of_package("2.375mm drill"),
            Some((2.375, false))
        );
        assert_eq!(
            crate::drill_of_package("4.5mm plated drill"),
            Some((4.5, true))
        );
        assert_eq!(crate::drill_of_package("0402"), None);
    }

    #[test]
    fn rejects_duplicate_refdes() {
        let d = Design {
            modules: Vec::new(),
            name: "t".into(),
            parts: vec![part("R1"), part("R1")],
            nets: vec![],
            process: None,
            features: Features::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
        };
        assert_eq!(d.validate(), Err(DesignError::DuplicateRefdes("R1".into())));
    }

    #[test]
    fn rejects_net_with_unknown_part() {
        let d = Design {
            modules: Vec::new(),
            name: "t".into(),
            parts: vec![part("R1")],
            nets: vec![Net {
                name: "A".into(),
                pins: vec![PinRef {
                    refdes: "R9".into(),
                    pin: "1".into(),
                }],
            }],
            process: None,
            features: Features::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
        };
        assert!(matches!(
            d.validate(),
            Err(DesignError::UnknownRefdes { .. })
        ));
    }
}
