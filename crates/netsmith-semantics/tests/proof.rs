//! The proof (`docs/spec/proof/*.nsm`), loaded as the dependency `proof` with the fixture
//! catalogs.

use netsmith_semantics::diag::SYNTAX;

use netsmith_semantics::check_fragment;

use crate::common::{check_proof, messages, proof, proof_options};

#[test]
fn the_proof_loads_with_no_syntax_errors() {
    let set = proof();
    let modules: Vec<String> = set.modules.keys().map(|m| m.to_string()).collect();
    assert_eq!(
        modules,
        [
            "proof::bus",
            "proof::env",
            "proof::passive",
            "proof::regulator",
            "proof::sources"
        ]
    );
    let families: Vec<&str> = set.catalogs.iter().map(|c| c.family.as_str()).collect();
    assert_eq!(families, ["capacitor", "inductor", "resistor"]);
    let checked = check_proof();
    let syntax: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.rule == SYNTAX)
        .collect();
    assert!(syntax.is_empty(), "{}", checked.render());
}

#[test]
#[ignore = "until WP15"]
fn the_proof_checks_clean() {
    let checked = check_proof();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

#[test]
fn a_fragment_beside_the_proof_reports_its_syntax_error() {
    let checked = check_fragment(".x = 5V", &proof(), &proof_options());
    assert_eq!(
        messages(&checked),
        ["there is no '='; to say what .x may be write '&=', to say what it is write '=='"]
    );
    assert!(!checked.is_ok());
    assert!(
        checked.render().starts_with("<fragment>:1:4: error: there is no '='"),
        "{}",
        checked.render()
    );
}
