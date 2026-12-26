//! The catalog commands on the reset road (`--reset`, switch plan 2.7): they read std's
//! catalogs and a project's in page 08's format, and `catalog add --reset` writes a row with its
//! code inline, checked against its part. No test reaches the network.

use crate::common;

use netsmith_testkit::TempDir;
use std::fs;
use std::path::Path;
use std::process::Command;

use common::endpoints::{Fake, Reply, Seen};
use netsmith_fabricate::refresh;

fn netsmith(cwd: &Path, fake: Option<&Fake>, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_netsmith"));
    command
        .current_dir(cwd)
        .env("NETSMITH_CACHE_DIR", cwd.join(".cache"))
        .args(args);
    if let Some(fake) = fake {
        command.env(refresh::LCSC_URL_VAR, fake.endpoints().lcsc);
    }
    command.output().unwrap()
}

fn repository() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn json(run: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&run.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        )
    })
}

#[test]
fn catalog_check_measures_std_rows() {
    let run = netsmith(repository(), None, &["catalog", "check", "--format", "json"]);
    assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
    let doc = json(&run);
    assert_eq!(doc["ok"], true);
    assert!(doc["measured"].as_u64().unwrap() > 300, "{doc}");
    assert!(doc["no_footprint"].as_array().unwrap().is_empty(), "{doc}");
}

#[test]
fn catalog_refresh_and_age_reset_read_std_and_refuse_the_old_format() {
    let root = repository();
    let age = netsmith(
        root,
        None,
        &["catalog", "age", "--reset", "--only", "led", "--format", "json"],
    );
    assert_eq!(age.status.code(), Some(0), "{}", String::from_utf8_lossy(&age.stderr));
    let doc = json(&age);
    assert!(doc["rows"].as_u64().unwrap() > 0);
    assert!(
        doc["unknown"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["file"] == "std/catalogs/led.csv"),
        "{doc}"
    );
    // A catalog of the old format, whose `notes` and prices follow `source`, is refused.
    let dir = TempDir::new("catalog-refresh-old-format");
    fs::write(
        dir.path().join("led.csv"),
        "mpn,package,price,stock,date,checked,source,notes\nX1,0603,0.01,5,2026-11-01,,s,n\n",
    )
    .unwrap();
    let old = netsmith(
        dir.path(),
        None,
        &["catalog", "refresh", "--reset", "--offline", "led.csv"],
    );
    assert_eq!(old.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&old.stderr).contains("`notes` follows `source`"),
        "{}",
        String::from_utf8_lossy(&old.stderr)
    );
}

#[test]
fn catalog_add_reset_writes_the_code_in_the_row_of_a_projects_family() {
    let dir = TempDir::new("catalog-add-reset");
    let root = dir.path();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"leds\"\ntop_level = [\"src/leds.nsm\"]\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/leds.nsm"),
        "part MyLed {\n    pins {\n        .a passive \"A\" \"1\"\n        .k passive \"K\" \"2\"\n    }\n    order (.mpn, .manufacturer, .package) from \"my_led\"\n}\n",
    )
    .unwrap();
    let fake = Fake::start(|_: &Seen| {
        Reply::ok(r#"{"code":200,"msg":null,"ok":true,"result":{"productCode":"C2286","productModel":"KT-0603R","brandNameEn":"Hubei KENTO Elec","encapStandard":"0603","stockNumber":10}}"#)
    });
    let run = netsmith(
        root,
        Some(&fake),
        &[
            "catalog", "add", "--reset", "--lcsc", "C2286", "--to", "catalogs/my_led.csv",
            "--no-cache", "--format", "json",
        ],
    );
    assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
    let doc = json(&run);
    assert_eq!(doc["written"]["line"], 2);
    assert!(doc["offer"].is_null(), "no offers file: {doc}");
    let text = fs::read_to_string(root.join("catalogs/my_led.csv")).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("mpn,manufacturer,package,source,lcsc,lcsc_class")
    );
    assert!(lines.next().unwrap().ends_with(",C2286,"), "{text}");
    assert!(!root.join("offers").exists());
    // The same code again is refused, and the file keeps its bytes.
    let again = netsmith(
        root,
        Some(&fake),
        &["catalog", "add", "--reset", "--lcsc", "C2286", "--to", "catalogs/my_led.csv", "--no-cache"],
    );
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(fs::read_to_string(root.join("catalogs/my_led.csv")).unwrap(), text);
}
