//! The message helpers of P0 (`src/messages.rs`): an expression printed with board paths, and
//! a range as page 01 writes it.

use netsmith_elaborate::model::IExpr;
use netsmith_elaborate::{Choices, elaborate};
use netsmith_resolve::messages;
use netsmith_resolve::model::Iv;
use netsmith_semantics::ir::{RelOp, Ty};

use crate::common::{def, with};

/// Row S2's board (design P3).
const S2: &str = "\
import proof::sources::Rail
import fx::parts::Zres

board T {
    .s: Rail { .voltage &= 12V }
    .r: Zres {
        .resistance &= 1.2kohm
        .max_power &= 100mW
        .mpn &= \"ZRES-1\"
        .manufacturer &= \"invented\"
    }
    .s.pos ~> .r ~> .s.neg
}
";

#[test]
fn an_expression_is_printed_with_board_paths() {
    let checked = with(S2);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", "T"), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let board = &done.board;
    let bound = board
        .relations
        .iter()
        .find(|r| r.op == RelOp::AtMost && r.written.text.contains("max_power"))
        .expect("Zres's bound");
    let p = &checked.program;
    assert_eq!(messages::expr(p, board, &bound.left), ".r.drop * .r.current");
    assert_eq!(messages::expr(p, board, &bound.right), ".r.max_power");

    // A constant takes the unit of what it is added to, and a sum or a product on the right
    // of a product is bracketed.
    let IExpr::Bin(_, drop, _) = &bound.left else {
        panic!("not a product: {:?}", bound.left);
    };
    let sum = IExpr::Bin(
        netsmith_semantics::ir::BinOp::Mul,
        Box::new(IExpr::Bin(
            netsmith_semantics::ir::BinOp::Add,
            drop.clone(),
            Box::new(IExpr::Const(netsmith_semantics::ir::Value::Range(
                netsmith_semantics::consts::ConstRange::single(0.5),
            ))),
        )),
        Box::new(bound.left.clone()),
    );
    assert_eq!(
        messages::expr(p, board, &sum),
        "(.r.drop + 500mV) * (.r.drop * .r.current)"
    );

    let IExpr::Slot(slot) = **drop else {
        panic!("not a slot: {drop:?}");
    };
    let Ty::Quantity(volts) = board.slot(slot).ty else {
        panic!("not a quantity");
    };
    assert_eq!(messages::range(Iv { lo: 3.0, hi: 3.6 }, volts), "3V..3.6V");
    assert_eq!(
        messages::range(
            Iv {
                lo: 0.0,
                hi: f64::INFINITY
            },
            volts
        ),
        "0V.."
    );
}
