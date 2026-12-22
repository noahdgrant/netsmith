//! A declared member's name is `lower_snake_case` (page 02: the naming style is a language
//! rule, not a lint), and the message writes it so.

use crate::common::{errors, file_errors, stmt};

fn message(snake: &str) -> String {
    format!("a member name is lower_snake_case: `.{snake}`")
}

#[test]
fn a_name_with_capitals_is_an_error() {
    assert_eq!(errors(".MaxVoltage: Voltage"), [message("max_voltage")]);
    assert_eq!(errors(".maxVoltage: Voltage"), [message("max_voltage")]);
    assert_eq!(errors(".VIN: Rail"), [message("vin")]);
    assert_eq!(errors(".VinMAX2: Voltage"), [message("vin_max2")]);
    assert_eq!(errors(".SPIClock: Frequency"), [message("spi_clock")]);
}

#[test]
fn an_offer_is_named_so_too() {
    assert_eq!(
        file_errors("part P {\n    offer .Uart0: Uart on App\n}\n"),
        [message("uart0")]
    );
}

#[test]
fn lower_snake_case_and_quoted_names_are_no_error() {
    assert_eq!(stmt(".max_voltage2: Voltage"), "(decl .max_voltage2: Voltage)");
    assert!(errors(".'3V3': Rail").is_empty());
}
