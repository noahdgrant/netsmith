//! An aggregate's bound name (page 10, 4.2) may not be a word that begins a statement, as a
//! `for`'s may not.

use crate::common::errors;

#[test]
fn a_binder_named_like_a_statement_word_is_an_error() {
    for word in ["check", "if", "match", "for", "case", "unused", "accept", "pins", "dc"] {
        assert_eq!(
            errors(&format!(".x == sum({word} in .caps: 1pF)")),
            [format!(
                "`{word}` begins a statement, so it cannot be a bound name; choose another name"
            )],
            "{word}"
        );
    }
}

#[test]
fn the_error_names_the_word_where_it_is_written() {
    let src = ".x == count(match in .caps where true: true)";
    let (_, diags) = netsmith_syntax::parse_fragment(src);
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].span.text(src), "match");
}

#[test]
fn another_name_is_no_error() {
    assert!(errors(".x == sum(checked in .caps: checked.capacitance)").is_empty());
}
