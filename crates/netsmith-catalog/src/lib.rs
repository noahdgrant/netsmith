//! The catalog and supply side of a build: the refusal of an old picks file, the supply
//! providers (prices and stock), search, the catalog refresh, and the catalog tools of the
//! language's road ([`reset`]), over catalogs of page 08's format, with std's catalogs embedded.
//!
//! Not here: the pick lock (`pick_lock`) and the provider trials (`providers`), which run the
//! pipeline driver in `netsmith`, and which catalog files a command acts on (it reads the
//! project's manifest).

pub mod picks;
pub mod refresh;
pub mod reset;
pub mod search;
pub mod supply;
