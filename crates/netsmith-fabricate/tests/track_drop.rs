//! The `track drop` guideline (issue #652): `fab` measures the voltage a power net's routed
//! tracks drop at its current and warns, or stops with strict guidelines, when it is more than
//! 1 % of the rail's voltage.

use netsmith_testkit::TempDir;
use std::fs;

use netsmith_fabricate::fab::{FabOptions, Fabricated, fab_with_options};
use netsmith_pipeline::Libraries;
use netsmith_pipeline::BuildPolicy;

/// 2 A from a 3.3 V supply's header to a load's header, the tracks sized for heat (0.98 mm).
const FEED: &str = "\
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::Header1x2
import std::sources::Rail

board Feed {
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
    }
    .load: Rail {
        .current &= 0A..2A
    }
    .source: Rail {
        .pos.net &= \"3V3\"
        .neg.net &= \"GND\"
        .voltage &= 3.3V
        .current &= -2A..0A
    }
    .supply: Header1x2
    .out: Header1x2
    .supply.p1 ~ .source.pos
    .supply.p2 ~ .source.neg
    .out.p1 ~ .load.pos
    .out.p2 ~ .load.neg
    // One net each: the new road joins nets by `~`, not by a name two rails share.
    .load.pos ~ .source.pos
    .load.neg ~ .source.neg
}
";

const PHYSICAL: &str = "\
import std::pcb::Outline

physical for Feed {
    case {
        .outline: Outline {
            .width &= 80mm
            .height &= 20mm
        }
    }
}
";

/// `fab` of [`FEED`] with the two headers `apart` mm apart.
fn run(name: &str, apart: f64, strict: bool) -> (TempDir, Result<Vec<Fabricated>, String>) {
    let dir = TempDir::unused(&format!("track-drop-{name}"));
    let layout = dir.join("source").join("feed.pcb.toml");
    fs::create_dir_all(layout.parent().unwrap()).unwrap();
    fs::write(
        &layout,
        format!(
            "version = 1\n\n[Feed.parts.supply]\nat = [10.0, 10.0]\n\n[Feed.parts.out]\nat = [{}, 10.0]\n",
            10.0 + apart
        ),
    )
    .unwrap();
    let made = fab_with_options(
        "feed.nsm",
        FEED,
        &netsmith_pipeline::Loader::new().with_physical("feed.nsm", "feed.physical.nsm", PHYSICAL),
        &dir.join("fab"),
        &BuildPolicy::new().with_strict_guidelines(strict),
        &Libraries::standard(),
        None,
        &FabOptions {
            layout: Some(layout),
            ..FabOptions::default()
        },
    );
    (dir, made)
}

#[test]
fn a_short_power_track_has_no_finding() {
    // About 10 mm drops about 0.01 V, 0.3 % of 3.3 V.
    let (_dir, made) = run("near", 10.0, false);
    let made = made.expect("fab succeeds");
    assert!(
        !made[0].notes.contains("track drop"),
        "{}",
        made[0].notes
    );
}
