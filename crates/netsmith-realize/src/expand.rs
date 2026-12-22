//! Group tails expanded (design 4.2): every copy of every part instance on the board, and the
//! indexes a multiplicity stands for, with `CountVar::same_as` giving tied counts one value.
//! This file belongs to W1.
//!
//! A tail `.caps[1..]` of a group whose count resolve fixes at `n` is one elaborated instance
//! that stands for `n - 1` parts; its copies are `caps[1]` to `caps[n-1]`. An instance inside
//! several tails is the product of them, the outermost first. An explicit member (`caps[0]`)
//! is an instance of its own, outside the tail, and stays one part (design, open question 7).

use netsmith_elaborate::model::{CountId, InstId, InstKind, Mult};

use crate::Cx;
use crate::model::Expanded;

/// Every copy of every part instance on the board, in the tree's order, each tail's copies in
/// the order of their indexes. Counts each copy of a tail in `Work::copies`.
pub(crate) fn parts(cx: &mut Cx<'_>) -> Vec<Expanded> {
    let board = cx.board();
    let mut out = Vec::new();
    for (i, inst) in board.insts.iter().enumerate() {
        let id = InstId::new(i);
        if inst.kind != InstKind::Part || !cx.on_board(id) {
            continue;
        }
        let indexes = indexes(cx, &inst.mult);
        if !inst.mult.is_one() {
            cx.work.copies += indexes.len() as u64;
        }
        out.extend(
            indexes
                .into_iter()
                .map(|index| Expanded { inst: id, index }),
        );
    }
    out
}

/// The indexes `mult` stands for, one entry per factor, the outermost first: the product of
/// `lo..n` over its factors, where `n` is the factor's count (`Resolved::counts`). One empty
/// index for a multiplicity of one. A factor whose count has no value, or a value at or below
/// its `lo`, stands for no copy, and so does the whole product.
pub(crate) fn indexes(cx: &Cx<'_>, mult: &Mult) -> Vec<Vec<u32>> {
    let mut out: Vec<Vec<u32>> = vec![Vec::new()];
    for factor in &mult.factors {
        let n = count(cx, factor.count).unwrap_or(factor.lo);
        let mut next = Vec::with_capacity(out.len() * n.saturating_sub(factor.lo) as usize);
        for prefix in &out {
            for i in factor.lo..n {
                let mut index = prefix.clone();
                index.push(i);
                next.push(index);
            }
        }
        out = next;
    }
    out
}

/// The value resolve gives the count `id`, or the count a join ties it to (`same_as`).
fn count(cx: &Cx<'_>, id: CountId) -> Option<u32> {
    let counts = &cx.resolved.counts;
    counts.get(&id).copied().or_else(|| {
        let tied = cx.board().counts.get(id.index())?.same_as?;
        counts.get(&tied).copied()
    })
}
