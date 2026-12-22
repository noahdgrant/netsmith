//! Who assembles a part (`netsmith_core::Assembly`).

use netsmith_core::Assembly;

#[test]
fn each_assembly_reads_back_from_its_word_and_its_variant() {
    for a in Assembly::ALL {
        assert_eq!(Assembly::parse(a.word()), Some(a));
        assert_eq!(Assembly::from_variant(a.variant()), Some(a));
    }
    assert_eq!(Assembly::parse("consigned"), Some(Assembly::Consigned));
    assert_eq!(Assembly::from_variant("Hand"), Some(Assembly::Hand));
    assert_eq!(Assembly::parse("Fab"), None);
    assert_eq!(Assembly::from_variant("fab"), None);
}
