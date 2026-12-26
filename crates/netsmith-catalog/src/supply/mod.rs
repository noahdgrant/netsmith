//! Price and stock from a provider (ADR 0047).
//!
//! A catalog row says what a part is. What a supplier says about it today (the pieces in
//! stock, the price at each quantity) comes from a [`SupplyProvider`], is asked for when the
//! bill of materials or `fab` is made, and is kept in a local cache with the time it was
//! read ([`cache`]). When no provider has an answer the price and stock are **unknown**:
//! never guessed from a neighbouring row and never 0.
//!
//! The one provider built reads a local file ([`file`]); it is how the tests work. No
//! provider here talks to a supplier: their terms of use are unread (ADR 0039, ADR 0047). Finding
//! parts a catalog lacks is the search provider's ([`crate::search`]), which a project turns on.
//! The solver, the checker and the language know nothing of this module.
//!
//! **The decision** (ADR 0047; accepted by the owner, 2026-11-11). A catalog row keeps what a part is (`lcsc`, `mpn`,
//! `library`, `package`, the electrical values, `source`, `checked`); price, stock and date are
//! a supplier's word about a day and go stale within days. A file that still has the columns is
//! read as the last resort of the chain, the `catalog` answer (the bill of materials and
//! `catalog age` fall back to the row's cells and say "catalog file, entered by hand"; it is not
//! a type here), and the shipped files leave them blank. The solver never reads them: the
//! stock-0 rule of ADR 0039 item 9 is withdrawn, and a row is offered whatever its `stock` says.
//! A sold-out part therefore no longer changes which part the solver picks; it changes what
//! resolution picks (`resolve.rs`), and says so.
//!
//! - *The answer says which stock it is.* JLCPCB assembly stock and LCSC retail stock differ for
//!   the same number (ADR 0039 recorded 1,085,700 against 2,059,008). A bill for a JLCPCB order
//!   shows `jlcpcb-assembly`; if a provider has only `lcsc-retail` that is shown, labelled, and is
//!   never presented as assembly stock. The manifest's `channels` say which a project means, in
//!   order (ADR 0143): the first channel with an offer of a part buys it.
//! - *A price is a ladder.* A line is priced at the highest break at or below the quantity it
//!   needs; below the first break the first break's price is shown, marked "from N pieces". No
//!   currency is converted. The bill of materials of the editor is for one board, so its
//!   quantity is the parts of one board; `order.txt` of an order prices each line at the quantity
//!   of the whole order (copies of every board, and of a panel with all its cells, summed over
//!   the order, issue #804).
//! - *Cache* (`$NETSMITH_CACHE_DIR`, else `$XDG_CACHE_HOME/netsmith`, else `~/.cache/netsmith`,
//!   in `supply/<provider>.csv`, the format in [`cache`]). An entry younger than `cache_hours`
//!   (24) is used without asking; an older one makes a request and a good answer replaces it; if
//!   the request fails or the run is offline the older entry is used and shown with its age
//!   ("read 12 days ago"), never silently refreshed and never dropped for being old; an entry
//!   older than 90 days is marked stale wherever it is shown; a part the provider does not list,
//!   and a failed request, are not cached. An unreadable row is ignored with a note. The file
//!   provider is not cached.
//! - *Unknown* is the state of a part with no quote: with no provider, with `--offline`, with
//!   the network down, and for a part the provider does not list ("not listed by <provider>").
//!   It is shown wherever a price or stock would be and is never 0; a total counts the priced
//!   lines and says how many have no price; nothing guesses a price from a neighbouring row. A
//!   made-up part (no `lcsc`) has nothing to look up. A line with a quote says "<provider>,
//!   <channel>, read <date>, <age>".
//! - *Configuration.* The `[supply]` table of `netsmith.toml` has `channels` (the project's
//!   supply channels in order, ADR 0143; `channel = "..."` is a list of one), `provider` (only
//!   `"file"` is built; without it nothing is quoted), `file` (relative to the project) and
//!   `cache_hours`. The manifest's parser refuses an unknown key, so a secret cannot be committed
//!   by mistake; a credential is given by the name of an environment variable and never by its
//!   value (owner, 2026-11-03), and the value is never stored in the manifest, a project file or
//!   the cache. The series of generic parts is the `series` key of `[project]` (owner,
//!   2026-11-04: not a statement of the language).
//! - *`--offline`* (`fab` and `editor`, [`Supply::with_offline`]): no provider that would use the
//!   network is asked and a kept answer of any age is used. The bill of materials (the editor's
//!   note) and `fab-notes.txt` (so `order.txt`) say that the stock and price were not checked.
//!   A file provider is local and is still read: its numbers are the project's own.
//! - *Terms of use.* Nothing here contacts a supplier. No provider that does is built until the
//!   maintainer has read the supplier's terms and the official API's licence: JLCPCB's
//!   `robots.txt` disallows `/api`, and ADR 0039 recorded that its terms could not be read. A
//!   real provider is a [`SupplyProvider`] that uses the supplier's official API with the user's
//!   own key and changes nothing else.
//!
//! Decided by the owner (2026-11-03 and 2026-11-04): the `[supply]` table; the `series` key; a
//! quantity below the first break shown at the first break's price with "from N pieces"; the
//! 24 hour cache and the 90 day stale mark.
//!
//! **Choices accepted as built by the owner, 2026-11-11** (ADR 0047, each a question of the ADR's
//! text with the answer the code gives):
//! - Generic parts are appended after the identity rows and not put instead of them: appended
//!   keeps every design as it is. The end state, in which the solver picks generic parts only
//!   and resolution picks the row, would change which part existing designs get, and is not
//!   planned.
//! - "JLCPCB Basic, then Preferred, then Extended, then file order" was the preferred-parts rule
//!   of resolution; it is the rule of the `jlcpcb-assembly` channel now, and a retail channel
//!   goes by stock, then price (ADR 0143, `netsmith_core::supply::Rule`). A project's `preferred.csv`
//!   beside the manifest (issue #802, `netsmith_solve::Preferred`) still puts the rows it names
//!   first, in its order.
//! - `fab` refuses an unresolved part, by name, with the three nearest rows and the result of the
//!   checks with each.
//! - The `price`, `stock` and `date` columns stay in the format, as the `catalog` answer that is
//!   the last resort of the chain.
//!
//! **Credentials.** There is no user-level credentials file for now (owner, 2026-11-11). A
//! credential is the name of an environment variable, written in the `[supply]` table of
//! `netsmith.toml`. The first provider that uses one is the search provider of
//! [`crate::search`] (issue #1460): `[supply.nexar]` with `client_id_env` and
//! `client_secret_env`, the names of the variables that hold a Nexar application's client id and
//! secret (the spelling is proposed with it and is the owner's to confirm), and `[supply.digikey]`
//! with the same two keys and an optional `account_id_env` for Digi-Key's API (issue #1477). No
//! supply provider
//! that quotes a price uses a credential yet.
//!
//! **Not built:**
//! - Which real providers, and in which order (the LCSC API, JLCAPI, an aggregator such as the
//!   Nexar API, or a community snapshot such as the one the KiCad JLCPCB plugin downloads
//!   daily): not now; issue #30. Each needs a person to read its terms of use and to decide
//!   whose key a user brings: a person must do this, checklist in issue #10.
//! - Currency conversion, taxes, shipping and JLCPCB's feeder fee for each Extended part: not
//!   planned until a board needs it.

pub mod cache;
pub mod file;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use netsmith_core::supply::Availability;

pub use cache::Cache;
pub use file::FileProvider;

/// Which stock a quote is about: a supply channel (ADR 0047, ADR 0143), defined with the
/// supplier whose offers it reads and its rule in [`netsmith_core::supply`]. JLCPCB's assembly stock (the
/// pieces it holds for its assembly service, which a board ordered with assembly uses) is not
/// LCSC's retail stock (the pieces LCSC sells to a buyer): the same number has different counts
/// in the two.
pub use netsmith_core::supply::Channel;

/// How a part is asked for: by its identity (ADR 0143), the manufacturer's part number and the
/// manufacturer, and by the LCSC number where a side has no manufacturer's number.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartKey {
    pub lcsc: Option<String>,
    /// The part's manufacturer, when its row names one.
    pub manufacturer: Option<String>,
    pub mpn: Option<String>,
}

impl PartKey {
    pub fn lcsc(lcsc: &str) -> PartKey {
        PartKey {
            lcsc: Some(lcsc.to_string()),
            manufacturer: None,
            mpn: None,
        }
    }

    /// Whether the part has either number: a made-up part has nothing to look up.
    pub fn is_empty(&self) -> bool {
        self.lcsc.is_none() && self.mpn.is_none()
    }

    /// Whether a row that names `lcsc`, `manufacturer` and `mpn` (each empty when the row has
    /// none) is this part. The manufacturer's part number decides when the key and the row both
    /// have one, with the manufacturer when both name one (a row or a key with no manufacturer is
    /// the number whoever makes it); the LCSC number decides when either has no `mpn`.
    pub fn matches(&self, lcsc: &str, manufacturer: &str, mpn: &str) -> bool {
        match &self.mpn {
            Some(k) if !mpn.is_empty() => {
                k == mpn
                    && self
                        .manufacturer
                        .as_deref()
                        .is_none_or(|m| manufacturer.is_empty() || m == manufacturer)
            }
            _ => self
                .lcsc
                .as_ref()
                .is_some_and(|k| !lcsc.is_empty() && k == lcsc),
        }
    }
}

/// The price of one piece from a quantity on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PriceBreak {
    pub from: u32,
    pub price: f64,
}

/// What a provider said about one part for one channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    /// The provider that answered (`file`).
    pub provider: String,
    pub channel: Channel,
    /// Pieces in stock, or `None` if the provider does not say. Not 0.
    pub stock: Option<u64>,
    /// Rising by `from`.
    pub price_breaks: Vec<PriceBreak>,
    /// `USD`. Nothing converts it.
    pub currency: String,
    /// Unix seconds: when the provider answered.
    pub fetched: u64,
}

impl Quote {
    /// The price of one piece when `quantity` pieces are needed: the highest break at or
    /// below the quantity. Below the first break the first break's price is given and the
    /// second value is the quantity it starts at (the price applies "from N pieces").
    /// `None` if the quote has no price.
    pub fn price_for(&self, quantity: u64) -> Option<(f64, Option<u32>)> {
        let first = self.price_breaks.first()?;
        match self
            .price_breaks
            .iter()
            .rev()
            .find(|b| u64::from(b.from) <= quantity.max(1))
        {
            Some(b) => Some((b.price, None)),
            None => Some((first.price, Some(first.from))),
        }
    }

    /// `jlcpcb-assembly` or `lcsc-retail`, with the provider: `file, JLCPCB assembly stock`.
    pub fn source(&self) -> String {
        format!("{}, {}", self.provider, self.channel.describe())
    }
}

/// Why a provider gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupplyError {
    /// There is no network, or the run was told not to use it.
    Offline,
    /// The provider could not answer (a refusal, a missing credential, a bad reply).
    Unavailable(String),
}

impl fmt::Display for SupplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SupplyError::Offline => f.write_str("offline"),
            SupplyError::Unavailable(why) => f.write_str(why),
        }
    }
}

/// A source of price and stock for a part number.
pub trait SupplyProvider: Send + Sync {
    /// The provider's name: `file`, later `lcsc` or `jlcapi`.
    fn name(&self) -> &str;

    /// Whether answers are worth keeping in the cache. False for a provider that reads a
    /// local file: the file is already a local copy.
    fn cacheable(&self) -> bool;

    /// Every quote the provider has for the part, one for each channel. An empty list is a
    /// part the provider does not list; an error is not an answer.
    fn lookup(&self, part: &PartKey) -> Result<Vec<Quote>, SupplyError>;
}

/// What asking for a part came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// A quote. It may be old: its `fetched` says when.
    Quoted(Quote),
    /// No provider has an answer; the text says why, for a message.
    Unknown(String),
}

impl Lookup {
    pub fn quote(&self) -> Option<&Quote> {
        match self {
            Lookup::Quoted(q) => Some(q),
            Lookup::Unknown(_) => None,
        }
    }
}

/// The providers a project configured, the cache in front of the cacheable ones, and the
/// project's channels, in order: the first is the one whose stock the bill of materials shows
/// when a provider quotes several.
pub struct Supply {
    providers: Vec<Box<dyn SupplyProvider>>,
    cache: Option<Cache>,
    channels: Vec<Channel>,
    cache_secs: u64,
    offline: bool,
    now: u64,
}

impl fmt::Debug for Supply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Supply")
            .field(
                "providers",
                &self.providers.iter().map(|p| p.name()).collect::<Vec<_>>(),
            )
            .field("channels", &self.channels)
            .finish()
    }
}

/// How long an answer in the cache is used without asking again, unless the manifest says.
pub const CACHE_HOURS: u64 = 24;

impl Supply {
    /// No provider: every price and stock is unknown.
    pub fn none() -> Supply {
        Supply {
            providers: Vec::new(),
            cache: None,
            channels: Channel::DEFAULT.to_vec(),
            cache_secs: CACHE_HOURS * 3600,
            offline: false,
            now: crate::refresh::now_secs(),
        }
    }

    pub fn with_provider(mut self, provider: Box<dyn SupplyProvider>) -> Supply {
        self.providers.push(provider);
        self
    }

    /// Keep the answers of cacheable providers in this directory.
    pub fn with_cache_dir(mut self, dir: PathBuf) -> Supply {
        self.cache = Some(Cache::new(dir));
        self
    }

    /// Only `channel`: a list of one.
    pub fn with_channel(self, channel: Channel) -> Supply {
        self.with_channels(vec![channel])
    }

    /// The project's channels, in the order of its manifest (empty is [`Channel::DEFAULT`]).
    pub fn with_channels(mut self, channels: Vec<Channel>) -> Supply {
        self.channels = if channels.is_empty() {
            Channel::DEFAULT.to_vec()
        } else {
            channels
        };
        self
    }

    pub fn with_cache_hours(mut self, hours: u64) -> Supply {
        self.cache_secs = hours.saturating_mul(3600);
        self
    }

    /// Ask no provider that would use the network; use kept answers of any age.
    pub fn with_offline(mut self, offline: bool) -> Supply {
        self.offline = offline;
        self
    }

    /// Whether the run is offline ([`Supply::with_offline`]).
    pub fn is_offline(&self) -> bool {
        self.offline
    }

    /// The time a cached answer's age is counted from, Unix seconds (a test sets it).
    pub fn with_now(mut self, now: u64) -> Supply {
        self.now = now;
        self
    }

    /// The first of the project's channels.
    pub fn channel(&self) -> Channel {
        self.channels[0]
    }

    /// The project's channels, in order.
    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    /// Whether any provider is configured.
    pub fn is_configured(&self) -> bool {
        !self.providers.is_empty()
    }

    /// The quote for a part from the first provider that has one: fresh from the cache, else
    /// from the provider (which then fills the cache), else an older cached answer if the
    /// provider cannot answer or the run is offline. The quote of the first of the project's
    /// channels that the provider quotes is preferred; if the provider has only a channel the
    /// project does not list, that is the answer and it says which it is.
    pub fn lookup(&self, part: &PartKey) -> Lookup {
        match self.quotes(part) {
            Ok(quotes) => Lookup::Quoted(self.choose(quotes)),
            Err(why) => Lookup::Unknown(why),
        }
    }

    /// The quote of `part` in `channel`, if the first provider that answers has one for it: what
    /// a channel's stock and price are read from when a generic part is resolved.
    pub fn quote_in(&self, part: &PartKey, channel: Channel) -> Option<Quote> {
        self.quotes(part)
            .ok()?
            .into_iter()
            .find(|q| q.channel == channel)
    }

    /// Every quote of the first provider that has an answer for `part`, as [`Self::lookup`]
    /// reads them; the error says why there is none.
    fn quotes(&self, part: &PartKey) -> Result<Vec<Quote>, String> {
        if self.providers.is_empty() {
            return Err("no supply provider is configured ([supply] in netsmith.toml)".to_string());
        }
        if part.is_empty() {
            return Err("the part has no LCSC or manufacturer's number".to_string());
        }
        let mut why: Vec<String> = Vec::new();
        for provider in &self.providers {
            let name = provider.name();
            let kept = match (&self.cache, provider.cacheable()) {
                (Some(cache), true) => cache.get(name, part),
                _ => Vec::new(),
            };
            let age = |quotes: &[Quote]| {
                quotes
                    .iter()
                    .map(|q| self.now.saturating_sub(q.fetched))
                    .max()
                    .unwrap_or(u64::MAX)
            };
            if !kept.is_empty() && age(&kept) <= self.cache_secs {
                return Ok(kept);
            }
            let asked = if self.offline && provider.cacheable() {
                Err(SupplyError::Offline)
            } else {
                provider.lookup(part)
            };
            match asked {
                Ok(quotes) if !quotes.is_empty() => {
                    if let (Some(cache), true) = (&self.cache, provider.cacheable()) {
                        cache.put(name, part, &quotes);
                    }
                    return Ok(quotes);
                }
                Ok(_) => why.push(format!("{name} does not list the part")),
                Err(e) => {
                    if kept.is_empty() {
                        why.push(format!("{name}: {e}"));
                    } else {
                        return Ok(kept);
                    }
                }
            }
        }
        Err(why.join("; "))
    }

    fn choose(&self, quotes: Vec<Quote>) -> Quote {
        let mut quotes = quotes;
        let i = self
            .channels
            .iter()
            .find_map(|c| quotes.iter().position(|q| q.channel == *c))
            .unwrap_or(0);
        quotes.swap_remove(i)
    }
}

/// The stock and the price of a part in the channel that buys it, for the step that resolves
/// generic parts to rows.
#[derive(Debug)]
pub struct StockOf(pub Supply);

impl Availability for StockOf {
    fn stock(&self, channel: Channel, sku: &str) -> Option<u64> {
        // Only the stock of the channel that buys the part counts: another's is not its stock.
        self.0
            .quote_in(&PartKey::lcsc(sku), channel)
            .and_then(|q| q.stock)
    }

    fn price(&self, channel: Channel, sku: &str) -> Option<f64> {
        self.0
            .quote_in(&PartKey::lcsc(sku), channel)
            .and_then(|q| q.price_for(1))
            .map(|(price, _)| price)
    }
}

impl Supply {
    /// This supply as the catalogs' source of stock.
    pub fn into_availability(self) -> Arc<dyn Availability> {
        Arc::new(StockOf(self))
    }
}
