//! `netsmith import dxf`: the board outline, cutouts and mounting holes of an enclosure's DXF
//! file as source for the board's physical file (ADR 0045, step C0 piece 3, ADR 0048).
//!
//! The reader is `netsmith-dxf`. What this adds is the translation into what the language
//! has: an `Outline` (a rectangle with equal rounded corners), `Cutout` members (rounded
//! rectangles, slots and circles) and `MountingHole` parts at the holes' centres, with their
//! places, which are requirements the case fixes. They go in the `case { }` section of the
//! board's physical file: `--write` edits `<stem>.physical.nsm` at the spans of its syntax
//! tree, so its comments and the lines it does not name stay, and prints what changed. The
//! circuit source is never written. Without `--write` the text is printed, for a person (or
//! an agent) to paste.
//!
//! An opening (a loop that crosses the outline, such as a window in a case wall that is partly beyond
//! the board) is already cut out of the outline by the reader, so it is a polygon with a notch (issue
//! #90): the report says each one. An outline that is not a rounded rectangle (an L, a notch, a polygon,
//! corners of different radii) is written as a `polygon` statement in the `Outline` (issue #57): each vertex of the loop a
//! corner, and each arc of the drawing `arc through` its middle point, so the source states the
//! drawing's edge exactly (splines and ellipses are already chords). A cutout that is not a
//! rounded rectangle, a slot or a circle is still refused with its size and edge count, and
//! nothing is printed (issue #57).
//!
//! **The frame.** The board's origin is the outline's top left corner, y down; the output prints
//! the drawing point that is the origin and the formula, so a hole's coordinates in the case's
//! frame and in the board's differ by a number the person can see. An outline is recognised as
//! a rounded rectangle by measuring and not by counting edges: every edge lies on the boundary
//! of the fitted rectangle to 2 micrometres and the edges add up to its perimeter. A circle on
//! the outline layer becomes a round `Cutout`; on the holes layer it is a mounting hole, stated by its drill (`.package &= "2.5mm drill"`, any size).
//! Entries are named `cutout1...` and `hole1...` in order of position (top to bottom, then left
//! to right). Two things seen while testing and not caused by the import: holes close to the top
//! and bottom edges put their reference designators near the edge, which KiCad's
//! `silk_edge_clearance` warns about and netsmith's check does not; and the placer, given holes
//! locked 6 mm in from the edges of a small board, left two headers overlapping them (it reports
//! that, and it is the placer's matter, ADR 0033).

use std::fmt::Write as _;
use std::path::Path;

use netsmith_dxf::{ArcGeom, Options, Outline, Polygon, RoundedRect, Units, read_outline};
use netsmith_fabricate::physical::{Edit, Section};

/// What `import dxf` is asked for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    /// The outline layers; none lets the reader choose if there is only one possible.
    pub layers: Vec<String>,
    /// The layers whose circles are mounting holes.
    pub holes_layers: Vec<String>,
    /// The units, if the file does not say or is wrong.
    pub units: Option<Units>,
}

/// The result of an import: the text to paste into the physical file.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// What the file says in the way of the frame, the layers and the units.
    pub report: Vec<String>,
    /// The `import` lines to put at the top of the physical file.
    pub imports: String,
    /// The same, as `(module, name)` pairs.
    pub(crate) needed: Vec<(&'static str, &'static str)>,
    /// The statements to put in the `case { }` section: the outline, the cutouts and the
    /// holes, each with its place.
    pub members: String,
    /// The names of the members, which a later import replaces.
    pub names: Vec<String>,
    /// The prefixes of the numbered members (`cutout`, `hole`, `limit`): a later import takes
    /// out every member named one and digits, not only the names above, so the surplus of an
    /// import that found more is not left.
    pub families: Vec<&'static str>,
    pub warnings: Vec<String>,
    /// The command that printed it, as `render` names it in the first comment.
    command: &'static str,
}

/// A length in millimetres as source: `36mm`, `12.5mm`, at most four decimals.
fn mm(v: f64) -> String {
    format!("{}mm", number(v))
}

fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn round4(v: f64) -> f64 {
    let r = (v * 1e4).round() / 1e4;
    if r == 0.0 { 0.0 } else { r }
}

fn rounded_member(name: &str, kind: &str, rr: &RoundedRect, with_place: bool) -> String {
    let mut s = format!("{name}: {kind} {{\n");
    if with_place {
        let _ = writeln!(s, "    .x &= {}", mm(rr.x));
        let _ = writeln!(s, "    .y &= {}", mm(rr.y));
    }
    let _ = writeln!(s, "    .width &= {}", mm(rr.width));
    let _ = writeln!(s, "    .height &= {}", mm(rr.height));
    if rr.radius > 5e-5 {
        let _ = writeln!(s, "    .corner_radius &= {}", mm(rr.radius));
    }
    s.push_str("}\n");
    s
}

/// An outline that is not a rounded rectangle, as a `polygon` statement in the `Outline`: the
/// loop's vertices in order, three to a line, each arc `arc through` its middle point.
fn polygon_member(p: &Polygon) -> String {
    let point = |(x, y): (f64, f64)| format!("({}, {})", mm(round4(x)), mm(round4(y)));
    let mut s = String::from(
        ".outline: Outline {
    polygon",
    );
    for (k, (a, b, bulge)) in p.edges().enumerate() {
        if k > 0 && k % 3 == 0 {
            s.push_str(
                "
           ",
            );
        }
        let _ = write!(s, " {}", point(a));
        if let Some(arc) = ArcGeom::of(a, b, bulge) {
            let _ = write!(s, " arc through {}", point(arc.point_at(0.5)));
        }
    }
    s.push_str(
        "
}
",
    );
    s
}

/// Read the file's text and translate it. `name` is the file's name for messages.
pub fn import(text: &str, name: &str, request: &Request) -> Result<Imported, String> {
    let outline: Outline = read_outline(
        text,
        &Options {
            outline_layers: request.layers.clone(),
            holes_layers: request.holes_layers.clone(),
            units: request.units,
            ..Options::default()
        },
    )
    .map_err(|e| format!("{name}: {e}"))?;

    let mut imported = translate(&outline, name, "import dxf")?;
    let mut head = vec![
        format!(
            "units: {} ({})",
            outline.units.name(),
            if outline.units_from_file {
                "from the file's $INSUNITS"
            } else {
                "stated with --units"
            }
        ),
        format!("outline layer: {}", outline.outline_layers.join(", ")),
    ];
    if !outline.holes_layers.is_empty() {
        head.push(format!("holes layer: {}", outline.holes_layers.join(", ")));
    }
    imported.report.splice(0..0, head);
    Ok(imported)
}

/// The `import` lines for `needed`: one for each module, its names in alphabetical order, the
/// modules in the order they first appear.
pub(crate) fn imports_text(needed: &[(&'static str, &'static str)]) -> String {
    let mut modules: Vec<(&str, Vec<&str>)> = Vec::new();
    for (module, name) in needed {
        match modules.iter_mut().find(|(m, _)| m == module) {
            Some((_, names)) => names.push(name),
            None => modules.push((module, vec![name])),
        }
    }
    let mut out = String::new();
    for (module, mut names) in modules {
        names.sort_unstable();
        names.dedup();
        match names[..] {
            [one] => {
                let _ = writeln!(out, "import {module}::{one}");
            }
            _ => {
                let _ = writeln!(out, "import {module}::{{{}}}", names.join(", "));
            }
        }
    }
    out
}

/// The source for `outline`, a board in the frame of [`netsmith_dxf::Outline`]: `name` is where it
/// came from, for messages, and `command` the command that prints it.
pub(crate) fn translate(
    outline: &Outline,
    name: &str,
    command: &'static str,
) -> Result<Imported, String> {
    // Everything that cannot be said in the language is collected, so that one run lists it.
    let mut refused: Vec<String> = Vec::new();
    let outer = outline.outer.as_rounded_rect();
    let mut cutouts: Vec<RoundedRect> = Vec::new();
    for (i, c) in outline.cutouts.iter().enumerate() {
        match c.as_rounded_rect() {
            Some(rr) => cutouts.push(rr),
            None => refused.push(format!(
                "cutout {} is not a rectangle with equal rounded corners, a slot or a circle ({}): \
                 a cutout of another shape is not in the language yet (issue #57)",
                i + 1,
                c.describe()
            )),
        }
    }
    // A hole is stated by its drill, whatever it is: its package, `"2.5mm drill"`. Only a drill the
    // generator cannot draw is refused.
    let (least, most) = netsmith_pcb::HOLE_DRILL;
    let mut holes: Vec<(f64, f64, f64)> = Vec::new();
    for (i, h) in outline.holes.iter().enumerate() {
        let diameter = round4(h.diameter);
        if diameter < least || diameter > most {
            refused.push(format!(
                "hole {} at ({}, {}) has a diameter of {} mm, and a mounting hole's drill is from {least} mm to {most} mm",
                i + 1,
                number(h.centre.0),
                number(h.centre.1),
                number(h.diameter),
            ));
        } else {
            holes.push((h.centre.0, h.centre.1, diameter));
        }
    }
    if !refused.is_empty() {
        return Err(format!(
            "{name}: cannot import:\n  - {}",
            refused.join("\n  - ")
        ));
    }

    let warnings = outline.warnings.clone();

    let mut members = String::new();
    let mut names = vec!["outline".to_string()];
    match &outer {
        Some(rr) => members.push_str(&rounded_member(".outline", "Outline", rr, false)),
        None => members.push_str(&polygon_member(&outline.outer)),
    }
    for (i, rr) in cutouts.iter().enumerate() {
        let id = format!("cutout{}", i + 1);
        members.push('\n');
        members.push_str(&rounded_member(&format!(".{id}"), "Cutout", rr, true));
        names.push(id);
    }
    if !holes.is_empty() {
        members.push('\n');
    }
    for (i, (x, y, diameter)) in holes.iter().enumerate() {
        let id = format!("hole{}", i + 1);
        let _ = writeln!(
            members,
            ".{id}: MountingHole {{ .package &= \"{} drill\" }}",
            mm(*diameter)
        );
        // The hole is where the case drills it: a requirement, stated by the centre of its body.
        let _ = writeln!(members, ".{id}.place.x &= {}", mm(round4(*x)));
        let _ = writeln!(members, ".{id}.place.y &= {}", mm(round4(*y)));
        names.push(id);
    }

    let mut needed = vec![("std::pcb", "Outline")];
    if !cutouts.is_empty() {
        needed.push(("std::pcb", "Cutout"));
    }
    if !holes.is_empty() {
        needed.push(("std::parts::mechanical", "MountingHole"));
    }
    let imports = imports_text(&needed);

    let mut report = vec![format!(
        "frame: the board's origin is the outline's top left corner, the drawing's point ({}, {}) \
         (mm), with y flipped: a drawing point (x, y) is at (x - {}, {} - y) on the board",
        number(outline.origin.0),
        number(outline.origin.1),
        number(outline.origin.0),
        number(outline.origin.1),
    )];
    let shape = match &outer {
        Some(rr) if rr.radius > 5e-5 => format!(
            "outline {} x {} mm with corner radius {} mm",
            number(rr.width),
            number(rr.height),
            number(rr.radius)
        ),
        Some(rr) => format!("outline {} x {} mm", number(rr.width), number(rr.height)),
        None => {
            let (lo, hi) = outline.outer.bounds();
            let (arcs, lines) = outline.outer.edge_counts();
            format!(
                "outline {} x {} mm, a polygon of {} corners ({lines} straight edges, {arcs} arcs)",
                number(hi.0 - lo.0),
                number(hi.1 - lo.1),
                outline.outer.vertices.len()
            )
        }
    };
    // An opening is already cut out of the outline (issue #90): said, so that the notch in the
    // polygon is not a surprise.
    for (i, o) in outline.openings.iter().enumerate() {
        let (lo, hi) = o.shape.bounds();
        report.push(format!(
            "opening {} crosses the board edge and is cut into the outline as a notch: layer {}, {} x {} mm with \
             its top left corner at ({}, {}) on the board",
            i + 1,
            o.layers
                .iter()
                .map(|l| format!("`{l}`"))
                .collect::<Vec<_>>()
                .join(", "),
            number(hi.0 - lo.0),
            number(hi.1 - lo.1),
            number(lo.0),
            number(lo.1),
        ));
    }
    report.push(format!(
        "{shape}; {} cutout{}; {} hole{}",
        cutouts.len(),
        if cutouts.len() == 1 { "" } else { "s" },
        holes.len(),
        if holes.len() == 1 { "" } else { "s" },
    ));
    Ok(Imported {
        report,
        imports,
        needed,
        members,
        names,
        families: vec!["cutout", "hole"],
        warnings,
        command,
    })
}

/// What `import dxf` prints for a person to paste.
pub fn render(imported: &Imported, board: Option<&str>, file: &str, written: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Imported from {file} by `netsmith {}`.",
        imported.command
    );
    for line in &imported.report {
        let _ = writeln!(out, "// {line}");
    }
    let name = board.unwrap_or("YourBoard");
    let _ = writeln!(
        out,
        "\n// in the physical file beside the board's source, `<stem>.physical.nsm` (or give `--write <file.nsm>` to put it there):"
    );
    out.push_str(&imported.imports);
    let _ = writeln!(out, "\nphysical for {name} {{\n    case {{");
    for line in imported.members.lines() {
        if line.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "        {line}");
        }
    }
    out.push_str("    }\n}\n");
    if written {
        // The diff that follows shows what was written.
        return out;
    }
    out
}

/// The names of the boards a source file declares: `board Name {` at the start of a line.
fn boards_of(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("board "))
        .filter_map(|rest| {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// Put the outline, cutouts and holes into the `case { }` section of the physical file
/// beside `source` (creating the file, the unit or the section if they are not there), and
/// return the board's name and what changed as a diff. The members of an earlier import
/// (`outline`, `cutout1`, `hole1`...) and the lines that state their places are replaced; every
/// other line and every comment stays. `board` may be left out when the source has one board.
/// The source is read to find the board's name and never written.
pub fn write_physical(
    source: &Path,
    board: Option<&str>,
    imported: &Imported,
) -> Result<(String, String), String> {
    let text = std::fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let boards = boards_of(&text);
    let board = match (board, boards.as_slice()) {
        (Some(b), _) if boards.iter().any(|x| x == b) => b.to_string(),
        (Some(b), _) => {
            return Err(format!(
                "{} has no board `{b}`; its boards: {}",
                source.display(),
                boards.join(", ")
            ));
        }
        (None, [one]) => one.clone(),
        (None, _) => {
            return Err(format!(
                "{} has {} boards ({}); say which with --board NAME",
                source.display(),
                boards.len(),
                boards.join(", ")
            ));
        }
    };
    let path = netsmith_fabricate::physical::physical_path(source);
    let shown = path.display().to_string();
    let old = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{shown}: {e}")),
    };
    let new = netsmith_fabricate::physical::edit(
        old.as_deref(),
        &Edit {
            board: &board,
            section: Section::Case,
            remove: &imported.names,
            families: &imported.families,
            text: &imported.members,
            imports: &imported.needed,
        },
    )
    .map_err(|e| format!("{shown}: {e}"))?;
    let before = old.clone().unwrap_or_default();
    if new == before {
        return Ok((board, format!("{shown}: no change\n")));
    }
    std::fs::write(&path, &new).map_err(|e| format!("{shown}: {e}"))?;
    Ok((board, diff(&shown, &before, &new)))
}

/// A line diff of `old` to `new`: lines only in `old` start with `-`, only in `new` with `+`.
pub fn diff(name: &str, old: &str, new: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    // The longest common subsequence, by dynamic programming: the files are small.
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut out = format!("--- {name} (before)\n+++ {name} (after)\n");
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            let _ = writeln!(out, " {}", a[i]);
            i += 1;
            j += 1;
        } else if j < b.len() && (i == a.len() || lcs[i][j + 1] >= lcs[i + 1][j]) {
            let _ = writeln!(out, "+{}", b[j]);
            j += 1;
        } else {
            let _ = writeln!(out, "-{}", a[i]);
            i += 1;
        }
    }
    out
}
