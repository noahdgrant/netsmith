//! Pins left open and pins that must stay open (EP2; 05 4.6, 07 4.1.5, 12 2.2; rows 4, 5 and
//! 6 of design 1.2).

use netsmith_elaborate::Choices;

use crate::common::{BOARDS, board, board_with, mine};

/// EP2's rules of this page.
const RULES: &[&str] = &["05-pin-unjoined", "07-pin-unjoined", "07-no-connect-joined"];

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for (module, name) in BOARDS {
        let (_, done) = board(module, name, &Choices::none());
        assert_eq!(mine(&done, RULES), [], "{name}");
    }
}

/// Page 07's `Probe`, with `extra` in its body.
fn probe(extra: &str) -> String {
    format!(
        "\
import proof::sources::Rail
import src::parts::Ldo9

board Probe {{
    .input: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= \"VIN\" }}
    .u: Ldo9 {{ .package &= \"DFN-8-EP\" }}
    .input ~ .u.vin
    .u.sense ~ .u.vout.pos
{extra}}}
"
    )
}

/// What page 07's `Probe` leaves open as the page writes it: its output, `.u.vout.pos`, which
/// only `.u.sense` (a pin of the same part) is joined to. A power pin must be joined (07's
/// table), and a part's own pins do not join it (07 4.1.5).
const VOUT: &str = "`.u.vout.pos` (OUT, power) is joined to nothing; join it, or mark it unused";

/// `.u.sense`, on `.u.vout.pos`'s net: only the DFN package has it, and `Probe` narrows the
/// package to DFN, so the pin exists and must be joined (07 4.1.3).
const SENSE: &str = "`.u.sense` (SENSE, input) is joined to nothing; join it, or mark it unused";

/// `Probe` as page 07 writes it: `.u.en ~ .u.vin.pos` joins `.u.en`, through the net of the
/// board's rail. Its output and the sense pin joined only to it are left open.
#[test]
fn probe_joins_its_enable_through_the_rail() {
    let (_, done) = board_with(&probe("    .u.en ~ .u.vin.pos\n"), "Probe", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [
            (VOUT.to_string(), "07-pin-unjoined"),
            (SENSE.to_string(), "07-pin-unjoined")
        ]
    );
}

/// A pin some packages lack is not reported while the package is open: it becomes a
/// constraint on the row (design 1.4). `Probe` with no `.package` narrowing.
#[test]
fn a_pin_some_packages_lack_waits_for_the_package() {
    let src = probe("    .u.en ~ .u.vin.pos\n").replace(" { .package &= \"DFN-8-EP\" }", "");
    let (_, done) = board_with(&src, "Probe", &Choices::none());
    assert_eq!(mine(&done, RULES), [(VOUT.to_string(), "07-pin-unjoined")]);
}

/// Row 5 of design 1.2: `Probe` without `.u.en ~ ...`.
#[test]
fn a_part_pin_left_open() {
    let (_, done) = board_with(&probe(""), "Probe", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [
            (VOUT.to_string(), "07-pin-unjoined"),
            (SENSE.to_string(), "07-pin-unjoined"),
            (
                "`.u.en` (EN, input) is joined to nothing; join it, or mark it unused".to_string(),
                "07-pin-unjoined"
            ),
        ]
    );
}

/// `unused .u.en` says it is meant to stay open (05 4.6.3), and `unused .u.vout` says so of
/// every pin of the rail.
#[test]
fn unused_silences_an_open_pin() {
    let (_, done) = board_with(
        &probe("    unused .u.en\n    unused .u.vout\n    unused .u.sense\n"),
        "Probe",
        &Choices::none(),
    );
    assert_eq!(mine(&done, RULES), []);
}

/// Row 6 of design 1.2: `Probe` with `.u.nc ~ .input.neg`.
#[test]
fn a_no_connect_pin_joined() {
    let (_, done) = board_with(
        &probe("    .u.en ~ .u.vin.pos\n    .u.nc ~ .input.neg\n    unused .u.vout .u.sense\n"),
        "Probe",
        &Choices::none(),
    );
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.u.nc` is a no-connect pin and must stay open".to_string(),
            "07-no-connect-joined"
        )]
    );
}

/// Row 4 of design 1.2: a pin of an open generic whose every candidate is a part whose row
/// must be joined (open question 3).
#[test]
fn a_generic_pin_left_open() {
    let src = "\
import src::parts::Zopen

board Open {
    .u: Zopen
}
";
    let (_, done) = board_with(src, "Open", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.u.en` is joined to nothing; join it, mark it unused, or its pin table says whether it may float"
                .to_string(),
            "05-pin-unjoined"
        )]
    );
    // Once the provider is chosen, the pin has its row, and 07's message.
    let (checked, _) = board_with(src, "Open", &Choices::none());
    let provider = crate::common::def(&checked, "src::parts", "Zopen1");
    let choices = Choices::none().with(netsmith_elaborate::ChoiceKey::provider("u"), provider);
    let unit = crate::common::def(&checked, "src::t", "Open");
    let done = netsmith_elaborate::elaborate(&checked, unit, &choices);
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.u.en` (EN, input) is joined to nothing; join it, or mark it unused".to_string(),
            "07-pin-unjoined"
        )]
    );
}

/// A generic one of whose candidates is a module waits for the choice: `BuckConverter`'s
/// rails are not reported on an open buck.
#[test]
fn a_generic_with_a_module_candidate_waits() {
    let src = "\
import proof::regulator::BuckConverter

board Open {
    .reg: BuckConverter
}
";
    let (_, done) = board_with(src, "Open", &Choices::none());
    assert_eq!(mine(&done, RULES), []);
}

/// `may_float` lets a pin that must be joined by its kind stay open, and `must_join` makes
/// a passive pin one that must be joined (07's table).
#[test]
fn may_float_and_must_join_flip_the_kind() {
    let src = "\
part Pad {
    pins {
        .en   input    \"EN\"  \"1\"  may_float
        .ep   passive  \"EP\"  \"2\"  must_join
        .out  output   \"OUT\" \"3\"
    }
    order (.mpn, .package) {
        \"PAD-1\" \"SOT-23\"  source \"invented for netsmith's elaboration tests\"
    }
}

board Pads {
    .u: Pad
}
";
    let (_, done) = board_with(src, "Pads", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.u.ep` (EP, passive) is joined to nothing; join it, or mark it unused".to_string(),
            "07-pin-unjoined"
        )]
    );
}

/// The effective kind is the pin's `.kind` once the design gives it one variant (12 2.2): a
/// passive pin narrowed to `PinKind::Input` must be joined.
#[test]
fn a_narrowed_kind_must_be_joined() {
    let src = "\
part Sda {
    .scl.kind &= PinKind::Input
    pins {
        .scl  passive  \"SCL\"  \"1\"
    }
    order (.mpn, .package) {
        \"SDA-1\" \"SOT-23\"  source \"invented for netsmith's elaboration tests\"
    }
}

board Bus {
    .u: Sda
}
";
    let (_, done) = board_with(src, "Bus", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.u.scl` (SCL, input) is joined to nothing; join it, or mark it unused".to_string(),
            "07-pin-unjoined"
        )]
    );
}
