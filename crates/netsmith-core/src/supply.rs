//! Supply channels (ADR 0047, ADR 0143): where a project buys a part, and JLCPCB's library
//! classes.
//!
//! A channel is named by who sells and how (`jlcpcb-assembly`, `lcsc-retail`,
//! `digikey-retail`, `mouser-retail`), reads the offers of one supplier and has its own rule for
//! choosing among the rows that fit a part ([`Rule`]):
//!
//! | channel | offers it reads | rule |
//! |---|---|---|
//! | `jlcpcb-assembly` | LCSC's, only the offers that have a `class` (the parts JLCPCB's library lists) | [`Rule::Class`]: Basic, then Preferred, then Extended |
//! | `lcsc-retail` | LCSC's, every offer | [`Rule::StockThenPrice`] |
//! | `digikey-retail` | Digi-Key's | [`Rule::StockThenPrice`] |
//! | `mouser-retail` | Mouser's | [`Rule::StockThenPrice`] |
//!
//! A project lists its channels in order (`[supply] channels` of `netsmith.toml`, default
//! [`Channel::DEFAULT`]), and the first channel with an offer for a part buys it. A channel is
//! not `.assembly` (who places the part, ADRs 0024 and 0084): the two are independent. The words
//! are the ones a manifest, a lock and a supply file write; a new channel is a row here, with the
//! supplier whose offers it reads and its rule.

use std::fmt;

/// Whether JLCPCB stocks a part in its Basic library (no feeder fee), its Extended library
/// (a feeder fee for each different part), or its Preferred Extended parts (Extended, with
/// no fee).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Library {
    Basic,
    Extended,
    Preferred,
}

impl fmt::Display for Library {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Basic => "Basic",
            Self::Extended => "Extended",
            Self::Preferred => "Preferred",
        })
    }
}

/// How a channel chooses among the rows that fit a generic part, after the project's
/// `preferred.csv` and before the file order of the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rule {
    /// JLCPCB's sorting of its assembly library: Basic, then Preferred, then Extended (a part
    /// with no class last). A Basic part costs no feeder fee.
    Class,
    /// A row the provider says is in stock, then one whose stock is unknown; among those the
    /// lowest price of one piece, a row with no price after the priced ones. A row with no
    /// stock is passed over in every channel.
    StockThenPrice,
}

impl Rule {
    /// Where a class stands in [`Rule::Class`]: Basic 0, Preferred 1, Extended 2, and a part
    /// with no class 3.
    pub fn class_rank(library: Option<Library>) -> u8 {
        match library {
            Some(Library::Basic) => 0,
            Some(Library::Preferred) => 1,
            Some(Library::Extended) => 2,
            None => 3,
        }
    }
}

/// A supply channel: one row of [`Channel::ALL`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Channel {
    word: &'static str,
    supplier: &'static str,
    needs_class: bool,
    rule: Rule,
    describe: &'static str,
}

impl Channel {
    /// JLCPCB's assembly stock: the pieces it holds for the boards it assembles, bought by the
    /// LCSC numbers its parts library lists (the `lcsc` offers that have a `class`).
    pub const JLCPCB_ASSEMBLY: Channel = Channel {
        word: "jlcpcb-assembly",
        supplier: "lcsc",
        needs_class: true,
        rule: Rule::Class,
        describe: "JLCPCB assembly stock",
    };
    /// LCSC's retail stock: the pieces LCSC sells to a buyer.
    pub const LCSC_RETAIL: Channel = Channel {
        word: "lcsc-retail",
        supplier: "lcsc",
        needs_class: false,
        rule: Rule::StockThenPrice,
        describe: "LCSC retail stock",
    };
    /// Digi-Key's retail stock, bought by its numbers (`offers/digikey.csv`).
    pub const DIGIKEY_RETAIL: Channel = Channel {
        word: "digikey-retail",
        supplier: "digikey",
        needs_class: false,
        rule: Rule::StockThenPrice,
        describe: "Digi-Key retail stock",
    };
    /// Mouser's retail stock, bought by its numbers (`offers/mouser.csv`).
    pub const MOUSER_RETAIL: Channel = Channel {
        word: "mouser-retail",
        supplier: "mouser",
        needs_class: false,
        rule: Rule::StockThenPrice,
        describe: "Mouser retail stock",
    };

    /// Every channel netsmith knows, in the order a pick lock lists a part's skus.
    pub const ALL: [Channel; 4] = [
        Channel::JLCPCB_ASSEMBLY,
        Channel::LCSC_RETAIL,
        Channel::DIGIKEY_RETAIL,
        Channel::MOUSER_RETAIL,
    ];

    /// The channels of a project whose manifest names none: JLCPCB's assembly, then LCSC's
    /// retail stock for a part JLCPCB's library does not list.
    pub const DEFAULT: [Channel; 2] = [Channel::JLCPCB_ASSEMBLY, Channel::LCSC_RETAIL];

    /// The word a manifest, a lock and a supply file use: `jlcpcb-assembly`.
    pub const fn word(self) -> &'static str {
        self.word
    }

    /// The channel a word names, if netsmith knows it.
    pub fn parse(word: &str) -> Option<Channel> {
        Channel::ALL.into_iter().find(|c| c.word == word.trim())
    }

    /// What a person reads: `JLCPCB assembly stock`.
    pub fn describe(self) -> &'static str {
        self.describe
    }

    /// The supplier whose offers file the channel reads (`lcsc`).
    pub fn supplier(self) -> &'static str {
        self.supplier
    }

    /// How the channel chooses among the rows that fit a generic part.
    pub fn rule(self) -> Rule {
        self.rule
    }

    /// Whether the channel buys by an offer of `supplier` in `class`: one of its supplier's,
    /// and, for `jlcpcb-assembly`, one that has a class (a part JLCPCB's library lists).
    pub fn takes(self, supplier: &str, class: Option<Library>) -> bool {
        supplier == self.supplier && (!self.needs_class || class.is_some())
    }

    /// The words of every channel, as a message lists them: `` `jlcpcb-assembly`,
    /// `lcsc-retail`, `digikey-retail` or `mouser-retail` ``.
    pub fn words() -> String {
        let all: Vec<String> = Channel::ALL
            .iter()
            .map(|c| format!("`{}`", c.word))
            .collect();
        let (last, rest) = all.split_last().expect("there are channels");
        format!("{} or {last}", rest.join(", "))
    }

    /// The words of `channels`, as a message lists the ones tried: `jlcpcb-assembly,
    /// lcsc-retail`.
    pub fn list(channels: &[Channel]) -> String {
        channels
            .iter()
            .map(|c| c.word)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl fmt::Debug for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word)
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word)
    }
}

/// What a source of stock knows about a part (ADR 0047). The solver never asks: only the
/// step that resolves a generic part to an orderable one does, so that a part with no stock
/// is passed over there and not silently dropped from the catalog.
pub trait Availability: std::fmt::Debug + Send + Sync {
    /// Pieces in stock of the part `sku` in `channel` (the channel that buys it), or `None` if
    /// nobody knows. `None` is not 0: an unknown stock never excludes a part.
    fn stock(&self, channel: Channel, sku: &str) -> Option<u64>;

    /// The price of one piece of the part `sku` in `channel`, in the provider's currency, or
    /// `None` if nobody knows: what a channel that goes by stock, then price, orders the rows
    /// that fit a generic part by ([`Rule::StockThenPrice`]). Nothing converts a currency.
    fn price(&self, channel: Channel, sku: &str) -> Option<f64> {
        let _ = (channel, sku);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_names_a_channel_and_an_unknown_word_none() {
        for c in Channel::ALL {
            assert_eq!(Channel::parse(c.word()), Some(c));
        }
        assert_eq!(Channel::parse(" lcsc-retail "), Some(Channel::LCSC_RETAIL));
        assert_eq!(Channel::parse("jlcpcb"), None);
        assert_eq!(
            Channel::words(),
            "`jlcpcb-assembly`, `lcsc-retail`, `digikey-retail` or `mouser-retail`"
        );
        assert_eq!(
            Channel::list(&Channel::DEFAULT),
            "jlcpcb-assembly, lcsc-retail"
        );
    }
}
