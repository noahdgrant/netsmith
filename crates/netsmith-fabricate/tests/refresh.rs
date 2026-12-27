//! `netsmith catalog refresh` and `catalog age` (ADR 0039), against a fake server that answers
//! from responses saved from the real endpoints. No test reaches the network. A refresh checks
//! the LCSC code of each catalog row (page 08: the code is in the row) against LCSC's record and
//! writes nothing.

use crate::common;

use netsmith_testkit::TempDir;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::endpoints::{Fake, Reply, Seen, fixture_reply};
use netsmith_core::csv::parse_csv;
use netsmith_fabricate::refresh::{
    self, Options, Report, Status, Target, render_age, resolve_catalog_targets, rows,
};
use netsmith_pipeline::supply::Supply;

/// 2026-11-02 12:00 UTC.
const NOW: u64 = 1_793_620_800;
const TODAY: &str = "2026-11-02";

/// std's catalogs in the repository.
const STD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/catalogs");

/// An empty directory of its own.
fn dir(name: &str) -> TempDir {
    TempDir::new(&format!("refresh-test-{name}"))
}

fn write(root: &Path, file: &str, text: &str) -> PathBuf {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

fn options(fake: &Fake, cache: Option<&Path>) -> Options {
    Options {
        network: fake.network(cache, NOW),
        ..Options::default()
    }
}

fn quiet(_: &str) {}

/// The cells of a file, by row, each row by column name.
fn rows(text: &str) -> Vec<BTreeMap<String, String>> {
    let records = parse_csv(text).unwrap();
    let (_, header) = &records[0];
    records[1..]
        .iter()
        .map(|(_, f)| header.iter().cloned().zip(f.iter().cloned()).collect())
        .collect()
}

const HEADER: &str = "mpn,manufacturer,resistance,package,source,lcsc,lcsc_class\n";

/// A resistor catalog with rows for parts the saved responses know, and a row with no code.
fn small_catalog() -> String {
    let mut text = String::from(HEADER);
    text.push_str("0402WGF3300TCE,UNI-ROYAL,330ohm +/- 1%,0402,\"jlcpcb-api:https://x ; lcsc-api:https://y\",C25104,basic\n");
    text.push_str("0402WGF3000TCE,UNI-ROYAL,300ohm +/- 1%,0402,src,C25102,extended\n");
    // A made-up row has no code: nothing to look up.
    text.push_str("MADE-UP-1K,,1kohm,0402,src,,\n");
    text
}

/// Write the catalog `catalogs/<name>.csv` of `root`; its path.
fn project(root: &Path, name: &str, text: &str) -> PathBuf {
    write(root, &format!("catalogs/{name}.csv"), text)
}

/// The catalogs of `root`.
fn target(root: &Path) -> Vec<Target> {
    resolve_catalog_targets(root, &[PathBuf::from("catalogs")]).unwrap()
}

fn run(targets: &[Target], options: &Options, say: &dyn Fn(&str)) -> Result<Report, String> {
    rows::refresh(targets, options, say)
}

#[test]
fn a_refresh_verifies_each_code_and_writes_no_byte() {
    let root = dir("verify");
    let path = project(&root, "resistor", &small_catalog());
    let fake = Fake::fixtures();
    let report = run(&target(&root), &options(&fake, None), &quiet).unwrap();
    let file = &report.files[0];
    assert_eq!(file.file, "catalogs/resistor.csv");
    assert_eq!(file.rows.len(), 2);
    assert!(!file.written);
    for row in &file.rows {
        assert_eq!(row.status, Status::Verified, "{}", row.lcsc);
        assert!(row.changes.is_empty());
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), small_catalog());
    assert!(rows::render_summary(&report).starts_with(rows::NOTICE));
}

/// LCSC's answer for C25104 with `stockNumber` set to `stock` (none if `None`).
fn with_lcsc_stock(stock: Option<u64>) -> Fake {
    Fake::start(move |r: &Seen| {
        let mut json: serde_json::Value = serde_json::from_str(&fixture_reply(r).body).unwrap();
        if let Some(record) = json["result"].as_object_mut() {
            match stock {
                Some(n) => record.insert("stockNumber".to_string(), n.into()),
                None => record.remove("stockNumber"),
            };
        }
        Reply::ok(json.to_string())
    })
}

#[test]
fn lcsc_listing_no_stock_is_said_as_a_note_and_the_row_is_as_it_was() {
    let root = dir("sold-out");
    let path = project(&root, "resistor", &small_catalog());
    let fake = with_lcsc_stock(Some(0));
    let mut opts = options(&fake, None);
    opts.lcsc = vec!["C25104".to_string()];
    let report = run(&target(&root), &opts, &quiet).unwrap();
    let row = &report.files[0].rows[0];
    assert_eq!(row.status, Status::Verified);
    assert_eq!(
        row.notes,
        ["LCSC lists stock 0: the row is not changed; check JLCPCB's parts page by hand"]
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), small_catalog());
}

// ---- the network -----------------------------------------------------------------------

#[test]
fn requests_are_one_at_a_time_with_a_pause_and_say_what_they_are() {
    let root = dir("polite");
    project(&root, "resistor", &small_catalog());
    let fake = Fake::fixtures();
    let mut opts = options(&fake, None);
    opts.network.delay = Duration::from_millis(40);
    run(&target(&root), &opts, &quiet).unwrap();
    let seen = fake.seen();
    assert_eq!(seen.len(), 2, "one LCSC request for each of two parts");
    for s in &seen {
        assert!(
            s.user_agent.starts_with("netsmith-catalog-refresh/"),
            "{}",
            s.user_agent
        );
        assert!(s.user_agent.contains("one request at a time"));
    }
    for pair in seen.windows(2) {
        assert!(
            pair[1].at.duration_since(pair[0].at) >= Duration::from_millis(35),
            "two requests {:?} apart",
            pair[1].at.duration_since(pair[0].at)
        );
    }
    assert_eq!(seen[0].method, "GET");
    assert_eq!(seen[0].target, "/lcsc?productCode=C25104");
    assert_eq!(seen[1].target, "/lcsc?productCode=C25102");
}

#[test]
fn a_cache_answers_again_within_its_time_and_not_after() {
    let root = dir("cache");
    project(&root, "resistor", &small_catalog());
    let cache = root.join("cache");
    let fake = Fake::fixtures();
    let mut opts = options(&fake, Some(&cache));
    run(&target(&root), &opts, &quiet).unwrap();
    assert_eq!(fake.seen().len(), 2);

    let again = run(&target(&root), &opts, &quiet).unwrap();
    assert_eq!(fake.seen().len(), 2, "the second run asked nothing");
    assert_eq!(again.requests, 0);

    // A day and a minute later the kept answers are too old.
    opts.network.now = Some(NOW + 24 * 3600 + 60);
    run(&target(&root), &opts, &quiet).unwrap();
    assert_eq!(fake.seen().len(), 4);
}

#[test]
fn offline_uses_the_cache_whatever_its_age_and_skips_the_rest() {
    let root = dir("offline");
    project(&root, "resistor", &small_catalog());
    let cache = root.join("cache");
    let fake = Fake::fixtures();
    // Fill the cache for C25104 only.
    let mut opts = options(&fake, Some(&cache));
    opts.lcsc = vec!["C25104".to_string()];
    run(&target(&root), &opts, &quiet).unwrap();
    let asked = fake.seen().len();

    // A month later, offline.
    let mut opts = options(&fake, Some(&cache));
    opts.network.offline = true;
    opts.network.now = Some(NOW + 30 * 86_400);
    let report = run(&target(&root), &opts, &quiet).unwrap();
    assert_eq!(fake.seen().len(), asked, "offline asks nothing");
    let looked = &report.files[0].rows;
    assert_eq!(looked[0].status, Status::Verified);
    assert_eq!(
        looked[1].status,
        Status::Skipped("offline and not in the cache".to_string())
    );
}

#[test]
fn a_busy_server_is_asked_again_after_a_wait_and_given_up_on_after_a_few_tries() {
    let root = dir("retry");
    project(&root, "resistor", &small_catalog());
    let count = std::sync::atomic::AtomicU32::new(0);
    let fake = Fake::start(move |r: &Seen| {
        // The first two requests of the run are told to wait.
        match count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
            0 => Reply::status(503, "busy"),
            1 => Reply {
                headers: vec![("Retry-After".to_string(), "0".to_string())],
                ..Reply::status(429, "slow down")
            },
            _ => fixture_reply(r),
        }
    });
    let mut opts = options(&fake, None);
    opts.lcsc = vec!["C25104".to_string()];
    let report = run(&target(&root), &opts, &quiet).unwrap();
    assert_eq!(report.files[0].rows[0].status, Status::Verified);
    assert_eq!(fake.seen().len(), 3, "503, 429, then LCSC answered");

    let always = Fake::start(|_| Reply::status(503, "busy"));
    let mut opts = options(&always, None);
    opts.lcsc = vec!["C25104".to_string()];
    let e = run(&target(&root), &opts, &quiet).unwrap_err();
    assert!(
        e.contains("LCSC: answered 503; gave up on C25104 after 3 tries"),
        "{e}"
    );
    assert_eq!(always.seen().len(), 3);
}

#[test]
fn a_refusal_or_a_changed_endpoint_stops_the_run_with_a_message() {
    let root = dir("blocked");
    project(&root, "resistor", &small_catalog());
    let check = |fake: Fake, expect: &[&str]| {
        let e = run(&target(&root), &options(&fake, None), &quiet).unwrap_err();
        for part in expect {
            assert!(e.contains(part), "{e}\nlacks {part}");
        }
    };
    // Blocked: no retry.
    let blocked = Fake::start(|_| Reply::status(403, "Forbidden"));
    let e = run(&target(&root), &options(&blocked, None), &quiet).unwrap_err();
    assert!(
        e.contains("answered 403: it refuses this client or the endpoint has moved"),
        "{e}"
    );
    assert_eq!(blocked.seen().len(), 1);
    // A web page instead of JSON (a captcha).
    check(
        Fake::start(|_| Reply::ok("<html><body>Please verify you are human</body></html>")),
        &["answered a web page, not JSON", "<html><body>Please verify"],
    );
    // JSON of another shape.
    check(
        Fake::start(|_| Reply::ok(r#"{"code":200,"data":{"results":[]}}"#)),
        &["`result`", "may have changed or may be blocking this client", "ADR 0039"],
    );
    // The first part answered, the second in a new shape.
    check(
        Fake::start(|r: &Seen| {
            if r.lcsc() == "C25102" {
                Reply::ok(r#"{"code":200,"result":{"productCode":"C25102"}}"#)
            } else {
                fixture_reply(r)
            }
        }),
        &["`productModel`"],
    );
}

#[test]
fn an_lcsc_code_that_is_not_one_is_refused_and_never_sent() {
    let root = dir("badnumber");
    project(
        &root,
        "resistor",
        &format!("{HEADER}X,,1ohm,0402,s,../../etc,basic\n"),
    );
    let fake = Fake::fixtures();
    let e = run(&target(&root), &options(&fake, None), &quiet).unwrap_err();
    assert_eq!(e, "`../../etc` is not an LCSC part number like C25104");
    assert!(fake.seen().is_empty());
}

#[test]
fn only_get_lcsc_product_code_is_ever_requested_never_a_jlcpcb_host_or_an_api_path() {
    // The fake server stands for every host: it records the method, path and query it is asked.
    // A refresh of every row of std's catalogs asks it nothing else.
    let targets = resolve_catalog_targets(Path::new(STD), &[PathBuf::from(".")]).unwrap();
    let fake = echo_of(&targets);
    let report = run(&targets, &options(&fake, None), &quiet).unwrap();
    let asked: usize = report.files.iter().map(|f| f.rows.len()).sum();
    let seen = fake.seen();
    assert!(
        asked > 300 && seen.len() == asked,
        "{asked} rows, {} requests",
        seen.len()
    );
    assert!(!report.has_findings(), "{}", rows::render_summary(&report));
    for s in &seen {
        assert_eq!(s.method, "GET", "{s:?}");
        assert_eq!(s.path(), "/lcsc", "{s:?}");
        assert!(s.target.starts_with("/lcsc?productCode=C"), "{s:?}");
        assert!(!s.target.contains("/api") && !s.target.to_lowercase().contains("jlcpcb"));
        assert!(s.body.is_empty(), "{s:?}");
    }
    // The saved responses are LCSC's only: no response of JLCPCB's endpoint is kept to be served.
    for entry in fs::read_dir(common::endpoints::fixtures_dir()).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        assert!(name == "README.md" || name.starts_with("lcsc-"), "{name}");
    }
}

#[test]
fn an_endpoint_at_a_jlcpcb_host_or_under_api_is_refused_before_anything_is_sent() {
    let root = dir("refused-endpoint");
    project(&root, "resistor", &small_catalog());
    let fake = Fake::fixtures();
    for url in [
        "https://jlcpcb.com/parts/list",
        "https://www.JLCPCB.com/parts",
        "https://wmsc.lcsc.com/api/wm/product/detail",
        &format!("http://127.0.0.1:{}/api/product", fake.port),
    ] {
        let mut opts = options(&fake, None);
        opts.network.endpoints.lcsc = url.to_string();
        let e = run(&target(&root), &opts, &quiet).unwrap_err();
        assert!(
            e.contains(url)
                && (e.contains("does not fetch JLCPCB data") || e.contains("is under /api")),
            "{e}"
        );
    }
    assert!(fake.seen().is_empty(), "{:?}", fake.seen());
    // What the command asks by default is allowed.
    assert!(refresh::check_endpoint("https://wmsc.lcsc.com/ftps/wm/product/detail").is_ok());
    assert!(refresh::check_endpoint(&refresh::Endpoints::live().lcsc).is_ok());
}

/// Responses made from the files themselves: each row's code is listed with its `mpn` and its
/// `package`.
fn echo_of(targets: &[Target]) -> Fake {
    let mut parts: BTreeMap<String, (String, String)> = BTreeMap::new();
    for t in targets {
        for row in rows(&fs::read_to_string(&t.path).unwrap()) {
            if let Some(code) = row.get("lcsc").filter(|c| !c.is_empty()) {
                parts.insert(
                    code.clone(),
                    (row["mpn"].clone(), row.get("package").cloned().unwrap_or_default()),
                );
            }
        }
    }
    Fake::start(move |r: &Seen| {
        let code = r.lcsc();
        let Some((mpn, package)) = parts.get(&code) else {
            return fixture_reply(r);
        };
        Reply::ok(
            serde_json::json!({"code": 200, "msg": null, "ok": true, "result": {
                "productCode": code, "productModel": mpn, "encapStandard": package,
                "stockNumber": 1000,
            }})
            .to_string(),
        )
    })
}

#[test]
fn with_no_argument_outside_a_project_and_the_repository_there_is_nothing_to_act_on() {
    let root = dir("nothing");
    let e = resolve_catalog_targets(&root, &[]).unwrap_err();
    assert!(
        e.contains("has no catalog files") && e.contains("std/catalogs/"),
        "{e}"
    );
    let e = resolve_catalog_targets(&root, &[PathBuf::from("nope.csv")]).unwrap_err();
    assert!(e.contains("no such file or directory"), "{e}");
}

// ---- age -------------------------------------------------------------------------------

#[test]
fn a_provider_answer_ages_a_row() {
    let root = dir("age-provider");
    project(
        &root,
        "r",
        "mpn,source,lcsc\nZZ-1,s,C900001\nZZ-2,s,C900002\nZZ-3,s,C900003\n",
    );
    let quotes = "lcsc,channel,stock,price_breaks,date\n\
                  C900001,jlcpcb-assembly,50,1:0.01,2026-11-01\n\
                  C900002,jlcpcb-assembly,,,2026-06-01\n";
    let supply = Supply::none().with_provider(Box::new(
        netsmith_pipeline::supply::FileProvider::parse("quotes.csv", quotes).unwrap(),
    ));
    let report = rows::age(&target(&root), &[], 90, TODAY, &supply).unwrap();
    let old: Vec<(&str, Option<i64>)> = report
        .old
        .iter()
        .map(|a| (a.lcsc.as_str(), a.days))
        .collect();
    assert_eq!(old, [("C900002", Some(154))]);
    assert_eq!(report.unknown.len(), 1);
    assert_eq!(report.unknown[0].lcsc, "C900003");
    assert_eq!(
        report.unknown[0].unknown.as_deref(),
        Some("file does not list the part")
    );
}

#[test]
fn the_standard_catalogs_ship_no_price_so_without_a_provider_every_row_is_unknown_not_old() {
    let targets = resolve_catalog_targets(Path::new(STD), &[PathBuf::from(".")]).unwrap();
    let report = rows::age(&targets, &[], u32::MAX, TODAY, &Supply::none()).unwrap();
    assert!(report.rows > 300);
    assert!(report.old.is_empty(), "{:?}", report.old);
    assert_eq!(report.unknown.len(), report.rows);
    assert!(!render_age(&report).contains("undated"));
}
