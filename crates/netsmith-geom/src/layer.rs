//! A copper layer of a board, named in the model by its place from the top.

/// A copper layer a track can be on: an outer layer, or an inner signal layer (ADR 0111, issue
/// #833). It is counted from the top and holds no layer count, so [`LayerId::Bottom`] is still
/// the bottom after a stackup change. An inner plane holds no track; the router draws on the
/// inner layers the process declares signal layers only.
///
/// KiCad's names (`F.Cu`, `In1.Cu`) are made and read by [`LayerId::name`] and
/// [`LayerId::of_name`] only, the words of the layout, routes and physical files (`top`,
/// `inner1`) by [`LayerId::word`] and [`LayerId::of_word`] only. The JSON keeps the spellings
/// `Front` and `Back` of the board's format 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LayerId {
    #[serde(rename = "Front")]
    Top,
    #[serde(rename = "Back")]
    Bottom,
    /// The inner layer `In{n}.Cu`, counted from the top from 1.
    Inner(u8),
}

/// KiCad's names of the inner layers, `In1.Cu` to `In30.Cu`: KiCad has at most 30.
const INNER_NAMES: [&str; 30] = [
    "In1.Cu", "In2.Cu", "In3.Cu", "In4.Cu", "In5.Cu", "In6.Cu", "In7.Cu", "In8.Cu", "In9.Cu",
    "In10.Cu", "In11.Cu", "In12.Cu", "In13.Cu", "In14.Cu", "In15.Cu", "In16.Cu", "In17.Cu",
    "In18.Cu", "In19.Cu", "In20.Cu", "In21.Cu", "In22.Cu", "In23.Cu", "In24.Cu", "In25.Cu",
    "In26.Cu", "In27.Cu", "In28.Cu", "In29.Cu", "In30.Cu",
];

/// The files' names of the inner layers, `inner1` to `inner30`.
const INNER_WORDS: [&str; 30] = [
    "inner1", "inner2", "inner3", "inner4", "inner5", "inner6", "inner7", "inner8", "inner9",
    "inner10", "inner11", "inner12", "inner13", "inner14", "inner15", "inner16", "inner17",
    "inner18", "inner19", "inner20", "inner21", "inner22", "inner23", "inner24", "inner25",
    "inner26", "inner27", "inner28", "inner29", "inner30",
];

impl LayerId {
    /// KiCad's name for the layer.
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "F.Cu",
            Self::Bottom => "B.Cu",
            Self::Inner(n) => INNER_NAMES[usize::from(n.clamp(1, 30)) - 1],
        }
    }

    /// The layer's name in the layout, routes and physical files: `top`, `inner2`, `bottom`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Inner(n) => INNER_WORDS[usize::from(n.clamp(1, 30)) - 1],
        }
    }

    /// The layer a [`LayerId::word`] names, if it names one.
    pub fn of_word(word: &str) -> Option<LayerId> {
        match word {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            _ => {
                let n: u8 = word.strip_prefix("inner")?.parse().ok()?;
                (1..=30).contains(&n).then_some(Self::Inner(n))
            }
        }
    }

    /// The layer KiCad names `name` (`F.Cu`, `In2.Cu`, `B.Cu`), if it is a copper layer.
    pub fn of_name(name: &str) -> Option<LayerId> {
        match name {
            "F.Cu" => Some(Self::Top),
            "B.Cu" => Some(Self::Bottom),
            _ => {
                let n = inner_number(name);
                (1..=30).contains(&n).then_some(Self::Inner(n as u8))
            }
        }
    }

    /// Its place from the top on a board of `layers` copper layers: 0 for the top, `layers - 1`
    /// for the bottom, `n` for `In{n}.Cu`.
    pub fn position(self, layers: u32) -> usize {
        match self {
            Self::Top => 0,
            Self::Bottom => layers.max(2) as usize - 1,
            Self::Inner(n) => usize::from(n),
        }
    }

    /// The layer at a place from the top, on a board of `layers` copper layers.
    pub fn at_position(position: usize, layers: u32) -> LayerId {
        match position {
            0 => Self::Top,
            p if p + 1 >= layers as usize => Self::Bottom,
            p => Self::Inner(p as u8),
        }
    }

    /// The copper layers of a board of `layers` copper layers, top first: the top, the inner
    /// layers from `Inner(1)`, the bottom. A board of fewer than 2 has the top and the bottom.
    pub fn all(layers: u32) -> Vec<LayerId> {
        let mut all = vec![Self::Top];
        all.extend((1..=layers.saturating_sub(2)).map(|n| Self::Inner(n as u8)));
        all.push(Self::Bottom);
        all
    }

    /// Whether it is an outer layer, where parts stand.
    pub fn is_outer(self) -> bool {
        !matches!(self, Self::Inner(_))
    }
}

/// The number of an inner layer's KiCad name, `In3.Cu` -> 3, and 0 for any other.
pub fn inner_number(layer: &str) -> u32 {
    layer
        .strip_prefix("In")
        .and_then(|n| n.strip_suffix(".Cu"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::LayerId;

    #[test]
    fn json_keeps_the_spellings_of_format_1() {
        let json = serde_json::to_string(&[LayerId::Top, LayerId::Bottom, LayerId::Inner(2)]);
        assert_eq!(json.unwrap(), r#"["Front","Back",{"Inner":2}]"#);
    }

    #[test]
    fn names_and_words_go_both_ways() {
        for layer in [
            LayerId::Top,
            LayerId::Bottom,
            LayerId::Inner(1),
            LayerId::Inner(30),
        ] {
            assert_eq!(LayerId::of_name(layer.name()), Some(layer));
            assert_eq!(LayerId::of_word(layer.word()), Some(layer));
        }
        assert_eq!(LayerId::of_name("F.SilkS"), None);
        assert_eq!(LayerId::of_word("inner31"), None);
    }
}
