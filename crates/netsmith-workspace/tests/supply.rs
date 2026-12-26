//! Price and stock from a provider, from the `[supply]` table to the bill of materials. Every
//! part, number and file here is invented; no test reaches a supplier.
//!
//! The generic resistors of ADR 0047 (`series`) and price and stock in a catalog's rows are not
//! in the new language (spec pages 08 and 13); their tests went with them (switch plan 3,
//! "Shipped without in 0.13.0").

use netsmith_testkit::TempDir;
use std::fs;
use std::path::Path;

use netsmith_editor::Backend;
use netsmith_editor::api::Bom;
use netsmith_fabricate::project::{Manifest, Project, Target};
use netsmith_fabricate::refresh::Network;
use netsmith_workspace::Workspace;

/// 2026-11-02 12:00 UTC.
const NOW: u64 = 1_793_620_800;
const DAY: u64 = 86_400;

/// A resistor in series with an LED on 5 V: the resistor must be between 230 and 470 ohm.
const LED: &str = include_str!("../../../examples/led.nsm");

/// An invented resistor only this project has, in page 08's format (the members of
/// `CatalogResistor`'s order header, then `source` and the LCSC columns).
const OWN_CATALOG: &str = "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class\n\
     ZZR-316,Acme,316ohm +/- 1%,250mW,0402,,-55degC,155degC,0.4mm,https://example.invalid/zzr,C9999999,extended\n";

/// Invented prices: 42 pieces at JLCPCB for assembly, 9000 at retail.
const QUOTES: &str = "lcsc,mpn,channel,stock,price_breaks,currency,date\n\
     C9999999,ZZR-316,jlcpcb-assembly,42,1:0.0123 100:0.0100,USD,2026-10-31\n\
     C9999999,ZZR-316,lcsc-retail,9000,1:0.0300,USD,2026-10-30\n";

struct Setup<'a> {
    name: &'a str,
    /// Extra keys of the `[project]` table.
    project: &'a str,
    /// The `[supply]` table, or none.
    supply: Option<&'a str>,
    quotes: Option<&'a str>,
    catalog: Option<&'a str>,
    resistance: &'a str,
}

fn open(s: &Setup) -> (TempDir, Workspace) {
    let root = TempDir::new(&format!("supply-test-{}", s.name));
    fs::create_dir_all(root.join("src")).unwrap();
    // The catalog file, if there is one, is in `catalogs/`, which the manifest reads by default.
    let mut manifest = format!("[project]\nname = \"own\"\n{}\n", s.project);
    if let Some(supply) = s.supply {
        manifest.push_str(&format!("[supply]\n{supply}\n"));
    }
    fs::write(root.join("netsmith.toml"), manifest).unwrap();
    if let Some(catalog) = s.catalog {
        fs::create_dir_all(root.join("catalogs")).unwrap();
        fs::write(root.join("catalogs/resistor.csv"), catalog).unwrap();
    }
    if let Some(quotes) = s.quotes {
        fs::create_dir_all(root.join("supply")).unwrap();
        fs::write(root.join("supply/quotes.csv"), quotes).unwrap();
    }
    let source = LED.replace(
        ".r1: Resistor\n",
        &format!(".r1: Resistor {{ .resistance &= {} }}\n", s.resistance),
    );
    fs::write(root.join("src/main.nsm"), source).unwrap();
    let editor = open_at(&root, NOW);
    (root, editor)
}

fn open_at(root: &Path, now: u64) -> Workspace {
    Workspace::open(Target::resolve_from(root, None).unwrap())
        .unwrap()
        .with_network(Network {
            now: Some(now),
            offline: true,
            cache_dir: None,
            ..Network::default()
        })
}

fn bom_of(editor: &Workspace) -> Bom {
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    editor.bom(&analysis.boards[0].name).unwrap()
}

/// The kind of the resistor's line: on the new road a line names the provider part the row is
/// of, not the generic part the source asked for.
const RESISTOR: &str = "CatalogResistor";

const FILE_PROVIDER: &str = "provider = \"file\"\nfile = \"supply/quotes.csv\"";

fn priced(name: &str) -> Setup<'_> {
    Setup {
        name,
        project: "",
        supply: Some(FILE_PROVIDER),
        quotes: Some(QUOTES),
        catalog: Some(OWN_CATALOG),
        resistance: "316ohm +/- 1%",
    }
}

#[test]
fn the_bom_takes_price_stock_and_day_from_the_provider_and_says_which_stock_it_is() {
    let (_root, editor) = open(&priced("quoted"));
    let bom = bom_of(&editor);
    let r = bom.lines.iter().find(|l| l.kind == RESISTOR).unwrap();
    assert_eq!(r.sku.as_deref(), Some("C9999999"));
    assert_eq!((r.unit_usd, r.stock), (Some(0.0123), Some(42)));
    assert_eq!(r.supply.as_deref(), Some("file, JLCPCB assembly stock"));
    assert_eq!(r.date.as_deref(), Some("2026-10-31"));
    assert_eq!((r.age_days, r.stale), (Some(2), false));
    assert_eq!(
        (r.unknown.as_deref(), r.unresolved.as_deref()),
        (None, None)
    );
    // The LED has a number the file does not list: unknown, not zero and not stale.
    let led = bom.lines.iter().find(|l| l.kind == "CatalogLed").unwrap();
    assert_eq!(
        (led.unit_usd, led.stock, led.date.as_deref()),
        (None, None, None)
    );
    assert_eq!(led.unknown.as_deref(), Some("file does not list the part"));
    assert!(!led.stale && led.supply.is_none());
    // The total is the priced lines only, and the note says one line is left out.
    assert_eq!(bom.total_usd, Some(0.0123));
    assert!(
        bom.note
            .contains("The total leaves out 1 line with no known price"),
        "{}",
        bom.note
    );
}

#[test]
fn an_offline_run_says_in_the_bom_that_stock_and_price_are_not_checked() {
    let (root, _) = open(&priced("offline"));
    let note = |offline: bool| {
        let target = Target::resolve_from(&root, None)
            .unwrap()
            .with_offline(offline);
        assert_eq!(target.offline(), offline);
        let editor = Workspace::open(target).unwrap().with_network(Network {
            now: Some(NOW),
            offline: true,
            cache_dir: None,
            ..Network::default()
        });
        bom_of(&editor)
    };
    let online = note(false);
    assert!(!online.note.contains("--offline"), "{}", online.note);
    let offline = note(true);
    assert!(
        offline
            .note
            .contains("no supplier was asked, so stock and price are not checked now"),
        "{}",
        offline.note
    );
    // The file is the project's own and is still read; only the words differ.
    assert_eq!(offline.lines, online.lines);
}

#[test]
fn the_offline_choice_of_a_run_survives_a_reload_of_the_manifest() {
    let (root, _) = open(&priced("offline-reload"));
    let target = Target::resolve_from(&root, None)
        .unwrap()
        .with_offline(true);
    let supply = target.project.as_ref().unwrap().supply().unwrap();
    assert!(supply.is_offline());
    // A changed manifest builds the target again, and the run is still offline.
    let manifest = fs::read_to_string(root.join("netsmith.toml")).unwrap();
    fs::write(root.join("netsmith.toml"), manifest.replace("name = \"own\"", "name = \"renamed\"")).unwrap();
    let again = target.reloaded().unwrap().expect("the manifest changed");
    assert!(again.offline());
}

#[test]
fn the_channel_of_the_manifest_chooses_which_stock_is_shown() {
    let mut setup = priced("channel");
    setup.supply =
        Some("provider = \"file\"\nfile = \"supply/quotes.csv\"\nchannel = \"lcsc-retail\"");
    let (_root, editor) = open(&setup);
    let bom = bom_of(&editor);
    let r = bom.lines.iter().find(|l| l.kind == RESISTOR).unwrap();
    assert_eq!((r.unit_usd, r.stock), (Some(0.03), Some(9000)));
    assert_eq!(r.supply.as_deref(), Some("file, LCSC retail stock"));
    assert_eq!(r.date.as_deref(), Some("2026-10-30"));
}

#[test]
fn a_price_is_for_the_quantity_the_line_needs() {
    // 100 pieces of the part on one board is not a board; use the price rule through the
    // quote itself: one resistor is priced at the one-piece break.
    let (_root, editor) = open(&priced("break"));
    let bom = bom_of(&editor);
    let r = bom.lines.iter().find(|l| l.kind == RESISTOR).unwrap();
    assert_eq!(r.line_usd, Some(0.0123));
}

#[test]
fn an_old_answer_is_marked_stale_and_still_shown_with_its_age() {
    let (root, _) = open(&priced("stale"));
    let editor = open_at(&root, NOW + 91 * DAY);
    let bom = bom_of(&editor);
    let r = bom.lines.iter().find(|l| l.kind == RESISTOR).unwrap();
    assert_eq!((r.age_days, r.stale), (Some(93), true));
    assert_eq!(r.unit_usd, Some(0.0123));
}

#[test]
fn with_no_provider_price_and_stock_are_unknown_and_nothing_is_called_undated() {
    let (_root, editor) = open(&Setup {
        name: "none",
        project: "",
        supply: None,
        quotes: None,
        catalog: Some(OWN_CATALOG),
        resistance: "316ohm +/- 1%",
    });
    let bom = bom_of(&editor);
    for line in bom.lines.iter().chain(&bom.hand) {
        assert_eq!(
            (line.unit_usd, line.stock, line.line_usd),
            (None, None, None)
        );
        assert!(!line.stale, "unknown is not stale: {line:?}");
        assert_eq!(line.date, None);
        assert!(
            line.unknown
                .as_deref()
                .is_some_and(|u| u.contains("no supply provider is configured")),
            "{line:?}"
        );
    }
    assert_eq!(bom.total_usd, None);
    assert!(!bom.note.contains("undated"));
}

#[test]
fn a_row_the_solver_picked_is_shown_with_its_stock_even_when_that_is_0() {
    // The resolver does not read stock: it takes the first row that works, and the bill of
    // materials says the provider has none of it. Nothing hides the row or turns the 0 into
    // unknown. (Ported from a generic resistor to a stated value: both rows fit it.)
    let mut setup = priced("sold-out");
    setup.catalog = Some(
        "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class\n\
         ZZR-316-A,Acme,316ohm +/- 1%,250mW,0402,,-55degC,155degC,0.4mm,https://example.invalid/a,C9999998,basic\n\
         ZZR-316-B,Acme,316ohm +/- 1%,250mW,0402,,-55degC,155degC,0.4mm,https://example.invalid/b,C9999997,extended\n",
    );
    setup.quotes = Some(
        "lcsc,channel,stock,price_breaks,date\n\
         C9999998,jlcpcb-assembly,0,1:0.002,2026-11-01\n\
         C9999997,jlcpcb-assembly,5,1:0.004,2026-11-01\n",
    );
    let (_root, editor) = open(&setup);
    let r = bom_of(&editor)
        .lines
        .into_iter()
        .find(|l| l.kind == RESISTOR)
        .unwrap();
    assert_eq!((r.sku.as_deref(), r.stock), (Some("C9999998"), Some(0)));
}

// ---- the manifest ------------------------------------------------------------------

#[test]
fn the_manifest_has_no_field_for_a_credential_and_names_only_the_provider_that_is_built() {
    let parse =
        |supply: &str| Manifest::parse(&format!("[project]\nname = \"a\"\n[supply]\n{supply}\n"));
    let ok = parse("provider = \"file\"\nfile = \"supply/q.csv\"\ncache_hours = 6").unwrap();
    assert_eq!(ok.supply.as_ref().unwrap().cache_hours, Some(6));
    // A key, token or password is not a field; the parser refuses it with the key's name.
    for secret in ["key", "api_key", "token", "secret", "password"] {
        let e = parse(&format!(
            "provider = \"file\"\nfile = \"q.csv\"\n{secret} = \"x\""
        ))
        .unwrap_err();
        assert!(e.contains(&format!("unknown field `{secret}`")), "{e}");
    }
    let e = parse("provider = \"lcsc\"").unwrap_err();
    assert!(e.contains("only \"file\" is built"), "{e}");
    let e = parse("provider = \"file\"").unwrap_err();
    assert!(e.contains("needs `file ="), "{e}");
    let e = parse("provider = \"file\"\nfile = \"../q.csv\"").unwrap_err();
    assert!(e.contains("inside the project"), "{e}");
    let e = parse("provider = \"file\"\nfile = \"q.csv\"\nchannel = \"warehouse\"").unwrap_err();
    assert!(e.contains("jlcpcb-assembly"), "{e}");
    let e = Manifest::parse("[project]\nname = \"a\"\nseries = \"E48\"\n").unwrap_err();
    assert!(e.contains("series = \"E48\""), "{e}");
    // It is written back as it was read.
    let text = ok.render();
    assert!(
        text.contains("[supply]") && text.contains("cache_hours = 6"),
        "{text}"
    );
    assert_eq!(Manifest::parse(&text).unwrap(), ok);
}

#[test]
fn the_manifest_lists_the_channels_in_order_and_one_channel_is_a_list_of_one() {
    use netsmith_pipeline::supply::Channel;
    let parse =
        |supply: &str| Manifest::parse(&format!("[project]\nname = \"a\"\n[supply]\n{supply}\n"));
    let list = |supply: &str| parse(supply).unwrap().supply.unwrap().channel_list();
    assert_eq!(
        list("channels = [\"digikey-retail\", \"lcsc-retail\"]"),
        [Channel::DIGIKEY_RETAIL, Channel::LCSC_RETAIL]
    );
    assert_eq!(list("channel = \"lcsc-retail\""), [Channel::LCSC_RETAIL]);
    // Channels need no provider: then nothing is quoted, and the channels still buy.
    let ok = parse("channels = [\"mouser-retail\", \"jlcpcb-assembly\"]").unwrap();
    assert_eq!(Manifest::parse(&ok.render()).unwrap(), ok);
    for (wrong, said) in [
        (
            "channel = \"lcsc-retail\"\nchannels = [\"lcsc-retail\"]",
            "has both `channel` and `channels`",
        ),
        (
            "channels = [\"lcsc-retail\", \"lcsc-retail\"]",
            "lists \"lcsc-retail\" twice",
        ),
        (
            "channels = [\"farnell-retail\"]",
            "\"farnell-retail\", which is not a supply channel netsmith knows: `jlcpcb-assembly`, `lcsc-retail`, `digikey-retail` or `mouser-retail`",
        ),
        ("channels = []", "names no channel"),
        ("file = \"supply/q.csv\"", "write `provider = \"file\"` beside it"),
        // A credential is the name of an environment variable, and there is no field for one.
        ("channels = [\"digikey-retail\"]\nkey = \"x\"", "unknown field `key`"),
    ] {
        let e = parse(wrong).unwrap_err();
        assert!(e.contains(said), "{wrong}: {e}");
    }
}

#[test]
fn the_first_channel_of_the_list_is_the_stock_the_bom_shows() {
    let mut setup = priced("channels");
    setup.supply = Some(
        "channels = [\"lcsc-retail\", \"jlcpcb-assembly\"]\nprovider = \"file\"\nfile = \"supply/quotes.csv\"",
    );
    let (_root, editor) = open(&setup);
    let bom = bom_of(&editor);
    let r = bom.lines.iter().find(|l| l.kind == RESISTOR).unwrap();
    assert_eq!((r.unit_usd, r.stock), (Some(0.03), Some(9000)));
    assert_eq!(r.supply.as_deref(), Some("file, LCSC retail stock"));
}

#[test]
fn a_supply_file_that_is_wrong_stops_the_project_with_its_line() {
    let mut bad = priced("bad-file");
    bad.quotes = Some("lcsc,channel,stock,date\nC1,warehouse,5,2026-11-01\n");
    let root = TempDir::new("supply-test-bad-file");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("supply")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        format!("[project]\nname = \"own\"\n[supply]\n{FILE_PROVIDER}\n"),
    )
    .unwrap();
    fs::write(root.join("supply/quotes.csv"), bad.quotes.unwrap()).unwrap();
    // The file is read by `supply`, which the new road asks for prices; `catalogs` no longer
    // reads it.
    let e = Project::load(&root).unwrap().supply().err().unwrap();
    assert!(
        e.contains("supply/quotes.csv:2: channel `warehouse`"),
        "{e}"
    );
}
