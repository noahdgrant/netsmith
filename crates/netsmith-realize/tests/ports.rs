//! The examples (design 6.1): each checks, elaborates and resolves with no error.

use crate::common::{def, each_port, errors, port_set, project};
use netsmith_resolve::resolve;

each_port!(mod every_port_resolves_with_no_error = resolves_with_no_error);

fn resolves_with_no_error((module, name, stem): (&str, &str, &str)) {
    let checked = port_set(stem);
    let done = resolve(&project(checked), def(checked, module, name));
    assert!(done.elaborated.is_ok(), "{module}::{name} elaborates: {:?}", errors(&done));
    assert_eq!(errors(&done), Vec::new(), "{module}::{name} resolves");
}
