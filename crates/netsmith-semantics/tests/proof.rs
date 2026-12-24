//! The proof (`docs/spec/proof/*.nsm`), loaded as the dependency `proof` with the fixture
//! catalogs.

use netsmith_semantics::diag::SYNTAX;

use netsmith_semantics::ir::{Origin, PinKind, Program};
use netsmith_semantics::{check_fragment, ids::DefId, print};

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
fn the_proof_checks_clean() {
    let checked = check_proof();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

/// The definition of the proof's module `module` named `name`.
fn def_of(p: &Program, module: &str, name: &str) -> DefId {
    let module = netsmith_semantics::source::ModulePath::parse(module);
    p.def_named(&module, name)
        .unwrap_or_else(|| panic!("no {name} in {module}"))
}

/// The facts of design section 5 that the checked proof holds.
#[test]
fn the_proof_lowers_as_the_design_says() {
    let checked = check_proof();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;

    // `CatalogCapacitor` provides `Part` without saying so, and has its members, as the
    // generic `Capacitor` it provides has them (page 06 4.3).
    let capacitor = def_of(p, "proof::passive", "CatalogCapacitor");
    let part = def_of(p, "proof::env", "Part");
    assert!(p.def(capacitor).provides.contains(&part));
    let printed = print::def(p, capacitor);
    for m in ["temp_min", "temp_max", "qualification"] {
        let id = p.def(capacitor).member_named(m).unwrap_or_else(|| panic!("no .{m}"));
        assert_eq!(
            p.def(capacitor).inherited.get(&(part, p.def(part).member_named(m).expect(m))),
            Some(&id),
            "{printed}"
        );
        assert!(printed.contains(&format!("(member .{m} ")), "{printed}");
    }

    // `Buck`'s `.vin` is inherited from `BuckConverter`.
    let buck = def_of(p, "proof::regulator", "Buck");
    let converter = def_of(p, "proof::regulator", "BuckConverter");
    let vin = p.def(buck).member_named("vin").expect(".vin");
    assert!(
        matches!(p.def(buck).member(vin).origin, Origin::Inherited { from, .. } if from == converter),
        "{:?}",
        p.def(buck).member(vin).origin
    );
    let printed = print::def(p, buck);
    assert!(printed.contains("(member .vin Rail (from BuckConverter.vin))"), "{printed}");

    // `.ic.vin ~ .vin` joins two rails whole, and pairs their pins by name.
    assert!(
        printed.contains("(~ .ic.vin .vin whole (pairs (.ic.vin.pos .vin.pos) (.ic.vin.neg .vin.neg)))"),
        "{printed}"
    );

    // `I2c.sda` is a passive pin by default; a role narrows its kind.
    let i2c = def_of(p, "proof::bus", "I2c");
    let sda = p.def(i2c).member_named("sda").expect(".sda");
    let facts = p.def(i2c).member(sda).pin.as_ref().expect("a pin");
    assert_eq!(facts.kind, Some(PinKind::Passive));
    assert!(print::def(p, i2c).contains("(member .sda Pin (pin passive)"));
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
