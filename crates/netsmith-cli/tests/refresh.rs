//! `netsmith catalog refresh` and `catalog age` (ADR 0039), against a fake server that answers
//! from responses saved from the real endpoints. No test reaches the network. A refresh checks the
//! LCSC code of each row of the project's catalogs (page 08: the code is in the row) and writes
//! nothing.

use crate::common;

use netsmith_testkit::TempDir;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::endpoints::{Fake, Reply};
use netsmith_fabricate::refresh::{self};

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

/// A resistor catalog of page 08's format: each row carries its LCSC code, so there is no
/// offers file. The rows are parts the saved responses know, and one with no code.
const CATALOG: &str = "mpn,manufacturer,resistance,package,source,lcsc,lcsc_class\n\
0402WGF3300TCE,UNI-ROYAL,330ohm +/- 1%,0402,\"jlcpcb-api:https://x ; lcsc-api:https://y\",C25104,basic\n\
0402WGF3000TCE,UNI-ROYAL,300ohm +/- 1%,0402,src,C25102,extended\n\
MADE-UP-1K,,1kohm,0402,src,,\n";

/// A project with the catalog `catalogs/<name>.csv` of `text`; the path of the catalog.
fn project(root: &Path, name: &str, text: &str) -> PathBuf {
    write(root, "netsmith.toml", "[project]\nname = \"acme\"\n");
    write(root, &format!("catalogs/{name}.csv"), text)
}

// ---- the command -----------------------------------------------------------------------

fn netsmith(cwd: &Path, fake: &Fake, args: &[&str]) -> std::process::Output {
    let ends = fake.endpoints();
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .current_dir(cwd)
        .env(refresh::LCSC_URL_VAR, &ends.lcsc)
        .env("NETSMITH_CACHE_DIR", cwd.join("cache"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_command_checks_the_projects_catalog_prints_the_summary_and_exits_1_on_a_finding() {
    let root = dir("command");
    let path = project(&root, "acme_res", CATALOG);
    let fake = Fake::fixtures();

    let run = netsmith(&root, &fake, &["catalog", "refresh", "--delay", "0"]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(String::from_utf8_lossy(&run.stderr).contains("acme_res 1/3: C25104"));
    // The command says plainly what it does not do, why, what it does, and what is unchecked.
    for words in [
        "JLCPCB data is not fetched",
        "This is a check of each catalog row's `lcsc` code against LCSC's product record",
        "Nothing is written",
        "LCSC's terms of use have not been read",
        "Official APIs (JLCAPI, the LCSC API)",
        "future work",
        "catalogs/acme_res.csv: 2 offers looked up, 2 verified, 0 conflict, 0 missing, 0 skipped",
    ] {
        assert!(out.contains(words), "{out}\nlacks {words}");
    }
    // Nothing is written, with or without `--dry-run`.
    assert_eq!(fs::read_to_string(&path).unwrap(), CATALOG);

    // A leftover variable for JLCPCB's address is not read: nothing is sent there.
    let jlcpcb = Fake::start(|_| Reply::status(500, "never asked"));
    let again = Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .current_dir(&root)
        .env(
            "NETSMITH_JLCPCB_URL",
            format!("http://127.0.0.1:{}/jlcpcb", jlcpcb.port),
        )
        .env(refresh::LCSC_URL_VAR, fake.endpoints().lcsc)
        .env("NETSMITH_CACHE_DIR", root.join("cache"))
        .args(["catalog", "refresh", "--dry-run", "--delay", "0"])
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(0));
    assert!(jlcpcb.seen().is_empty());
    // An address of JLCPCB's for the LCSC variable stops the run (exit 2), and nothing is sent.
    let refused = Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .current_dir(&root)
        .env(refresh::LCSC_URL_VAR, "https://jlcpcb.com/api/x")
        .args(["catalog", "refresh", "--dry-run", "--no-cache"])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
    let err = String::from_utf8_lossy(&refused.stderr);
    assert!(
        err.contains("does not fetch JLCPCB data") && err.contains("JLCPCB data is not fetched"),
        "{err}"
    );

    // The records no longer agree with the row about the manufacturer's number.
    let other = CATALOG.replace("0402WGF3300TCE", "OTHER");
    fs::write(&path, &other).unwrap();
    let bad = netsmith(&root, &fake, &["catalog", "refresh", "--offline"]);
    // Offline, with what the earlier runs kept (the cache is in the test's directory).
    assert_eq!(
        bad.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
    assert!(
        String::from_utf8_lossy(&bad.stdout).contains("CONFLICT catalogs/acme_res.csv:2 C25104:"),
        "{}",
        String::from_utf8_lossy(&bad.stdout)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), other);

    // An endpoint that refuses stops the run with exit code 2.
    let blocked = Fake::start(|_| Reply::status(403, "no"));
    let stopped = netsmith(
        &root,
        &blocked,
        &["catalog", "refresh", "--no-cache", "--delay", "0"],
    );
    assert_eq!(stopped.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&stopped.stderr).contains("error: LCSC: answered 403"));
}

#[test]
fn the_command_lists_the_rows_whose_price_is_unknown() {
    let root = dir("command-age");
    let fake = Fake::fixtures();
    project(&root, "r", CATALOG);
    let out = netsmith(&root, &fake, &["catalog", "age", "catalogs/r.csv", "--days", "30"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let out = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.contains("catalogs/r.csv:2 C25104: price and stock unknown (no supply provider"),
        "{out}"
    );
    assert!(out.contains("2 have them unknown"), "{out}");
}

fn json(run: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&run.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not one JSON document ({e}): {}",
            String::from_utf8_lossy(&run.stdout)
        )
    })
}

#[test]
fn refresh_prints_one_json_document_with_what_the_text_says_and_the_same_exit_codes() {
    let root = dir("command-json");
    let path = project(&root, "acme_res", CATALOG);
    let fake = Fake::fixtures();

    let dry = netsmith(
        &root,
        &fake,
        &["catalog", "refresh", "--dry-run", "--delay", "0", "--format", "json"],
    );
    assert_eq!(dry.status.code(), Some(0));
    let doc = json(&dry);
    assert_eq!(doc["command"], "catalog refresh");
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["dry_run"], true);
    let file = &doc["files"][0];
    assert_eq!(file["file"], "catalogs/acme_res.csv");
    assert_eq!(file["catalog"], "acme_res");
    // The text's "2 rows looked up, 2 verified, 0 conflict, 0 missing, 0 skipped".
    assert_eq!(
        (file["looked_up"].as_u64(), file["verified"].as_u64()),
        (Some(2), Some(2))
    );
    assert_eq!(
        (file["conflict"].as_u64(), file["missing"].as_u64(), file["skipped"].as_u64()),
        (Some(0), Some(0), Some(0))
    );
    assert_eq!(file["written"], false);

    // A row the records no longer agree with is a finding: exit code 1, `ok` false, and its `why`.
    fs::write(&path, CATALOG.replace("0402WGF3300TCE", "OTHER")).unwrap();
    let bad = netsmith(&root, &fake, &["catalog", "refresh", "--offline", "--format", "json"]);
    assert_eq!(bad.status.code(), Some(1));
    let doc = json(&bad);
    assert_eq!(doc["ok"], false);
    let conflict = doc["files"][0]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["status"] == "conflict")
        .unwrap_or_else(|| panic!("no conflict in {doc}"));
    assert_eq!(conflict["lcsc"], "C25104");
    assert!(conflict["why"].as_str().is_some_and(|w| !w.is_empty()));
}

#[test]
fn age_prints_the_unknown_rows_as_json() {
    let root = dir("command-age-json");
    let fake = Fake::fixtures();
    project(&root, "r", CATALOG);
    let out = netsmith(
        &root,
        &fake,
        &["catalog", "age", "catalogs/r.csv", "--days", "30", "--format", "json"],
    );
    assert_eq!(out.status.code(), Some(0));
    let doc = json(&out);
    assert_eq!((doc["command"].as_str(), doc["ok"].as_bool()), (Some("catalog age"), Some(true)));
    assert_eq!((doc["rows"].as_u64(), doc["days"].as_u64()), (Some(2), Some(30)));
    assert!(doc["old"].as_array().unwrap().is_empty());
    // `r.csv:2 C25104: price and stock unknown (no supply provider ...)`.
    let unknown = &doc["unknown"];
    assert_eq!(unknown.as_array().unwrap().len(), 2);
    assert_eq!(
        (unknown[0]["file"].as_str(), unknown[0]["line"].as_u64(), unknown[0]["lcsc"].as_str()),
        (Some("catalogs/r.csv"), Some(2), Some("C25104"))
    );
    assert!(unknown[0]["why"].as_str().unwrap().starts_with("no supply provider"));
}

#[test]
fn add_prints_the_record_as_json() {
    let root = dir("command-add-json");
    let fake = Fake::fixtures();
    let record = netsmith(
        &root,
        &fake,
        &["catalog", "add", "--lcsc", "C25104", "--no-cache", "--format", "json"],
    );
    assert_eq!(
        record.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&record.stderr)
    );
    let doc = json(&record);
    assert_eq!((doc["command"].as_str(), doc["ok"].as_bool()), (Some("catalog add"), Some(true)));
    assert_eq!(doc["lcsc"], "C25104");
    assert_eq!(doc["mpn"], "0402WGF3300TCE");
    assert_eq!(doc["package"], "0402");
    // With no `--to`, nothing is written.
    assert!(doc["written"].is_null());
}

#[test]
fn the_help_of_the_catalog_commands_names_every_option_and_status() {
    let mut cli = crate::cli_help::model();
    let catalog = cli.find_subcommand_mut("catalog").expect("catalog");
    let mut help = |name: &str| {
        catalog
            .find_subcommand_mut(name)
            .expect(name)
            .render_long_help()
            .to_string()
    };
    let (refresh, age) = (help("refresh"), help("age"));
    for word in [
        "--dry-run",
        "--offline",
        "--only",
        "--lcsc",
        "--delay",
        "--cache-ttl",
        "--no-cache",
        "CONFLICT",
        "MISSING",
        "SKIPPED",
        "ADR 0039",
    ] {
        assert!(
            refresh.contains(word),
            "`catalog refresh --help` lacks `{word}`"
        );
    }
    for word in ["--days", "--only", "[default: 90]"] {
        assert!(age.contains(word), "`catalog age --help` lacks `{word}`");
    }
}

/// A record whose package field says `SOT-23` while its description says SOT323 (issue #1658):
/// the number and the part are made up for the test.
fn sot_323_listed_as_sot_23(_: &common::endpoints::Seen) -> Reply {
    Reply::ok(
        r#"{"code":200,"msg":null,"ok":true,"result":{"productCode":"C99901658","productModel":"TEST-SOT323","brandNameEn":"TEST","encapStandard":"SOT-23","stockNumber":10,"productNameEn":"MOSFET N-CH 60V 115mA SOT323","productIntroEn":"N-Channel 60V 115mA SOT323"}}"#,
    )
}

#[test]
fn add_refuses_a_package_its_description_contradicts_unless_told() {
    let root = dir("command-add-package");
    let fake = Fake::start(sot_323_listed_as_sot_23);
    write(&root, "netsmith.toml", "[project]\nname = \"acme\"\n");
    write(
        &root,
        "src/fet.nsm",
        "part MyFet {\n    pins {\n        .g passive \"G\" \"1\"\n        .s passive \"S\" \"2\"\n        .d passive \"D\" \"3\"\n    }\n    order (.mpn, .manufacturer, .package) from \"my_fet\"\n}\n",
    );
    let header = "mpn,manufacturer,package,source\n";
    let to = write(&root, "catalogs/my_fet.csv", header);
    let args = [
        "catalog", "add", "--lcsc", "C99901658", "--to", "catalogs/my_fet.csv", "--no-cache",
    ];
    // No terminal to ask on: nothing is written, and the message gives both packages.
    let refused = netsmith(&root, &fake, &args);
    assert_eq!(refused.status.code(), Some(1));
    let err = String::from_utf8_lossy(&refused.stderr);
    assert!(
        err.contains("the package is `SOT-23`") && err.contains("`SOT-323`") && err.contains("--accept-package-mismatch"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(&to).unwrap(), header);
    assert!(!root.join("offers/lcsc.csv").exists());
    // Told to: the row is written, and what was accepted is said.
    let mut told: Vec<&str> = args.to_vec();
    told.extend(["--accept-package-mismatch", "--format", "json"]);
    let added = netsmith(&root, &fake, &told);
    assert_eq!(added.status.code(), Some(0), "{}", String::from_utf8_lossy(&added.stdout));
    let doc = json(&added);
    let found = doc["package_check"].as_array().unwrap();
    // One finding for each of the record's two descriptions.
    assert_eq!(found.len(), 2, "{doc}");
    assert!(found.iter().all(|f| f.as_str().unwrap().contains("SOT323")), "{doc}");
    let text = fs::read_to_string(&to).unwrap();
    assert!(text.contains("TEST-SOT323,TEST,SOT-23,"), "{text}");
}
