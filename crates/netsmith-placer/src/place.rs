//! Placement: where each footprint goes (ADR 0033).
//!
//! A placement is derived from the circuit alone, by [`crate::anneal`], which moves and
//! turns the footprints to lower a cost made of wire length over pad centres, module
//! cohesion, decoupling distance, connectors at edges, silkscreen clearance and the
//! courtyard, outline and keepout rules. The same design, options and seed always give the
//! same board.
//!
//! The annealer starts from a simple arrangement made here: connectors in a column on the
//! left edge, then the right edge, alternating, every other part in rows between them
//! (parts of one module together), and the three blocks centred on each other. This also
//! decides whether the parts fit a given size ([`PlaceOptions::fit`]): rows that do not fit
//! are not helped by moving parts closer, so the parts are shared between the faces by area,
//! largest first, and if they still do not fit the placer says by how much.
//!
//! Parts can be on either face of the board ([`PlaceOptions::sides`]). The back is laid out
//! in the same area as the front, but a part with a hole in it (a through-hole part, a
//! mounting hole) takes room on both faces, so the other face keeps clear of it. The rows the
//! annealer starts from count such a part once, in the rows of the face it is on, and the other
//! face's rows keep clear of what it takes there (its pads where its footprint draws its
//! courtyard on its own face only, ADR 0031), not of the whole box (issue #818). Parts a layout file
//! puts somewhere ([`PlaceOptions::fixed`]) stay there and the rest are placed round them.
//! [`place_subset`] places some parts of a board that is placed already and leaves the rest.
//!
//! # Faces, the layout file and the limit of a size (ADR 0031, ADR 0033)
//!
//! **Parts on the back.** A part has a `Side`: `Front` or `Back`. A part on the back is its
//! footprint mirrored in its own frame (x negated), then turned by its rotation; its
//! surface-mount pads are on `B.Cu`, and in the `.kicad_pcb` the footprint is written already
//! flipped as KiCad flips it (y negated and turned a half more, which is the same place), on the
//! back layers, with mirrored text. The router starts and ends
//! a line on the layers a pad has, so lines between faces use vias as lines between layers do.
//! Two courtyards on opposite faces may overlap unless one part has a hole through the board.
//! A courtyard is a list of shapes (`Footprint::courtyard_shapes`), each its own room against
//! other parts, keepouts and cutouts (`PartAt::courtyards`, `Engine::rooms`): a part may stand
//! between two of them. The outline, the rows' first arrangement and the walls use the box
//! round them, and a footprint with one shape is the box, as ever.
//! A part with a hole takes its courtyard on both faces only if its footprint draws the
//! courtyard on both `F.CrtYd` and `B.CrtYd`, or on neither (then the box made from its pads).
//! If the footprint draws it on one of them only, the face of the other layer is judged by the
//! part's pad boxes (every pad, copper or not) each grown by the process's clearance: another
//! part's courtyard on that face may cover the rest of its body, and a pad of the one under a
//! pad box is still an error. The same sentence holds for the annealer's overlap cost
//! (`PartAt::room_on` and `Engine::rooms_on`), the placement check and the fit test
//! (`could_fit` counts the pads' area on that face). The hole-to-hole and hole-to-copper rules
//! are unchanged. A through-hole part whose board states how far its pins protrude may let a
//! hand-fitted part stand over them (`protrusion.rs`, ADR 0045 section 15). The fabrication
//! package handles a part on the bottom: its position row is `bottom`, and its rotation is not
//! corrected because no board of the evidence had one, so `fab-notes.txt` lists it as
//! unverified.
//!
//! **A size to fit** (ADR 0045 section 10). The rows no longer decide whether the
//! parts fit, since they never turn a part and count a part that hangs over the edge whole.
//! If the rows are too big the annealer is run in the size anyway, first on the faces the
//! parts are on, then, if that fails, with the parts nobody placed shared between the faces by
//! area, largest first; only if the last run ends with courtyards over each other or parts
//! outside does the error give the numbers. The back is laid out in the same rows as the
//! front, in the same area. A part with a hole is in the rows of its own face and the other
//! face keeps clear of what it takes there. Boxes in `keepouts` (holes that are not parts) are kept clear of by the rows.
//! A part that is too big for the outline as it lies but fits turned 90 degrees starts turned
//! (`turn_to_fit`), unless the layout file locks it or an overhang governs it. A part whose
//! requirements state only a face, or only a window on a position, has all four turns; one
//! whose requirements state a rotation keeps the turns they leave and, if none fits, the
//! refusal names it. Before any run, courtyards that are more than both faces hold inside the
//! margin are refused at once (`refuse_dense`, issue #819): the sizes the rows need and the
//! areas, with no run and so no list of parts, whichever the faces they share. After a run the
//! refusal opens with `N part(s) do not fit the outline of W x H mm:` and
//! lists every part outside the outline or inside its margin, by how far, and every pair of
//! courtyards that overlap, by area; the rows' size is given only when the courtyards' area
//! alone is more than both faces hold inside the margin. `fab` writes every part's final place
//! and state to `placement-failure.txt` and names the file in the message (PROVISIONAL, not
//! reviewed by the owner).
//!
//! **At the limit** (accepted as built by the owner, 2026-11-11; found on a real, very tight board,
//! measured here only on invented ones in `tests/tight_limits.rs`). (1) A part whose courtyard
//! is a tenth of a face or more was left 1 to 15 mm outside by the annealer on a crowded
//! board, which moves a big block as it moves a resistor and rarely finds a hole for it. When
//! a run ends short (and the courtyards could fit), `retry` runs the annealer again from the
//! rows with the largest parts (at most three, free, not connectors, not hanging over an
//! edge) put in the first corner where they clash with nothing that stays (top left, top
//! right, bottom left, bottom right, text toward the middle) and held there. (2) A refusal-bound
//! run with at most 12 offenders is tried up to 4 more times, from the rows, the first with
//! the given seed and the large parts in corners, the others with seeds from `derived_seed` (a
//! fixed mixing of seed and try number: no clock, no new random choice); the run that missed
//! by least is kept (`Ended::badness`: the number of parts and relations, then the sum of
//! distances and areas), and the refusal says how many tries were made. A run that places on
//! its first try is unchanged. (3) `Engine::legalise_by(1, 40)` runs after the half-millimetre
//! pass: a part left over a neighbour or inside its margin moves by the least (steps of 0.05
//! mm up to 2 mm) where it clears everything. (4) A hard cost under 1e-3 is not a violation
//! (below the 1e-6 mm the placement check ignores), and a shortfall is shown with the digits it
//! needs. Measured on invented boards (35 x 60 mm, parts of 4 to 6 x 3 to 4 mm, seeds 0 to
//! 15): 160 small parts, 6 of 16 seeds placed before and 15 of 16 after; one 15 x 37 mm part
//! on the bottom face among 115 small parts, 8 of 16 before and 16 of 16 after. Limits: the
//! retries cost up to five times the time of a refused placement, and the large-part corner is
//! chosen without looking at the nets.
//!
//! **Progress and a budget** (issue #764). The placer tells the job's progress
//! (`netsmith_core::job::report`) the moves of a run (`moves tried`) and the parts of a
//! legalising pass (`parts legalised`), before a run in a fixed size what the courtyards need
//! on each face against what a face holds (`report_area`), and after each run what was still
//! out, the worst by name (`placer runs`, with a detail). Under a `job::limited` limit each
//! move of the annealer and each pose a legalising pass tries a part at is a unit of work
//! (`job::spend`, ADR 0152): the move or pose a unit is refused for is not made, the run in
//! hand ends there and is judged as any run that ends short, and no retry and no run with the
//! faces shared is begun. Nothing reads a clock, so a budget stops the placer at the same
//! move on every machine, and a run that spends no more than its budget is the same as with
//! none. The caller (the seed search of `netsmith-fabricate`) begins no other seed and gives
//! the closest try; past the limit's hang guard it gives no board and says the placer hung.
//!
//! **What a layout file does.** [`netsmith_pcb::place_options`] gives the placer the face of every
//! part the file has an entry for, its seed, and `PlaceOptions::fixed` for the parts whose
//! entry has `lock = true`. A locked part is where the file says (its text side too), the others
//! are placed round it, and the outline holds all of them. A part that has an entry and is not
//! locked is derived as if it had none and then put where the file says (`apply_layout`), so
//! moving one part by hand does not move the rest and the findings say what it now overlaps.
//! [`place_subset`] places the parts named inside `region` with everything else fixed (the pads
//! of the fixed parts still pull on the nets), changes nothing and says by how much the region
//! is short if the parts do not fit, and gives the same arrangement for the same seed. The
//! caller chooses the parts (a module's, from `Placed::path`), the region and whether locked
//! ones are left out.
//!
//! **Limits.** The rotation and mirroring of bottom parts in the position file are unmeasured:
//! a person must check them against JLCPCB's assembly preview (issue #12; checklist in issue
//! #10). A footprint's 3D model is copied unchanged for a part on the back, and connectors are
//! not moved to the back: not planned until a board needs it. A mask opening drawn in a
//! footprint keeps vias away but not tracks (not built; issue #58). The two-face rule was
//! checked against KiCad 9's check (`tests/hole_faces.rs`, 16 boards): KiCad flags nothing the
//! rule passes, `courtyards_overlap` agrees layer by layer, and where the rule keeps a
//! courtyard off a part's pads KiCad's `pth_inside_courtyard` (ignored by default) flags only
//! the holes, so the rule is stricter by about 0.55 mm round the pads. Hierarchical placement
//! is not built (issue #58); the `layout` block of the language is read by the annealer
//! (`anneal.rs`, **Datasheet guidelines**).

use std::collections::VecDeque;

use crate::anneal::{self, Outcome, Problem};
use netsmith_pcb::{
    BoardNet, DoesNotFit, Edges, Ended, ORIGIN, Overhang, PartAt, PartState, PlaceOptions, Pose,
    Pt, Rect, ReferenceSide, Rules, Side, Want, check_oversize, fit_inside, overhang_needs,
};

/// Space kept between courtyards side by side.
const GAP_X: f64 = 1.5;
/// Space kept between courtyards above one another: room for the reference text.
const GAP_Y: f64 = 2.5;
/// Space between the connector columns and the rows of parts.
const BLOCK_GAP: f64 = 3.0;
/// A row of parts is filled up to this width, or to the side of a square with the area of
/// all the parts if that is more, so that a board with many parts grows in both directions.
const ROW_WIDTH: f64 = 30.0;

/// What the placer needs of the board besides the parts and the options.
pub(crate) struct Context<'a> {
    pub rules: &'a Rules,
    /// The nets poured as planes on inner layers.
    pub planes: &'a [String],
    pub corner_radius: f64,
    /// Whether the board has a pour on an outer layer.
    pub pours: bool,
    /// The layers tracks run on: the two outer layers and each inner layer that is not a
    /// plane (ADR 0111).
    pub signal_layers: usize,
    /// The diff pairs of the board (`netsmith_pcb::diff_pairs_of`): the placer pulls a
    /// termination across one to the connector on it (issue #1193).
    pub pairs: &'a [(String, String)],
}

/// A connector is a part of the kind `connector` (ADR 0125), whatever its name.
pub(crate) fn is_connector(part: &PartAt<'_>) -> bool {
    part.declared_kind == Some(netsmith_core::PartKind::Connector)
}

/// A box of courtyards laid out relative to its own top left corner.
struct Block {
    width: f64,
    height: f64,
    /// For each part: its index, and where its courtyard's top left corner goes.
    slots: Vec<(usize, Pt)>,
}

/// The size a part takes in the rows: its courtyard grown by its routing margin (issue #1313)
/// and its soft margin (issue 1310) on each side, so that the rows the annealer starts from
/// already keep the margins.
fn size_of(parts: &[PartAt<'_>], index: usize) -> (f64, f64) {
    let c = parts[index].courtyard();
    let m = 2.0 * (parts[index].routing_margin + parts[index].soft_margin);
    (c.width() + m, c.height() + m)
}

/// Parts one above the other, centred on a common line.
fn column(parts: &[PartAt<'_>], members: &[usize]) -> Block {
    let width = members
        .iter()
        .map(|&i| size_of(parts, i).0)
        .fold(0.0, f64::max);
    let mut y = 0.0;
    let mut slots = Vec::new();
    for &i in members {
        let (w, h) = size_of(parts, i);
        slots.push((i, Pt::new((width - w) / 2.0, y)));
        y += h + GAP_Y;
    }
    Block {
        width,
        height: (y - GAP_Y).max(0.0),
        slots,
    }
}

/// The width a row of `members` is filled up to: `ROW_WIDTH`, or the side of a square with
/// the area of all the parts if that is more.
fn row_width_for(parts: &[PartAt<'_>], members: &[usize]) -> f64 {
    let area: f64 = members
        .iter()
        .map(|&i| {
            let (w, h) = size_of(parts, i);
            (w + GAP_X) * (h + GAP_Y)
        })
        .sum();
    ROW_WIDTH.max(area.sqrt())
}

/// Parts side by side in rows of at most `row_width`, each part centred on its row.
fn rows(parts: &[PartAt<'_>], members: &[usize], row_width: f64) -> Block {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut used = 0.0;
    for &i in members {
        let w = size_of(parts, i).0;
        match lines.last_mut() {
            Some(line) if used + GAP_X + w <= row_width => {
                line.push(i);
                used += GAP_X + w;
            }
            _ => {
                lines.push(vec![i]);
                used = w;
            }
        }
    }
    let mut width: f64 = 0.0;
    let mut y = 0.0;
    let mut slots = Vec::new();
    for line in &lines {
        let height = line
            .iter()
            .map(|&i| size_of(parts, i).1)
            .fold(0.0, f64::max);
        let mut x = 0.0;
        for &i in line {
            let (w, h) = size_of(parts, i);
            slots.push((i, Pt::new(x, y + (height - h) / 2.0)));
            x += w + GAP_X;
        }
        width = width.max(x - GAP_X);
        y += height + GAP_Y;
    }
    Block {
        width,
        height: (y - GAP_Y).max(0.0),
        slots,
    }
}

/// Parts side by side in rows of at most `row_width` like [`rows`], but each row keeps clear
/// of the boxes in `avoid` (given relative to the block's top left corner): a part that
/// would touch one is moved along the row to its far side, and one that then does not fit in
/// the row begins the next. A part wider than the row, or a row filled with boxes, stands
/// alone on a row of its own.
fn rows_around(parts: &[PartAt<'_>], members: &[usize], row_width: f64, avoid: &[Rect]) -> Block {
    let mut queue: VecDeque<usize> = members.iter().copied().collect();
    let clear = |at: Rect| {
        avoid
            .iter()
            .find(|a| {
                a.overlaps(&Rect::new(
                    Pt::new(at.min.x - GAP_X, at.min.y - GAP_Y),
                    Pt::new(at.max.x + GAP_X, at.max.y + GAP_Y),
                ))
            })
            .copied()
    };
    let mut width: f64 = 0.0;
    let mut y = 0.0;
    let mut slots = Vec::new();
    while !queue.is_empty() {
        let mut line: Vec<(usize, f64)> = Vec::new();
        let mut height: f64 = 0.0;
        let mut x = 0.0;
        while let Some(&i) = queue.front() {
            let (w, h) = size_of(parts, i);
            let span = height.max(h);
            let mut at = x;
            while let Some(hit) = clear(Rect::new(Pt::new(at, y), Pt::new(at + w, y + span))) {
                at = hit.max.x + GAP_X;
            }
            let fits = at + w <= row_width + 1e-9;
            if !fits && !line.is_empty() {
                break;
            }
            if !fits && line.is_empty() && w <= row_width {
                // Boxes fill this row: leave it empty and try further down.
                break;
            }
            queue.pop_front();
            line.push((i, at));
            height = span;
            x = at + w + GAP_X;
        }
        if line.is_empty() {
            y += GAP_Y + 1.0;
            continue;
        }
        for &(i, at) in &line {
            let (w, h) = size_of(parts, i);
            slots.push((i, Pt::new(at, y + (height - h) / 2.0)));
            width = width.max(at + w);
        }
        y += height + GAP_Y;
    }
    Block {
        width,
        height: (y - GAP_Y).max(0.0),
        slots,
    }
}

/// Round to a hundredth of a millimetre, so positions are short numbers.
fn tidy(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Whether the part has a hole through the board, which puts it on both faces.
fn is_through(part: &PartAt<'_>) -> bool {
    part.has_hole()
}

/// The box of a part's courtyard with its top left corner at `corner`.
fn own_box(parts: &[PartAt<'_>], index: usize, corner: Pt) -> Rect {
    let (w, h) = size_of(parts, index);
    Rect::new(corner, Pt::new(corner.x + w, corner.y + h))
}

/// What a part with a hole takes on the face it is not on, with its courtyard's top left
/// corner at `corner`: its courtyard, or only its pads where the footprint draws the courtyard
/// on its own face alone ([`PartAt::room_on`], ADR 0031). A part with no hole takes nothing.
fn other_face_rooms(part: &PartAt<'_>, corner: Pt) -> Vec<Rect> {
    if !is_through(part) {
        return Vec::new();
    }
    let other = match part.pose.side {
        Side::Front => Side::Back,
        Side::Back => Side::Front,
    };
    let court = part.courtyard();
    let shift = Pt::new(corner.x - court.min.x, corner.y - court.min.y);
    part.room_on(other, 0.0, &part.courtyards())
        .into_iter()
        .map(|r| r.translated(shift))
        .collect()
}

/// Where the parts were put: the outline, and what the parts need of it.
struct Arrangement {
    outline: Rect,
    /// Width and height of the arrangement with its margin.
    needs: (f64, f64),
}

/// Set every part's position, taking the parts in `order`, and return the board outline.
/// The parts' sides are as they are in `parts`.
fn arrange(parts: &mut [PartAt<'_>], order: &[usize], options: &PlaceOptions) -> Arrangement {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut front = Vec::new();
    let mut back = Vec::new();
    let mut back_through = Vec::new();
    let mut connectors = 0;
    for &i in order {
        if is_connector(&parts[i]) {
            if connectors % 2 == 0 {
                left.push(i);
            } else {
                right.push(i);
            }
            connectors += 1;
        } else if parts[i].pose.side == Side::Back {
            // A part with a hole is counted once, in the rows of the face it is on (issue
            // #818); the other face's rows keep clear of what it takes there only.
            if is_through(&parts[i]) {
                back_through.push(i);
            } else {
                back.push(i);
            }
        } else {
            front.push(i);
        }
    }
    let left_block = column(parts, &left);
    let right_block = column(parts, &right);

    // The rows' width and, with a given size, where they begin on the board.
    let columns = [&left_block, &right_block]
        .iter()
        .filter(|b| !b.slots.is_empty())
        .count();
    let has_rows = !front.is_empty() || !back.is_empty() || !back_through.is_empty();
    let blocks_count = columns + usize::from(has_rows);
    let (row_width, begin) = match options.fit {
        Some((w, _)) => {
            let used = left_block.width
                + right_block.width
                + BLOCK_GAP * blocks_count.saturating_sub(1) as f64;
            let widest = front
                .iter()
                .chain(&back)
                .chain(&back_through)
                .map(|&i| size_of(parts, i).0)
                .fold(0.0, f64::max);
            let x = ORIGIN.x
                + options.wall()
                + if left.is_empty() {
                    0.0
                } else {
                    left_block.width + BLOCK_GAP
                };
            (
                (w - 2.0 * options.wall() - used).max(widest),
                Some(Pt::new(x, ORIGIN.y + options.wall())),
            )
        }
        None => (
            row_width_for(parts, &front).max(row_width_for(
                parts,
                &back
                    .iter()
                    .chain(&back_through)
                    .copied()
                    .collect::<Vec<_>>(),
            )),
            None,
        ),
    };
    // Where the rows are is known when the size is: the boxes to keep clear of are then
    // relative to the rows' corner.
    let keepouts: Vec<Rect> = match begin {
        Some(corner) => options
            .keepouts
            .iter()
            .map(|k| k.translated(Pt::new(-corner.x, -corner.y)))
            .collect(),
        None => Vec::new(),
    };
    // The parts with a hole that are on the back come first, in the back rows, so that the
    // front rows can keep clear of what they take on the front; the front rows come next,
    // and the rest of the back rows keep clear of the front's parts with a hole and of those.
    let empty = || Block {
        width: 0.0,
        height: 0.0,
        slots: Vec::new(),
    };
    let through_back = if back_through.is_empty() {
        empty()
    } else {
        rows_around(parts, &back_through, row_width, &keepouts)
    };
    let mut front_avoid = keepouts.clone();
    front_avoid.extend(
        through_back
            .slots
            .iter()
            .flat_map(|&(i, corner)| other_face_rooms(&parts[i], corner)),
    );
    let front_block = if front_avoid.is_empty() {
        rows(parts, &front, row_width)
    } else {
        rows_around(parts, &front, row_width, &front_avoid)
    };
    let mut avoid = keepouts;
    avoid.extend(
        through_back
            .slots
            .iter()
            .map(|&(i, corner)| own_box(parts, i, corner)),
    );
    avoid.extend(
        front_block
            .slots
            .iter()
            .filter(|(i, _)| is_through(&parts[*i]))
            .flat_map(|&(i, corner)| other_face_rooms(&parts[i], corner)),
    );
    let back_block = if back.is_empty() {
        through_back
    } else {
        let rest = rows_around(parts, &back, row_width, &avoid);
        Block {
            width: rest.width.max(through_back.width),
            height: rest.height.max(through_back.height),
            slots: through_back.slots.into_iter().chain(rest.slots).collect(),
        }
    };
    let middle = Block {
        width: front_block.width.max(back_block.width),
        height: front_block.height.max(back_block.height),
        slots: front_block
            .slots
            .into_iter()
            .chain(back_block.slots)
            .collect(),
    };

    // Which block is which, for placing them at the edges of a given size.
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Left,
        Rows,
        Right,
    }
    let blocks: Vec<(Kind, Block)> = [
        (Kind::Left, left_block),
        (Kind::Rows, middle),
        (Kind::Right, right_block),
    ]
    .into_iter()
    .filter(|(_, b)| !b.slots.is_empty())
    .collect();
    let width = blocks.iter().map(|(_, b)| b.width).sum::<f64>()
        + BLOCK_GAP * blocks.len().saturating_sub(1) as f64;
    let height = blocks.iter().map(|(_, b)| b.height).fold(0.0, f64::max);
    let needs = (width + 2.0 * options.wall(), height + 2.0 * options.wall());
    let (outline_width, outline_height) = match options.fit {
        Some(size) => size,
        None => (needs.0.ceil(), needs.1.ceil()),
    };
    let outline = Rect::new(
        ORIGIN,
        Pt::new(ORIGIN.x + outline_width, ORIGIN.y + outline_height),
    );

    // Without a size, the arrangement is centred in the outline, and each block on the
    // others. With one, the rows are at the top left, the connectors at the edges.
    let mut x = ORIGIN.x + (outline_width - width) / 2.0;
    for (kind, block) in &blocks {
        let centred = ORIGIN.y + (outline_height - block.height) / 2.0;
        let (block_x, top) = match (options.fit, kind) {
            (Some(_), Kind::Left) => (ORIGIN.x + options.wall(), centred),
            (Some(_), Kind::Rows) => (begin.map_or(x, |b| b.x), ORIGIN.y + options.wall()),
            (Some(_), Kind::Right) => (
                ORIGIN.x + outline_width - options.wall() - block.width,
                centred,
            ),
            (None, _) => (x, centred),
        };
        for &(i, corner) in &block.slots {
            // The footprint's courtyard where it would be with the part at the origin, which
            // is mirrored for a part on the back.
            parts[i].pose.set_at_mm(Pt::default());
            let courtyard = parts[i].courtyard();
            // The slot holds the courtyard grown by its routing margin ([`size_of`]).
            let margin = parts[i].routing_margin + parts[i].soft_margin;
            parts[i].pose.set_at_mm(Pt::new(
                tidy(block_x + corner.x + margin - courtyard.min.x),
                tidy(top + corner.y + margin - courtyard.min.y),
            ));
        }
        x += block.width + BLOCK_GAP;
    }
    Arrangement { outline, needs }
}

/// The parts that are not fixed, taken in the order of their instance paths, so that the
/// rows keep the parts of a module together.
fn initial_order(parts: &[PartAt<'_>], fixed: &[bool]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..parts.len()).filter(|&i| !fixed[i]).collect();
    order.sort_by(|&a, &b| parts[a].path.cmp(&parts[b].path));
    order
}

/// The box round the courtyards of the parts, and the box round them and their reference
/// text, on the board.
pub(crate) fn boxes(parts: &[PartAt<'_>], rules: &Rules) -> Option<(Rect, Rect)> {
    let mut court: Option<Rect> = None;
    let mut all: Option<Rect> = None;
    for part in parts {
        let c = part.courtyard();
        court = Some(court.map_or(c, |r| r.union(&c)));
        let e = anneal::text_box(part, rules).map_or(c, |t| c.union(&t));
        all = Some(all.map_or(e, |r| r.union(&e)));
    }
    court.zip(all)
}

/// What parts need of the outline, given the box round their courtyards and the box round
/// them and their text: `wall` round the courtyards and [`anneal::TEXT_EDGE`] round the
/// text, whichever is more on each side. Also the margins on the low and high sides.
pub(crate) fn needs_of(court: Rect, all: Rect, wall: f64) -> ((f64, f64), (f64, f64), (f64, f64)) {
    let lo = (
        wall.max(court.min.x - all.min.x + anneal::TEXT_EDGE),
        wall.max(court.min.y - all.min.y + anneal::TEXT_EDGE),
    );
    let hi = (
        wall.max(all.max.x - court.max.x + anneal::TEXT_EDGE),
        wall.max(all.max.y - court.max.y + anneal::TEXT_EDGE),
    );
    (
        (court.width() + lo.0 + hi.0, court.height() + lo.1 + hi.1),
        lo,
        hi,
    )
}

/// [`needs_of`], with more room on a side where a fiducial's copper would be nearer the edge
/// than the fabricator allows (`fiducial_edge`, issue #761): a board with no stated size is as
/// big as its parts need, and a fiducial near the edge of the arrangement needs a wider wall
/// there. The copper is 0.01 mm further in than the least, because the places are rounded to
/// 0.01 mm.
pub(crate) fn needs_with_fiducials(
    court: Rect,
    all: Rect,
    wall: f64,
    parts: &[PartAt<'_>],
    rules: &Rules,
) -> ((f64, f64), (f64, f64), (f64, f64)) {
    let (needs, mut lo, mut hi) = needs_of(court, all, wall);
    if rules.fiducial_edge <= 0.0 {
        return (needs, lo, hi);
    }
    let least = rules.fiducial_edge + 0.01;
    for part in parts
        .iter()
        .filter(|p| p.declared_kind == Some(netsmith_core::PartKind::Fiducial))
    {
        for pad in &part.footprint.pads {
            let b = part.pad_bounds(pad);
            lo.0 = lo.0.max(least - (b.min.x - court.min.x));
            lo.1 = lo.1.max(least - (b.min.y - court.min.y));
            hi.0 = hi.0.max(least - (court.max.x - b.max.x));
            hi.1 = hi.1.max(least - (court.max.y - b.max.y));
        }
    }
    (
        (court.width() + lo.0 + hi.0, court.height() + lo.1 + hi.1),
        lo,
        hi,
    )
}

/// Where the parts are, to put them back if a try fails.
fn snapshot(parts: &[PartAt<'_>]) -> Vec<(Pt, f64, ReferenceSide)> {
    parts
        .iter()
        .map(|p| (p.pose.at_mm(), p.pose.rotation(), p.pose.reference_side))
        .collect()
}

fn restore(parts: &mut [PartAt<'_>], saved: Vec<(Pt, f64, ReferenceSide)>) {
    for (p, (at, rotation, text)) in parts.iter_mut().zip(saved) {
        p.pose.set_at_mm(at);
        p.pose.set_rotation(rotation);
        p.pose.reference_side = text;
    }
}

/// The want of each part, in the order of `parts`.
/// The edges each part's requirements say it may hang over.
fn overhangs_of(parts: &[PartAt<'_>], options: &PlaceOptions) -> Vec<Edges> {
    parts
        .iter()
        .map(|p| {
            options
                .overhang
                .get(&p.refdes)
                .map(Overhang::edges)
                .unwrap_or_default()
        })
        .collect()
}

fn wants_of(parts: &[PartAt<'_>], options: &PlaceOptions) -> Vec<Option<Want>> {
    parts
        .iter()
        .map(|p| options.wants.get(&p.refdes).cloned())
        .collect()
}

/// Put the fixed parts where they stay, and turn a part whose turn is right angles away from
/// every turn its requirements allow to the first they do: the annealer turns a part by right
/// angles from the turn it starts at, so one whose requirements state a turn off the right
/// angles (45 degrees, issue #822) starts at it.
fn apply_fixed(parts: &mut [PartAt<'_>], options: &PlaceOptions) -> Vec<bool> {
    parts
        .iter_mut()
        .map(|p| match options.fixed.get(&p.refdes) {
            Some(f) => {
                p.pose.set_at_mm(ORIGIN + f.at);
                p.pose.set_rotation(f.rotation);
                p.pose.side = f.side;
                p.pose.reference_side = f.text.unwrap_or_default();
                p.pose.designator = f.designator;
                true
            }
            None => {
                if let Some(want) = options.wants.get(&p.refdes)
                    && want.turn(p.pose.rotation()).is_none()
                    && let Some(q) = (0..want.turns()).find(|&q| want.reach[q].is_some())
                {
                    p.pose.set_rotation(want.angle(q));
                }
                false
            }
        })
        .collect()
}

/// Whether the height limits leave no room for the part on `face` (ADR 0045
/// section 11): its height is known, and the zones that rule it out there cover the face so
/// that no place inside the outline's margin is left where its body (grown by the placer's
/// margin) is clear of them, in either turn. A part with no stated height is never forbidden
/// a face: nobody knows whether it needs one. Only a given size is judged (without one the
/// board grows to hold what is asked of it).
fn face_forbidden(part: &PartAt<'_>, face: Side, options: &PlaceOptions) -> bool {
    let (Some(height), Some(fit)) = (part.grown_height(), options.fit) else {
        return false;
    };
    let blocked: Vec<Rect> = options
        .height_zones
        .iter()
        .filter(|z| z.rules_out(height, face))
        .map(|z| z.rect)
        .collect();
    if blocked.is_empty() {
        return false;
    }
    let region = Rect::new(
        Pt::new(ORIGIN.x + options.wall(), ORIGIN.y + options.wall()),
        Pt::new(
            ORIGIN.x + fit.0 - options.wall(),
            ORIGIN.y + fit.1 - options.wall(),
        ),
    );
    let margin = if part.footprint.body_is_courtyard {
        0.0
    } else {
        anneal::HEIGHT_ZONE_MARGIN
    };
    let body = part.body();
    let (w, h) = (body.width() + 2.0 * margin, body.height() + 2.0 * margin);
    // A free box, if there is one, can be slid left and up until it rests on the region's
    // edge or a zone's: so only those corners need trying.
    let mut lefts = vec![region.min.x];
    let mut tops = vec![region.min.y];
    for z in &blocked {
        lefts.push(z.max.x);
        tops.push(z.max.y);
    }
    for (w, h) in [(w, h), (h, w)] {
        for &x in &lefts {
            for &y in &tops {
                let at = Rect::new(Pt::new(x, y), Pt::new(x + w, y + h));
                let inside = at.max.x <= region.max.x + 1e-9 && at.max.y <= region.max.y + 1e-9;
                if inside
                    && blocked.iter().all(|z| {
                        at.max.x <= z.min.x + 1e-9
                            || z.max.x <= at.min.x + 1e-9
                            || at.max.y <= z.min.y + 1e-9
                            || z.max.y <= at.min.y + 1e-9
                    })
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Put a part that nobody placed on the face its height allows, when the height limits rule
/// out the face it is on and not the other (B1, PROVISIONAL): the face split would otherwise
/// leave a tall part under a lid that cannot hold it while the other face is free.
fn keep_tall_parts_off_low_faces(parts: &mut [PartAt<'_>], fixed: &[bool], options: &PlaceOptions) {
    for (i, part) in parts.iter_mut().enumerate() {
        if fixed[i] || options.sides.contains_key(&part.refdes) || is_through(part) {
            continue;
        }
        let other = if part.pose.side == Side::Back {
            Side::Front
        } else {
            Side::Back
        };
        if face_forbidden(part, part.pose.side, options) && !face_forbidden(part, other, options) {
            part.pose.side = other;
        }
    }
}

/// Set every part's position and return the board outline. The sides of `parts` are those
/// the caller chose; with a size to fit, parts the caller did not place are moved between
/// the faces if they do not fit it on the faces they have.
///
/// The rows are only where the annealer starts. They do not decide whether the parts fit: a
/// part that is wider than the board (the rows never turn one) or that hangs over its edge
/// makes the rows too big for boards that are placed without trouble. With a size the
/// annealer is run in it whatever the rows say, first with the parts on the faces they
/// have, then, if that fails, with the free parts shared between the faces. The parts do not
/// fit only if it ends with courtyards over each other or parts outside.
pub(crate) fn arrange_best(
    parts: &mut [PartAt<'_>],
    nets: &[BoardNet],
    options: &PlaceOptions,
    context: &Context,
) -> Result<Rect, DoesNotFit> {
    let fixed = apply_fixed(parts, options);
    keep_tall_parts_off_low_faces(parts, &fixed, options);
    turn_to_fit(parts, &fixed, options);
    let mut arrangement = arrange_free(parts, &fixed, options);
    let Some(fit) = options.fit else {
        return refine(
            parts,
            nets,
            options,
            context,
            &fixed,
            &arrangement,
            Stage {
                rows_fit: true,
                retries: false,
            },
        );
    };
    report_area(parts, fit, options);
    if let Some(refusal) = refuse_dense(parts, options) {
        return Err(refusal);
    }
    let fits = |a: &Arrangement| a.needs.0 <= fit.0 + 1e-9 && a.needs.1 <= fit.1 + 1e-9;
    if fits(&arrangement) {
        return refine(
            parts,
            nets,
            options,
            context,
            &fixed,
            &arrangement,
            Stage {
                rows_fit: true,
                retries: false,
            },
        );
    }
    // The rows are too big. The annealer may still place the parts in the size, on the faces
    // they are on, unless their courtyards alone cannot fit the area of a face.
    let start = snapshot(parts);
    // Share the parts that nobody placed between the faces, the largest first, each to the
    // face with the least area so far. Connectors, parts with holes and parts the layout
    // fixes stay as they are.
    let area = |i: usize, p: &PartAt<'_>| face_load(p, fixed[i], fit, options);
    let free = |i: usize, p: &PartAt<'_>| may_change_face(i, p, &fixed, options);
    let mut movable: Vec<usize> = (0..parts.len()).filter(|&i| free(i, &parts[i])).collect();
    // Where nothing can be shared, the first try is the only one there is, and it is tried
    // again if it ends a hair short.
    let first = if could_fit(parts, fit, options) {
        match refine(
            parts,
            nets,
            options,
            context,
            &fixed,
            &arrangement,
            Stage {
                rows_fit: false,
                retries: movable.is_empty(),
            },
        ) {
            Ok(outline) => return Ok(outline),
            Err(e) => Some(e),
        }
    } else {
        None
    };
    // A spent limit (issue #764) keeps the run there was, and so does a fault that no run
    // avoids (issue #1891): the parts it is about stay on their faces.
    if (movable.is_empty()
        || netsmith_core::job::spent()
        || first.as_ref().is_some_and(|e| e.lasting().is_some()))
        && let Some(error) = first
    {
        return Err(error);
    }
    restore(parts, start);
    let mut load = [0.0f64; 2];
    for (i, p) in parts.iter().enumerate().filter(|(i, p)| !free(*i, p)) {
        load[usize::from(p.pose.side == Side::Back)] += area(i, p);
    }
    movable.sort_by(|&a, &b| area(b, &parts[b]).total_cmp(&area(a, &parts[a])));
    // With the objective for routing (issue #1534) the power chain keeps to one face: the face
    // of a chain part that stays where it is (the input connector), else the face its largest
    // movable part takes, while that face has the room.
    let chain = if options.routing_objective > 0.0 {
        anneal::routing::chain_parts(parts, nets, &options.net_currents, context.planes)
    } else {
        vec![false; parts.len()]
    };
    let faces = [Side::Front, Side::Back];
    let mut chain_face: Option<usize> = (0..parts.len())
        .find(|&i| chain[i] && !free(i, &parts[i]))
        .map(|i| usize::from(parts[i].pose.side == Side::Back));
    let (_, inside) = face_loads(parts, fit, options);
    for i in movable {
        let mut face = usize::from(load[1] < load[0]);
        if chain[i] {
            match chain_face {
                Some(f) if load[f] + area(i, &parts[i]) <= inside => face = f,
                Some(_) => {}
                None => chain_face = Some(face),
            }
        }
        // A face whose height limit leaves no room for the part is not its to take, when the
        // other is (B1, PROVISIONAL).
        if face_forbidden(&parts[i], faces[face], options)
            && !face_forbidden(&parts[i], faces[1 - face], options)
        {
            face = 1 - face;
        }
        load[face] += area(i, &parts[i]);
        parts[i].pose.side = faces[face];
    }
    arrangement = arrange_free(parts, &fixed, options);
    let rows_fit = fits(&arrangement);
    refine(
        parts,
        nets,
        options,
        context,
        &fixed,
        &arrangement,
        Stage {
            rows_fit,
            retries: true,
        },
    )
}

/// Whether [`arrange_best`] may move part `i` to the other face when the parts do not fit on
/// the faces they have: a part nobody placed (not fixed, no face stated), not a connector and
/// with no hole.
fn may_change_face(i: usize, part: &PartAt<'_>, fixed: &[bool], options: &PlaceOptions) -> bool {
    !fixed[i]
        && !options.sides.contains_key(&part.refdes)
        && !is_connector(part)
        && !is_through(part)
}

/// What a part adds to the load of its face when the free parts are shared between the faces:
/// its courtyard and the gaps around it. A part the layout fixes that the person said hangs
/// over an edge counts only as its courtyard clipped to the outline of the size `fit`, the
/// part of it that takes room on the board, as [`fixed_needs`] counts it. A part that is not
/// fixed has no known place against the outline, so it counts whole.
fn face_load(part: &PartAt<'_>, fixed: bool, fit: (f64, f64), options: &PlaceOptions) -> f64 {
    let mut court = part.courtyard();
    if fixed && options.overhang.contains_key(&part.refdes) {
        let outline = Rect::new(ORIGIN, Pt::new(ORIGIN.x + fit.0, ORIGIN.y + fit.1));
        court = netsmith_pcb::clip_to_outline(&court, &outline);
    }
    (court.width() + GAP_X) * (court.height() + GAP_Y)
}

/// Turn the part whose courtyard is too big for the outline to fit in the turn it has, and
/// fits it turned a quarter (PROVISIONAL, ADR 0033): the rows, which are where the annealer
/// starts, never turn a part, and a part longer than the outline's short side starts far
/// outside it. The turn is by 90 degrees (then 270, if its requirements rule the first
/// out), so the same input gives the same board. A part with requirements on its face or
/// its position is turned like any other, to a turn they allow; one whose requirements
/// state a rotation keeps to the turns they leave, and if none of them fits, the error names
/// it. A part that fits as it is, one that fits in neither turn (the annealer tries them
/// all; the error says so, see [`oversize`]), one the layout file locks and one that may hang
/// over an edge stay as they are. A part whose `.place.turn_step` is 45 (issue #1046) and
/// that fits in no right angle is turned to the first step of 45 degrees from its turn that
/// fits, if one does.
fn turn_to_fit(parts: &mut [PartAt<'_>], fixed: &[bool], options: &PlaceOptions) {
    let Some(fit) = options.fit else { return };
    let (width, height) = fit_inside(fit, options);
    for (i, part) in parts.iter_mut().enumerate() {
        if fixed[i] || options.overhang.contains_key(&part.refdes) {
            continue;
        }
        let court = part.courtyard();
        let fits = |w: f64, h: f64| w <= width + 1e-9 && h <= height + 1e-9;
        if fits(court.width(), court.height()) {
            continue;
        }
        let want = options.wants.get(&part.refdes);
        let allowed = |angle: f64| want.is_none_or(|w| w.allows(angle));
        let quarter = fits(court.height(), court.width())
            .then(|| {
                [90.0, 270.0]
                    .into_iter()
                    .map(|extra| (part.pose.rotation() + extra).rem_euclid(360.0))
                    .find(|&angle| allowed(angle))
            })
            .flatten();
        // A part that may turn by 45 degrees (issue #1046) and fits in no right angle tries
        // the turns between them, in order, the first whose courtyard's box fits.
        let between = || {
            let w = want.filter(|w| w.step != netsmith_pcb::RIGHT)?;
            (1..w.turns())
                .map(|k| (part.pose.rotation() + w.step * k as f64).rem_euclid(360.0))
                .find(|&angle| {
                    let c = part.footprint.courtyard.rotated_for(part.mirrored(), angle);
                    allowed(angle) && fits(c.width(), c.height())
                })
        };
        if let Some(angle) = quarter.or_else(between) {
            part.pose.set_rotation(angle);
        }
    }
}

/// Where every part is and in what state, from what the annealer ended with.
fn part_states(parts: &[PartAt<'_>], fixed: &[bool], ended: &Ended) -> Vec<PartState> {
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut state: Vec<String> = ended
                .outside_parts
                .iter()
                .filter(|o| o.part == p.refdes)
                .flat_map(|o| o.why.iter().cloned())
                .collect();
            state.extend(ended.overlapping.iter().filter_map(|o| {
                let named = |r: &String| ended.member(r);
                let other = if o.a == p.refdes {
                    &o.b
                } else if o.b == p.refdes {
                    &o.a
                } else {
                    return None;
                };
                Some(format!(
                    "its courtyard overlaps that of {} by {:.2} mm2 ({:.2} x {:.2} mm)",
                    named(other),
                    o.area,
                    o.size.0,
                    o.size.1
                ))
            }));
            let court = p.courtyard();
            PartState {
                part: p.refdes.clone(),
                path: p.path.clone(),
                kind: p.kind.clone(),
                side: p.pose.side,
                at: (p.pose.at_mm().x - ORIGIN.x, p.pose.at_mm().y - ORIGIN.y),
                rotation: p.pose.rotation(),
                size: (court.width(), court.height()),
                fixed: fixed[i],
                state,
            }
        })
        .collect()
}

/// Whether the courtyards could fit `fit` on the faces they are on: the area of those on a
/// face, with a hole on both, must not be more than what is left inside the margin. Parts
/// that may hang over the edge are not counted, for it is not known how much of them is
/// inside.
fn could_fit(parts: &[PartAt<'_>], fit: (f64, f64), options: &PlaceOptions) -> bool {
    let (load, inside) = face_loads(parts, fit, options);
    load[0] <= inside + 1e-9 && load[1] <= inside + 1e-9
}

/// What the courtyards certainly take on the front and on the back, on the faces the parts are
/// on now, and what one face holds inside the margin, in mm2: [`could_fit`]'s numbers.
fn face_loads(parts: &[PartAt<'_>], fit: (f64, f64), options: &PlaceOptions) -> ([f64; 2], f64) {
    let inside = (fit.0 - 2.0 * options.wall()).max(0.0) * (fit.1 - 2.0 * options.wall()).max(0.0);
    let mut load = [0.0f64; 2];
    for p in parts
        .iter()
        .filter(|p| !options.overhang.contains_key(&p.refdes))
    {
        // The area the courtyard's shapes cover (not the box round them, which a part with
        // two rows of pads does not take).
        let shapes = p.courtyards();
        let area = Rect::union_area(&shapes);
        if is_through(p) {
            // On a face the footprint draws no courtyard for, the part takes only its pads
            // (`PartAt::room_on`; the pads' own area is what is certainly taken).
            for (k, face) in [Side::Front, Side::Back].into_iter().enumerate() {
                // Pins with a stated protrusion may be stood over: nothing is certainly taken
                // there (`netsmith_pcb::judge_protrusion`).
                if netsmith_pcb::may_be_covered(p, face) {
                    continue;
                }
                load[k] += p
                    .room_on(face, 0.0, &shapes)
                    .iter()
                    .map(|r| r.width() * r.height())
                    .sum::<f64>();
            }
        } else {
            load[usize::from(p.pose.side == Side::Back)] += area;
        }
    }
    (load, inside)
}

/// The rows arrangement of the parts that are not fixed, with the fixed ones where they stay.
fn arrange_free(parts: &mut [PartAt<'_>], fixed: &[bool], options: &PlaceOptions) -> Arrangement {
    let order = initial_order(parts, fixed);
    let mut arrangement = arrange(parts, &order, options);
    // The fixed parts are where the layout put them; the outline must hold them too.
    if let Some(needs) = fixed_needs(parts, fixed, options) {
        arrangement.needs.0 = arrangement.needs.0.max(needs.0);
        arrangement.needs.1 = arrangement.needs.1.max(needs.1);
        arrangement.outline.max.x = arrangement
            .outline
            .max
            .x
            .max(ORIGIN.x + arrangement.needs.0.ceil());
        arrangement.outline.max.y = arrangement
            .outline
            .max
            .y
            .max(ORIGIN.y + arrangement.needs.1.ceil());
    }
    arrangement
}

/// What the fixed parts need of the outline, with the margin beyond them. A fixed part that
/// the person said hangs over an edge of a given size counts only as its courtyard clipped to
/// the outline, and needs no margin on the side it hangs over.
fn fixed_needs(parts: &[PartAt<'_>], fixed: &[bool], options: &PlaceOptions) -> Option<(f64, f64)> {
    let outline = options
        .fit
        .map(|(w, h)| Rect::new(ORIGIN, Pt::new(ORIGIN.x + w, ORIGIN.y + h)));
    parts
        .iter()
        .zip(fixed)
        .filter(|(_, f)| **f)
        .map(|(p, _)| {
            let court = p.courtyard();
            match (&outline, options.overhang.get(&p.refdes)) {
                (Some(outline), Some(declared)) => {
                    overhang_needs(&court, outline, declared.edges(), options.wall())
                }
                _ => (
                    court.max.x - ORIGIN.x + options.wall(),
                    court.max.y - ORIGIN.y + options.wall(),
                ),
            }
        })
        .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
}

/// How many more tries a placement that ended a hair short is given. The placer had no retry
/// of its own before (B5, PROVISIONAL), so this is a small fixed number.
const RETRIES: u64 = 4;
/// A run that ended with more offenders than this is not tried again: another seed does not
/// turn a crowd of overlaps into a placement.
const RETRY_WORTH: usize = 12;
/// A part is large when its courtyard is at least this share of what one face holds inside
/// the margin (B2, PROVISIONAL).
const LARGE_SHARE: f64 = 0.10;

/// A seed derived from `seed` for the `k`th try, the same on every machine.
fn derived_seed(seed: u64, k: u64) -> u64 {
    let mut z = seed.wrapping_add(k.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The parts the annealer has trouble bringing inside, largest first: free parts whose
/// courtyard is a tenth of a face or more.
fn large_parts(
    parts: &[PartAt<'_>],
    fixed: &[bool],
    options: &PlaceOptions,
    region: Rect,
) -> Vec<usize> {
    let face = (region.width() - 2.0 * options.wall()).max(0.0)
        * (region.height() - 2.0 * options.wall()).max(0.0);
    let area = |p: &PartAt| p.courtyard().width() * p.courtyard().height();
    let mut large: Vec<usize> = (0..parts.len())
        .filter(|&i| {
            !fixed[i]
                && !options.overhang.contains_key(&parts[i].refdes)
                && !is_connector(&parts[i])
                && area(&parts[i]) >= LARGE_SHARE * face
        })
        .collect();
    large.sort_by(|&a, &b| area(&parts[b]).total_cmp(&area(&parts[a])).then(a.cmp(&b)));
    large.truncate(3);
    large
}

/// Put each large part in the corner of `region` where it clashes with nothing that stays
/// (the parts already fixed, the parts put before it, the keepouts), turned as it is, with
/// its reference text on the side toward the middle, and mark it fixed for the run. A part
/// with no clear corner is left to the annealer. Deterministic: the corners are taken in
/// the order top left, top right, bottom left, bottom right.
fn put_large_in_corners(
    parts: &mut [PartAt<'_>],
    frozen: &mut [bool],
    large: &[usize],
    options: &PlaceOptions,
    region: Rect,
) {
    let wall = options.wall();
    let inner = Rect::new(
        Pt::new(region.min.x + wall, region.min.y + wall),
        Pt::new(region.max.x - wall, region.max.y - wall),
    );
    let share = |a: &Rect, b: &Rect| {
        (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0)
            * (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0)
    };
    for &i in large {
        parts[i].pose.set_at_mm(Pt::default());
        let court = parts[i].courtyard();
        let up = |v: f64| (v / 0.05 - 1e-9).ceil() * 0.05;
        let down = |v: f64| (v / 0.05 + 1e-9).floor() * 0.05;
        // (x, y, side of the reference text) of the origin at each corner.
        let corners = [
            (
                up(inner.min.x - court.min.x),
                up(inner.min.y - court.min.y),
                ReferenceSide::Below,
            ),
            (
                down(inner.max.x - court.max.x),
                up(inner.min.y - court.min.y),
                ReferenceSide::Below,
            ),
            (
                up(inner.min.x - court.min.x),
                down(inner.max.y - court.max.y),
                ReferenceSide::Above,
            ),
            (
                down(inner.max.x - court.max.x),
                down(inner.max.y - court.max.y),
                ReferenceSide::Above,
            ),
        ];
        for (x, y, text) in corners {
            let mut at = Pt::new(tidy(x), tidy(y));
            if let Some(want) = options.wants.get(&parts[i].refdes) {
                at = want.clamp(parts[i].pose.rotation(), at);
            }
            parts[i].pose.set_at_mm(at);
            let room = parts[i].courtyard();
            let clear = inner.contains(&room)
                && options.keepouts.iter().all(|k| share(&room, k) < 1e-6)
                && parts.iter().enumerate().all(|(j, q)| {
                    j == i
                        || !(frozen[j] || options.fixed.contains_key(&q.refdes))
                        || (q.pose.side != parts[i].pose.side
                            && !is_through(q)
                            && !is_through(&parts[i]))
                        || share(&room, &q.courtyard()) < 1e-6
                });
            if clear {
                parts[i].pose.reference_side = text;
                frozen[i] = true;
                break;
            }
            parts[i].pose.set_at_mm(Pt::default());
        }
    }
}

/// Try a placement that ended a hair short again, up to [`RETRIES`] times: from the rows,
/// with the largest parts put in corners first (B2) and a seed derived from the given one
/// (B5), keeping the run that missed by least. Returns it and the number of runs made,
/// the first included. The same input gives the same result: nothing here reads a clock or a
/// random source.
fn retry(
    parts: &mut [PartAt<'_>],
    problem: &Problem,
    rows_at: &[(Pt, f64, ReferenceSide)],
    first: Outcome,
    options: &PlaceOptions,
) -> (Outcome, usize) {
    let mut best_poses = snapshot(parts);
    let mut best = first;
    let large = large_parts(parts, problem.fixed, options, problem.region);
    let mut tries = 1;
    for k in 1..=RETRIES {
        // A spent limit keeps the closest run so far (issue #764).
        if netsmith_core::job::spent() {
            break;
        }
        restore(parts, rows_at.to_vec());
        let mut frozen = problem.fixed.to_vec();
        put_large_in_corners(parts, &mut frozen, &large, options, problem.region);
        let seed = if k == 1 && !large.is_empty() {
            problem.seed
        } else {
            derived_seed(problem.seed, k)
        };
        let attempt = Problem {
            fixed: &frozen,
            seed,
            ..*problem
        };
        let outcome = anneal::anneal(parts, &attempt, 1.0);
        tries += 1;
        report_run(tries, options.fit, &outcome);
        if outcome.feasible {
            return (outcome, tries);
        }
        if outcome.ended.badness() < best.ended.badness() {
            best = outcome;
            best_poses = snapshot(parts);
        }
    }
    restore(parts, best_poses);
    (best, tries)
}

/// Tells the job's progress how a run of the annealer ended (issue #764): `placer runs`, the
/// run's number for this seed, and what was still out, the worst by name.
/// A run in a fixed size says it (`run 2 in 35.0 x 60.0 mm: ...`); one with no size, which
/// finds the size the parts need, says that (`run 1 sized to the parts: placed`).
fn report_run(run: usize, fit: Option<(f64, f64)>, outcome: &Outcome) {
    netsmith_core::job::report_detail("placer runs", run as u64, None, || {
        let ended = if outcome.feasible {
            "placed".to_string()
        } else {
            outcome.ended.summary(3)
        };
        match fit {
            Some((w, h)) => format!("run {run} in {w:.1} x {h:.1} mm: {ended}"),
            None => format!("run {run} sized to the parts: {ended}"),
        }
    });
}

/// Tells the job's progress, before the placer tries a fixed size, what the courtyards need on
/// each face and what a face holds inside the margin (issue #764), as [`could_fit`] counts
/// them, so that a board that cannot fit says so before the search and not after it.
fn report_area(parts: &[PartAt<'_>], fit: (f64, f64), options: &PlaceOptions) {
    netsmith_core::job::report_detail("placer runs", 0, None, || {
        let (load, inside) = face_loads(parts, fit, options);
        let verdict = if load[0] + load[1] > 2.0 * inside + 1e-9 {
            ": more than both faces hold, so the parts cannot fit"
        } else if load[0] > inside + 1e-9 || load[1] > inside + 1e-9 {
            ": more than one face holds, so parts must change face"
        } else {
            ""
        };
        format!(
            "the courtyards need {:.0} mm2 on the front and {:.0} mm2 on the back, and each face of the {:.1} x {:.1} mm outline holds {:.0} mm2 inside its margin{verdict}",
            load[0], load[1], fit.0, fit.1, inside
        )
    });
}

/// The refusal of a board whose courtyards alone are more than both faces of the size to fit
/// hold inside the margin (issue #819), before the annealer runs: whatever the placer does with
/// the faces, the courtyards do not fit, so trying takes as long as a placement and only says
/// so afterwards. `None` where the courtyards could fit (or `options` state no size), and the
/// placer goes on. It is the area [`face_loads`] counts (the courtyards that certainly take
/// room, the pads of a part on the face it draws no courtyard for) against both faces, so a
/// board it refuses is one that [`report_area`] says `cannot fit`; the sizes the rows need
/// and the parts bigger than the outline are given as after a run, and there is no run to
/// list the overlaps of (`ended` is `None`, `parts` is empty), which makes
/// [`DoesNotFit::seed_may_help`] false, so no other seed is tried.
pub(crate) fn refuse_dense(parts: &[PartAt<'_>], options: &PlaceOptions) -> Option<DoesNotFit> {
    let fit = options.fit?;
    let (load, inside) = face_loads(parts, fit, options);
    let (taken, held) = (load[0] + load[1], 2.0 * inside);
    if taken <= held + 1e-9 {
        return None;
    }
    // The rows' size is the measure of by how much, as when a run ends: they are made of a
    // copy, for the caller's parts are not moved.
    let mut rows = parts.to_vec();
    let fixed = apply_fixed(&mut rows, options);
    let needs = arrange_free(&mut rows, &fixed, options).needs;
    Some(DoesNotFit {
        wall: options.wall(),
        needs,
        outline: fit,
        oversize: check_oversize(&rows, &fixed, options, fit),
        area: (taken, held),
        parts: Box::new([]),
        requirements: None,
        ended: None,
    })
}

/// What `refine` is told of the try it is.
#[derive(Clone, Copy)]
struct Stage {
    /// Whether the rows fit the size.
    rows_fit: bool,
    /// Whether a run that ends short is tried again (B5, PROVISIONAL).
    retries: bool,
}

/// Anneal the parts that are not fixed inside the outline the rows made, and fit the
/// outline to the result if the board was not given a size. Falls back to the rows if the
/// annealer cannot place every part clear of the others and the rows fit; if they do not
/// (`rows_fit` is false) the parts do not fit the size, and the error says what the annealer
/// ended with.
fn refine(
    parts: &mut [PartAt<'_>],
    nets: &[BoardNet],
    options: &PlaceOptions,
    context: &Context,
    fixed: &[bool],
    rows: &Arrangement,
    stage: Stage,
) -> Result<Rect, DoesNotFit> {
    let Stage { rows_fit, retries } = stage;
    let rows_at = snapshot(parts);
    let mut region = rows.outline;
    if let Some(size) = options.fit {
        region = Rect::new(ORIGIN, Pt::new(ORIGIN.x + size.0, ORIGIN.y + size.1));
    }
    for k in options
        .keepouts
        .iter()
        .chain(options.height_zones.iter().map(|z| &z.rect))
        .chain(options.face_keepouts.iter().map(|k| &k.rect))
    {
        if options.fit.is_none() {
            region = region.union(&k.expanded(options.wall()));
        }
    }
    // Where a requirement puts a part is part of the board.
    let wants = wants_of(parts, options);
    let overhangs = overhangs_of(parts, options);
    for (part, want) in parts.iter().zip(&wants) {
        if let (Some(extent), None) = (want.as_ref().and_then(Want::extent), options.fit) {
            let size = part.courtyard();
            let reach = size.width().max(size.height());
            region = region.union(&extent.expanded(reach + options.wall()));
        }
    }
    // A relation may ask for more room than the rows leave: the far part must be able to
    // be as far from the near one as the window says.
    if options.fit.is_none() {
        let reach = options
            .offsets
            .iter()
            .flat_map(|o| [o.lo, o.hi])
            .filter(|v| v.is_finite())
            .map(f64::abs)
            // So may a distance two parts keep (`keep`, issue 1277).
            .chain(
                parts
                    .iter()
                    .flat_map(|p| p.apart.iter().map(|a| a.distance)),
            )
            .fold(0.0, f64::max);
        if reach > 0.0 {
            region = region.expanded(reach);
        }
    }
    let problem = Problem {
        nets,
        rules: context.rules,
        planes: context.planes,
        signal_layers: context.signal_layers,
        region,
        corner_radius: context.corner_radius,
        fixed,
        keepouts: &options.keepouts,
        cutouts: &options.cutouts,
        open_outside: &options.outside,
        pours: context.pours,
        seed: options.seed,
        wants: &wants,
        offsets: &options.offsets,
        overhangs: &overhangs,
        outline: region,
        zones: &options.height_zones,
        carried: &options.carried,
        face_keepouts: &options.face_keepouts,
        pairs: context.pairs,
        overflow: options.track_overflow,
        escape_room: options.escape_room,
        pin_distances: &options.pin_distances,
        rf_nets: &options.rf_nets,
        net_currents: &options.net_currents,
        routing: options.routing_objective,
    };
    let mut outcome = anneal::anneal(parts, &problem, 1.0);
    let mut tries = 1;
    report_run(tries, options.fit, &outcome);
    // A fault that holds wherever its parts may be is in every run, whatever its seed: the
    // refusal is this run's, with no retry (issue #1891).
    if !outcome.feasible && !rows_fit && options.fit.is_some() {
        let settled: Vec<bool> = (0..parts.len())
            .map(|i| !may_change_face(i, &parts[i], fixed, options))
            .collect();
        outcome.ended.lasting =
            anneal::lasting_fault(parts, &problem, &settled).map(|(why, _)| why);
    }
    // A run that ends a hair short is tried again (B2 and B5, PROVISIONAL), only where the
    // answer would be a refusal and the courtyards could fit.
    if !outcome.feasible
        && outcome.ended.lasting.is_none()
        && retries
        && !rows_fit
        && options
            .fit
            .is_some_and(|fit| could_fit(parts, fit, options))
        && outcome.ended.names().len() <= RETRY_WORTH
    {
        (outcome, tries) = retry(parts, &problem, &rows_at, outcome, options);
    }
    outcome.ended.tries = tries;
    if !outcome.feasible {
        if let (Some(fit), false) = (options.fit, rows_fit) {
            let room = fit_inside(fit, options);
            let area = parts
                .iter()
                .filter(|p| !options.overhang.contains_key(&p.refdes))
                .map(|p| {
                    let c = p.courtyard();
                    c.width() * c.height()
                })
                .sum();
            return Err(DoesNotFit {
                wall: options.wall(),
                needs: rows.needs,
                outline: fit,
                oversize: check_oversize(parts, fixed, options, fit),
                area: (area, 2.0 * room.0 * room.1),
                parts: part_states(parts, fixed, &outcome.ended).into_boxed_slice(),
                requirements: None,
                ended: Some(Box::new(outcome.ended)),
            });
        }
        restore(parts, rows_at);
        // The rows do not know the requirements: put the parts they govern in them.
        for (part, want) in parts.iter_mut().zip(&wants) {
            if let Some(want) = want {
                part.pose
                    .set_at_mm(want.clamp(part.pose.rotation(), part.pose.at_mm()));
            }
        }
        return Ok(rows.outline.union(&region));
    }
    if options.fit.is_some() {
        return Ok(region);
    }
    // Without a size the board is as big as the parts need.
    let Some((court, all)) = boxes(parts, context.rules) else {
        return Ok(region);
    };
    let (needs, lo, hi) = needs_with_fiducials(court, all, options.wall(), parts, context.rules);
    let size = (needs.0.ceil(), needs.1.ceil());
    let pinned = fixed.iter().any(|&f| f)
        || !options.keepouts.is_empty()
        || !options.height_zones.is_empty()
        || !options.face_keepouts.is_empty()
        || !options.wants.is_empty();
    if pinned {
        let width = (court.max.x + hi.0 - ORIGIN.x).max(size.0).ceil();
        let height = (court.max.y + hi.1 - ORIGIN.y).max(size.1).ceil();
        return Ok(Rect::new(
            ORIGIN,
            Pt::new(ORIGIN.x + width, ORIGIN.y + height),
        ));
    }
    // Move everything so that the parts are inside the new outline, a whole number of units.
    let shift = Pt::new(
        ((ORIGIN.x + lo.0 + (size.0 - needs.0) / 2.0 - court.min.x) / 0.05).round() * 0.05,
        ((ORIGIN.y + lo.1 + (size.1 - needs.1) / 2.0 - court.min.y) / 0.05).round() * 0.05,
    );
    for p in parts.iter_mut() {
        p.pose.set_at_mm(Pt::new(
            tidy(p.pose.at_mm().x + shift.x),
            tidy(p.pose.at_mm().y + shift.y),
        ));
    }
    Ok(Rect::new(
        ORIGIN,
        Pt::new(ORIGIN.x + size.0, ORIGIN.y + size.1),
    ))
}

/// [`crate::lasting_fault`] of `board`, with the options the placer was told (the requirements'
/// windows and faces in them).
pub(crate) fn lasting_on(
    board: &netsmith_pcb::stage::Placed,
    options: &PlaceOptions,
) -> Option<(String, Vec<String>)> {
    let mut parts: Vec<PartAt<'_>> = board
        .designed
        .parts
        .iter()
        .zip(&board.poses)
        .map(|(p, pose)| PartAt::new(p, *pose))
        .collect();
    let fixed: Vec<bool> = parts
        .iter()
        .map(|p| options.fixed.contains_key(&p.refdes))
        .collect();
    let settled: Vec<bool> = (0..parts.len())
        .map(|i| !may_change_face(i, &parts[i], &fixed, options))
        .collect();
    let wants = wants_of(&parts, options);
    let overhangs = overhangs_of(&parts, options);
    let problem = Problem {
        nets: &board.designed.nets,
        rules: &board.designed.rules,
        planes: &[],
        signal_layers: 2,
        region: board.designed.outline,
        corner_radius: board.designed.corner_radius,
        fixed: &fixed,
        keepouts: &options.keepouts,
        cutouts: &options.cutouts,
        open_outside: &options.outside,
        pours: !board.designed.pours.is_empty(),
        seed: options.seed,
        wants: &wants,
        offsets: &options.offsets,
        overhangs: &overhangs,
        outline: board.designed.outline,
        zones: &options.height_zones,
        carried: &options.carried,
        face_keepouts: &options.face_keepouts,
        pairs: &[],
        overflow: 0.0,
        escape_room: 0.0,
        pin_distances: &options.pin_distances,
        rf_nets: &[],
        net_currents: &[],
        routing: 0.0,
    };
    anneal::lasting_fault(&mut parts, &problem, &settled)
}

/// Anneal the parts that are not fixed where they are, inside `region`, clear of `keepouts`.
/// Returns whether every part was placed clear of the others; if not, nothing is changed.
pub(crate) fn anneal_within(
    parts: &mut [PartAt<'_>],
    nets: &[BoardNet],
    options: &PlaceOptions,
    context: &Context,
    region: Rect,
    keepouts: &[Rect],
) -> bool {
    let before = snapshot(parts);
    let fixed = apply_fixed(parts, options);
    let wants = wants_of(parts, options);
    let overhangs = overhangs_of(parts, options);
    let problem = Problem {
        nets,
        rules: context.rules,
        planes: context.planes,
        signal_layers: context.signal_layers,
        region,
        corner_radius: context.corner_radius,
        fixed: &fixed,
        keepouts,
        cutouts: &options.cutouts,
        open_outside: &options.outside,
        pours: context.pours,
        seed: options.seed,
        wants: &wants,
        offsets: &options.offsets,
        overhangs: &overhangs,
        outline: region,
        zones: &options.height_zones,
        carried: &options.carried,
        face_keepouts: &options.face_keepouts,
        pairs: context.pairs,
        overflow: options.track_overflow,
        escape_room: options.escape_room,
        pin_distances: &options.pin_distances,
        rf_nets: &options.rf_nets,
        net_currents: &options.net_currents,
        routing: options.routing_objective,
    };
    let outcome = anneal::anneal(parts, &problem, 1.0);
    if !outcome.feasible {
        restore(parts, before);
    }
    outcome.feasible
}

/// Why some parts of a board could not be placed.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaceError {
    /// A reference designator the board does not have.
    NoPart { refdes: String },
    /// The parts do not fit the region without overlapping what is there.
    Crowded {
        region: Rect,
        parts: Vec<String>,
        /// The path in the design of each of `parts`, for the message.
        paths: Vec<String>,
        /// The courtyard area of the parts and the region's free area, in mm squared.
        needs: f64,
        free: f64,
    },
}

impl std::fmt::Display for PlaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPart { refdes } => write!(f, "the board has no part `{refdes}` to place"),
            Self::Crowded {
                region,
                parts,
                paths,
                needs,
                free,
            } => write!(
                f,
                "{} part(s) ({}) with {needs:.0} mm2 of courtyard do not fit the region {:.1} x {:.1} mm at ({:.1}, {:.1}), which has {free:.0} mm2 free of other parts",
                parts.len(),
                parts
                    .iter()
                    .zip(
                        paths
                            .iter()
                            .map(String::as_str)
                            .chain(std::iter::repeat(""))
                    )
                    .map(|(r, p)| netsmith_pcb::board_member(p, r))
                    .collect::<Vec<_>>()
                    .join(", "),
                region.width(),
                region.height(),
                region.min.x,
                region.min.y,
            ),
        }
    }
}

impl std::error::Error for PlaceError {}

/// Place only the parts named by reference designator, inside `region` (in board
/// coordinates, mm), and leave every other part where it is: the others are obstacles, and
/// their pads pull on the nets of the parts placed. The same board, parts, region and seed
/// always give the same positions. This is what regenerating one module is made of.
///
/// Nothing is changed if the parts do not fit.
pub fn place_subset(
    placed: &mut netsmith_pcb::stage::Placed,
    parts: &[&str],
    region: Rect,
    seed: u64,
) -> Result<(), PlaceError> {
    let board = placed;
    for r in parts {
        if board.designed().part(r).is_none() {
            return Err(PlaceError::NoPart {
                refdes: (*r).to_string(),
            });
        }
    }
    let fixed: Vec<bool> = board
        .designed
        .parts
        .iter()
        .map(|p| !parts.contains(&p.refdes.as_str()))
        .collect();
    let mut keepouts: Vec<Rect> = board
        .keepout_areas()
        .into_iter()
        .filter(|k| {
            k.forbids_parts_on(Side::Front) && k.forbids_parts_on(Side::Back) && k.carrier.is_none()
        })
        .map(|k| k.rect)
        .collect();
    let cutouts: Vec<Rect> = board
        .designed()
        .cutout_shapes()
        .into_iter()
        .map(|(_, s)| s.rect)
        .chain(board.designed().outside_boxes())
        .collect();
    keepouts.extend(cutouts.iter().copied());
    let outside: Vec<(Rect, Edges)> = board
        .designed
        .polygon
        .as_ref()
        .map(|p| {
            p.outside_pieces()
                .into_iter()
                .flat_map(|(boxes, sides)| boxes.into_iter().map(move |b| (b, sides)))
                .collect()
        })
        .unwrap_or_default();
    let planes: Vec<String> = board
        .designed
        .planes
        .iter()
        .map(|p| p.net.clone())
        .collect();
    let zones = board.height_zones();
    let carried = board.carried_zones();
    let faces = board.face_keepouts();
    let pairs = board.designed().diff_pairs();
    let overhangs: Vec<Edges> = board
        .designed
        .parts
        .iter()
        .map(|p| {
            board
                .designed
                .overhang
                .get(&p.refdes)
                .map(Overhang::edges)
                .unwrap_or_default()
        })
        .collect();
    // The region the parts may be in is the outline's part of the region.
    let region = Rect::new(
        Pt::new(
            region.min.x.max(board.designed.outline.min.x),
            region.min.y.max(board.designed.outline.min.y),
        ),
        Pt::new(
            region.max.x.min(board.designed.outline.max.x),
            region.max.y.min(board.designed.outline.max.y),
        ),
    );
    let problem = Problem {
        nets: &board.designed.nets,
        rules: &board.designed.rules,
        planes: &planes,
        signal_layers: 2 + board.designed().signal_layers().len(),
        region: board.designed.outline,
        corner_radius: board.designed.corner_radius,
        fixed: &fixed,
        keepouts: &keepouts,
        cutouts: &cutouts,
        open_outside: &outside,
        pours: !board.designed.pours.is_empty(),
        seed: seed ^ scope_of(parts),
        wants: &[],
        offsets: &[],
        overhangs: &overhangs,
        outline: board.designed.outline,
        zones: &zones,
        carried: &carried,
        face_keepouts: &faces,
        pairs: &pairs,
        overflow: 0.0,
        escape_room: 0.0,
        pin_distances: &[],
        rf_nets: &[],
        net_currents: &[],
        routing: 0.0,
    };
    // The parts are kept in the region by a keepout round it.
    let mut walls = keepouts.clone();
    let o = board.designed.outline;
    let big = 1.0e4;
    walls.extend([
        Rect::new(
            Pt::new(o.min.x - big, o.min.y - big),
            Pt::new(region.min.x, o.max.y + big),
        ),
        Rect::new(
            Pt::new(region.max.x, o.min.y - big),
            Pt::new(o.max.x + big, o.max.y + big),
        ),
        Rect::new(
            Pt::new(o.min.x - big, o.min.y - big),
            Pt::new(o.max.x + big, region.min.y),
        ),
        Rect::new(
            Pt::new(o.min.x - big, region.max.y),
            Pt::new(o.max.x + big, o.max.y + big),
        ),
    ]);
    let problem = Problem {
        keepouts: &walls,
        ..problem
    };
    // The parts the annealer moves: each one's facts, with its pose; the poses go back to the
    // board after.
    let mut work: Vec<PartAt<'_>> = board
        .designed
        .parts
        .iter()
        .zip(&board.poses)
        .map(|(p, pose)| PartAt::new(p, *pose))
        .collect();
    let before = snapshot(&work);
    let outcome = anneal::anneal(&mut work, &problem, 1.0);
    if !outcome.feasible {
        restore(&mut work, before);
    }
    let poses: Vec<Pose> = work.iter().map(|p| p.pose).collect();
    let feasible = outcome.feasible;
    if !feasible {
        let moved: Vec<&PartAt<'_>> = work
            .iter()
            .filter(|p| parts.contains(&p.refdes.as_str()))
            .collect();
        let needs = moved
            .iter()
            .map(|p| p.courtyard().width() * p.courtyard().height())
            .sum();
        let overlap = |a: &Rect, b: &Rect| {
            (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0)
                * (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0)
        };
        let used: f64 = work
            .iter()
            .filter(|p| !parts.contains(&p.refdes.as_str()))
            .map(|p| overlap(&p.courtyard(), &region))
            .sum();
        let path_of = |r: &str| {
            board
                .designed
                .parts
                .iter()
                .find(|p| p.refdes == r)
                .map_or(String::new(), |p| p.path.clone())
        };
        let error = PlaceError::Crowded {
            region,
            parts: parts.iter().map(|s| s.to_string()).collect(),
            paths: parts.iter().map(|s| path_of(s)).collect(),
            needs,
            free: (region.width() * region.height() - used).max(0.0),
        };
        board.poses = poses;
        return Err(error);
    }
    board.poses = poses;
    Ok(())
}

/// A number from the names of the parts being placed, so that placing one module does not
/// use the random numbers of placing another.
fn scope_of(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for part in parts {
        for b in part.bytes().chain([0]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use netsmith_core::{Design, Net, Part, PinRef};

    use std::collections::BTreeMap;

    use netsmith_pcb::Fixed;

    use crate::testlib::{fixtures, led_design};
    use netsmith_pcb::{PartGuideline, stage};

    use super::*;

    fn refusal(tries: usize) -> DoesNotFit {
        DoesNotFit {
            needs: (30.0, 40.0),
            outline: (35.0, 60.0),
            ended: Some(Box::new(Ended {
                tries,
                outside: 1,
                outside_parts: vec![netsmith_pcb::OutsideAt {
                    part: "U1".into(),
                    why: vec!["0.004 mm inside the 0.75 mm margin at the left edge".into()],
                    worst: 0.004,
                }],
                ..Ended::default()
            })),
            wall: 0.75,
            oversize: Vec::new(),
            area: (100.0, 3000.0),
            parts: Box::default(),
            requirements: None,
        }
    }

    #[test]
    fn a_refusal_says_how_many_tries_were_made_and_shows_a_small_shortfall_with_its_digits() {
        let message = refusal(5).to_string();
        assert!(message.contains("U1 0.004"), "{message}");
        assert!(!message.contains("U1 0.00 "), "{message}");
        assert!(
            message.contains("the placer made 5 tries (the first, then 4 more"),
            "{message}"
        );
        // One try is not worth a line.
        assert!(!refusal(1).to_string().contains("tries"));
    }

    #[test]
    fn a_refusal_names_what_blocks_it_by_member_path_and_by_how_much() {
        let state = |part: &str, path: &str| PartState {
            part: part.into(),
            path: path.into(),
            kind: "Capacitor".into(),
            side: Side::Front,
            at: (0.0, 0.0),
            rotation: 0.0,
            size: (1.0, 1.0),
            fixed: false,
            state: Vec::new(),
        };
        let refusal = DoesNotFit {
            needs: (30.0, 20.0),
            outline: (25.0, 20.0),
            ended: Some(Box::new(Ended {
                overlaps: 1,
                outside: 1,
                overlapping: vec![netsmith_pcb::OverlapAt {
                    a: "J2".into(),
                    b: "C37".into(),
                    area: 0.42,
                    size: (0.6, 0.7),
                    at: (1.0, 1.0),
                    nearest: ("left", 1.0),
                    margin: 0.0,
                }],
                outside_parts: vec![netsmith_pcb::OutsideAt {
                    part: "R3".into(),
                    why: vec!["0.80 mm outside the left edge".into()],
                    worst: 0.8,
                }],
                relations: vec![
                    "`stage.r3` is 2 mm from `stage.c1`, and must be within 1 mm".into(),
                ],
                ..Ended::default()
            })),
            wall: 0.5,
            oversize: Vec::new(),
            area: (100.0, 900.0),
            parts: vec![
                state("J2", "usb"),
                state("C37", "vbus.c37"),
                state("R3", ""),
            ]
            .into_boxed_slice(),
            requirements: None,
        };
        assert_eq!(
            refusal.blockers(),
            [
                "the courtyards of `usb` (J2) and `vbus.c37` (C37) overlap by 0.42 mm2",
                "R3: 0.80 mm outside the left edge",
                "`stage.r3` is 2 mm from `stage.c1`, and must be within 1 mm",
            ]
        );
        assert!(
            refusal
                .full_report()
                .contains("\n`usb` (J2) (Capacitor) top at (0.00, 0.00) turned 0 courtyard 1.00 x 1.00 mm: ok\n"),
            "{}",
            refusal.full_report()
        );
        assert!(refusal.seed_may_help());
        assert_eq!(refusal.badness(), (4, 0.8 + 0.42));
        // A refusal the placer did not try is no better for another seed.
        let untried = DoesNotFit {
            ended: None,
            ..refusal
        };
        assert!(!untried.seed_may_help());
    }

    #[test]
    fn the_refusal_lists_and_the_full_report_name_members_by_path() {
        let ended = Ended {
            overlapping: vec![netsmith_pcb::OverlapAt {
                a: "J2".into(),
                b: "C37".into(),
                area: 0.42,
                size: (0.6, 0.7),
                at: (1.0, 1.0),
                nearest: ("left", 1.0),
                margin: 0.0,
            }],
            outside_parts: vec![netsmith_pcb::OutsideAt {
                part: "R3".into(),
                why: vec!["0.80 mm outside the left edge".into()],
                worst: 0.8,
            }],
            paths: [("J2", "usb"), ("C37", "vbus.c37"), ("R3", "stage.r3")]
                .into_iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            ..Ended::default()
        };
        assert_eq!(
            ended.compact(),
            "outside the outline or inside its margin, by mm past what is kept clear: `stage.r3` (R3) 0.80; courtyards overlapping, by mm2: `usb` (J2) and `vbus.c37` (C37) 0.42"
        );
        assert_eq!(
            netsmith_pcb::Oversize {
                part: "J3".into(),
                path: "edge".into(),
                kind: "Connector".into(),
                tried: vec![(0.0, (40.0, 10.0))],
                free: true,
            }
            .to_string(),
            "`edge` (J3) (Connector) has a courtyard of 40.0 x 10.0 mm turned 0 degrees"
        );
        assert_eq!(
            PlaceError::Crowded {
                region: Rect::new(Pt::new(0.0, 0.0), Pt::new(5.0, 4.0)),
                parts: vec!["R1".into(), "R2".into()],
                paths: vec!["stage.r1".into(), String::new()],
                needs: 30.0,
                free: 12.0,
            }
            .to_string(),
            "2 part(s) (`stage.r1` (R1), R2) with 30 mm2 of courtyard do not fit the region 5.0 x 4.0 mm at (0.0, 0.0), which has 12 mm2 free of other parts"
        );
        let mut board = crate::board_from_design(
            &led_design(),
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
        )
        .unwrap();
        for p in &mut board.designed.parts {
            p.path = format!("m.{}", p.refdes.to_lowercase());
        }
        let (a, b) = (
            board.designed.parts[0].refdes.clone(),
            board.designed.parts[1].refdes.clone(),
        );
        let ended = Ended {
            overlapping: vec![netsmith_pcb::OverlapAt {
                a: a.clone(),
                b: b.clone(),
                area: 1.0,
                size: (1.0, 1.0),
                at: (0.0, 0.0),
                nearest: ("left", 0.0),
                margin: 0.0,
            }],
            paths: board
                .parts()
                .map(|p| (p.refdes.clone(), p.path.clone()))
                .collect(),
            ..Ended::default()
        };
        let states = part_states(
            &board.parts().collect::<Vec<_>>(),
            &vec![false; board.designed.parts.len()],
            &ended,
        );
        assert_eq!(states[0].path, format!("m.{}", a.to_lowercase()));
        assert_eq!(
            states[0].state,
            [format!(
                "its courtyard overlaps that of `m.{}` ({b}) by 1.00 mm2 (1.00 x 1.00 mm)",
                b.to_lowercase()
            )]
        );
    }

    #[test]
    fn the_seeds_of_the_retries_are_derived_from_the_given_one_and_differ() {
        let seeds: Vec<u64> = (1..=RETRIES).map(|k| derived_seed(7, k)).collect();
        assert_eq!(
            seeds,
            (1..=RETRIES)
                .map(|k| derived_seed(7, k))
                .collect::<Vec<_>>()
        );
        for (i, a) in seeds.iter().enumerate() {
            assert_ne!(*a, 7);
            assert!(seeds[i + 1..].iter().all(|b| a != b));
        }
        assert_ne!(derived_seed(7, 1), derived_seed(8, 1));
    }

    fn part(refdes: &str, kind: &str, package: Option<&str>) -> Part {
        Part {
            provides: Vec::new(),
            declared_kind: netsmith_testkit::std_kind(kind)
                .and_then(netsmith_core::PartKind::from_word),
            refdes: refdes.into(),
            kind: kind.into(),
            value: "1".into(),
            package: package.map(str::to_string),
            path: String::new(),
            pins: Vec::new(),
        }
    }

    fn board_of(parts: Vec<Part>) -> stage::Placed {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets: vec![Net {
                name: "N".into(),
                pins: vec![PinRef {
                    refdes: "R1".into(),
                    pin: "1".into(),
                }],
            }],
        };
        crate::board_from_design(&design, &netsmith_kicad::Mapping::standard(), &fixtures())
            .unwrap()
    }

    /// The distance from a part's courtyard to the nearest side of the outline.
    fn edge_gap(board: &stage::Placed, refdes: &str) -> f64 {
        let c = board.part(refdes).unwrap().courtyard();
        let o = board.designed.outline;
        (c.min.x - o.min.x)
            .min(o.max.x - c.max.x)
            .min(c.min.y - o.min.y)
            .min(o.max.y - c.max.y)
    }

    #[test]
    fn a_connector_is_at_an_edge_of_the_board() {
        let board = crate::board_from_design(
            &led_design(),
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
        )
        .unwrap();
        let gap = edge_gap(&board, "J1");
        let wall = board.designed.rules.edge_wall();
        assert!((wall - 1e-9..wall + 3.0).contains(&gap), "{gap} mm");
        assert_eq!(board.check_placement(), vec![]);
    }

    /// A connector is a part that provides the standard generic `Connector` (ADR 0068): a part
    /// of a project that does is one whatever its name, and a name that starts like a header's
    /// does not make one.
    #[test]
    fn a_connector_is_found_by_its_kind_not_by_its_name() {
        let mut board = board_of(vec![
            part("J1", "Header1x2", None),
            part("R1", "Resistor", Some("0402")),
        ]);
        assert!(is_connector(&board.part_at(0)));
        board.designed.parts[0].kind = "MolexPicoBlade".into();
        assert!(is_connector(&board.part_at(0)));
        board.designed.parts[0].declared_kind = None;
        assert!(!is_connector(&board.part_at(0)));
        board.designed.parts[0].kind = "HeaderBuffer".into();
        assert!(!is_connector(&board.part_at(0)));
    }

    #[test]
    fn connectors_go_to_the_edges_and_the_other_parts_between_them() {
        let board = board_of(vec![
            part("J1", "Header1x2", None),
            part("J2", "Header1x2", None),
            part("J3", "Header1x2", None),
            part("R1", "Resistor", Some("0402")),
        ]);
        for j in ["J1", "J2", "J3"] {
            let gap = edge_gap(&board, j);
            assert!(
                gap < board.designed.rules.edge_wall() + 3.0,
                "{j} is {gap} mm from the edge"
            );
        }
        assert_eq!(board.check_placement(), vec![]);
    }

    #[test]
    fn the_outline_is_on_whole_millimetres_and_inside_the_sheet() {
        let board = crate::board_from_design(
            &led_design(),
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
        )
        .unwrap();
        assert_eq!(board.designed.outline.min, ORIGIN);
        assert_eq!(board.designed.outline.width().fract(), 0.0);
        assert_eq!(board.designed.outline.height().fract(), 0.0);
    }

    #[test]
    fn many_parts_make_a_board_that_is_wide_as_well_as_tall() {
        // 120 parts of 0805 take about 1300 mm2 with their gaps, a square of 36 mm.
        let parts = (1..=120)
            .map(|i| part(&format!("R{i}"), "Resistor", Some("0805")))
            .collect();
        let board = board_of(parts);
        let (w, h) = (
            board.designed.outline.width(),
            board.designed.outline.height(),
        );
        assert!(
            w > ROW_WIDTH + 2.0 * board.designed.rules.edge_wall(),
            "{w} by {h} mm"
        );
        assert!(h < 2.0 * w, "{w} by {h} mm");
        assert_eq!(board.check_placement(), vec![]);
    }

    fn placed_with(
        parts: Vec<Part>,
        options: &PlaceOptions,
    ) -> Result<stage::Placed, netsmith_pcb::BoardError> {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets: vec![Net {
                name: "N".into(),
                pins: vec![PinRef {
                    refdes: "R1".into(),
                    pin: "1".into(),
                }],
            }],
        };
        crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            options,
        )
    }

    fn resistors(n: usize, package: &str) -> Vec<Part> {
        (1..=n)
            .map(|i| part(&format!("R{i}"), "Resistor", Some(package)))
            .collect()
    }

    fn back(refdes: &[&str]) -> PlaceOptions {
        PlaceOptions {
            sides: refdes.iter().map(|r| (r.to_string(), Side::Back)).collect(),
            ..PlaceOptions::default()
        }
    }

    #[test]
    fn parts_the_placement_puts_on_the_back_are_there_and_the_two_faces_each_have_no_overlap() {
        let board = placed_with(resistors(40, "0603"), &back(&["R1", "R2", "R3", "R4"])).unwrap();
        for r in ["R1", "R2", "R3", "R4"] {
            assert_eq!(board.part(r).unwrap().pose.side, Side::Back, "{r}");
        }
        assert_eq!(board.part("R5").unwrap().pose.side, Side::Front);
        assert_eq!(board.check_placement(), vec![]);
    }

    #[test]
    fn a_part_on_the_back_shares_board_area_with_the_front() {
        // 30 parts on the front alone make rows; the same 30 split in two take half the
        // height, since the faces are laid out in the same area.
        let all = placed_with(resistors(60, "0603"), &PlaceOptions::default()).unwrap();
        let names: Vec<String> = (1..=60).step_by(2).map(|i| format!("R{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let split = placed_with(resistors(60, "0603"), &back(&refs)).unwrap();
        assert!(
            split.designed.outline.width() * split.designed.outline.height()
                < 0.75 * all.designed.outline.width() * all.designed.outline.height(),
            "{:?} against {:?}",
            split.designed.outline,
            all.designed.outline
        );
        assert_eq!(split.check_placement(), vec![]);
    }

    #[test]
    fn courtyards_of_the_two_faces_may_overlap_but_not_over_the_pads_of_a_hole_part() {
        // Through-hole headers (also kept as connectors) among resistors, with resistors on
        // the back all round. The header draws its courtyard on F.CrtYd only, so the back
        // is judged by its pads (ADR 0031).
        let mut parts = resistors(12, "0603");
        parts.push(part("J1", "Header1x2", None));
        parts.push(part("J2", "Header1x2", None));
        let names: Vec<String> = (1..=12).map(|i| format!("R{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let board = placed_with(parts, &back(&refs)).unwrap();
        for j in ["J1", "J2"] {
            let header = board.part(j).unwrap();
            assert_eq!(header.footprint.courtyard_faces, (true, false));
            for r in &refs {
                for pad in &header.footprint.pads {
                    let near = header
                        .pad_bounds(pad)
                        .expanded(board.designed.rules.clearance);
                    assert!(
                        !board.part(r).unwrap().courtyard().overlaps(&near),
                        "{r} over a pad of {j}"
                    );
                }
            }
        }
        assert_eq!(board.check_placement(), vec![]);
    }

    /// The board of `resistors(1 + others)` with R1 made a big part with a hole on `face`
    /// whose footprint draws its courtyard (20 x 20 mm) on the layers `faces` says, and the
    /// others on the other face.
    fn big_hole_part_with_others(face: Side, faces: (bool, bool), others: usize) -> stage::Placed {
        let mut board = board_of(resistors(1 + others, "0603"));
        let court = Rect::new(Pt::new(-10.0, -10.0), Pt::new(10.0, 10.0));
        board.poses[0].side = face;
        let hole = &mut board.designed.parts[0];
        hole.footprint.pads[0].drill = Some(netsmith_pcb::Drill::round(0.8));
        hole.footprint.courtyard = court;
        hole.footprint.courtyard_shapes = vec![court];
        hole.footprint.courtyard_faces = faces;
        for p in &mut board.poses[1..] {
            p.side = if face == Side::Front {
                Side::Back
            } else {
                Side::Front
            };
        }
        board
    }

    /// The rows' start counts a part with a hole once, on its own face (issue #818): the
    /// other face's rows keep clear of its pads only where its footprint draws the courtyard
    /// on its own face alone, so ten small parts on the other face start under the body of
    /// a 20 x 20 mm part and the rows need no more than that part's own face does.
    #[test]
    fn the_rows_count_a_hole_part_once_and_the_other_face_starts_under_its_body() {
        let options = PlaceOptions::default();
        for face in [Side::Front, Side::Back] {
            let board = big_hole_part_with_others(face, (true, false), 10);
            let mut parts: Vec<PartAt> = board.parts().collect();
            let fixed = vec![false; parts.len()];
            let rows = arrange_free(&mut parts, &fixed, &options);
            // Nothing the other face has is taller than the part's own face: the rows need
            // its 20 mm and the margin, no more.
            assert!(
                rows.needs.1 < 20.0 + 2.0 * options.wall() + 1e-9,
                "{face:?}: the rows need {:?} mm",
                rows.needs
            );
            let body = parts[0].courtyard();
            let under = parts[1..]
                .iter()
                .filter(|p| p.courtyard().overlaps(&body))
                .count();
            assert!(under > 0, "{face:?}: no part starts under the body");
            // The pads of the part are still kept clear of.
            for p in &parts[1..] {
                for pad in &parts[0].footprint.pads {
                    let near = parts[0].pad_bounds(pad);
                    assert!(!p.courtyard().overlaps(&near), "{face:?}: over a pad");
                }
            }
        }
    }

    #[test]
    fn the_rows_keep_the_other_face_off_the_whole_body_when_both_courtyards_are_drawn() {
        let options = PlaceOptions::default();
        for face in [Side::Front, Side::Back] {
            let board = big_hole_part_with_others(face, (true, true), 10);
            let mut parts: Vec<PartAt> = board.parts().collect();
            let fixed = vec![false; parts.len()];
            let rows = arrange_free(&mut parts, &fixed, &options);
            let body = parts[0].courtyard();
            for p in &parts[1..] {
                assert!(!p.courtyard().overlaps(&body), "{face:?}: {p:?}");
            }
            assert!(rows.needs.1 > 0.0);
        }
    }

    /// [`placed_with`] under `limit`, with what the job's progress was told.
    fn placed_limited(
        parts: Vec<Part>,
        options: &PlaceOptions,
        limit: netsmith_core::job::Limit,
    ) -> (
        Result<stage::Placed, netsmith_pcb::BoardError>,
        Vec<netsmith_core::job::Work>,
    ) {
        let (result, heard, _) = placed_counted(parts, options, limit, |_| ());
        (result, heard)
    }

    /// What [`placed_limited`] places, with `listen` called on each report (a slow listener
    /// sleeps), and the work spent and whether a unit was refused.
    fn placed_counted(
        parts: Vec<Part>,
        options: &PlaceOptions,
        limit: netsmith_core::job::Limit,
        listen: fn(&netsmith_core::job::Work),
    ) -> (
        Result<stage::Placed, netsmith_pcb::BoardError>,
        Vec<netsmith_core::job::Work>,
        (u64, bool),
    ) {
        use netsmith_core::job;
        let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = {
            let heard = std::rc::Rc::clone(&heard);
            std::rc::Rc::new(move |w: &job::Work| {
                listen(w);
                heard.borrow_mut().push(w.clone())
            })
        };
        let (result, work) = job::reporting(sink, || {
            job::limited(limit, || {
                let result = placed_with(parts, options);
                (result, (job::work_spent(), job::ran_out()))
            })
        });
        let heard = heard.borrow().clone();
        (result, heard, work)
    }

    /// The places of the parts of a board, to compare two placings.
    fn poses(board: &stage::Placed) -> Vec<(String, Pt, f64, Side)> {
        board
            .parts()
            .map(|p| {
                (
                    p.refdes.clone(),
                    p.pose.at_mm(),
                    p.pose.rotation(),
                    p.pose.side,
                )
            })
            .collect()
    }

    /// The details the placer told, in order.
    fn details(heard: &[netsmith_core::job::Work]) -> Vec<String> {
        heard.iter().filter_map(|w| w.detail.clone()).collect()
    }

    #[test]
    fn a_watched_placing_shows_every_part_at_each_stage_and_places_the_same_board() {
        // Issue #764: the editor draws the parts where the placer has them as it works.
        let options = PlaceOptions {
            fit: Some((30.0, 20.0)),
            ..PlaceOptions::default()
        };
        let quiet = placed_with(resistors(12, "0603"), &options).unwrap();
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let heard = std::rc::Rc::new(std::cell::RefCell::new(0usize));
        let watched = {
            let seen = std::rc::Rc::clone(&seen);
            let heard = std::rc::Rc::clone(&heard);
            netsmith_core::job::reporting(
                std::rc::Rc::new(move |w: &netsmith_core::job::Work| {
                    if w.unit == "moves tried" && w.done > 0 {
                        *heard.borrow_mut() += 1;
                    }
                }),
                || {
                    netsmith_pcb::watching_glimpses(
                        std::rc::Rc::new(move |g: &netsmith_pcb::Glimpse| {
                            seen.borrow_mut().push(g.clone())
                        }),
                        || placed_with(resistors(12, "0603"), &options).unwrap(),
                    )
                },
            )
        };
        // The glimpses only read: the board is the same.
        for (a, b) in quiet.parts().zip(watched.parts()) {
            assert_eq!(
                (&a.refdes, a.pose.at_mm(), a.pose.rotation(), a.pose.side),
                (&b.refdes, b.pose.at_mm(), b.pose.rotation(), b.pose.side)
            );
        }
        let seen = seen.borrow();
        // One at the end of each stage of the annealer (each a `moves tried` report past 0) and
        // one at the end of each run.
        let stages = *heard.borrow();
        assert!(stages > 0);
        assert!(
            seen.len() > stages,
            "{} glimpses, {stages} stages",
            seen.len()
        );
        for g in seen.iter() {
            let netsmith_pcb::Glimpse::Placing { region, parts } = g else {
                panic!("the placer shows parts: {g:?}");
            };
            assert_eq!(parts.len(), 12);
            assert!(region.width() > 0.0 && region.height() > 0.0);
            assert!(parts.iter().all(|p| p.court.width() > 0.0 && !p.back));
        }
    }

    #[test]
    fn a_limit_spent_before_the_run_ends_it_at_once_with_what_is_out_and_tries_no_more() {
        // 40 resistors on 15 x 10 mm do not fit, though their courtyards are less than both
        // faces hold: the placer would run the outline again with the parts shared between
        // the faces. A limit of no work ends the first run before its first move.
        let options = PlaceOptions {
            fit: Some((15.0, 10.0)),
            ..PlaceOptions::default()
        };
        let limit = netsmith_core::job::Limit {
            work: Some(0),
            hang_guard: None,
        };
        let (result, heard) = placed_limited(resistors(40, "0603"), &options, limit);
        let Err(netsmith_pcb::BoardError::DoesNotFit(error)) = result else {
            panic!("40 parts fit 15 x 10 mm");
        };
        assert!(error.seed_may_help(), "{error}");
        assert_eq!(error.ended.as_ref().map(|e| e.tries), Some(1), "{error}");
        let moves: Vec<u64> = heard
            .iter()
            .filter(|w| w.unit == "moves tried")
            .map(|w| w.done)
            .collect();
        assert!(
            !moves.is_empty() && moves.iter().all(|&d| d == 0),
            "{moves:?}"
        );
        let details = details(&heard);
        assert!(
            details[0].starts_with("the courtyards need ")
                && details[0].contains(" mm2 on the front and ")
                && details[0].contains("each face of the 15.0 x 10.0 mm outline holds "),
            "{details:?}"
        );
        let runs: Vec<&String> = details.iter().filter(|d| d.starts_with("run ")).collect();
        assert_eq!(runs.len(), 1, "{details:?}");
        assert!(
            runs[0].starts_with("run 1 in 15.0 x 10.0 mm: ") && runs[0].contains("; the worst: "),
            "{details:?}"
        );
    }

    #[test]
    fn courtyards_that_are_more_than_both_faces_hold_are_refused_before_the_annealer_runs() {
        // 60 0805 resistors take about 400 mm2; both faces of 14 x 12 mm hold about 296 mm2
        // inside the margin, whatever the faces are shared as (issue #819).
        let options = PlaceOptions {
            fit: Some((14.0, 12.0)),
            ..PlaceOptions::default()
        };
        let (result, heard) = placed_limited(
            resistors(60, "0805"),
            &options,
            netsmith_core::job::Limit::default(),
        );
        let Err(netsmith_pcb::BoardError::DoesNotFit(error)) = result else {
            panic!("60 parts fit 14 x 12 mm");
        };
        // No run: no move was tried, no run was reported, and no other seed could help.
        assert!(
            !heard
                .iter()
                .any(|w| w.unit == "moves tried" || w.unit == "parts legalised"),
            "{heard:?}"
        );
        assert!(
            !details(&heard).iter().any(|d| d.starts_with("run ")),
            "{:?}",
            details(&heard)
        );
        assert!(error.ended.is_none() && !error.seed_may_help(), "{error}");
        assert!(error.report().certain);
        let message = error.to_string();
        assert!(
            message.starts_with("the parts need ")
                && message.contains("; the courtyards add up to ")
                && message.contains(" mm2 inside its margin, so no arrangement of the parts fits")
                && message.ends_with("the placer did not try"),
            "{message}"
        );
        assert!(
            details(&heard)[0].contains("more than both faces hold, so the parts cannot fit"),
            "{:?}",
            details(&heard)
        );
    }

    #[test]
    fn a_budget_of_work_gives_the_same_board_and_count_twice_and_under_a_slow_listener() {
        // ADR 0152: the placer reads no clock, so a listener that is slow, as a busy machine
        // is, changes neither where the parts go nor the work counted.
        let options = PlaceOptions {
            fit: Some((30.0, 20.0)),
            ..PlaceOptions::default()
        };
        let budget = netsmith_core::job::Limit {
            work: Some(u64::MAX),
            hang_guard: None,
        };
        let (a, _, work_a) = placed_counted(resistors(12, "0603"), &options, budget, |_| ());
        let (b, _, work_b) = placed_counted(resistors(12, "0603"), &options, budget, |_| ());
        let (slow, _, work_slow) = placed_counted(resistors(12, "0603"), &options, budget, |_| {
            std::thread::sleep(std::time::Duration::from_millis(1))
        });
        let (a, b, slow) = (a.unwrap(), b.unwrap(), slow.unwrap());
        assert!(work_a.0 > 0 && !work_a.1, "{work_a:?}");
        assert_eq!(work_a, work_b);
        assert_eq!(work_a, work_slow);
        assert_eq!(poses(&a), poses(&b));
        assert_eq!(poses(&a), poses(&slow));
        // With no limit at all the board is the same.
        let free = placed_with(resistors(12, "0603"), &options).unwrap();
        assert_eq!(poses(&a), poses(&free));
    }

    #[test]
    fn a_budget_stops_the_placer_at_the_unit_past_it_and_exactly_its_need_stops_nothing() {
        // 40 resistors on 15 x 10 mm do not fit: the placer runs the outline, retries, and
        // runs it again with the faces shared, so its need is several runs.
        let options = PlaceOptions {
            fit: Some((15.0, 10.0)),
            ..PlaceOptions::default()
        };
        let limit = |work| netsmith_core::job::Limit {
            work: Some(work),
            hang_guard: None,
        };
        let runs = |heard: &[netsmith_core::job::Work]| {
            details(heard)
                .into_iter()
                .filter(|d| d.starts_with("run "))
                .count()
        };
        let place = |work| placed_counted(resistors(40, "0603"), &options, limit(work), |_| ());
        let (whole, heard, (need, short)) = place(u64::MAX);
        assert!(
            !short && runs(&heard) > 1,
            "{need} units, {} runs",
            runs(&heard)
        );
        // Exactly the need: the same placing, nothing refused.
        let (exact, heard_exact, counted) = place(need);
        assert_eq!(counted, (need, false));
        assert_eq!(runs(&heard_exact), runs(&heard));
        // Everything the placing gives, the refusal's parts and numbers included.
        let ended = |r: &Result<stage::Placed, netsmith_pcb::BoardError>| format!("{r:?}");
        assert_eq!(ended(&exact), ended(&whole));
        // Half of it: stopped at that unit, the same way twice, with fewer runs.
        let (half, heard_half, counted) = place(need / 2);
        assert_eq!(counted, (need / 2, true));
        assert!(runs(&heard_half) < runs(&heard), "{}", runs(&heard_half));
        let (again, _, counted_again) = place(need / 2);
        assert_eq!(counted_again, counted);
        assert_eq!(ended(&half), ended(&again));
    }

    /// Twelve resistors in 30 x 20 mm, each with a routing margin of `margin` mm (issue #1313).
    fn spaced(margin: f64) -> stage::Placed {
        let parts: Vec<Part> = (1..=12)
            .map(|i| {
                at_path(
                    part(&format!("R{i}"), "Resistor", Some("0603")),
                    &format!("r{i}"),
                )
            })
            .collect();
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: netsmith_core::Features {
                routing_margins: parts
                    .iter()
                    .filter(|_| margin > 0.0)
                    .map(|p| netsmith_core::PartRoutingMargin {
                        path: p.path.clone(),
                        margin,
                    })
                    .collect(),
                ..Default::default()
            },
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets: Vec::new(),
        };
        let options = PlaceOptions {
            fit: Some((30.0, 20.0)),
            ..PlaceOptions::default()
        };
        crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            &options,
        )
        .unwrap()
    }

    /// The pairs of parts nearer than their routing margins ask, and the nearest two
    /// courtyards, in mm.
    fn shortest(board: &stage::Placed) -> (usize, f64) {
        let mut short = 0;
        let mut nearest = f64::INFINITY;
        for (i, a) in board.parts().enumerate() {
            for b in board.parts().skip(i + 1) {
                short += usize::from(a.margin_short(&b).is_some());
                let (ca, cb) = (a.courtyard(), b.courtyard());
                let dx = (ca.min.x - cb.max.x).max(cb.min.x - ca.max.x);
                let dy = (ca.min.y - cb.max.y).max(cb.min.y - ca.max.y);
                nearest = nearest.min(dx.max(dy));
            }
        }
        (short, nearest)
    }

    #[test]
    fn the_placer_keeps_the_routing_margins_of_two_parts_between_their_courtyards() {
        // Without a margin the rows put two resistors nearer than 2 mm.
        let plain = spaced(0.0);
        assert_eq!(plain.check_placement(), vec![]);
        let (_, nearest) = shortest(&plain);
        assert!(nearest < 2.0 - 1e-6, "{nearest}");
        // With 1 mm round each, every two keep 2 mm, and the check finds nothing.
        let board = spaced(1.0);
        assert_eq!(board.check_placement(), vec![]);
        assert!(board.parts().all(|p| p.routing_margin == 1.0));
        let (short, nearest) = shortest(&board);
        assert_eq!(short, 0, "the nearest two are {nearest} mm apart");
        assert!(nearest >= 2.0 - 1e-6, "{nearest}");
    }

    #[test]
    fn a_given_size_is_the_outline_and_the_parts_are_inside_it() {
        let options = PlaceOptions {
            fit: Some((50.0, 40.0)),
            ..PlaceOptions::default()
        };
        let board = placed_with(resistors(20, "0603"), &options).unwrap();
        assert_eq!(
            (
                board.designed.outline.width(),
                board.designed.outline.height()
            ),
            (50.0, 40.0)
        );
        assert_eq!(board.designed.outline.min, ORIGIN);
        assert_eq!(board.check_placement(), vec![]);
    }

    #[test]
    fn parts_that_do_not_fit_the_front_share_the_faces_and_say_so_if_that_is_not_enough() {
        let mut options = PlaceOptions {
            fit: Some((30.0, 20.0)),
            ..PlaceOptions::default()
        };
        // 100 0603s do not fit 30 by 20 mm on one face, and do on two.
        let alone = placed_with(
            resistors(100, "0603"),
            &PlaceOptions {
                fit: Some((30.0, 60.0)),
                ..PlaceOptions::default()
            },
        )
        .unwrap();
        assert!(alone.parts().all(|p| p.pose.side == Side::Front));
        let board = placed_with(resistors(100, "0603"), &options).unwrap();
        let on_back = board.parts().filter(|p| p.pose.side == Side::Back).count();
        assert!(on_back > 20 && on_back < 60, "{on_back} on the back");
        assert_eq!(board.check_placement(), vec![]);
        assert_eq!(board.designed.outline.height(), 20.0);

        // Too many even for two faces: the message names the numbers.
        options.fit = Some((15.0, 10.0));
        let message = placed_with(resistors(40, "0603"), &options)
            .unwrap_err()
            .to_string();
        // The courtyards of 40 parts are not more than the two faces hold, so it is not a
        // certain no: the message says which parts are out and by how much, and not what the
        // rows need.
        assert!(
            message.contains(" part(s) do not fit the outline of 15.0 x 10.0 mm: ")
                && message.contains("outside the outline or inside its margin, by mm past")
                && !message.contains("the parts need")
                && !message.contains("mm over in"),
            "{message}"
        );
        // Twice that is more courtyard than both faces hold: a certain no, and the message
        // gives the aggregate and the areas.
        let message = placed_with(resistors(100, "0603"), &options)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("the parts need")
                && message.contains("the outline is 15.0 x 10.0 mm")
                && message.contains("mm over in y")
                && message.contains("the courtyards add up to ")
                && message.ends_with("the placer did not try"),
            "{message}"
        );
        // A board 3 mm wide is narrower than an 0603 as it lies but not as it is turned: the
        // placer turns it (it used to refuse, because the rows never turn a part).
        options.fit = Some((3.0, 200.0));
        let board = placed_with(resistors(4, "0603"), &options).unwrap();
        assert!(
            board
                .parts()
                .all(|p| p.pose.rotation().rem_euclid(180.0) == 90.0)
        );
        assert_eq!(board.check_placement(), vec![]);
        // A board narrower than a part in every turn names the part and its courtyard in
        // each turn, and not the rows' size.
        options.fit = Some((1.0, 200.0));
        let message = placed_with(resistors(4, "0603"), &options)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("R1 (Resistor) has a courtyard of")
                && message.contains("turned 90 degrees")
                && !message.contains("the parts need"),
            "{message}"
        );
    }

    #[test]
    fn a_part_too_long_for_the_outline_starts_turned_and_one_that_may_not_turn_does_not() {
        let board = placed_with(resistors(3, "0603"), &PlaceOptions::default()).unwrap();
        let mut board = board;
        board.poses.iter_mut().for_each(|p| p.set_rotation(0.0));
        let mut fresh = board.clone();
        // R1 is 40 mm long, R2 as well but locked, R3 small.
        for p in &mut board.designed.parts[..2] {
            p.footprint
                .set_courtyard(Rect::new(Pt::new(-20.0, -2.0), Pt::new(20.0, 2.0)));
        }
        let mut parts = board.parts().collect::<Vec<_>>();
        let mut options = PlaceOptions {
            fit: Some((20.0, 60.0)),
            ..PlaceOptions::default()
        };
        let fixed = [false, true, false];
        turn_to_fit(&mut parts, &fixed, &options);
        let turns: Vec<f64> = parts.iter().map(|p| p.pose.rotation()).collect();
        assert_eq!(turns, vec![90.0, 0.0, 0.0]);
        assert!((parts[0].courtyard().height() - 40.0).abs() < 1e-9);
        // Turned again it is not turned further, and in an outline it fits as it is nothing
        // changes.
        turn_to_fit(&mut parts, &fixed, &options);
        assert_eq!(parts[0].pose.rotation(), 90.0);
        options.fit = Some((60.0, 20.0));
        fresh.designed.parts[0]
            .footprint
            .set_courtyard(Rect::new(Pt::new(-20.0, -2.0), Pt::new(20.0, 2.0)));
        let mut again = fresh.parts().collect::<Vec<_>>();
        turn_to_fit(&mut again, &[false; 3], &options);
        assert_eq!(again[0].pose.rotation(), 0.0);
        // A part that fits no turn is left alone: the error names it (see `oversize`).
        options.fit = Some((20.0, 30.0));
        turn_to_fit(&mut again, &[false; 3], &options);
        assert_eq!(again[0].pose.rotation(), 0.0);
        let found = check_oversize(&again, &[false; 3], &options, (20.0, 30.0));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].part, "R1");
        assert_eq!(found[0].tried.len(), 4);
    }

    #[test]
    fn rows_that_overflow_the_size_do_not_decide_that_the_parts_do_not_fit() {
        // The rows put 44 0603s in lines 26 mm long, which need more than 20 mm; the annealer
        // packs them closer and they all fit on the front.
        let options = PlaceOptions {
            fit: Some((30.0, 20.0)),
            ..PlaceOptions::default()
        };
        let board = placed_with(resistors(44, "0603"), &options).unwrap_or_else(|e| panic!("{e}"));
        assert!(board.parts().all(|p| p.pose.side == Side::Front));
        assert_eq!(board.check_placement(), vec![]);
        // The rows alone are too big for it.
        let mut parts = board.parts().collect::<Vec<_>>();
        let rows = arrange_free(&mut parts, &[false; 44], &options);
        assert!(rows.needs.1 > 20.0, "the rows need {:?} mm", rows.needs);
    }

    #[test]
    fn a_fixed_part_that_hangs_over_counts_as_its_courtyard_clipped_to_the_outline() {
        let board = board_of(vec![
            part("J1", "Header1x2", None),
            part("R1", "Resistor", Some("0402")),
        ]);
        let mut parts: Vec<PartAt> = board.parts().filter(|p| p.refdes == "J1").collect();
        // The courtyard's bottom is 3 mm past the bottom edge of a 35 x 60 mm outline.
        let c = parts[0].courtyard();
        let at = parts[0].pose.at_mm();
        parts[0].pose.set_at_mm(Pt::new(
            at.x + ORIGIN.x + 5.0 - c.min.x,
            at.y + ORIGIN.y + 63.0 - c.max.y,
        ));
        let court = parts[0].courtyard();
        let mut options = PlaceOptions {
            fit: Some((35.0, 60.0)),
            ..PlaceOptions::default()
        };
        let fixed = [true];
        // Unstated, it needs all of its courtyard and the margin.
        let needs = fixed_needs(&parts, &fixed, &options).unwrap();
        assert!(
            (needs.1 - (63.0 + Rules::DEFAULT_EDGE_WALL)).abs() < 1e-9,
            "{needs:?}"
        );
        // Stated for the bottom edge, it needs the board to its edge and no margin there; the
        // side that is on the board keeps its margin.
        let mut edges = netsmith_pcb::Edges::default();
        edges.set(netsmith_pcb::Edge::Bottom);
        options.overhang.insert(
            "J1".into(),
            Overhang::Stated {
                edges,
                says: String::new(),
            },
        );
        let needs = fixed_needs(&parts, &fixed, &options).unwrap();
        assert!((needs.1 - 60.0).abs() < 1e-9, "{needs:?}");
        assert!(
            (needs.0 - (court.max.x - ORIGIN.x + Rules::DEFAULT_EDGE_WALL)).abs() < 1e-9,
            "{needs:?}"
        );
        // Stated for another edge, nothing is waived.
        edges = netsmith_pcb::Edges::default();
        edges.set(netsmith_pcb::Edge::Left);
        options.overhang.insert(
            "J1".into(),
            Overhang::Stated {
                edges,
                says: String::new(),
            },
        );
        let needs = fixed_needs(&parts, &fixed, &options).unwrap();
        assert!(
            (needs.1 - (60.0 + Rules::DEFAULT_EDGE_WALL)).abs() < 1e-9,
            "{needs:?}"
        );
    }

    #[test]
    fn the_face_load_of_a_fixed_part_that_hangs_over_is_its_courtyard_clipped_to_the_outline() {
        let board = board_of(vec![
            part("J1", "Header1x2", None),
            part("R1", "Resistor", Some("0402")),
        ]);
        let mut j1 = board.part_at(0);
        let c = j1.courtyard();
        let at = j1.pose.at_mm();
        // The courtyard's bottom is 3 mm past the bottom edge of a 35 x 60 mm outline.
        j1.pose.set_at_mm(Pt::new(
            at.x + ORIGIN.x + 5.0 - c.min.x,
            at.y + ORIGIN.y + 63.0 - c.max.y,
        ));
        let court = j1.courtyard();
        let fit = (35.0, 60.0);
        let whole = (court.width() + GAP_X) * (court.height() + GAP_Y);
        let clipped = (court.width() + GAP_X) * (court.height() - 3.0 + GAP_Y);
        let mut options = PlaceOptions {
            fit: Some(fit),
            ..PlaceOptions::default()
        };
        // Unstated, or not fixed, the whole courtyard counts.
        assert!((face_load(&j1, true, fit, &options) - whole).abs() < 1e-9);
        let mut edges = netsmith_pcb::Edges::default();
        edges.set(netsmith_pcb::Edge::Bottom);
        options.overhang.insert(
            "J1".into(),
            Overhang::Stated {
                edges,
                says: String::new(),
            },
        );
        assert!((face_load(&j1, false, fit, &options) - whole).abs() < 1e-9);
        // Stated and fixed, only the part on the board counts.
        assert!((face_load(&j1, true, fit, &options) - clipped).abs() < 1e-9);
    }

    #[test]
    fn parts_the_caller_placed_stay_where_they_were_put_when_the_rest_share_the_faces() {
        let options = PlaceOptions {
            fit: Some((30.0, 20.0)),
            sides: BTreeMap::from([("R1".to_string(), Side::Front)]),
            ..PlaceOptions::default()
        };
        let board = placed_with(resistors(40, "0603"), &options).unwrap();
        assert_eq!(board.part("R1").unwrap().pose.side, Side::Front);
    }

    #[test]
    fn parts_that_do_not_fit_are_listed_by_name_with_the_area_and_the_side_of_the_outline() {
        let options = PlaceOptions {
            fit: Some((17.0, 14.0)),
            ..PlaceOptions::default()
        };
        let text = placed_with(resistors(60, "0805"), &options)
            .unwrap_err()
            .to_string();
        let after = |header: &str| -> Vec<&str> {
            let (_, rest) = text
                .split_once(header)
                .unwrap_or_else(|| panic!("{header}: {text}"));
            rest.lines()
                .skip(1)
                .take_while(|l| l.starts_with("    "))
                .collect()
        };
        let pairs = after("courtyards overlapping (");
        let described: Vec<&&str> = pairs.iter().filter(|l| l.contains(" mm2 (")).collect();
        assert_eq!(described.len(), netsmith_pcb::DESCRIBED, "{text}");
        assert!(
            described[0].contains(" and R") && described[0].contains(" mm from the "),
            "{}",
            described[0]
        );
        // The most overlapped come first.
        let area = |l: &str| -> f64 {
            let (_, rest) = l.split_once(": ").unwrap();
            rest.split(" mm2").next().unwrap().parse().unwrap()
        };
        assert!(
            area(described[0]) >= area(described[netsmith_pcb::DESCRIBED - 1]),
            "{text}"
        );
        // The rest are named, so that the message holds the whole list.
        let counted = text
            .split_once(" pair(s) of courtyards")
            .and_then(|(head, _)| head.rsplit(' ').next())
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap();
        let more = pairs.last().unwrap();
        assert!(
            more.contains(&format!(
                "and {} more: R",
                counted - netsmith_pcb::DESCRIBED
            )),
            "{more}"
        );
        let parts = after("parts outside the outline or inside its margin (");
        assert!(
            parts
                .iter()
                .filter(|l| !l.starts_with("    and "))
                .all(|l| l.contains(" mm outside the ")
                    || (l.contains(" mm inside the ") && l.contains(" mm margin at the "))
                    || l.contains("reference text too near the edge")),
            "{parts:?}"
        );
    }

    #[test]
    fn rows_keep_clear_of_a_keepout_when_there_is_a_size() {
        let keepout = Rect::new(Pt::new(25.0, 22.0), Pt::new(29.0, 30.0));
        let options = PlaceOptions {
            fit: Some((60.0, 40.0)),
            keepouts: vec![keepout],
            ..PlaceOptions::default()
        };
        let board = placed_with(resistors(30, "0805"), &options).unwrap();
        for p in board.parts() {
            assert!(
                !p.courtyard().overlaps(&keepout),
                "{} is over the hole",
                p.refdes
            );
        }
        assert_eq!(board.check_placement(), vec![]);
    }

    #[test]
    fn a_placement_naming_a_part_the_design_lacks_is_refused() {
        let message = placed_with(resistors(2, "0603"), &back(&["R9"]))
            .unwrap_err()
            .to_string();
        assert!(message.contains("R9"), "{message}");
    }

    #[test]
    fn a_design_with_nothing_on_the_back_is_placed_as_before() {
        // The same arrangement with and without the options is the rule that keeps the
        // examples' files as they were.
        let plain = board_of(resistors(30, "0603"));
        let with = placed_with(resistors(30, "0603"), &PlaceOptions::default()).unwrap();
        assert_eq!(plain.designed.parts, with.designed.parts);
        assert_eq!(plain.poses, with.poses);
        assert_eq!(plain.designed.outline, with.designed.outline);
    }

    #[test]
    fn a_board_with_one_part_still_places_it() {
        let board = board_of(vec![part("R1", "Resistor", Some("0402"))]);
        assert_eq!(board.check_placement(), vec![]);
    }

    // The placer derived from the circuit (ADR 0033).

    fn power_pin(name: &str, pad: &str) -> netsmith_core::PartPin {
        netsmith_core::PartPin {
            name: name.into(),
            datasheet: name.to_uppercase(),
            kind: netsmith_core::PinKind::Power,
            pads: vec![pad.into()],
            function: None,
            power_flow: None,
        }
    }

    fn wire(name: &str, pins: &[(&str, &str)]) -> Net {
        Net {
            name: name.into(),
            pins: pins
                .iter()
                .map(|(r, p)| PinRef {
                    refdes: (*r).into(),
                    pin: (*p).into(),
                })
                .collect(),
        }
    }

    fn at_path(mut p: Part, path: &str) -> Part {
        p.path = path.into();
        p
    }

    fn board_from(parts: Vec<Part>, nets: Vec<Net>, options: &PlaceOptions) -> stage::Placed {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets,
        };
        crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            options,
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    /// A chain of resistors `prefix1`..`prefixN` in the module `module`, each joined to the
    /// next, and the nets that join them.
    fn chain(prefix: &str, module: &str, n: usize) -> (Vec<Part>, Vec<Net>) {
        let parts: Vec<Part> = (1..=n)
            .map(|i| {
                at_path(
                    part(&format!("{prefix}{i}"), "Resistor", Some("0603")),
                    &format!("{module}.{prefix}{i}"),
                )
            })
            .collect();
        let nets = (1..n)
            .map(|i| {
                wire(
                    &format!("{prefix}n{i}"),
                    &[
                        (&format!("{prefix}{i}"), "2"),
                        (&format!("{prefix}{}", i + 1), "1"),
                    ],
                )
            })
            .collect();
        (parts, nets)
    }

    #[test]
    fn the_same_input_gives_the_same_board_and_another_seed_another_arrangement() {
        let (parts, nets) = chain("R", "m", 14);
        let board = |seed| {
            board_from(
                parts.clone(),
                nets.clone(),
                &PlaceOptions {
                    seed,
                    ..PlaceOptions::default()
                },
            )
        };
        assert_eq!(board(0), board(0));
        assert_eq!(board(5), board(5));
        let (a, b) = (board(0), board(5));
        assert_ne!(
            a.parts().map(|p| p.pose.at_mm()).collect::<Vec<_>>(),
            b.parts().map(|p| p.pose.at_mm()).collect::<Vec<_>>()
        );
        assert_eq!(a.check_placement(), vec![]);
        assert_eq!(b.check_placement(), vec![]);
    }

    #[test]
    fn a_chain_of_parts_is_placed_in_a_line_not_the_length_of_the_rows() {
        // Fourteen resistors in a chain: the wire is near the least it can be, a part's
        // width to the next.
        let (parts, nets) = chain("R", "m", 14);
        let board = board_from(parts, nets, &PlaceOptions::default());
        let q = stage::Routed::unrouted(board).quality();
        assert!(q.ratsnest < 14.0 * 3.5, "ratsnest {:.1} mm", q.ratsnest);
        assert!(q.crossings <= 1, "{} crossings", q.crossings);
    }

    #[test]
    fn parts_turn_in_right_angles_only() {
        let (parts, nets) = chain("R", "m", 20);
        let board = board_from(parts, nets, &PlaceOptions::default());
        for p in board.parts() {
            assert_eq!(
                p.pose.rotation() % 90.0,
                0.0,
                "{} at {}",
                p.refdes,
                p.pose.rotation()
            );
        }
    }

    #[test]
    fn the_parts_of_a_module_are_together() {
        // Two modules, each a chain of ten, joined by one net: neither is spread over the
        // board.
        let (mut parts, mut nets) = chain("A", "a", 10);
        let (b_parts, b_nets) = chain("B", "b", 10);
        parts.extend(b_parts);
        nets.extend(b_nets);
        nets.push(wire("link", &[("A10", "2"), ("B1", "1")]));
        let board = board_from(parts, nets, &PlaceOptions::default());
        let hull = |prefix: &str| {
            board
                .parts()
                .filter(|p| p.refdes.starts_with(prefix))
                .map(|p| p.courtyard())
                .reduce(|a, b| a.union(&b))
                .unwrap()
        };
        let (a, b) = (hull("A"), hull("B"));
        let board_area = board.designed.outline.width() * board.designed.outline.height();
        assert!(
            a.width() * a.height() < 0.6 * board_area && b.width() * b.height() < 0.6 * board_area,
            "{a:?} and {b:?} on a board of {board_area} mm2"
        );
        assert_eq!(board.check_placement(), vec![]);
    }

    fn regulator(refdes: &str, path: &str) -> Part {
        let mut p = at_path(part(refdes, "LinearRegulator", Some("SOT-23")), path);
        p.pins = vec![power_pin("vin", "3"), power_pin("gnd", "1")];
        p
    }

    #[test]
    fn a_decoupling_capacitor_is_next_to_the_pins_it_decouples() {
        // A regulator with power pins, a capacitor between its supply and ground nets, and
        // thirty resistors in a chain that have nothing to do with either.
        let mut parts = vec![regulator("U1", "ldo.u")];
        parts.push(at_path(part("C1", "Capacitor", Some("0603")), "ldo.cin"));
        let (rest, mut nets) = chain("R", "other", 30);
        parts.extend(rest);
        nets.push(wire("IN", &[("U1", "3"), ("C1", "1"), ("R1", "1")]));
        nets.push(wire("GND", &[("U1", "1"), ("C1", "2"), ("R30", "2")]));
        let board = board_from(parts, nets, &PlaceOptions::default());
        let board = stage::Routed::unrouted(board);
        let q = board.quality();
        assert_eq!(q.decoupling.len(), 1);
        assert_eq!(q.decoupling[0].cap, "C1");
        assert_eq!(q.decoupling[0].part, "U1");
        assert!(q.decoupling[0].distance < 3.0, "{:?}", q.decoupling);
        assert_eq!(board.placed().check_placement(), vec![]);
    }

    /// A regulator with a feedback pin, `fb` on pad 2, at `ldo.u`.
    fn regulator_with_fb(refdes: &str) -> Part {
        let mut p = regulator(refdes, "ldo.u");
        let mut fb = power_pin("fb", "2");
        fb.kind = netsmith_core::PinKind::Input;
        p.pins.push(fb);
        p
    }

    /// A guideline of the regulator at `ldo.u`, as the design stage hands it on.
    fn guideline(name: &str, rule: netsmith_core::LayoutRule) -> netsmith_core::LayoutGuideline {
        netsmith_core::LayoutGuideline {
            part: "ldo.u".into(),
            name: name.into(),
            source: "LD9, 9.1 Layout, p.12".into(),
            site: "ld9.nsm:20".into(),
            rule,
        }
    }

    /// A `near` guideline of the regulator at `ldo.u` with a `within` of 2 mm.
    fn near(
        name: &str,
        select: netsmith_core::NearSelect,
        to: &str,
    ) -> netsmith_core::LayoutGuideline {
        guideline(
            name,
            netsmith_core::LayoutRule::Near {
                select,
                to: to.into(),
                within: Some(2.0),
            },
        )
    }

    fn board_with_layout(
        parts: Vec<Part>,
        nets: Vec<Net>,
        layout: Vec<netsmith_core::LayoutGuideline>,
    ) -> stage::Placed {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: netsmith_core::Features {
                layout,
                ..Default::default()
            },
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets,
        };
        crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            &PlaceOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_datasheet_near_finds_its_parts_from_the_nets() {
        // `on .fb kind resistor` finds the resistor on the feedback net and not the capacitor
        // there; `bridging .vin .gnd` finds the capacitor across the input and not the
        // resistor from the input to the feedback net.
        let parts = vec![
            regulator_with_fb("U1"),
            at_path(part("R1", "Resistor", Some("0603")), "ldo.rtop"),
            at_path(part("C1", "Capacitor", Some("0603")), "ldo.cin"),
            at_path(part("C2", "Capacitor", Some("0603")), "ldo.cff"),
        ];
        let nets = vec![
            wire("IN", &[("U1", "3"), ("C1", "1"), ("R1", "1")]),
            wire("GND", &[("U1", "1"), ("C1", "2"), ("C2", "2")]),
            wire("FB", &[("U1", "2"), ("R1", "2"), ("C2", "1")]),
        ];
        let layout = vec![
            near(
                "feedback",
                netsmith_core::NearSelect::On {
                    pin: "fb".into(),
                    kind: Some(netsmith_core::PartKind::Resistor),
                },
                "fb",
            ),
            near(
                "input_cap",
                netsmith_core::NearSelect::Bridging {
                    a: "vin".into(),
                    b: "gnd".into(),
                },
                "vin",
            ),
        ];
        let board = board_with_layout(parts, nets, layout);
        let u1 = board.part_at(0);
        assert_eq!(u1.layout.len(), 2);
        assert_eq!(
            u1.layout[0].pads,
            [vec!["2".to_string()], vec!["2".to_string()]]
        );
        assert_eq!(
            u1.layout[1].pads,
            [
                vec!["3".to_string()],
                vec!["1".to_string()],
                vec!["3".to_string()]
            ]
        );
        let found: Vec<(&str, &str, Vec<String>)> =
            netsmith_pcb::near_pairs(&board.designed.parts, &board.designed.nets)
                .iter()
                .map(|p| {
                    (
                        p.rule(&board.designed.parts).name.as_str(),
                        board.designed.parts[p.other].refdes.as_str(),
                        p.other_pads.clone(),
                    )
                })
                .collect();
        assert_eq!(
            found,
            [
                ("feedback", "R1", vec!["2".to_string()]),
                ("input_cap", "C1", vec!["1".to_string()]),
            ]
        );
    }

    #[test]
    fn a_part_a_datasheet_near_finds_is_placed_next_to_its_pin() {
        // The resistor on the feedback pin has one other pad, on a net with the far end of a
        // chain of thirty resistors, which pulls it away; the guideline pulls it to the pin.
        let mut parts = vec![
            regulator_with_fb("U1"),
            at_path(part("RF", "Resistor", Some("0603")), "ldo.rf"),
        ];
        let (rest, mut nets) = chain("R", "other", 30);
        parts.extend(rest);
        nets.push(wire("FB", &[("U1", "2"), ("RF", "1")]));
        nets.push(wire("FAR", &[("RF", "2"), ("R30", "2")]));
        nets.push(wire("IN", &[("U1", "3"), ("R1", "1")]));
        let layout = vec![near(
            "feedback",
            netsmith_core::NearSelect::On {
                pin: "fb".into(),
                kind: Some(netsmith_core::PartKind::Resistor),
            },
            "fb",
        )];
        let board = board_with_layout(parts, nets, layout);
        let pairs = netsmith_pcb::near_pairs(&board.designed.parts, &board.designed.nets);
        assert_eq!(pairs.len(), 1);
        let d = pairs[0].distance(&board).unwrap();
        // Without the guideline the placer puts it 3.3 mm away.
        assert!(d < 2.5, "the resistor is {d:.2} mm from the pin");
        assert_eq!(board.check_placement(), vec![]);
    }

    /// A board of `parts` and `nets` with the features `features`, placed.
    fn board_with_features(
        parts: Vec<Part>,
        nets: Vec<Net>,
        features: netsmith_core::Features,
    ) -> (Design, stage::Placed) {
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features,
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets,
        };
        let board = crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            &PlaceOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        (design, board)
    }

    #[test]
    fn a_part_the_physical_file_holds_within_a_distance_of_a_pin_is_placed_there() {
        // Issue #1274: an antenna resistor on the regulator's input pin, with its other pad on
        // the far end of a chain of thirty resistors, which pulls it away.
        let mut parts = vec![
            regulator("U1", "ldo.u"),
            at_path(part("RA", "Resistor", Some("0603")), "ant"),
        ];
        let (rest, mut nets) = chain("R", "other", 30);
        parts.extend(rest);
        nets.push(wire("IN", &[("U1", "3"), ("RA", "1")]));
        nets.push(wire("FAR", &[("RA", "2"), ("R30", "2")]));
        nets.push(wire("GND", &[("U1", "1"), ("R1", "1")]));
        let within = |mm: f64| netsmith_core::Features {
            pin_distances: vec![netsmith_core::PinDistance {
                part: "ant".into(),
                pin: None,
                to_part: "ldo.u".into(),
                to_pin: "vin".into(),
                within: mm,
                source: "t.physical.nsm:2".into(),
            }],
            ..Default::default()
        };
        let (design, board) = board_with_features(parts.clone(), nets.clone(), within(2.0));
        let [near] = netsmith_pcb::PinNear::of_design(&design)
            .try_into()
            .unwrap();
        assert_eq!(near.pads, ["1"]);
        assert_eq!(near.to_pads, ["3"]);
        let d = near.distance(&board.parts().collect::<Vec<_>>()).unwrap();
        assert!(d <= 2.0 + 1e-6, "the resistor is {d:.2} mm from the pin");
        assert_eq!(board.check_placement(), vec![]);
        // Without the requirement, as measured.
        let (_, free) = board_with_features(parts, nets, Default::default());
        println!(
            "{d:.2} mm with the requirement, {:.2} mm without",
            near.distance(&free.parts().collect::<Vec<_>>()).unwrap()
        );
    }

    #[test]
    fn an_rf_net_is_placed_shorter_than_the_same_net_with_no_impedance() {
        // Issue #1274: two resistors on one net, each also on the far end of a chain of its
        // own, which pull them apart. As an RF net (a stated impedance of one track) the line
        // between them weighs more than every other net's, so it comes out shorter.
        let mut parts = vec![
            at_path(part("RA", "Resistor", Some("0603")), "ant.a"),
            at_path(part("RB", "Resistor", Some("0603")), "ant.b"),
        ];
        let (left, mut nets) = chain("L", "left", 12);
        let (right, more) = chain("Q", "right", 12);
        parts.extend(left);
        parts.extend(right);
        nets.extend(more);
        nets.push(wire("RF", &[("RA", "1"), ("RB", "1")]));
        nets.push(wire("PA", &[("RA", "2"), ("L12", "2")]));
        nets.push(wire("PB", &[("RB", "2"), ("Q12", "2")]));
        let rf = netsmith_core::Features {
            impedance_targets: vec![netsmith_core::ImpedanceTarget {
                path: "rf_line".into(),
                nets: vec!["RF".into()],
                ohms: 50.0,
                spacing: None,
                skew: None,
            }],
            ..Default::default()
        };
        let length = |board: &stage::Placed| {
            let at = |r: &str| {
                let p = board.parts().find(|p| p.refdes == r).unwrap();
                let pad = p.footprint.pads_numbered("1").next().unwrap();
                p.pad_centre(pad)
            };
            at("RA").distance(at("RB"))
        };
        let (_, plain) = board_with_features(parts.clone(), nets.clone(), Default::default());
        let (design, with_rf) = board_with_features(parts, nets, rf);
        assert_eq!(design.features.rf_nets(), ["RF"]);
        let (a, b) = (length(&plain), length(&with_rf));
        println!("the line is {a:.2} mm as a plain net, {b:.2} mm as an RF net");
        assert!(b < a, "{b:.2} mm as an RF net, {a:.2} mm as a plain one");
        assert_eq!(with_rf.check_placement(), vec![]);
    }

    #[test]
    fn a_part_further_than_a_datasheet_near_allows_is_a_finding() {
        let parts = vec![
            regulator_with_fb("U1"),
            at_path(part("RF", "Resistor", Some("0603")), "ldo.rf"),
        ];
        let nets = vec![wire("FB", &[("U1", "2"), ("RF", "1")])];
        let mut rule = near(
            "feedback",
            netsmith_core::NearSelect::On {
                pin: "fb".into(),
                kind: Some(netsmith_core::PartKind::Resistor),
            },
            "fb",
        );
        if let netsmith_core::LayoutRule::Near { within, .. } = &mut rule.rule {
            *within = Some(8.0);
        }
        let layout = vec![rule];
        let mut board = board_with_layout(parts, nets, layout);
        assert_eq!(netsmith_pcb::near_findings(&board), Vec::<String>::new());
        // Moved 20 mm along x, away from the pin.
        let rf = board.parts().position(|p| p.refdes == "RF").unwrap();
        board.poses[rf].move_mm(Pt::new(20.0, 0.0));
        let d = netsmith_pcb::near_pairs(&board.designed.parts, &board.designed.nets)[0]
            .distance(&board)
            .unwrap();
        let found = netsmith_pcb::near_findings(&board);
        let [line] = found.as_slice() else {
            panic!("{found:?}")
        };
        let text = format!("{}", (d * 100.0).round() / 100.0);
        assert!(
            line.starts_with("`ldo.u` (U1) asks for `feedback` within 8 mm of its pin `.fb` (pads 2), and RF (`ldo.rf`) is ")
                && line.contains(&format!(" is {text} mm from it (LD9, 9.1 Layout, p.12; ld9.nsm:20): move RF nearer U1")),
            "{line}"
        );
    }

    /// The measure of the guideline `name` on the board, for the part found `other` (none for
    /// `edge`, `vias` and `route`).
    fn measured(board: &stage::Placed, name: &str, other: Option<&str>) -> f64 {
        netsmith_pcb::measures(&netsmith_pcb::stage::Routed::unrouted((*board).clone()))
            .into_iter()
            .find(|m| m.guideline.name == name && m.other.as_deref() == other)
            .and_then(|m| m.measured)
            .unwrap_or_else(|| {
                panic!(
                    "no measure of {name}: {:?}",
                    netsmith_pcb::measures(&netsmith_pcb::stage::Routed::unrouted(
                        (*board).clone()
                    ))
                )
            })
    }

    /// A regulator with a feedback pin, a capacitor whose one net is the regulator's input,
    /// which pulls it next to the regulator, and twenty resistors in a chain.
    fn coil_board(layout: Vec<netsmith_core::LayoutGuideline>) -> stage::Placed {
        let mut parts = vec![
            regulator_with_fb("U1"),
            at_path(part("L1", "Capacitor", Some("0603")), "ldo.coil"),
        ];
        let (rest, mut nets) = chain("R", "other", 20);
        parts.extend(rest);
        nets.push(wire("IN", &[("U1", "3"), ("L1", "1")]));
        nets.push(wire("FB", &[("U1", "2"), ("R1", "1")]));
        board_with_layout(parts, nets, layout)
    }

    #[test]
    fn a_part_a_datasheet_away_finds_is_pushed_beyond_its_distance() {
        let away = || {
            guideline(
                "coil",
                netsmith_core::LayoutRule::Away {
                    select: netsmith_core::NearSelect::On {
                        pin: "vin".into(),
                        kind: Some(netsmith_core::PartKind::Capacitor),
                    },
                    from: "fb".into(),
                    beyond: 6.0,
                },
            )
        };
        let mut plain = coil_board(Vec::new());
        plain.designed.parts[0].layout =
            PartGuideline::of_part(&regulator_with_fb("U1"), &[away()]);
        let before = measured(&plain, "coil", Some("L1"));
        let board = coil_board(vec![away()]);
        let after = measured(&board, "coil", Some("L1"));
        println!(
            "the capacitor is {before:.2} mm from FB without the guideline, {after:.2} mm with it"
        );
        assert!(
            before < 6.0,
            "the board does not test the push: {before:.2} mm"
        );
        assert!(
            after >= 6.0 - 1e-6,
            "the capacitor is {after:.2} mm from FB"
        );
        assert_eq!(board.check_placement(), vec![]);
        assert!(
            netsmith_pcb::layout_findings(&netsmith_pcb::stage::Routed::unrouted(board.clone()))
                .is_empty()
        );
        let found =
            netsmith_pcb::layout_findings(&netsmith_pcb::stage::Routed::unrouted(plain.clone()));
        let [f] = found.as_slice() else {
            panic!("{found:?}")
        };
        assert_eq!((f.part.as_str(), f.name.as_str()), ("ldo.u", "coil"));
        assert!(
            f.message.starts_with("`ldo.u` (U1) asks for `coil`: no part it finds within 6 mm of its pin `.fb` (pads 2), and L1 (`ldo.coil`) is ")
                && f.message.ends_with("(LD9, 9.1 Layout, p.12; ld9.nsm:20): move L1 further from U1"),
            "{}",
            f.message
        );
    }

    /// A regulator with a feedback pin and a resistor across its input and feedback pins, which
    /// the two ends of a chain of thirty resistors pull away from it.
    fn loop_board(layout: Vec<netsmith_core::LayoutGuideline>) -> stage::Placed {
        let mut parts = vec![
            regulator_with_fb("U1"),
            at_path(part("RL", "Resistor", Some("0603")), "ldo.rl"),
        ];
        let (rest, mut nets) = chain("R", "other", 30);
        parts.extend(rest);
        nets.push(wire("IN", &[("U1", "3"), ("RL", "1"), ("R1", "1")]));
        nets.push(wire("FB", &[("U1", "2"), ("RL", "2"), ("R30", "2")]));
        board_with_layout(parts, nets, layout)
    }

    #[test]
    fn a_part_a_datasheet_loop_finds_closes_a_short_loop() {
        let rule = |within| {
            guideline(
                "hot",
                netsmith_core::LayoutRule::Loop {
                    a: "vin".into(),
                    b: "fb".into(),
                    within,
                },
            )
        };
        let mut plain = loop_board(Vec::new());
        plain.designed.parts[0].layout =
            PartGuideline::of_part(&regulator_with_fb("U1"), &[rule(None)]);
        let before = measured(&plain, "hot", Some("RL"));
        let board = loop_board(vec![rule(None)]);
        let after = measured(&board, "hot", Some("RL"));
        println!(
            "the loop through RL is {before:.2} mm without the guideline, {after:.2} mm with it"
        );
        assert!(
            after < before,
            "{after:.2} mm with it, {before:.2} mm without"
        );
        assert_eq!(board.check_placement(), vec![]);
        // A number the loop is longer than is a finding.
        plain.designed.parts[0].layout =
            PartGuideline::of_part(&regulator_with_fb("U1"), &[rule(Some(1.0))]);
        let found =
            netsmith_pcb::layout_findings(&netsmith_pcb::stage::Routed::unrouted(plain.clone()));
        let [f] = found.as_slice() else {
            panic!("{found:?}")
        };
        assert!(
            f.message.starts_with("`ldo.u` (U1) asks for `hot`: the loop from its pin `.vin` through RL (`ldo.rl`) to its pin `.fb` and back at most 1 mm long, and it is "),
            "{}",
            f.message
        );
    }

    #[test]
    fn a_part_with_a_datasheet_edge_is_pulled_to_the_edge() {
        let rule = || {
            guideline(
                "feed",
                netsmith_core::LayoutRule::Edge {
                    pin: "vin".into(),
                    within: Some(2.0),
                },
            )
        };
        // On a board of 30 by 30 mm, so that the edge is not where the parts end.
        let board_of = |layout: Vec<netsmith_core::LayoutGuideline>| {
            let mut parts = vec![regulator_with_fb("U1")];
            let (rest, mut nets) = chain("R", "other", 30);
            parts.extend(rest);
            nets.push(wire("IN", &[("U1", "3"), ("R10", "1"), ("R20", "1")]));
            let design = Design {
                modules: Vec::new(),
                name: "T".into(),
                process: Some(crate::testlib::test_process()),
                features: netsmith_core::Features {
                    layout,
                    outline: Some(netsmith_core::Outline {
                        width: (30.0, 30.0),
                        height: (30.0, 30.0),
                        corner_radius: 0.0,
                        polygon: None,
                    }),
                    ..Default::default()
                },
                interfaces: Vec::new(),
                notes: Vec::new(),
                parts,
                nets,
            };
            crate::board_from_design_placed(
                &design,
                &netsmith_kicad::Mapping::standard(),
                &fixtures(),
                &PlaceOptions::default(),
            )
            .unwrap_or_else(|e| panic!("{e}"))
        };
        let mut plain = board_of(Vec::new());
        plain.designed.parts[0].layout =
            PartGuideline::of_part(&regulator_with_fb("U1"), &[rule()]);
        let before = measured(&plain, "feed", None);
        let board = board_of(vec![rule()]);
        let after = measured(&board, "feed", None);
        println!("IN is {before:.2} mm from the edge without the guideline, {after:.2} mm with it");
        assert!(
            after < before,
            "{after:.2} mm with it, {before:.2} mm without"
        );
        assert_eq!(board.check_placement(), vec![]);
    }

    #[test]
    fn a_capacitor_is_paired_with_the_part_of_its_own_module_first() {
        let mut parts = vec![regulator("U1", "a.u"), regulator("U2", "b.u")];
        parts.push(at_path(part("C1", "Capacitor", Some("0603")), "b.c"));
        parts.push(at_path(part("C2", "Capacitor", Some("0603")), "a.c"));
        let nets = vec![
            wire("IN", &[("U1", "3"), ("U2", "3"), ("C1", "1"), ("C2", "1")]),
            wire("GND", &[("U1", "1"), ("U2", "1"), ("C1", "2"), ("C2", "2")]),
        ];
        let board = board_from(parts, nets, &PlaceOptions::default());
        let pairs = netsmith_pcb::decoupling_pairs(&board.designed.parts, &board.designed.nets);
        let named: Vec<(&str, &str)> = pairs
            .iter()
            .map(|p| {
                (
                    board.designed.parts[p.cap].refdes.as_str(),
                    board.designed.parts[p.nets[0].pins[0].0].refdes.as_str(),
                )
            })
            .collect();
        assert_eq!(named, [("C1", "U2"), ("C2", "U1")]);
    }

    #[test]
    fn a_capacitor_between_two_nets_no_part_has_power_pins_on_is_not_a_decoupling_pair() {
        let mut parts = vec![regulator("U1", "u")];
        parts.push(part("C1", "Capacitor", Some("0603")));
        let nets = vec![
            wire("IN", &[("U1", "3")]),
            wire("A", &[("C1", "1")]),
            wire("B", &[("C1", "2"), ("U1", "2")]),
        ];
        let board = board_from(parts, nets, &PlaceOptions::default());
        assert!(
            netsmith_pcb::decoupling_pairs(&board.designed.parts, &board.designed.nets).is_empty()
        );
    }

    /// A regulator whose pin table does not call its supply and return pins `power`.
    fn module_part(refdes: &str, path: &str) -> Part {
        let mut p = regulator(refdes, path);
        for pin in &mut p.pins {
            pin.kind = netsmith_core::PinKind::Input;
        }
        p
    }

    /// A header whose pins on the rail and on ground are `power`, as a source of the rail.
    fn source(refdes: &str, path: &str) -> Part {
        let mut p = at_path(part(refdes, "Header1x2", None), path);
        p.pins = vec![power_pin("pos", "1"), power_pin("neg", "2")];
        p
    }

    #[test]
    fn a_capacitor_is_paired_with_a_part_whose_supply_pins_are_not_called_power() {
        // The module's part has `input` pins on the rail and on ground; the header that feeds
        // the rail has `power` pins on both. The capacitor of the module is paired with the
        // module's part, found from the nets, and not with the header.
        let mut parts = vec![source("J1", "feed"), module_part("U1", "sensor.u")];
        parts.push(at_path(part("C1", "Capacitor", Some("0603")), "sensor.c"));
        let nets = vec![
            wire("IN", &[("J1", "1"), ("U1", "3"), ("C1", "1")]),
            wire("GND", &[("J1", "2"), ("U1", "1"), ("C1", "2")]),
        ];
        let board = board_from(parts, nets, &PlaceOptions::default());
        let pairs = netsmith_pcb::decoupling_pairs(&board.designed.parts, &board.designed.nets);
        assert_eq!(pairs.len(), 1);
        let named = |side: usize| -> Vec<(&str, &str)> {
            pairs[0].nets[side]
                .pins
                .iter()
                .map(|(i, pad)| (board.designed.parts[*i].refdes.as_str(), pad.as_str()))
                .collect()
        };
        assert_eq!(named(0), [("U1", "3")]);
        assert_eq!(named(1), [("U1", "1")]);
    }

    #[test]
    fn a_part_with_pins_called_power_is_still_paired_when_no_other_part_shares_more_of_the_path() {
        // The header has `power` pins on both nets and the module's part has `input` pins on
        // both: the capacitor of the module is the module part's, and one outside both is
        // paired with both.
        let mut parts = vec![source("J1", "feed"), module_part("U1", "sensor.u")];
        parts.push(at_path(part("C1", "Capacitor", Some("0603")), "other.c"));
        let nets = vec![
            wire("IN", &[("J1", "1"), ("U1", "3"), ("C1", "1")]),
            wire("GND", &[("J1", "2"), ("U1", "1"), ("C1", "2")]),
        ];
        let board = board_from(parts, nets, &PlaceOptions::default());
        let pairs = netsmith_pcb::decoupling_pairs(&board.designed.parts, &board.designed.nets);
        assert_eq!(pairs.len(), 1);
        let mut parts_of: Vec<&str> = pairs[0]
            .nets
            .iter()
            .flat_map(|n| {
                n.pins
                    .iter()
                    .map(|(i, _)| board.designed.parts[*i].refdes.as_str())
            })
            .collect();
        parts_of.sort_unstable();
        parts_of.dedup();
        assert_eq!(parts_of, ["J1", "U1"]);
    }

    #[test]
    fn a_resistor_on_a_rail_does_not_have_a_decoupling_capacitor_found_from_the_nets() {
        let mut r = at_path(part("R1", "Resistor", Some("0603")), "m.r");
        r.pins = vec![];
        let parts = vec![
            source("J1", "feed"),
            r,
            at_path(part("C1", "Capacitor", Some("0603")), "m.c"),
        ];
        let nets = vec![
            wire("IN", &[("J1", "1"), ("R1", "1"), ("C1", "1")]),
            wire("GND", &[("J1", "2"), ("C1", "2")]),
        ];
        let board = board_from(parts, nets, &PlaceOptions::default());
        let pairs = netsmith_pcb::decoupling_pairs(&board.designed.parts, &board.designed.nets);
        assert_eq!(pairs.len(), 1);
        let refs: Vec<&str> = pairs[0]
            .nets
            .iter()
            .flat_map(|n| {
                n.pins
                    .iter()
                    .map(|(i, _)| board.designed.parts[*i].refdes.as_str())
            })
            .collect();
        assert_eq!(refs, ["J1", "J1"]);
    }

    #[test]
    fn a_capacitor_between_signals_is_not_found_from_the_nets() {
        // An AC coupling capacitor between two nets no `power` pin is on, though both carry
        // pins of an IC.
        let mut parts = vec![module_part("U1", "m.u"), module_part("U2", "m.v")];
        parts.push(at_path(part("C1", "Capacitor", Some("0603")), "m.c"));
        let nets = vec![
            wire("A", &[("U1", "3"), ("C1", "1")]),
            wire("B", &[("U2", "3"), ("C1", "2")]),
        ];
        let board = board_from(parts, nets, &PlaceOptions::default());
        assert!(
            netsmith_pcb::decoupling_pairs(&board.designed.parts, &board.designed.nets).is_empty()
        );
    }

    #[test]
    fn a_decoupling_capacitor_is_next_to_a_part_found_from_the_nets() {
        let mut parts = vec![source("J1", "feed"), module_part("U1", "sensor.u")];
        parts.push(at_path(part("C1", "Capacitor", Some("0603")), "sensor.c"));
        let (rest, mut nets) = chain("R", "other", 30);
        parts.extend(rest);
        nets.push(wire(
            "IN",
            &[("J1", "1"), ("U1", "3"), ("C1", "1"), ("R1", "1")],
        ));
        nets.push(wire(
            "GND",
            &[("J1", "2"), ("U1", "1"), ("C1", "2"), ("R30", "2")],
        ));
        let board = board_from(parts, nets, &PlaceOptions::default());
        let q = stage::Routed::unrouted(board).quality();
        assert_eq!(q.decoupling.len(), 1);
        assert_eq!(q.decoupling[0].part, "U1");
        assert!(q.decoupling[0].distance < 3.0, "{:?}", q.decoupling);
    }

    #[test]
    fn parts_the_layout_fixes_stay_and_the_others_are_placed_round_them() {
        let (parts, nets) = chain("R", "m", 12);
        let mut options = PlaceOptions::default();
        options.fixed.insert(
            "R3".into(),
            Fixed {
                at: Pt::new(20.0, 15.0),
                rotation: 90.0,
                side: Side::Front,
                text: Some(ReferenceSide::Above),
                designator: None,
            },
        );
        options.fixed.insert(
            "R4".into(),
            Fixed {
                at: Pt::new(23.0, 15.0),
                rotation: 0.0,
                side: Side::Front,
                text: Some(ReferenceSide::Above),
                designator: None,
            },
        );
        let board = board_from(parts, nets, &options);
        let r3 = board.part("R3").unwrap();
        assert_eq!(
            (r3.pose.at_mm(), r3.pose.rotation()),
            (ORIGIN + Pt::new(20.0, 15.0), 90.0)
        );
        assert_eq!(
            board.part("R4").unwrap().pose.at_mm(),
            ORIGIN + Pt::new(23.0, 15.0)
        );
        assert!(board.designed.outline.contains(&r3.courtyard()));
        assert_eq!(board.check_placement(), vec![]);
    }

    #[test]
    fn a_subset_is_placed_in_its_region_and_the_rest_stays() {
        let (mut parts, mut nets) = chain("A", "a", 8);
        let (b_parts, b_nets) = chain("B", "b", 8);
        parts.extend(b_parts);
        nets.extend(b_nets);
        nets.push(wire("link", &[("A8", "2"), ("B1", "1")]));
        let board = board_from(parts, nets, &PlaceOptions::default());
        let names: Vec<&str> = (1..=8)
            .map(|i| ["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8"][i - 1])
            .collect();
        let hull = names
            .iter()
            .map(|r| board.part(r).unwrap().courtyard())
            .reduce(|a, b| a.union(&b))
            .unwrap();
        let region = hull.expanded(6.0);
        let mut again = board.clone();
        place_subset(&mut again, &names, region, 1).unwrap();
        for p in board.parts() {
            let q = again.part(&p.refdes).unwrap();
            if p.refdes.starts_with('A') {
                assert_eq!(
                    (p.pose.at_mm(), p.pose.rotation()),
                    (q.pose.at_mm(), q.pose.rotation()),
                    "{}",
                    p.refdes
                );
            } else {
                assert!(
                    region.contains(&q.courtyard()),
                    "{} left the region",
                    p.refdes
                );
            }
        }
        assert_eq!(again.check_placement(), vec![]);
        // The same seed gives the same arrangement; another gives another.
        let mut twice = board.clone();
        place_subset(&mut twice, &names, region, 1).unwrap();
        assert_eq!(again, twice);
        let mut other = board.clone();
        place_subset(&mut other, &names, region, 2).unwrap();
        assert_ne!(again, other);
        assert_eq!(other.check_placement(), vec![]);
    }

    #[test]
    fn a_subset_that_does_not_fit_its_region_says_so_and_changes_nothing() {
        let (parts, nets) = chain("R", "m", 12);
        let board = board_from(parts, nets, &PlaceOptions::default());
        let names = ["R1", "R2", "R3", "R4", "R5", "R6"];
        let c = board.part("R1").unwrap().courtyard();
        let region = Rect::new(c.min, Pt::new(c.max.x + 0.5, c.max.y + 0.5));
        let mut tried = board.clone();
        let message = place_subset(&mut tried, &names, region, 0)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("6 part(s)") && message.contains("do not fit the region"),
            "{message}"
        );
        assert_eq!(tried, board);
        let missing = place_subset(&mut tried, &["R99"], region, 0)
            .unwrap_err()
            .to_string();
        assert_eq!(missing, "the board has no part `R99` to place");
    }

    #[test]
    fn reference_text_is_kept_off_the_pads_and_the_text_of_other_parts() {
        let (parts, nets) = chain("R", "m", 30);
        let board = board_from(parts, nets, &PlaceOptions::default());
        let least = board.designed.rules.silk_to_pad;
        for a in board.parts() {
            let text = anneal::text_box(&a, &board.designed.rules).unwrap();
            for b in board.parts().filter(|b| b.refdes != a.refdes) {
                for pad in &b.footprint.pads {
                    assert!(
                        !text.overlaps(&b.pad_bounds(pad).expanded(least)),
                        "the text of {} is on a pad of {}",
                        a.refdes,
                        b.refdes
                    );
                }
                let other = anneal::text_box(&b, &board.designed.rules).unwrap();
                assert!(
                    !text.overlaps(&other),
                    "the text of {} is over the text of {}",
                    a.refdes,
                    b.refdes
                );
            }
        }
    }

    #[test]
    fn a_hidden_designator_takes_no_room_and_a_given_text_is_kept_clear_like_a_reference() {
        let (parts, nets) = chain("R", "m", 30);
        let silks = parts
            .iter()
            .enumerate()
            .filter_map(|(i, part)| {
                let print = match i % 3 {
                    0 => netsmith_core::SilkPrint::Nothing,
                    1 => netsmith_core::SilkPrint::Text("TX 5V".into()),
                    _ => return None,
                };
                Some(netsmith_core::PartSilk {
                    path: part.path.clone(),
                    print,
                })
            })
            .collect();
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features: netsmith_core::Features {
                silks,
                ..Default::default()
            },
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets,
        };
        let board = crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            &PlaceOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let least = board.designed.rules.silk_to_pad;
        for a in board.parts() {
            let text = anneal::text_box(&a, &board.designed.rules);
            assert_eq!(text.is_none(), a.silk == netsmith_pcb::Silk::Nothing);
            let Some(text) = text else { continue };
            for b in board.parts().filter(|b| b.refdes != a.refdes) {
                for pad in &b.footprint.pads {
                    assert!(
                        !text.overlaps(&b.pad_bounds(pad).expanded(least)),
                        "the text of {} is on a pad of {}",
                        a.refdes,
                        b.refdes
                    );
                }
                if let Some(other) = anneal::text_box(&b, &board.designed.rules) {
                    assert!(
                        !text.overlaps(&other),
                        "the text of {} is over the text of {}",
                        a.refdes,
                        b.refdes
                    );
                }
            }
        }
    }

    #[test]
    fn the_arrangement_of_a_small_board_is_a_fixed_one() {
        // Positions are whole units and nothing in the run depends on the machine, so these
        // are the same everywhere. A change to the cost or the moves changes them: say so in
        // the commit, and write the new ones.
        let (parts, nets) = chain("R", "m", 6);
        let board = board_from(parts, nets, &PlaceOptions::default());
        let got: Vec<(f64, f64, f64)> = board
            .parts()
            .map(|p| (p.pose.at_mm().x, p.pose.at_mm().y, p.pose.rotation()))
            .collect();
        assert_eq!(
            got,
            vec![
                (25.1, 21.65, 0.0),
                (28.4, 21.65, 0.0),
                (32.2, 22.35, 0.0),
                (36.15, 21.65, 0.0),
                (41.8, 22.35, 0.0),
                (47.4, 22.3, 0.0)
            ]
        );
        assert_eq!(
            board.designed.outline,
            Rect::new(Pt::new(20.0, 20.0), Pt::new(50.0, 24.0))
        );
    }

    /// A bus connector `J1`, a part `U1` on the two lines of the bus, a resistor `R1` across them
    /// and thirty resistors in a chain from `U1`'s third pin; with `paired`, the design states the
    /// lines `H` and `L` a pair (issue #1193).
    fn terminated(paired: bool) -> stage::Placed {
        let mut parts = vec![
            part("J1", "Header1x2", None),
            regulator("U1", "xcvr"),
            at_path(part("R1", "Resistor", Some("0603")), "term.resistor"),
        ];
        let (rest, mut nets) = chain("X", "other", 30);
        parts.extend(rest);
        nets.push(wire("H", &[("J1", "1"), ("U1", "2"), ("R1", "1")]));
        nets.push(wire("L", &[("J1", "2"), ("U1", "1"), ("R1", "2")]));
        nets.push(wire("S", &[("U1", "3"), ("X1", "1")]));
        let mut features = netsmith_core::Features::default();
        if paired {
            features.pairs = vec![netsmith_core::NetPair {
                path: "bus".into(),
                p: "H".into(),
                n: "L".into(),
                skew: None,
            }];
        }
        let design = Design {
            modules: Vec::new(),
            name: "T".into(),
            process: Some(crate::testlib::test_process()),
            features,
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts,
            nets,
        };
        crate::board_from_design_placed(
            &design,
            &netsmith_kicad::Mapping::standard(),
            &fixtures(),
            &PlaceOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    /// The least distance from a pad of `a` to a pad of `b`, centre to centre, in mm.
    fn pad_distance(board: &stage::Placed, a: &str, b: &str) -> f64 {
        let (a, b) = (board.part(a).unwrap(), board.part(b).unwrap());
        let mut least = f64::MAX;
        for p in &a.footprint.pads {
            for q in &b.footprint.pads {
                least = least.min(a.pad_centre(p).distance(b.pad_centre(q)));
            }
        }
        least
    }

    #[test]
    fn a_termination_across_a_pair_is_pulled_to_the_connector_on_it() {
        let board = terminated(true);
        let pairs = board.designed().diff_pairs();
        assert_eq!(pairs, [("H".to_string(), "L".to_string())]);
        let found =
            netsmith_pcb::termination_pairs(&board.designed.parts, &board.designed.nets, &pairs);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(board.designed.parts[found[0].cap].refdes, "R1");
        for side in &found[0].nets {
            assert!(!side.pins.is_empty());
            assert!(
                side.pins
                    .iter()
                    .all(|(i, _)| board.designed.parts[*i].refdes == "J1")
            );
        }
        assert_eq!(board.check_placement(), vec![]);
        let plain = terminated(false);
        assert!(
            netsmith_pcb::termination_pairs(
                &plain.designed.parts,
                &plain.designed.nets,
                &plain.designed().diff_pairs()
            )
            .is_empty()
        );
        let (with, without) = (
            pad_distance(&board, "R1", "J1"),
            pad_distance(&plain, "R1", "J1"),
        );
        println!("R1 is {with:.2} mm from J1 as a termination, {without:.2} mm as a plain part");
        assert!(
            with < without,
            "{with:.2} mm with the pair, {without:.2} mm without"
        );
    }
}
