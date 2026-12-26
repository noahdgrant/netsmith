//! Orders (ADR 0035): `[order.*]` in `netsmith.toml` and `netsmith project order`. The mistakes
//! and the listing and the orders themselves need no KiCad (ADR 0037).

use netsmith_testkit::TempDir;
use std::fs;
use std::path::Path;
use std::process::Command;

use netsmith_fab::KicadCliExe;

const LED: &str = include_str!("../../../examples/led.nsm");
const TWO_BOARDS: &str = include_str!("../../../examples/two_boards.nsm");

/// A project with a board `LedExample` and a system `TwoBoards` of two boards, and the
/// `[order.*]` tables `orders`.
fn project(name: &str, orders: &str) -> TempDir {
    let root = TempDir::new(&format!("order-test-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/led.nsm"), LED).unwrap();
    fs::write(root.join("src/two.nsm"), TWO_BOARDS).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        format!(
            "[project]\nname = \"kit\"\ntop_level = [\"src/led.nsm\", \"src/two.nsm\"]\n{orders}"
        ),
    )
    .unwrap();
    root
}

const ORDERS: &str = "
[order.small.boards]
LedExample = 10
\"TwoBoards/led\" = 3

[order.system.boards]
TwoBoards = 2
";

fn netsmith(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(args)
        .current_dir(cwd)
        .env("KICAD_CLI", "/nonexistent/kicad-cli")
        .output()
        .unwrap()
}

#[test]
fn an_order_without_kicad_is_made_and_its_boards_pass_the_check() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let root = project("nokicad", ORDERS);
    // KICAD_CLI points nowhere, so there is no KiCad: the files and the design rules check
    // are netsmith's own, and nothing has to be allowed.
    let made = netsmith(&root, &["project", "order", "small"]);
    let said = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{said}");
    let dir = root.join("fab/orders/small");
    assert!(dir.join("order.txt").is_file());
    let notes = fs::read_to_string(dir.join("LedExample/fab-notes.txt")).unwrap();
    assert!(notes.contains("design rules check: passed"), "{notes}");
    assert!(dir.join("LedExample/LedExample-gerbers.zip").is_file());
}

#[test]
fn an_order_reuses_the_package_a_plain_fab_made_and_says_how_many_stages_it_ran() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let root = project("reuse", "\n[order.one.boards]\nLedExample = 4\n");
    let fab = netsmith(&root, &["board", "fab", "src/led.nsm"]);
    assert!(fab.status.success(), "{}", String::from_utf8_lossy(&fab.stderr));
    let made = netsmith(&root, &["project", "order", "one"]);
    let said = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{said}");
    assert!(
        said.contains("LedExample: reused the package a plain fab made"),
        "{said}"
    );
    let out = String::from_utf8_lossy(&made.stdout);
    assert!(
        out.contains("reused 1 of 1 boards from a plain fab; 0 stages run"),
        "{out}"
    );
    assert!(root.join("fab/orders/one/LedExample/bom.csv").is_file());

    // A source that changed since is made again, and the count says so. (The pick lock of the
    // old picks goes, so that the parts are picked again for the new supply.)
    fs::remove_file(root.join("src/led.lock.toml")).unwrap();
    fs::write(
        root.join("src/led.nsm"),
        netsmith_testkit::replaced(LED, "5V +/- 5%", "9V +/- 5%"),
    )
    .unwrap();
    let again = netsmith(&root, &["project", "order", "one"]);
    let out = String::from_utf8_lossy(&again.stdout);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    assert!(out.contains("reused 0 of 1 boards from a plain fab; "), "{out}");
    assert!(!out.contains("; 0 stages run"), "{out}");
}

#[test]
fn the_program_refuses_to_order_a_board_of_a_fictional_fabricator() {
    let root = project("fictional", "\n[order.big.boards]\nTenLayerExample = 1\n");
    fs::write(
        root.join("src/ten.nsm"),
        include_str!("../../../examples/ten_layer.nsm"),
    )
    .unwrap();
    let manifest = fs::read_to_string(root.join("netsmith.toml"))
        .unwrap()
        .replace("\"src/two.nsm\"]", "\"src/two.nsm\", \"src/ten.nsm\"]");
    fs::write(root.join("netsmith.toml"), manifest).unwrap();
    let refused = netsmith(&root, &["project", "order", "big"]);
    assert!(!refused.status.success());
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        said.contains(
            "TenLayerExample is made by ACME's `TenLayer`, and ACME is a fictional fabricator"
        ) && said.contains("cannot be ordered"),
        "{said}"
    );
    assert!(!root.join("fab/orders/big").exists());
}

#[test]
fn the_program_lists_the_orders_and_refuses_an_unknown_one() {
    let root = project("cli", ORDERS);
    let listed = netsmith(&root, &["project", "order"]);
    assert!(listed.status.success());
    assert_eq!(
        String::from_utf8_lossy(&listed.stdout),
        "orders in netsmith.toml:\n  small: LedExample x10, TwoBoards/led x3\n  system: TwoBoards x2\n"
    );

    let unknown = netsmith(&root, &["project", "order", "devkit"]);
    assert!(!unknown.status.success());
    let said = String::from_utf8_lossy(&unknown.stderr);
    assert!(
        said.contains("no order `devkit`") && said.contains("the orders are: small, system"),
        "{said}"
    );

    // A board that does not exist is found before KiCad is looked for.
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"kit\"\ntop_level = [\"src/led.nsm\"]\n[order.d.boards]\nOther = 1\n",
    )
    .unwrap();
    let missing = netsmith(&root, &["project", "order", "d"]);
    assert!(!missing.status.success());
    let said = String::from_utf8_lossy(&missing.stderr);
    assert!(
        said.contains("netsmith.toml:5: order `d` names `Other`")
            && said.contains("the boards and panels are: LedExample"),
        "{said}"
    );

    // A manifest mistake stops every command, with its line.
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"kit\"\n[order.d.boards]\nLedExample = 0\n",
    )
    .unwrap();
    let broken = netsmith(&root, &["project", "order"]);
    assert!(!broken.status.success());
    let said = String::from_utf8_lossy(&broken.stderr);
    assert!(
        said.contains("netsmith.toml:4: order `d`") && said.contains("is 0"),
        "{said}"
    );

    let none = project("cli-none", "");
    let listed = netsmith(&none, &["project", "order"]);
    assert!(String::from_utf8_lossy(&listed.stdout).contains("has no orders"));
}

#[test]
fn the_program_makes_an_order_into_the_out_directory() {
    let Some(cli) = KicadCliExe::locate_runnable() else {
        return;
    };
    let _ = cli;
    let root = project("program", ORDERS);
    let out = root.join("elsewhere");
    let run = Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["project", "order", "small", "--out", out.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );
    assert!(run.status.success(), "{stderr}");
    assert!(out.join("orders/small/order.txt").is_file());
    assert!(!root.join("fab").exists());
    assert!(
        stdout.contains("order small: 2 board designs, 13 boards in all")
            && stdout.contains("wrote "),
        "{stdout}"
    );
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
fn the_list_of_orders_is_json_with_what_the_text_lists() {
    let root = project("list-json", ORDERS);
    let run = netsmith(&root, &["project", "order", "--format", "json"]);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let doc = json(&run);
    assert_eq!((doc["command"].as_str(), doc["ok"].as_bool()), (Some("order"), Some(true)));
    let orders = doc["orders"].as_array().unwrap();
    let names: Vec<&str> = orders.iter().map(|o| o["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["small", "system"]);
    // The text's `small: LedExample x10, TwoBoards/led x3`.
    let small: Vec<(&str, u64)> = orders[0]["boards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["name"].as_str().unwrap(), b["quantity"].as_u64().unwrap()))
        .collect();
    assert_eq!(small, [("LedExample", 10), ("TwoBoards/led", 3)]);
    // A project with no order lists none.
    let none = project("list-json-none", "");
    let doc = json(&netsmith(&none, &["project", "order", "--format", "json"]));
    assert_eq!(doc["orders"], serde_json::json!([]));
}

#[test]
fn an_order_that_is_made_is_json_and_one_that_does_not_exist_is_exit_code_two() {
    let missing = project("make-json-missing", ORDERS);
    let run = netsmith(&missing, &["project", "order", "nope", "--format", "json"]);
    assert_eq!(run.status.code(), Some(2));
    assert!(run.stdout.is_empty());

    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let root = project("make-json", ORDERS);
    let made = netsmith(&root, &["project", "order", "small", "--format", "json", "--quiet"]);
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let doc = json(&made);
    assert_eq!((doc["command"].as_str(), doc["ok"].as_bool()), (Some("order"), Some(true)));
    assert_eq!(doc["order"], "small");
    assert!(doc["dir"].as_str().unwrap().ends_with("orders/small"));
    let boards: Vec<(&str, u64)> = doc["boards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["board"].as_str().unwrap(), b["quantity"].as_u64().unwrap()))
        .collect();
    assert_eq!(boards, [("LedExample", 10), ("TwoBoards/led", 3)]);
    // The summary is the text of `order.txt`, and the files are what the order wrote.
    let summary = fs::read_to_string(root.join("fab/orders/small/order.txt")).unwrap();
    assert_eq!(doc["summary"].as_str().unwrap(), summary);
    assert!(doc["files"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().ends_with("order.txt")));
    assert_eq!(doc["reused"], 0);
    assert!(doc["stages_run"].as_u64().unwrap() > 0);
}
