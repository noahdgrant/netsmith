//! The schematic of a built board as the editor draws it (`GET /api/schematic.svg`), for the
//! command line (`netsmith view schematic`) and the fab package (`<board>-schematic.pdf`),
//! issue #1091. The drawing is `netsmith-view`'s, with the inputs the editor gives it: the
//! module groups of the board, its rails, the pins that must be connected, and the schematic
//! layout file beside the source (`<stem>.sch.toml`, ADR 0061). What it is written as
//! (PDF, PNG, one sheet's SVG) is `netsmith_view::export`'s, a function of the SVG alone, so
//! the editor's export and these give the same bytes.

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_pipeline::{Built, Libraries};

use crate::project::Project;
use netsmith_view::{HintFinding, LayoutHints};

pub use netsmith_view::export::{self, ExportError, Format, Heading};

/// The file the fab package holds the schematic in, beside the board's other files.
pub fn pdf_name(board: &str) -> String {
    format!("{board}-schematic.pdf")
}

/// What every title block of a project's schematic says besides the sheet and the board: the
/// project's name, its revision (`revision` in `netsmith.toml`, issue #1134) and the release of
/// netsmith that drew it.
pub fn heading(project: Option<&str>, revision: Option<&str>) -> Heading {
    Heading {
        project: project.map(str::to_string),
        revision: revision.map(str::to_string),
        release: format!("netsmith {}", env!("CARGO_PKG_VERSION")),
    }
}

/// What `fab` draws the schematic PDF with besides the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inputs {
    /// The schematic layout file beside the source (`<stem>.sch.toml`); one that is not there
    /// changes nothing.
    pub layout: PathBuf,
    /// The project's name, for the title blocks.
    pub project: Option<String>,
    /// The project's revision, for the title blocks.
    pub revision: Option<String>,
}

impl Inputs {
    /// The inputs of a source file of `project` (none for a file outside any project).
    pub fn of(source: &Path, project: Option<&Project>) -> Inputs {
        Inputs {
            layout: netsmith_view::schematic_hints_path(source),
            project: project.map(|p| p.manifest.name.clone()),
            revision: project.and_then(|p| p.manifest.revision.clone()),
        }
    }

    /// The heading these inputs give a title block.
    pub fn heading(&self) -> Heading {
        heading(self.project.as_deref(), self.revision.as_deref())
    }
}

/// The schematic layout file beside `source`, as the drawing reads it: see [`read_hints_file`].
pub fn read_hints(source: &Path) -> (Option<LayoutHints>, Option<String>) {
    read_hints_file(&netsmith_view::schematic_hints_path(source))
}

/// The schematic layout file `path`, as the drawing reads it: its entries, none when there is
/// no file, and why it is not used when it cannot be read or does not parse (the drawing is
/// then the one without it, as in the editor).
pub fn read_hints_file(path: &Path) -> (Option<LayoutHints>, Option<String>) {
    let shown = path.display();
    match fs::read_to_string(path) {
        Ok(text) => match netsmith_view::hints::parse(&text) {
            Ok(hints) => (Some(hints), None),
            Err(errors) => (
                None,
                Some(format!(
                    "{shown}: {}; the schematic is drawn without the file",
                    errors
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("; ")
                )),
            ),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None),
        Err(e) => (
            None,
            Some(format!(
                "{shown}: {e}; the schematic is drawn without the file"
            )),
        ),
    }
}

/// A finding of the schematic layout file as a line: `<file>:<line>: <entry>: <message>`.
pub fn finding_line(file: &Path, f: &HintFinding) -> String {
    if f.line == 0 {
        format!("{}: {}: {}", file.display(), f.entry, f.message)
    } else {
        format!("{}:{}: {}: {}", file.display(), f.line, f.entry, f.message)
    }
}

/// The PDF of the schematics of `boards` (one board, or a system's members one after the
/// other), titled `title`, as `fab` and `view schematic` write it, and what the drawing said of
/// the layout file (its entries it could not honour, a file it could not read).
pub fn pdf(
    title: &str,
    boards: &[&Built],
    libraries: &Libraries,
    inputs: Option<&Inputs>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut said = Vec::new();
    let hints = inputs.and_then(|i| {
        let (hints, why) = read_hints_file(&i.layout);
        said.extend(why);
        hints
    });
    let mut svgs = Vec::with_capacity(boards.len());
    for built in boards {
        let (svg, findings) = draw(built, libraries, hints.as_ref())
            .map_err(|why| format!("the schematic of {} cannot be drawn: {why}", built.label()))?;
        if let Some(i) = inputs {
            said.extend(findings.iter().map(|f| finding_line(&i.layout, f)));
        }
        svgs.push(svg);
    }
    let svgs: Vec<&str> = svgs.iter().map(String::as_str).collect();
    let heading = inputs.map_or_else(|| heading(None, None), Inputs::heading);
    let bytes = netsmith_view::export::pdf(title, &svgs, &heading).map_err(|e| e.to_string())?;
    Ok((bytes, said))
}

/// `<name>-schematic.pdf` in `dir`, of `boards` (or, with `write` false, the removal of one an
/// earlier run left): the file written and the notes for the person ordering when it could not
/// be. What the drawing said of the layout file is in the notes too, as `fab` says it.
pub fn write_pdf(
    dir: &Path,
    name: &str,
    boards: &[&Built],
    libraries: &Libraries,
    inputs: Option<&Inputs>,
    write: bool,
) -> (Option<PathBuf>, Vec<String>) {
    let file = dir.join(pdf_name(name));
    if !write {
        return match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => (
                None,
                vec![format!(
                    "{}: {e}; an earlier run's schematic PDF stays in the package",
                    file.display()
                )],
            ),
            _ => (None, Vec::new()),
        };
    }
    let (bytes, said) = match pdf(&format!("{name} schematic"), boards, libraries, inputs) {
        Ok(done) => done,
        Err(why) => {
            return (
                None,
                vec![format!(
                    "{why}; the schematic PDF {} was not written, and the package is complete without it",
                    file.display()
                )],
            );
        }
    };
    match fs::write(&file, bytes) {
        Ok(()) => (Some(file), said),
        Err(e) => (
            None,
            vec![format!(
                "the schematic PDF {} was not written ({e}); the package is complete without it",
                file.display()
            )],
        ),
    }
}

/// The SVG of `built`'s schematic, as the editor draws it with `hints` (the schematic layout
/// file, if any), and the entries of the file the drawing could not honour.
pub fn draw(
    built: &Built,
    libraries: &Libraries,
    hints: Option<&LayoutHints>,
) -> Result<(String, Vec<HintFinding>), String> {
    let groups = module_groups(built);
    let (resolved, mut findings) = match hints {
        Some(h) => h.resolve(&built.design, &groups),
        None => Default::default(),
    };
    let (svg, unusable) = draw_resolved(built, libraries, &groups, &resolved)?;
    findings.extend(unusable);
    Ok((svg, findings))
}

/// [`draw`] with the module groups and the layout file's entries for the board already
/// worked out (the editor resolves them first, to list what does not match even when the
/// drawing fails): the SVG and the entries the drawing could not honour.
pub fn draw_resolved(
    built: &Built,
    libraries: &Libraries,
    groups: &[netsmith_view::Group],
    resolved: &netsmith_view::ResolvedHints,
) -> Result<(String, Vec<HintFinding>), String> {
    let (layout, unusable) = netsmith_view::layout_sheets_hinted_findings(
        &built.design,
        groups,
        &rails_of(built),
        &must_connect(built),
        resolved,
        &libraries.mapping,
        &libraries.symbols,
    )
    .map_err(|e| e.to_string())?;
    Ok((
        netsmith_view::render_layout(&built.design, &layout),
        unusable,
    ))
}

/// The layout the schematic view draws for `built`, with the inputs the editor gives it
/// (its rails, its must-connect pins, its module groups): what `render_svg_by_module_marked`
/// draws, before it is drawn. For tools that measure the drawing.
pub fn schematic_layout(
    built: &Built,
    libraries: &Libraries,
) -> Result<netsmith_view::Layout, String> {
    netsmith_view::layout_sheets_marked(
        &built.design,
        &module_groups(built),
        &rails_of(built),
        &must_connect(built),
        &libraries.mapping,
        &libraries.symbols,
    )
    .map_err(|e| e.to_string())
}

/// The power nets of a board: a net a rail draws from is a supply, a net the current returns on
/// is a ground. The old road read them from its checker's model; none yet for a board the
/// language's road built.
pub fn rails_of(_built: &Built) -> netsmith_view::Rails {
    netsmith_view::Rails::default()
}

/// The pins the checker says must be connected that nothing else is on the net of, so the
/// drawing can mark them. The old road read them from its checker's model; none yet for a board
/// the language's road built.
pub fn must_connect(_built: &Built) -> netsmith_view::Marks {
    netsmith_view::Marks::default()
}

/// The parts of a board grouped by the module instance of the board each is inside (a part
/// declared on the board itself is in none), in the order the design lists the parts.
pub fn module_groups(built: &Built) -> Vec<netsmith_view::Group> {
    if let Some(trace) = built.trace.reset() {
        return reset_module_groups(trace);
    }
    Vec::new()
}

/// [`module_groups`] of a board the reset road built: each part by the board's member it is
/// inside, named as the member and described by its definition.
fn reset_module_groups(trace: &netsmith_pipeline::ResetTrace) -> Vec<netsmith_view::Group> {
    let board = &trace.resolved.elaborated.board;
    let program = &trace.checked.program;
    let root = board.inst(trace.root).path.0.clone();
    let mut groups: Vec<netsmith_view::Group> = Vec::new();
    for (part, &inst) in trace.origins.iter().enumerate() {
        let mut top = inst;
        let mut under_root = false;
        while let Some((parent, _)) = board.inst(top).parent {
            if parent == trace.root {
                under_root = true;
                break;
            }
            top = parent;
        }
        if top == inst || !under_root {
            continue;
        }
        let path = &board.inst(top).path.0;
        let name = if root.is_empty() {
            path.clone()
        } else {
            path.strip_prefix(&root)
                .and_then(|p| p.strip_prefix('.'))
                .unwrap_or(path)
                .to_string()
        };
        match groups.iter_mut().find(|g| g.name == name) {
            Some(g) => g.parts.push(part),
            None => groups.push(netsmith_view::Group {
                name,
                detail: program.def(board.inst(top).def).name.clone(),
                parts: vec![part],
            }),
        }
    }
    groups
}
