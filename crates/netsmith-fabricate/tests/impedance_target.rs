//! The impedance a design states for tracks (issue #1007): a design that states none has no
//! target. (std has no `TrackImpedance` or `PairImpedance` on the reset road: the track and pair
//! interfaces wait for the layout spec.)

use netsmith_pipeline::Loader;
use netsmith_pipeline::{Libraries, build_with};
use netsmith_pipeline::BuildPolicy;

const SIX_LAYER: &str = include_str!("../../../examples/six_layer.nsm");

#[test]
fn a_design_with_no_target_has_no_target_lines() {
    let loader = Loader::new();
    let built = build_with(
        "six.nsm",
        SIX_LAYER,
        &loader,
        &BuildPolicy::new(),
        &Libraries::sample(),
    )
    .unwrap_or_else(|e| panic!("{e}"))
    .remove(0);
    assert!(built.design.features.impedance_targets.is_empty());
}

