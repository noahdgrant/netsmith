//! Who puts a part on the board (ADR 0024): the built-in `.assembly` of a part, whose type is
//! the language's `AssemblyMode`. Both design stages read it, and the fab files sort parts by it.

/// Who puts a part on the board (ADR 0024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assembly {
    /// The board house places and solders it: a line in the BOM and the placement file.
    Fab,
    /// Soldered by hand after the board comes back: in the fab notes, not in the BOM or the
    /// placement file.
    Hand,
    /// Not on the BOM or the placement file at all: a mounting hole, a fiducial, a pad that
    /// a cable presses on. The fab notes list it as not fitted.
    None,
    /// The board house places and solders it, and the owner ships the part to the board house
    /// (JLCPCB's consigned parts): a line in the BOM and the placement file, with no supplier
    /// part number needed. The fab notes list it as consigned (ADR 0084).
    Consigned,
}

impl Assembly {
    /// Every variant.
    pub const ALL: [Self; 4] = [Self::Fab, Self::Hand, Self::None, Self::Consigned];

    /// The word for it in the language, in the catalog files and in messages.
    pub fn word(self) -> &'static str {
        match self {
            Self::Fab => "fab",
            Self::Hand => "hand",
            Self::None => "none",
            Self::Consigned => "consigned",
        }
    }

    /// The word for it in the catalog files and the project manifest (`"fab"`).
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.word() == word)
    }

    /// The variant of the language's `AssemblyMode` for it (`Fab`, ADR 0054).
    pub fn variant(self) -> &'static str {
        match self {
            Self::Fab => "Fab",
            Self::Hand => "Hand",
            Self::None => "None",
            Self::Consigned => "Consigned",
        }
    }

    /// The part a variant of `AssemblyMode` names.
    pub fn from_variant(variant: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.variant() == variant)
    }
}
