//! The two files of netsmith 0.12 that `project lock --update` converts (B2), read and never
//! written: the old lock (`version = 2`, `[<Board>.parts]`, ADR 0100) and the pin file beside a
//! source (`<stem>.pins.toml`, ADR 0101).
//!
//! Each reader holds only what the conversion reads, and refuses a file in the words the old
//! road's readers used, so a file that 0.12 refused is refused the same way here.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use netsmith_core::supply::Channel;
use toml::Spanned;
use toml::de::{DeInteger, DeTable, DeValue};

/// The versions of the old lock that 0.12 read, and the one it wrote.
const LOCK_READS: [i64; 2] = [1, 2];
const LOCK_VERSION: i64 = 2;

/// One part of an old lock: what the conversion keeps of its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldPart {
    /// The part's path in the board or system (`r1`, `caps[1]`).
    pub path: String,
    pub manufacturer: Option<String>,
    /// `None` in a lock of version 1, which recorded no mpn.
    pub mpn: Option<String>,
    /// Why a person held the part to its row.
    pub held: Option<String>,
}

/// What the conversion reads of an old lock: the parts and the designators of each board or
/// system, by its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OldLock {
    /// The parts of each unit that has a table `parts`, in path order.
    pub parts: BTreeMap<String, Vec<OldPart>>,
    /// The designators of each unit that records any, by the part's path.
    pub designators: BTreeMap<String, BTreeMap<String, String>>,
}

impl OldLock {
    /// The old lock in the file at `file`, or `None` if there is no such file. A file that
    /// cannot be read or is wrong is an error naming it and the place in it.
    pub fn read(file: &Path) -> Result<Option<OldLock>, String> {
        let name = file.display().to_string();
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("error: {name}: {e}")),
        };
        OldLock::parse(&text, &name).map(Some)
    }

    /// The old lock in `text`, the file a message calls `name`.
    pub fn parse(text: &str, name: &str) -> Result<OldLock, String> {
        let wrong = |what: String| format!("error: {name}: {what}");
        let table: toml::Table = text.parse().map_err(|e| wrong(format!("{e}")))?;
        match table.get("version") {
            Some(toml::Value::Integer(v)) if LOCK_READS.contains(v) => {}
            Some(other) => {
                return Err(wrong(format!(
                    "version {other} is not a version of the lock this netsmith reads (version {LOCK_VERSION}); delete the file to write it again"
                )));
            }
            None => return Err(wrong("it has no `version`".to_string())),
        }
        let mut lock = OldLock::default();
        for (unit, value) in &table {
            if unit == "version" {
                continue;
            }
            let unit_table = value.as_table().ok_or_else(|| {
                wrong(format!(
                    "`{unit}` must be a table of a board's or system's parts, not {value}"
                ))
            })?;
            if let Some(extra) = unit_table.keys().find(|k| {
                !["parts", "providers", "designators", "footprints"].contains(&k.as_str())
            }) {
                return Err(wrong(format!(
                    "`[{unit}]` has `{extra}`; it holds only `parts`, `providers`, `designators` and `footprints`"
                )));
            }
            if let Some(value) = unit_table.get("footprints") {
                let table = value.as_table().ok_or_else(|| {
                    wrong(format!(
                        "`[{unit}.footprints]` must be a table of a footprint for each part's path"
                    ))
                })?;
                check_entries(unit, "footprints", table, &["footprint", "hash"], &wrong)?;
            }
            if let Some(value) = unit_table.get("designators") {
                let table = value.as_table().ok_or_else(|| {
                    wrong(format!(
                        "`[{unit}.designators]` must be a table of a designator for each part's path"
                    ))
                })?;
                let mut designators = BTreeMap::new();
                for (path, value) in table {
                    match value {
                        toml::Value::String(d) if is_designator(d) => {
                            designators.insert(path.clone(), d.clone());
                        }
                        other => {
                            return Err(wrong(format!(
                                "[{unit}.designators] `{path}` is {other}, which is not a designator: capital letters and a number from 1, such as \"R1\" or \"TP12\""
                            )));
                        }
                    }
                }
                if !designators.is_empty() {
                    lock.designators.insert(unit.clone(), designators);
                }
            }
            if let Some(value) = unit_table.get("providers") {
                let table = value.as_table().ok_or_else(|| {
                    wrong(format!("`[{unit}.providers]` must be a table of uses"))
                })?;
                check_entries(unit, "providers", table, &["generic", "provider"], &wrong)?;
            }
            let parts = match unit_table.get("parts") {
                Some(parts) => parts
                    .as_table()
                    .ok_or_else(|| wrong(format!("`[{unit}.parts]` must be a table of parts")))?,
                None if unit_table.contains_key("providers")
                    || unit_table.contains_key("designators")
                    || unit_table.contains_key("footprints") =>
                {
                    continue;
                }
                None => return Err(wrong(format!("`[{unit}]` has no table `parts`"))),
            };
            let mut rows = Vec::new();
            for (path, entry) in parts {
                let at = format!("[{unit}.parts.\"{path}\"]");
                let entry = entry
                    .as_table()
                    .ok_or_else(|| wrong(format!("{at} must be a table")))?;
                if let Some(extra) = entry.keys().find(|k| {
                    ![
                        "catalog",
                        "row",
                        "lcsc",
                        "manufacturer",
                        "mpn",
                        "sku",
                        "held",
                    ]
                    .contains(&k.as_str())
                }) {
                    return Err(wrong(format!(
                        "{at} has `{extra}`; it holds `catalog`, `row`, `manufacturer`, `mpn`, `sku` and `held`"
                    )));
                }
                let text = |key: &str, needed: bool| -> Result<Option<String>, String> {
                    match entry.get(key) {
                        Some(toml::Value::String(s)) => Ok(Some(s.clone())),
                        Some(other) => {
                            Err(wrong(format!("{at} `{key}` must be text, not {other}")))
                        }
                        None if needed => Err(wrong(format!("{at} has no `{key}`"))),
                        None => Ok(None),
                    }
                };
                text("lcsc", false)?;
                check_skus(&at, entry.get("sku"), &wrong)?;
                text("catalog", true)?;
                text("row", true)?;
                rows.push(OldPart {
                    path: path.clone(),
                    manufacturer: text("manufacturer", false)?,
                    mpn: text("mpn", false)?,
                    held: match text("held", false)? {
                        Some(reason) if reason.trim().is_empty() => {
                            return Err(wrong(format!(
                                "{at} `held` is empty: it says why the part is held to its row"
                            )));
                        }
                        held => held,
                    },
                });
            }
            rows.sort_by(|a, b| a.path.cmp(&b.path));
            lock.parts.insert(unit.clone(), rows);
        }
        Ok(lock)
    }
}

/// The `sku` of a part's entry, checked as 0.12 checked it: a table of text by supply channel.
fn check_skus(
    at: &str,
    sku: Option<&toml::Value>,
    wrong: &dyn Fn(String) -> String,
) -> Result<(), String> {
    match sku {
        None => Ok(()),
        Some(toml::Value::Table(t)) => {
            for channel in Channel::ALL.map(Channel::word) {
                match t.get(channel) {
                    None | Some(toml::Value::String(_)) => {}
                    Some(other) => {
                        return Err(wrong(format!(
                            "{at} `sku.{channel}` must be text, not {other}"
                        )));
                    }
                }
            }
            if let Some(other) = t
                .keys()
                .find(|k| Channel::parse(k).is_none_or(|c| c.word() != k.as_str()))
            {
                return Err(wrong(format!(
                    "{at} `sku` has `{other}`, which is not a supply channel netsmith knows: {}",
                    Channel::words()
                )));
            }
            Ok(())
        }
        Some(other) => Err(wrong(format!(
            "{at} `sku` must be a table of a sku for each channel (`sku = {{ jlcpcb-assembly = \"C25104\" }}`), not {other}"
        ))),
    }
}

/// The entries of `[<unit>.footprints]` or `[<unit>.providers]`, checked as 0.12 checked them:
/// a table for each path with text for each of `keys`, and nothing else. The conversion reads
/// neither: the footprints are read again and the providers are left to the resolve.
fn check_entries(
    unit: &str,
    section: &str,
    table: &toml::Table,
    keys: &[&str; 2],
    wrong: &dyn Fn(String) -> String,
) -> Result<(), String> {
    for (path, entry) in table {
        let at = if section == "footprints" {
            format!("[{unit}.footprints] `{path}`")
        } else {
            format!("[{unit}.providers.\"{path}\"]")
        };
        let entry = entry.as_table().ok_or_else(|| {
            if section == "footprints" {
                wrong(format!(
                    "{at} must be a table of its `footprint` and `hash`, such as {{ footprint = \"Resistor_SMD:R_0402_1005Metric\", hash = \"0123456789abcdef\" }}"
                ))
            } else {
                wrong(format!("{at} must be a table"))
            }
        })?;
        if let Some(extra) = entry.keys().find(|k| !keys.contains(&k.as_str())) {
            return Err(wrong(format!(
                "{at} has `{extra}`; it holds `{}` and `{}`",
                keys[0], keys[1]
            )));
        }
        for key in keys {
            match entry.get(*key) {
                Some(toml::Value::String(_)) => {}
                Some(other) => {
                    return Err(wrong(format!("{at} `{key}` must be text, not {other}")));
                }
                None => return Err(wrong(format!("{at} has no `{key}`"))),
            }
        }
    }
    Ok(())
}

/// Whether `text` is a reference designator: capital letters, then a number from 1 (`R1`, `TP12`).
fn is_designator(text: &str) -> bool {
    let digits = text.trim_start_matches(|c: char| c.is_ascii_uppercase());
    digits.len() < text.len()
        && !digits.is_empty()
        && !digits.starts_with('0')
        && digits.chars().all(|c| c.is_ascii_digit())
}

/// The version of the pin file that 0.12 read and wrote.
const PINS_VERSION: i64 = 1;

/// Who chose an entry's pin: `"hand"` for a person, `"auto"` for the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntrySource {
    Hand,
    Auto,
}

impl EntrySource {
    pub fn word(self) -> &'static str {
        match self {
            Self::Hand => "hand",
            Self::Auto => "auto",
        }
    }
}

/// The pin of one request (`.status: .u.GPIO`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinEntry {
    /// The pin's path in the part (`p02`).
    pub pin: String,
    /// The function the request asked for (`GPIO`).
    pub function: String,
    pub lock: bool,
    pub source: EntrySource,
}

/// The answer of one request for the end of a bus (`.dbg: .u.Uart`): the pin of each line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusEntry {
    /// The pin of each line, by the line's name (`tx`).
    pub pins: BTreeMap<String, String>,
}

/// A pin file: board name, then request path. A request for a pin is in `boards`, one for the
/// end of a bus in `buses`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinFile {
    pub boards: BTreeMap<String, BTreeMap<String, PinEntry>>,
    pub buses: BTreeMap<String, BTreeMap<String, BusEntry>>,
}

/// One thing wrong with a pin file's text, at a byte range of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinFileError {
    pub span: Range<usize>,
    pub message: String,
}

impl PinFile {
    /// The entries of one board.
    pub fn board(&self, name: &str) -> Option<&BTreeMap<String, PinEntry>> {
        self.boards.get(name)
    }

    /// Read the text of a pin file. An empty file, or one of comments, has no entries. Every
    /// fault is returned, in the order of the file.
    pub fn parse(text: &str) -> Result<PinFile, Vec<PinFileError>> {
        let table = match DeTable::parse(text) {
            Ok(t) => t,
            Err(e) => {
                return Err(vec![PinFileError {
                    span: e.span().unwrap_or(0..0),
                    message: e.message().to_string(),
                }]);
            }
        };
        let mut reader = Reader {
            errors: Vec::new(),
            file: PinFile::default(),
        };
        reader.document(table.get_ref());
        if reader.errors.is_empty() {
            Ok(reader.file)
        } else {
            let mut errors = reader.errors;
            errors.sort_by(|a, b| (a.span.start, &a.message).cmp(&(b.span.start, &b.message)));
            Err(errors)
        }
    }
}

struct Reader {
    errors: Vec<PinFileError>,
    file: PinFile,
}

impl Reader {
    fn fail(&mut self, span: Range<usize>, message: String) {
        self.errors.push(PinFileError { span, message });
    }

    fn document(&mut self, table: &DeTable<'_>) {
        let mut versioned = false;
        let mut first_board: Option<Range<usize>> = None;
        for (key, value) in table.iter() {
            let name = key.get_ref().as_ref();
            if name == "version" {
                versioned = true;
                match value.get_ref() {
                    DeValue::Integer(i) if int_of(i) == Some(PINS_VERSION) => {}
                    other => {
                        let found = describe(other);
                        self.fail(
                            value.span(),
                            format!(
                                "`version` is {found}, and this reads only version {PINS_VERSION}"
                            ),
                        );
                    }
                }
                continue;
            }
            first_board.get_or_insert(key.span());
            let DeValue::Table(board) = value.get_ref() else {
                let found = describe(value.get_ref());
                self.fail(
                    value.span(),
                    format!("`{name}` is {found}; a board is a table, `[{name}.pins.<request>]`"),
                );
                continue;
            };
            let (entries, buses) = self.board(name, board);
            if !entries.is_empty() {
                self.file.boards.insert(name.to_string(), entries);
            }
            if !buses.is_empty() {
                self.file.buses.insert(name.to_string(), buses);
            }
        }
        if let Some(span) = first_board
            && !versioned
        {
            self.fail(
                span,
                format!("a pin file starts with `version = {PINS_VERSION}`; it has no `version`"),
            );
        }
    }

    fn board(
        &mut self,
        name: &str,
        table: &DeTable<'_>,
    ) -> (BTreeMap<String, PinEntry>, BTreeMap<String, BusEntry>) {
        let mut entries = BTreeMap::new();
        let mut buses = BTreeMap::new();
        for (key, value) in table.iter() {
            let k = key.get_ref().as_ref();
            if k != "pins" {
                self.fail(
                    key.span(),
                    format!(
                        "unknown key `{k}` in the table of board `{name}`; the only key is `pins`"
                    ),
                );
                continue;
            }
            let DeValue::Table(pins) = value.get_ref() else {
                let found = describe(value.get_ref());
                self.fail(
                    value.span(),
                    format!("`{name}.pins` is {found}; it is a table of requests"),
                );
                continue;
            };
            for (req, entry) in pins.iter() {
                let request = req.get_ref().as_ref();
                let DeValue::Table(fields) = entry.get_ref() else {
                    let found = describe(entry.get_ref());
                    self.fail(
                        entry.span(),
                        format!("`{name}.pins.{request}` is {found}; an entry is a table with `pin`, `function` and `source`"),
                    );
                    continue;
                };
                if fields.get("peripheral").is_some() {
                    if let Some(e) = self.bus_entry(name, request, req.span(), fields) {
                        buses.insert(request.to_string(), e);
                    }
                } else if let Some(e) = self.entry(name, request, req.span(), fields) {
                    entries.insert(request.to_string(), e);
                }
            }
        }
        (entries, buses)
    }

    /// An entry of a request for the end of a bus: `peripheral`, `pins` (the pin of each line),
    /// `lock` and `source`.
    fn bus_entry(
        &mut self,
        board: &str,
        request: &str,
        at: Range<usize>,
        fields: &DeTable<'_>,
    ) -> Option<BusEntry> {
        let place = format!("{board}.pins.{request}");
        let mut peripheral = false;
        let mut pins: Option<BTreeMap<String, String>> = None;
        let mut ok = true;
        for (key, value) in fields.iter() {
            let k = key.get_ref().as_ref();
            match (k, value.get_ref()) {
                ("peripheral", DeValue::String(s)) if !s.is_empty() => peripheral = true,
                ("pins", DeValue::Table(lines)) => {
                    let mut map = BTreeMap::new();
                    for (line, pin) in lines.iter() {
                        let l = line.get_ref().as_ref();
                        match pin.get_ref() {
                            DeValue::String(s) if !s.is_empty() => {
                                map.insert(l.to_string(), s.to_string());
                            }
                            other => {
                                ok = false;
                                let found = describe(other);
                                self.fail(
                                    pin.span(),
                                    format!("`{place}.pins.{l}` is {found}; it is the pin's name in quotes"),
                                );
                            }
                        }
                    }
                    if map.is_empty() && ok {
                        ok = false;
                        self.fail(
                            value.span(),
                            format!("`{place}.pins` is empty; it has the pin of each line of the peripheral"),
                        );
                    }
                    pins = Some(map);
                }
                ("lock", DeValue::Boolean(_)) => {}
                ("source", DeValue::String(s)) if s.as_ref() == "hand" || s.as_ref() == "auto" => {}
                ("peripheral" | "pins" | "lock" | "source", other) => {
                    ok = false;
                    let found = describe(other);
                    let want = match k {
                        "peripheral" => "a name in quotes",
                        "pins" => "a table of the pin of each line, `{ tx = \"p00\" }`",
                        "lock" => "`true` or `false`",
                        _ => "\"hand\" or \"auto\"",
                    };
                    self.fail(
                        value.span(),
                        format!("`{place}.{k}` is {found}; it is {want}"),
                    );
                }
                (other, _) => {
                    ok = false;
                    self.fail(
                        key.span(),
                        format!(
                            "unknown key `{other}` in `{place}`; an entry of a request for the end of a bus has `peripheral`, `pins`, `lock` and `source`"
                        ),
                    );
                }
            }
        }
        if pins.is_none() && ok {
            ok = false;
            self.fail(at, format!("`{place}` has no `pins`"));
        }
        if !ok || !peripheral {
            return None;
        }
        Some(BusEntry { pins: pins? })
    }

    fn entry(
        &mut self,
        board: &str,
        request: &str,
        at: Range<usize>,
        fields: &DeTable<'_>,
    ) -> Option<PinEntry> {
        let place = format!("{board}.pins.{request}");
        let mut pin = None;
        let mut function = None;
        let mut lock = false;
        let mut source = EntrySource::Hand;
        let mut ok = true;
        for (key, value) in fields.iter() {
            let k = key.get_ref().as_ref();
            let text = |v: &Spanned<DeValue<'_>>| match v.get_ref() {
                DeValue::String(s) => Some(s.to_string()),
                _ => None,
            };
            match k {
                "pin" | "function" => match text(value) {
                    Some(s) if !s.is_empty() => {
                        if k == "pin" {
                            pin = Some(s);
                        } else {
                            function = Some(s);
                        }
                    }
                    _ => {
                        ok = false;
                        let found = describe(value.get_ref());
                        self.fail(
                            value.span(),
                            format!("`{place}.{k}` is {found}; it is a name in quotes"),
                        );
                    }
                },
                "lock" => match value.get_ref() {
                    DeValue::Boolean(b) => lock = *b,
                    other => {
                        ok = false;
                        let found = describe(other);
                        self.fail(
                            value.span(),
                            format!("`{place}.lock` is {found}; it is `true` or `false`"),
                        );
                    }
                },
                "source" => match text(value).as_deref() {
                    Some("hand") => source = EntrySource::Hand,
                    Some("auto") => source = EntrySource::Auto,
                    _ => {
                        ok = false;
                        self.fail(
                            value.span(),
                            format!("`{place}.source` is not \"hand\" or \"auto\""),
                        );
                    }
                },
                other => {
                    ok = false;
                    self.fail(
                        key.span(),
                        format!(
                            "unknown key `{other}` in `{place}`; the keys are `pin`, `function`, `lock` and `source`"
                        ),
                    );
                }
            }
        }
        for (what, found) in [("pin", pin.is_some()), ("function", function.is_some())] {
            if !found && ok {
                ok = false;
                self.fail(at.clone(), format!("`{place}` has no `{what}`"));
            }
        }
        if !ok {
            return None;
        }
        Some(PinEntry {
            pin: pin?,
            function: function?,
            lock,
            source,
        })
    }
}

fn int_of(i: &DeInteger<'_>) -> Option<i64> {
    i64::from_str_radix(i.as_str(), i.radix()).ok()
}

fn describe(v: &DeValue<'_>) -> &'static str {
    match v {
        DeValue::String(_) => "text",
        DeValue::Integer(_) => "a whole number",
        DeValue::Float(_) => "a number",
        DeValue::Boolean(_) => "true or false",
        DeValue::Datetime(_) => "a date",
        DeValue::Array(_) => "a list",
        DeValue::Table(_) => "a table",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_lock_keeps_the_parts_and_designators() {
        let lock = OldLock::parse(
            "version = 2\n[Led.parts.r1]\ncatalog = \"resistors\"\nrow = \"0402\"\nmanufacturer = \"UNI-ROYAL\"\nmpn = \"M1\"\nsku = { jlcpcb-assembly = \"C1\" }\nheld = \"tested\"\n[Led.designators]\nr1 = \"R1\"\n[Led.footprints]\nr1 = { footprint = \"R:R\", hash = \"00\" }\n",
            "led.lock.toml",
        )
        .unwrap();
        assert_eq!(
            lock.parts["Led"],
            vec![OldPart {
                path: "r1".to_string(),
                manufacturer: Some("UNI-ROYAL".to_string()),
                mpn: Some("M1".to_string()),
                held: Some("tested".to_string()),
            }]
        );
        assert_eq!(lock.designators["Led"]["r1"], "R1");
    }

    #[test]
    fn an_old_lock_is_refused_in_the_old_words() {
        let refused = |text: &str| OldLock::parse(text, "a.lock.toml").unwrap_err();
        assert_eq!(
            refused("[A.parts]\n"),
            "error: a.lock.toml: it has no `version`"
        );
        assert!(
            refused("version = 2\n[A.parts.r1]\ncatalog = \"c\"\nrow = \"r\"\nsku = { nope = \"C1\" }\n")
                .contains("`sku` has `nope`, which is not a supply channel netsmith knows: `jlcpcb-assembly`, `lcsc-retail`, `digikey-retail` or `mouser-retail`")
        );
        assert!(refused("version = 2\n[A.parts.r1]\nrow = \"r\"\n").ends_with("has no `catalog`"));
    }

    #[test]
    fn a_pin_file_reads_its_pins_and_buses() {
        let file = PinFile::parse(
            "version = 1\n[Board.pins.status]\npin = \"p02\"\nfunction = \"GPIO\"\nlock = true\nsource = \"auto\"\n[Board.pins.dbg]\nperipheral = \"UARTE1\"\npins = { tx = \"p00\", rx = \"p01\" }\n",
        )
        .unwrap();
        let entry = &file.board("Board").unwrap()["status"];
        assert_eq!(
            (entry.pin.as_str(), entry.lock, entry.source.word()),
            ("p02", true, "auto")
        );
        assert_eq!(file.buses["Board"]["dbg"].pins["tx"], "p00");
        let errors = PinFile::parse("[Board.pins.status]\npin = \"p02\"\n").unwrap_err();
        assert_eq!(
            errors[0].message,
            "a pin file starts with `version = 1`; it has no `version`"
        );
    }
}
