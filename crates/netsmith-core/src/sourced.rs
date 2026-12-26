//! Where each part of a design comes from ([`Sourced`]), and what a design does against a
//! guideline ([`Guideline`]): what the design stage hands on beside the [`crate::Design`].

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use crate::supply::{Channel, Library};
use crate::{Assembly, NotFitted};

/// Where one part comes from. A part picked from a real catalog has its supplier number; a
/// part with a pick but no number is left for the fabrication step to refuse.
#[derive(Debug, Clone, PartialEq)]
pub struct Sourced {
    pub refdes: String,
    pub kind: String,
    pub value: String,
    pub package: Option<String>,
    /// The sku of the part in the supply channel that buys it ([`Sourced::channel`], ADR
    /// 0143): LCSC's `C25104` for `jlcpcb-assembly` and `lcsc-retail`, Digi-Key's or Mouser's
    /// number for theirs. A part from a candidate made in code may have one with no channel: it
    /// is then bought by that number in JLCPCB's assembly.
    pub sku: Option<String>,
    /// The supply channel that buys the part, `None` for a part no channel buys.
    pub channel: Option<Channel>,
    /// The part's manufacturer, as its datasheet spells it, if its row names one.
    pub manufacturer: Option<String>,
    /// The manufacturer's part number.
    pub mpn: Option<String>,
    pub library: Option<Library>,
    /// Who assembles it. The `.assembly` the kind or the design states, else the catalog
    /// row's, else the project's default (the manifest's `assembly`, ADR 0028), else `Fab`
    /// (`Hand` for a kind that is always through hole).
    pub assembly: Assembly,
    /// Whether the design or the catalog row said so. If not, the footprint decides when
    /// it is known: a through-hole footprint is soldered by hand.
    pub assembly_stated: bool,
    /// The `height` cell of the catalog row the part was picked as, in mm (ADR 0094), if it has
    /// one. It is the part's height only when the design states none.
    pub catalog_height: Option<f64>,
    /// What the old road adds to the part (see [`OldRoad`]); empty on the language's road.
    pub old_road: OldRoad,
    /// Set for a part that is not fitted (`.fitted &= false`, issue #1273): a `DNP` line of
    /// `bom.csv` and on no placement file. Its `assembly` is then `None`.
    pub not_fitted: Option<NotFitted>,
}

impl Sourced {
    /// Whether the board house places it: a part it assembles from stock (`Fab`) and a part
    /// the owner ships to it (`Consigned`). Both are in the placement file and the BOM.
    pub fn assembled(&self) -> bool {
        matches!(self.assembly, Assembly::Fab | Assembly::Consigned)
    }

    /// Whether the board house is to buy the part, so that it needs a supplier part number:
    /// a part it assembles from stock. A consigned part is the owner's to supply.
    pub fn needs_part_number(&self) -> bool {
        self.assembly == Assembly::Fab
    }

    /// The LCSC number JLCPCB's `bom.csv` takes for the part (ADR 0084, ADR 0143): its sku when
    /// the channel that buys it reads LCSC's offers (`jlcpcb-assembly`, `lcsc-retail`), or when
    /// no channel does and the part carries a number (a candidate made in code, bought by that
    /// number in JLCPCB's assembly). A part bought in `digikey-retail` or `mouser-retail` has
    /// none: JLCPCB assembles by LCSC's numbers, and a Digi-Key number in its cell would fail
    /// its upload.
    pub fn lcsc_number(&self) -> Option<&str> {
        match self.channel {
            Some(channel) if channel.supplier() != "lcsc" => None,
            _ => self.sku.as_deref(),
        }
    }

    /// Whether the old road's solver picked the part as a generic one (ADR 0047): by its value
    /// alone, with no row until `fab` or the bill of materials resolves it. Never on the
    /// language's road.
    pub fn is_generic(&self) -> bool {
        self.old_road.0.as_ref().is_some_and(|v| v.is_generic())
    }

    /// Whether the part is a generic one (see [`Sourced::is_generic`]) that no catalog row has
    /// been resolved to yet.
    pub fn is_unresolved_generic(&self) -> bool {
        self.old_road
            .0
            .as_ref()
            .is_some_and(|v| v.is_generic() && !v.is_resolved())
    }
}

/// What the old road's design stage adds to a part's sourcing, of types this crate does not
/// hold: the generic part its solver picked (ADR 0047) and the catalog row that `fab` resolved
/// it to (the old design stage's `OldPick`). The language's road leaves it empty. It goes with the old
/// road (switch plan, PR 2).
#[derive(Clone, Default)]
pub struct OldRoad(Option<Arc<dyn OldRoadValue>>);

/// The value an [`OldRoad`] holds.
pub trait OldRoadValue: Any + fmt::Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;
    /// Whether `other` holds the same value.
    fn same(&self, other: &dyn OldRoadValue) -> bool;
    /// Whether the part is a generic one.
    fn is_generic(&self) -> bool;
    /// Whether a catalog row has been resolved for it.
    fn is_resolved(&self) -> bool;
}

impl OldRoad {
    /// An [`OldRoad`] that holds `value`.
    pub fn new(value: impl OldRoadValue) -> OldRoad {
        OldRoad(Some(Arc::new(value)))
    }

    /// The value, if it holds one of type `T`.
    pub fn get<T: OldRoadValue>(&self) -> Option<&T> {
        self.0.as_deref()?.as_any().downcast_ref()
    }

    /// Whether it holds nothing, as on the language's road.
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
}

impl fmt::Debug for OldRoad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            None => f.write_str("OldRoad(None)"),
            Some(v) => write!(f, "OldRoad({v:?})"),
        }
    }
}

impl PartialEq for OldRoad {
    fn eq(&self, other: &OldRoad) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => a.same(b.as_ref()),
            _ => false,
        }
    }
}

/// What a design does against a guideline (ADR 0036): a finding that a person decides about,
/// which the project may make blocking (`guidelines = "error"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guideline {
    /// The guideline: `IPC-2221`.
    pub rule: &'static str,
    /// What is wrong, with the numbers.
    pub message: String,
    /// What the finding is about, if it is one thing in the source: the old checker's
    /// instance (the index of the old checker's `InstId`) of the rail or the part that carries
    /// the current. The language's road gives none.
    pub at: Option<usize>,
}
