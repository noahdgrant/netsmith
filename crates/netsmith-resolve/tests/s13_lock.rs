//! P10: the lock (13 4.6; 07b 4.2.4; 08 4.4.2; design 4.5). It records the providers, the rows
//! and the pins a build chose, by manufacturer and `.mpn` and by path; the next build tries
//! each first and keeps it while the design holds with it. A locked choice the build no longer
//! keeps is a note (`13-lock-moved`), an error with `locked: true`. The lock's TOML has sorted
//! keys and reads back to the same lock and the same bytes.
//!
//! Awaiting the owner's review: the notes' words (``the lock's GONE-1 for `.led` no longer
//! fits; picked KT-0603R``, ``the lock's pin `.u.p9` for `.a` is no longer allowed; put it on
//! `.u.p0` ``) and the lock's format (the tool's, 13 5).

use std::collections::BTreeMap;

use netsmith_resolve::messages::LOCK_MOVED;
use netsmith_resolve::model::{BoardLock, LockedFootprint, LockedPick, SourceLock};
use netsmith_resolve::{Project, Resolved, read_lock, resolve, write_lock};
use netsmith_semantics::Severity;

use crate::common::{check_fixtures, def, mine, project, with};

/// A lock with every kind of entry and keys that need quoting.
fn sample() -> SourceLock {
    let board = BoardLock {
        providers: BTreeMap::from([
            ("reg".to_string(), "proof::regulator::Buck".to_string()),
            ("reg<Ic>".to_string(), "src::parts::Zbuck".to_string()),
        ]),
        picks: BTreeMap::from([
            (
                "led".to_string(),
                LockedPick {
                    manufacturer: Some("Hubei KENTO Elec".to_string()),
                    mpn: "KT-0603R".to_string(),
                    count: None,
                    held: Some("the \"red\" one the case's window needs".to_string()),
                },
            ),
            (
                "reg.output_cap".to_string(),
                LockedPick {
                    manufacturer: None,
                    mpn: "CL10A226MQ8NRNC".to_string(),
                    count: Some(2),
                    held: None,
                },
            ),
        ]),
        pins: BTreeMap::from([("mcu.twim0.sda".to_string(), "mcu.p00".to_string())]),
        designators: BTreeMap::from([
            ("led".to_string(), "D1".to_string()),
            ("reg.output_cap[1]".to_string(), "C3".to_string()),
        ]),
        footprints: BTreeMap::from([(
            "led".to_string(),
            LockedFootprint {
                footprint: "LED_SMD:LED_0603_1608Metric".to_string(),
                hash: "2a500898dd78be5f".to_string(),
            },
        )]),
    };
    SourceLock {
        boards: BTreeMap::from([
            ("BuckOpen".to_string(), board),
            ("Empty".to_string(), BoardLock::default()),
        ]),
    }
}

#[test]
fn the_lock_round_trips_through_toml_byte_for_byte() {
    let lock = sample();
    let text = write_lock(&lock);
    assert_eq!(
        text,
        r#"[BuckOpen.designators]
led = "D1"
"reg.output_cap[1]" = "C3"

[BuckOpen.footprints]
led = { footprint = "LED_SMD:LED_0603_1608Metric", hash = "2a500898dd78be5f" }

[BuckOpen.picks]
led = { held = "the \"red\" one the case's window needs", manufacturer = "Hubei KENTO Elec", mpn = "KT-0603R" }
"reg.output_cap" = { count = 2, mpn = "CL10A226MQ8NRNC" }

[BuckOpen.pins]
"mcu.twim0.sda" = "mcu.p00"

[BuckOpen.providers]
reg = "proof::regulator::Buck"
"reg<Ic>" = "src::parts::Zbuck"

[Empty]
"#
    );
    let back = read_lock(&text).unwrap();
    assert_eq!(back, lock);
    assert_eq!(write_lock(&back), text);
}

#[test]
fn an_empty_lock_is_empty_text() {
    assert_eq!(write_lock(&SourceLock::default()), "");
    assert_eq!(read_lock("").unwrap(), SourceLock::default());
}

#[test]
fn a_lock_that_is_not_one_says_why() {
    assert!(read_lock("[A\n").unwrap_err().starts_with("the lock is not TOML: "));
    assert_eq!(
        read_lock("[A.picks]\nled = { count = 1 }\n").unwrap_err(),
        "the lock's `A.picks.led` has no `mpn`"
    );
    assert_eq!(
        read_lock("[A.footprints]\nr1 = { footprint = \"L:R\" }\n").unwrap_err(),
        "the lock's `A.footprints.r1` has no `hash`"
    );
    assert_eq!(
        read_lock("[A.rows]\n").unwrap_err(),
        "the lock's `A.rows` is not a section of a board"
    );
}

/// Resolves page 08's `Indicator` (`fx::boards::indicator_led`) with `lock`.
fn indicator(lock: Option<&BoardLock>, locked: bool) -> Resolved {
    let checked = check_fixtures();
    let unit = def(&checked, "fx::boards::indicator_led", "Indicator");
    let p = Project {
        lock,
        locked,
        ..project(&checked)
    };
    resolve(&p, unit)
}

fn lock_led(mpn: &str, manufacturer: Option<&str>) -> BoardLock {
    BoardLock {
        picks: BTreeMap::from([(
            "led".to_string(),
            LockedPick {
                manufacturer: manufacturer.map(str::to_string),
                mpn: mpn.to_string(),
                count: None,
                held: Some("kept by hand".to_string()),
            },
        )]),
        ..BoardLock::default()
    }
}

#[test]
fn a_build_records_its_rows_by_manufacturer_and_mpn() {
    let done = indicator(None, false);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let led = &done.lock.picks["led"];
    assert_eq!(
        (led.manufacturer.as_deref(), led.mpn.as_str(), led.count, &led.held),
        (Some("Hubei KENTO Elec"), "KT-0603R", None, &None)
    );
    assert!(done.lock.picks.contains_key("r1"), "{:?}", done.lock);
    assert!(done.lock.providers.is_empty());
}

#[test]
fn a_locked_row_is_kept_with_its_reason() {
    let lock = lock_led("XL-1608SURC-06", Some("XINGLIGHT"));
    let done = indicator(Some(&lock), false);
    assert_eq!(mine(&done, &[LOCK_MOVED]), vec![]);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let led = &done.lock.picks["led"];
    assert_eq!(led.mpn, "XL-1608SURC-06");
    assert_eq!(led.held.as_deref(), Some("kept by hand"));
}

#[test]
fn a_locked_row_that_is_gone_is_picked_again_with_a_note() {
    let lock = lock_led("GONE-1", None);
    let done = indicator(Some(&lock), false);
    let note = "the lock's GONE-1 for `.led` no longer fits; picked KT-0603R".to_string();
    assert_eq!(mine(&done, &[LOCK_MOVED]), vec![(note.clone(), LOCK_MOVED)]);
    let d = done.diagnostics.iter().find(|d| d.rule == LOCK_MOVED).unwrap();
    assert_eq!(d.severity, Severity::Note);
    assert_eq!(done.lock.picks["led"].mpn, "KT-0603R");
    assert_eq!(done.lock.picks["led"].held, None);
    // `locked: true` makes it an error.
    let done = indicator(Some(&lock), true);
    let d = done.diagnostics.iter().find(|d| d.rule == LOCK_MOVED).unwrap();
    assert_eq!((d.message.clone(), d.severity), (note, Severity::Error));
}

/// Two lines from Zfour's pool of four.
const TWO: &str = r#"
import fx::parts::Zfour
import proof::sources::Rail

board T {
    .s: Rail { .voltage &= 3.3V }
    .u: Zfour
    .s ~ .u.vdd
    .a: .u.gpio
    .b: .u.gpio
}
"#;

fn two(lock: Option<&BoardLock>) -> Resolved {
    let checked = with(TWO);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "fx::t", "T");
    let p = Project {
        lock,
        ..project(&checked)
    };
    resolve(&p, unit)
}

fn lock_pin(line: &str, pin: &str) -> BoardLock {
    BoardLock {
        pins: BTreeMap::from([(line.to_string(), pin.to_string())]),
        ..BoardLock::default()
    }
}

#[test]
fn a_build_records_its_pins_and_keeps_a_locked_one() {
    let done = two(None);
    assert_eq!(
        done.lock.pins,
        BTreeMap::from([
            ("a".to_string(), "u.p0".to_string()),
            ("b".to_string(), "u.p1".to_string()),
        ])
    );
    let lock = lock_pin("a", "u.p3");
    let done = two(Some(&lock));
    assert_eq!(mine(&done, &[LOCK_MOVED]), vec![]);
    assert_eq!(
        done.lock.pins,
        BTreeMap::from([
            ("a".to_string(), "u.p3".to_string()),
            ("b".to_string(), "u.p0".to_string()),
        ])
    );
}

#[test]
fn a_locked_pin_that_is_gone_is_placed_again_with_a_note() {
    let lock = lock_pin("a", "u.p9");
    let done = two(Some(&lock));
    assert_eq!(
        mine(&done, &[LOCK_MOVED]),
        vec![(
            "the lock's pin `.u.p9` for `.a` is no longer allowed; put it on `.u.p0`".to_string(),
            LOCK_MOVED
        )]
    );
    assert_eq!(done.lock.pins["a"], "u.p0");
}

#[test]
fn the_designators_read_as_the_old_lock_writes_them_and_write_back_bare() {
    // The old lock's `[unit.designators]`, every key quoted (`examples/led.lock.toml`).
    let old = "[LedExample.designators]\n\"led\" = \"D1\"\n\"power_in\" = \"J1\"\n\"r1\" = \"R1\"\n";
    let lock = read_lock(old).unwrap();
    let board = &lock.boards["LedExample"];
    assert_eq!(
        board.designators,
        BTreeMap::from([
            ("led".to_string(), "D1".to_string()),
            ("power_in".to_string(), "J1".to_string()),
            ("r1".to_string(), "R1".to_string()),
        ])
    );
    assert!(board.picks.is_empty() && board.pins.is_empty() && board.providers.is_empty());
    let text = write_lock(&lock);
    assert_eq!(
        text,
        "[LedExample.designators]\nled = \"D1\"\npower_in = \"J1\"\nr1 = \"R1\"\n"
    );
    assert_eq!(read_lock(&text).unwrap(), lock);
    assert_eq!(
        read_lock("[A.designators]\nled = 1\n").unwrap_err(),
        "the lock's `A.designators.led` is not a text"
    );
}

#[test]
fn a_build_keeps_the_designators_of_its_lock() {
    let done = indicator(None, false);
    assert!(done.lock.designators.is_empty(), "{:?}", done.lock);
    let lock = BoardLock {
        designators: BTreeMap::from([
            ("led".to_string(), "D7".to_string()),
            ("gone".to_string(), "R9".to_string()),
        ]),
        ..BoardLock::default()
    };
    let done = indicator(Some(&lock), false);
    assert_eq!(mine(&done, &[LOCK_MOVED]), vec![]);
    assert_eq!(done.lock.designators, lock.designators);
}
