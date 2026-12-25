//! The bridge (switch plan C1): the old form of a board's physical file (`<stem>.physical.nsm`,
//! ADR 0048) read for a board the reset road built, so that the stages after the design get
//! from it what the old road gives them. P2 (the physical grammar, draft) replaces it.
//!
//! - **What reads the file.** `netsmith_lang::parse`, as the old checker does; nothing of the old
//!   checker, solver or std is used, so the bridge outlives them (switch plan C2).
//! - **The vocabulary** is a fixed table of its own ([`Kind`]): `std::pcb::{Outline, Cutout,
//!   Keepout, CaseModel}` and `std::parts::mechanical::{MountingHole, Fiducial, Label}`, each
//!   accepted by name in an `import`, with the members and defaults the old std gives them;
//!   and `std::mfg::jlcpcb::VCutPanel`, the board's panel (P2 4.6, switch plan C3), whose
//!   members and figures are the checked std's ([`panel`]).
//! - **What it resolves against.** The realized design's part and module paths: the ports keep
//!   the old paths, so a path of the file names the same part on both roads. A path of a group
//!   of one (`input_cap`) is each of its members (`input_cap[0]`).
//! - **What it fills.** The outline, cutouts, keepouts, case models and labels of the design's
//!   features; the requirements on places (`constraints`, with the windows the statements leave)
//!   and between places (`offsets`, from the equations and the `row` statements); the heights
//!   and pin protrusions it states; the lines that state each (`line_texts`); and the parts the
//!   case declares (`MountingHole`, `Fiducial`, `Label`), with no pins and `AssemblyMode::None`,
//!   their designators from the lock or numbered after the board's, and their doc comments as
//!   notes. Each part is put where the old road puts it, in the natural order of the paths.
//! - **The enclosure** a unit names (`case SensorCase`, ADR 0132) is read from the file its
//!   import names: `src::case` is `src/case.physical.nsm`, as it becomes at the switch, or until
//!   then the plain source `src/case.nsm` (switch plan C2).
//! - **What it refuses.** Anything else the old form allows and the examples do not use (a
//!   polygon outline, a screw head, a `within`, `route`, `keep` or `soft margin` statement, a
//!   module's own physical file, an anchor, a unit for a board of a system) is an error that
//!   names its line and says the bridge does not read it, never a silent loss.
//!
//! The windows follow the old solver: `&=` narrows a field, `==` gives a field with no value yet
//! the value of the other side, and `>=` or `<=` bounds it with what the other side evaluates
//! to. A relation between the places of two parts (`.b.place.x - .a.place.x == 17.5mm`) is an
//! offset of `b` from `a`, as `netsmith_solve::offsets` reads one.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_core::designators::{natural_path_order, number};
use netsmith_core::{
    Assembly, CaseFigures, CaseModel, Cutout, Keepout, Label, Note, NoteAt, NoteKind, Offset,
    OffsetEnd, Outline, PanelRules, PanelSpec, Part, PartHeight, PartKind, PinProtrusion,
    PlaceBound, PlaceField, Placement,
};
use netsmith_elaborate::model::InstId;
use netsmith_lang::ast::{self, BinOp, CmpOp, Expr, Item};
use netsmith_realize::{Held, Realized, Sourcing};
use netsmith_semantics::ModulePath;
use netsmith_semantics::ir::{Base, Program, RelOp, Step, Stmt, TExprKind, Ty, Value};
use netsmith_semantics::units::Dim as Dimension;

/// A file the bridge reads: its name as the old road names it (`src/main.physical.nsm`, from the
/// project's root) and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub text: String,
}

/// A board's physical file and the enclosure files it imports, parsed.
#[derive(Debug, Clone)]
pub struct Physical {
    files: Vec<(File, ast::File)>,
}

/// The modules of std the old physical vocabulary is imported from, and the names of each.
const VOCABULARY: &[(&str, &[&str])] = &[
    ("std::pcb", &["Outline", "Cutout", "Keepout", "CaseModel"]),
    (
        "std::parts::mechanical",
        &["MountingHole", "Fiducial", "Label"],
    ),
    ("std::mfg::jlcpcb", &["VCutPanel"]),
];

impl Physical {
    /// The physical file `file` and the enclosure files its imports name, which `find` reads by
    /// their module path (`src::case`). A file that does not parse, an import of std that is not
    /// of the vocabulary and an import `find` does not have are errors.
    pub fn read(
        file: File,
        find: &dyn Fn(&str) -> Result<Option<File>, String>,
    ) -> Result<Physical, Vec<String>> {
        let mut files = Vec::new();
        let mut errors = Vec::new();
        let mut pending = vec![file];
        let mut seen = BTreeSet::new();
        while let Some(file) = pending.pop() {
            let parsed = match netsmith_lang::parse(&file.text) {
                Ok(parsed) => parsed,
                Err(e) => {
                    errors.push(e.render(&file.name, &file.text));
                    continue;
                }
            };
            for import in &parsed.imports {
                let mut module: Vec<&str> = import.path.iter().map(|i| i.name.as_str()).collect();
                let names: Vec<&str> = match &import.names {
                    Some(names) => names.iter().map(|n| n.name.as_str()).collect(),
                    None => module.pop().into_iter().collect(),
                };
                let module = module.join("::");
                if module == "std" || module.starts_with("std::") {
                    let known = VOCABULARY
                        .iter()
                        .find(|(m, _)| *m == module)
                        .map(|(_, n)| *n)
                        .unwrap_or_default();
                    for name in names.iter().filter(|n| !known.contains(n)) {
                        errors.push(at(&file, import.span.start, &format!(
                            "`import {module}::{name}`: the reset road reads a physical file's std names from a table of its own ({}), and `{name}` is not in it",
                            vocabulary()
                        )));
                    }
                    continue;
                }
                if !seen.insert(module.clone()) {
                    continue;
                }
                match find(&module) {
                    Ok(Some(found)) => pending.push(found),
                    Ok(None) => errors.push(at(
                        &file,
                        import.span.start,
                        &format!("`import {module}`: there is no file of that module"),
                    )),
                    Err(e) => errors.push(e),
                }
            }
            files.push((file, parsed));
        }
        if errors.is_empty() {
            Ok(Physical { files })
        } else {
            Err(errors)
        }
    }

    /// The physical file itself.
    pub fn file(&self) -> &File {
        &self.files[0].0
    }

    /// The boards the file's units are for, in the order written.
    pub fn boards(&self) -> Vec<String> {
        self.files[0]
            .1
            .physicals
            .iter()
            .map(|u| u.board.name.clone())
            .collect()
    }
}

fn vocabulary() -> String {
    VOCABULARY
        .iter()
        .map(|(m, names)| format!("{m}::{{{}}}", names.join(", ")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `file:line: message`, at the byte `start` of `file`.
fn at(file: &File, start: usize, message: &str) -> String {
    format!("{}:{}: {message}", file.name, line_of(&file.text, start))
}

fn line_of(text: &str, start: usize) -> usize {
    text[..netsmith_lang::floor_boundary(text, start)]
        .matches('\n')
        .count()
        + 1
}

/// Where a statement is: the file and the line, and the line's text, trimmed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Site {
    file: String,
    line: usize,
    text: String,
}

impl Site {
    fn new(file: &File, start: usize) -> Site {
        let line = line_of(&file.text, start);
        Site {
            file: file.name.clone(),
            line,
            text: file
                .text
                .lines()
                .nth(line - 1)
                .unwrap_or("")
                .trim()
                .to_string(),
        }
    }

    fn place(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

/// The lines of `sites`, each once, separated by commas.
fn lines_of(sites: &[Site]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for s in sites {
        let place = s.place();
        if !lines.contains(&place) {
            lines.push(place);
        }
    }
    lines.join(", ")
}

/// What a member the file declares is: the old std's types, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Outline,
    Cutout,
    Keepout,
    CaseModel,
    MountingHole,
    Fiducial,
    Label,
    /// The board's panel (P2 4.6), read with the checked std's `VCutPanel` ([`panel`]).
    Panel,
}

impl Kind {
    fn of(name: &str) -> Option<Kind> {
        Some(match name {
            "Outline" => Kind::Outline,
            "Cutout" => Kind::Cutout,
            "Keepout" => Kind::Keepout,
            "CaseModel" => Kind::CaseModel,
            "MountingHole" => Kind::MountingHole,
            "Fiducial" => Kind::Fiducial,
            "Label" => Kind::Label,
            "VCutPanel" => Kind::Panel,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Outline => "Outline",
            Kind::Cutout => "Cutout",
            Kind::Keepout => "Keepout",
            Kind::CaseModel => "CaseModel",
            Kind::MountingHole => "MountingHole",
            Kind::Fiducial => "Fiducial",
            Kind::Label => "Label",
            Kind::Panel => "VCutPanel",
        }
    }

    /// Whether it is a part of the board (with a designator, a place and a footprint).
    fn part(self) -> Option<(PartKind, &'static str)> {
        match self {
            Kind::MountingHole => Some((PartKind::MountingHole, "H")),
            Kind::Fiducial => Some((PartKind::Fiducial, "FID")),
            Kind::Label => Some((PartKind::Label, "LBL")),
            _ => None,
        }
    }

    /// The members it has, each a length, a number or a text, as the old std declares them.
    fn fields(self) -> &'static [(&'static str, Dim)] {
        use Dim::{Length as L, Number as N, Text as T};
        match self {
            Kind::Outline => &[("width", L), ("height", L), ("corner_radius", L)],
            Kind::Cutout => &[
                ("x", L),
                ("y", L),
                ("width", L),
                ("height", L),
                ("corner_radius", L),
            ],
            Kind::Keepout => &[
                ("x", L),
                ("y", L),
                ("width", L),
                ("height", L),
                ("layers", T),
                ("tracks", T),
                ("vias", T),
                ("copper", T),
                ("parts", T),
                ("max_height", L),
            ],
            Kind::CaseModel => &[
                ("file", T),
                ("x", L),
                ("y", L),
                ("z", L),
                ("rx", N),
                ("ry", N),
                ("rz", N),
                ("clearance", L),
                ("reach", L),
                ("check", T),
                ("boss_gap", L),
                ("color", T),
            ],
            Kind::MountingHole | Kind::Fiducial => &[("package", T)],
            Kind::Label => &[("text", T), ("text_height", L)],
            // Its members are std's, which [`panel`] reads them against.
            Kind::Panel => &[],
        }
    }

    /// Whether it belongs in the `case { }` section (ADR 0048, "Syntax decisions" 7): all but a
    /// keepout, which may be anywhere in the unit, and the panel, which is the unit's and not
    /// the case's (P2 4.6).
    fn in_case(self) -> bool {
        !matches!(self, Kind::Keepout | Kind::Panel)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dim {
    Length,
    Number,
    Text,
}

/// A value: a range of a length in mm or of a number, or a text.
#[derive(Debug, Clone, PartialEq)]
enum Val {
    Q { lo: f64, hi: f64, length: bool },
    Text(String),
}

impl Val {
    fn point(v: f64, length: bool) -> Val {
        Val::Q {
            lo: v,
            hi: v,
            length,
        }
    }
}

/// A member the file declares.
#[derive(Debug, Clone)]
struct Member {
    name: String,
    kind: Kind,
    fields: BTreeMap<String, (Val, Site)>,
    docs: Vec<String>,
    decl: Site,
}

impl Member {
    fn quantity(&self, field: &str) -> Option<(f64, f64)> {
        match self.fields.get(field) {
            Some((Val::Q { lo, hi, .. }, _)) => Some((*lo, *hi)),
            _ => None,
        }
    }

    fn text(&self, field: &str) -> Option<&str> {
        match self.fields.get(field) {
            Some((Val::Text(t), _)) => Some(t),
            _ => None,
        }
    }

    /// The one value of a length or number that is stated, or an error when it is a range.
    fn exact(&self, field: &str, errors: &mut Vec<String>) -> Option<f64> {
        let (lo, hi) = self.quantity(field)?;
        if (hi - lo).abs() < 1e-9 {
            return Some(lo);
        }
        let site = &self.fields[field].1;
        errors.push(format!(
            "{}: `{}.{field}` is a range, and a position, a size or a height is one value: say it with `&= {}mm`",
            site.place(),
            self.name,
            if lo.is_finite() { lo } else { hi }
        ));
        None
    }
}

/// A field of a part's or module's `.place`: one of [`PlaceField`] by its word.
type PlaceRef = (String, PlaceField);

/// A statement on places that the windows and the offsets read, in source order.
#[derive(Debug, Clone)]
struct Relation {
    lhs: Expr,
    op: CmpOp,
    rhs: Expr,
    site: Site,
}

/// What the units of one board state, read.
#[derive(Default)]
struct Unit {
    members: Vec<Member>,
    /// `&=` on a field of a place, by the part or module and the field, in source order.
    narrowed: BTreeMap<PlaceRef, Vec<(f64, f64, Site)>>,
    sides: BTreeMap<String, (String, Site)>,
    turn_steps: BTreeMap<String, (f64, Site)>,
    heights: BTreeMap<String, (f64, Site)>,
    protrusions: BTreeMap<String, (f64, Site)>,
    relations: Vec<Relation>,
}

/// The bridge for the board `board` of `realized` (a board alone, not a board of a system):
/// what the units of `physical` for it state, put into its design, its sourcing, its origins
/// (the board's own instance, `root`, for each part the case declares, which has no instance
/// of its own) and its designators (the lock's, `held`, else the next of their letters).
pub fn apply(
    physical: &Physical,
    board: &str,
    root: InstId,
    held: &Held,
    realized: &mut Realized,
) -> Result<(), Vec<String>> {
    let unit = read_unit(physical, board)?;
    let mut errors = Vec::new();
    unit.fill(board, root, held, realized, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// What the units of `physical` for `board` state.
fn read_unit(physical: &Physical, board: &str) -> Result<Unit, Vec<String>> {
    let mut errors = Vec::new();
    let mut unit = Unit::default();
    let (file, parsed) = &physical.files[0];
    let units: Vec<&ast::Physical> = parsed
        .physicals
        .iter()
        .filter(|u| u.board.name == board)
        .collect();
    if units.len() > 1 {
        errors.push(at(
            file,
            units[1].span.start,
            &format!("a second `physical for {board}`: a board has one unit"),
        ));
    }
    for u in &units {
        unit.items(physical, file, &u.items, false, &mut errors);
    }
    if errors.is_empty() {
        Ok(unit)
    } else {
        Err(errors)
    }
}

/// The units of `physical` that name none of `boards` (the boards alone the file builds), each
/// an error.
pub fn stray_units(physical: &Physical, boards: &[String]) -> Vec<String> {
    let (file, parsed) = &physical.files[0];
    parsed
        .physicals
        .iter()
        .filter(|u| !boards.contains(&u.board.name))
        .map(|u| {
            at(
                file,
                u.board.span.start,
                &format!(
                    "`physical for {}` names no board the source builds alone ({}); the reset road reads a physical file of a board alone, not of a board of a system",
                    u.board.name,
                    if boards.is_empty() {
                        "it builds none".to_string()
                    } else {
                        boards
                            .iter()
                            .map(|b| format!("`{b}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                ),
            )
        })
        .collect()
}

/// The member path a declaration names: `.hole1` is `hole1`.
fn decl_name(path: &ast::Path) -> Option<String> {
    (path.leading_dot && path.segments.len() == 1).then(|| path.segments[0].name.clone())
}

fn segments(path: &ast::Path) -> Vec<&str> {
    path.segments.iter().map(|s| s.name.as_str()).collect()
}

/// The `.place` field a path names (`.radio.row_a.place.x`), if it names one.
fn place_ref(e: &Expr) -> Option<PlaceRef> {
    let Expr::Path(p) = e else { return None };
    let s = segments(p);
    if !p.leading_dot || s.len() < 3 || s[s.len() - 2] != "place" {
        return None;
    }
    let field = PlaceField::from_word(s[s.len() - 1])?;
    Some((s[..s.len() - 2].join("."), field))
}

/// Every `.place` field `e` names, in the order written.
fn place_refs(e: &Expr, out: &mut Vec<PlaceRef>) {
    match e {
        Expr::Path(_) => out.extend(place_ref(e)),
        Expr::Neg(a, _) | Expr::Paren(a, _) => place_refs(a, out),
        Expr::Binary { lhs, rhs, .. } => {
            place_refs(lhs, out);
            place_refs(rhs, out);
        }
        Expr::Tolerance { center, tol, .. } => {
            place_refs(center, out);
            place_refs(tol, out);
        }
        Expr::Range { lo, hi, .. } => {
            for e in lo.iter().chain(hi) {
                place_refs(e, out);
            }
        }
        _ => {}
    }
}

/// What the bridge does not read, named for a message.
fn unread(item: &Item) -> &'static str {
    match item {
        Item::Within(_) => "a `within` statement",
        Item::Route(_) => "a `route` statement",
        Item::KeepApart(_) => "a `keep ... between` statement",
        Item::SoftMargin(_) => "a `soft margin` statement",
        Item::Polygon(_) => "a polygon outline",
        Item::Anchor(_) => "an anchor",
        Item::PhysicalFile(_) => "a module's physical file",
        _ => "this statement",
    }
}

fn item_start(item: &Item) -> usize {
    match item {
        Item::Decl(d) => d.span.start,
        Item::Constraint(c) => c.span.start,
        Item::Case(c) => c.span.start,
        Item::CaseOf(c) => c.span.start,
        Item::Row(r) => r.span.start,
        Item::Within(w) => w.span.start,
        Item::Route(r) => r.span.start,
        Item::Polygon(p) => p.span.start,
        Item::Connect(c) => c.span.start,
        _ => 0,
    }
}

impl Unit {
    /// Reads `items` of `file`, in the `case { }` section when `case` is set.
    fn items(
        &mut self,
        physical: &Physical,
        file: &File,
        items: &[Item],
        case: bool,
        errors: &mut Vec<String>,
    ) {
        for item in items {
            match item {
                Item::Decl(d) => self.decl(file, d, case, errors),
                Item::Constraint(c) => self.statement(file, c, errors),
                Item::Case(c) => self.items(physical, file, &c.items, true, errors),
                Item::CaseOf(c) => match enclosure(physical, &c.name.name) {
                    Some((theirs, def)) => self.items(physical, theirs, &def.items, true, errors),
                    None => errors.push(at(
                        file,
                        c.span.start,
                        &format!(
                            "`case {}` names no `enclosure` of the files the physical file imports",
                            c.name.name
                        ),
                    )),
                },
                Item::Row(r) => self.row(file, r, errors),
                other => errors.push(at(
                    file,
                    item_start(other),
                    &format!(
                        "the reset road's bridge does not read {} of a physical file yet",
                        unread(other)
                    ),
                )),
            }
        }
    }

    fn decl(&mut self, file: &File, d: &ast::Decl, case: bool, errors: &mut Vec<String>) {
        let ty: Vec<&str> = d.ty.segments.iter().map(|s| s.name.as_str()).collect();
        let (Some(name), Some(kind)) = (decl_name(&d.name), ty.last().and_then(|t| Kind::of(t)))
        else {
            errors.push(at(
                file,
                d.span.start,
                &format!(
                    "`{}: {}`: a physical file declares a member of the board of one of {}, and the reset road's bridge reads no other",
                    d.name.to_source(),
                    ty.join("::"),
                    vocabulary()
                ),
            ));
            return;
        };
        if kind == Kind::Panel && case {
            errors.push(at(
                file,
                d.span.start,
                &format!(
                    "`.{name}` is the board's panel, which belongs in the unit, outside the `case {{ }}` section"
                ),
            ));
            return;
        }
        if kind.in_case() && !case {
            errors.push(at(
                file,
                d.span.start,
                &format!(
                    "`.{name}` is a `{}`, which belongs in the `case {{ }}` section",
                    kind.name()
                ),
            ));
            return;
        }
        if self.members.iter().any(|m| m.name == name) {
            errors.push(at(
                file,
                d.span.start,
                &format!("`.{name}` is declared twice"),
            ));
            return;
        }
        let mut member = Member {
            name,
            kind,
            fields: BTreeMap::new(),
            docs: d.docs.clone(),
            decl: Site::new(file, d.span.start),
        };
        for item in d.body.iter().flatten() {
            match item {
                Item::Constraint(c) if c.op == CmpOp::Narrow => {
                    let Expr::Path(p) = &c.lhs else {
                        errors.push(at(file, c.span.start, "a member's body states its fields: `.width &= 10mm`"));
                        continue;
                    };
                    let field = segments(p).join(".");
                    set_field(&mut member, file, &field, &c.rhs, c.span.start, errors);
                }
                other => errors.push(at(
                    file,
                    item_start(other),
                    &format!(
                        "the body of `.{}` states its fields with `&=`, and the reset road's bridge reads nothing else there",
                        member.name
                    ),
                )),
            }
        }
        self.members.push(member);
    }

    fn member(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.name == name)
    }

    fn statement(&mut self, file: &File, c: &ast::Constraint, errors: &mut Vec<String>) {
        let site = Site::new(file, c.span.start);
        if c.at.is_some() {
            errors.push(format!(
                "{}: a physical file's statement has no `at`",
                site.place()
            ));
            return;
        }
        if let Expr::Path(p) = &c.lhs
            && c.op == CmpOp::Narrow
        {
            let s = segments(p);
            // A field of a member the file declares, stated outside its body.
            if s.len() == 2
                && let Some(i) = self.members.iter().position(|m| m.name == s[0])
            {
                let mut member = self.members[i].clone();
                set_field(&mut member, file, s[1], &c.rhs, c.span.start, errors);
                self.members[i] = member;
                return;
            }
            let Some((last, owner)) = s.split_last() else {
                return;
            };
            let owner_path = if owner.last() == Some(&"place") {
                owner[..owner.len() - 1].join(".")
            } else {
                owner.join(".")
            };
            if owner.last() == Some(&"place") {
                match *last {
                    "side" => match eval(self, &c.rhs) {
                        Some(Val::Text(t)) => {
                            if t != "top" && t != "bottom" {
                                errors.push(format!(
                                    "{}: `{owner_path}.place.side` is \"{t}\", which is not \"top\" or \"bottom\"",
                                    site.place()
                                ));
                            }
                            self.sides.insert(owner_path, (t, site));
                        }
                        _ => errors.push(format!(
                            "{}: a side is \"top\" or \"bottom\"",
                            site.place()
                        )),
                    },
                    "turn_step" => match eval(self, &c.rhs) {
                        Some(Val::Q { lo, hi, .. }) if lo == hi => {
                            if (lo - 45.0).abs() > 1e-9 && (lo - 90.0).abs() > 1e-9 {
                                errors.push(format!(
                                    "{}: `{owner_path}.place.turn_step` is {lo}, and the placer turns a part by steps of 90 or 45 degrees; state one of them (`.place.turn_step &= 45`)",
                                    site.place()
                                ));
                            }
                            self.turn_steps.insert(owner_path, (lo, site));
                        }
                        _ => errors.push(format!(
                            "{}: `.place.turn_step` is one number, 45 or 90",
                            site.place()
                        )),
                    },
                    word => match (PlaceField::from_word(word), eval(self, &c.rhs)) {
                        (Some(field), Some(Val::Q { lo, hi, .. })) => self
                            .narrowed
                            .entry((owner_path, field))
                            .or_default()
                            .push((lo, hi, site)),
                        (Some(_), _) => errors.push(format!(
                            "{}: `{}` is narrowed to a value the bridge cannot evaluate",
                            site.place(),
                            p.to_source()
                        )),
                        (None, _) => errors.push(format!(
                            "{}: `.place.{word}` is not a field of a place (x, y, left, right, top, bottom, rotation, side, turn_step)",
                            site.place()
                        )),
                    },
                }
                return;
            }
            let table = match *last {
                "height" => Some(&mut self.heights),
                "pin_protrusion" => Some(&mut self.protrusions),
                _ => None,
            };
            if let Some(table) = table {
                match eval_static(&c.rhs) {
                    Some(Val::Q {
                        lo,
                        hi,
                        length: true,
                    }) if (hi - lo).abs() < 1e-9 => {
                        table.insert(owner_path, (lo, site));
                    }
                    _ => errors.push(format!(
                        "{}: `{}` is one length, such as `&= 3mm`",
                        site.place(),
                        p.to_source()
                    )),
                }
                return;
            }
            errors.push(format!(
                "{}: `{}`: a physical file states where a part is (`.place`), its `.height` and its `.pin_protrusion`, and the fields of what it declares itself",
                site.place(),
                p.to_source()
            ));
            return;
        }
        let mut refs = Vec::new();
        place_refs(&c.lhs, &mut refs);
        place_refs(&c.rhs, &mut refs);
        if refs.is_empty() || c.op == CmpOp::Narrow || c.op == CmpOp::Default {
            errors.push(format!(
                "{}: the reset road's bridge reads a relation of a physical file only on the places of parts",
                site.place()
            ));
            return;
        }
        self.relations.push(Relation {
            lhs: c.lhs.clone(),
            op: c.op,
            rhs: c.rhs.clone(),
            site,
        });
    }

    /// `row .a1 .. .a12 along x pitch P`, as the old checker lowers it (`netsmith-check`'s
    /// `row.rs`): for each pair of neighbours, `b.x - a.x == P` and `b.y == a.y`.
    fn row(&mut self, file: &File, r: &ast::Row, errors: &mut Vec<String>) {
        let site = Site::new(file, r.span.start);
        let (first, last) = (segments(&r.first), segments(&r.last));
        let split = |name: &str| {
            let stem = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            (stem < name.len()).then(|| (name[..stem].to_string(), name[stem..].to_string()))
        };
        let (Some((f_last, f_prefix)), Some((l_last, l_prefix))) =
            (first.split_last(), last.split_last())
        else {
            return;
        };
        let (Some((stem, a)), Some((stem_b, b))) = (split(f_last), split(l_last)) else {
            errors.push(format!(
                "{}: the two ends of a row are the same name with a number at the end",
                site.place()
            ));
            return;
        };
        if f_prefix != l_prefix || stem != stem_b {
            errors.push(format!(
                "{}: the two ends of a row are the same name with a number at the end",
                site.place()
            ));
            return;
        }
        let (Ok(from), Ok(to)) = (a.parse::<u64>(), b.parse::<u64>()) else {
            return;
        };
        if to <= from {
            errors.push(format!("{}: a row is of two parts or more", site.place()));
            return;
        }
        let width = if a.starts_with('0') { a.len() } else { 0 };
        let names: Vec<String> = (from..=to)
            .map(|n| {
                let mut s: Vec<String> = f_prefix.iter().map(|s| s.to_string()).collect();
                s.push(format!("{stem}{n:0width$}"));
                s.join(".")
            })
            .collect();
        let (along, across) = match r.axis {
            ast::Axis::X => (PlaceField::X, PlaceField::Y),
            ast::Axis::Y => (PlaceField::Y, PlaceField::X),
        };
        let field = |path: &str, f: PlaceField| {
            let mut segments: Vec<ast::Ident> = path
                .split('.')
                .map(|s| ast::Ident {
                    name: s.to_string(),
                    quoted: false,
                    span: r.span,
                })
                .collect();
            for word in ["place", f.word()] {
                segments.push(ast::Ident {
                    name: word.to_string(),
                    quoted: false,
                    span: r.span,
                });
            }
            Expr::Path(ast::Path {
                leading_dot: true,
                segments,
                span: r.span,
            })
        };
        for pair in names.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            self.relations.push(Relation {
                lhs: Expr::Binary {
                    op: BinOp::Sub,
                    lhs: Box::new(field(b, along)),
                    rhs: Box::new(field(a, along)),
                    span: r.span,
                },
                op: CmpOp::EqEq,
                rhs: r.pitch.clone(),
                site: site.clone(),
            });
            self.relations.push(Relation {
                lhs: field(b, across),
                op: CmpOp::EqEq,
                rhs: field(a, across),
                site: site.clone(),
            });
        }
    }
}

/// The enclosure `name` of the files `physical` imports.
fn enclosure<'p>(physical: &'p Physical, name: &str) -> Option<(&'p File, &'p ast::Definition)> {
    physical.files.iter().find_map(|(file, parsed)| {
        parsed
            .definitions
            .iter()
            .find(|d| d.kind == ast::DefKind::Enclosure && d.name.name == name)
            .map(|d| (file, d))
    })
}

/// Sets the field `field` of `member` to what `e` evaluates to.
fn set_field(
    member: &mut Member,
    file: &File,
    field: &str,
    e: &Expr,
    start: usize,
    errors: &mut Vec<String>,
) {
    if member.kind == Kind::Panel {
        // Its members and their types are std's, which [`panel`] reads them against.
        match eval_static(e) {
            Some(value) => {
                member
                    .fields
                    .insert(field.to_string(), (value, Site::new(file, start)));
            }
            None => errors.push(at(
                file,
                start,
                &format!(
                    "`.{}.{field}` is narrowed to `{}`, which the reset road's bridge cannot evaluate: a number, a length or a text",
                    member.name,
                    e.to_source()
                ),
            )),
        }
        return;
    }
    let Some(&(_, dim)) = member.kind.fields().iter().find(|(n, _)| *n == field) else {
        errors.push(at(
            file,
            start,
            &format!(
                "`.{}.{field}`: a `{}` has no member `{field}` the reset road's bridge reads ({})",
                member.name,
                member.kind.name(),
                member
                    .kind
                    .fields()
                    .iter()
                    .map(|(n, _)| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
        return;
    };
    let value = eval_static(e);
    let fits = match (&value, dim) {
        (Some(Val::Text(_)), Dim::Text) => true,
        (Some(Val::Q { length: true, .. }), Dim::Length) => true,
        (Some(Val::Q { length: false, .. }), Dim::Number) => true,
        // A length of zero written as a plain `0`.
        (
            Some(Val::Q {
                lo,
                hi,
                length: false,
            }),
            Dim::Length,
        ) => *lo == 0.0 && *hi == 0.0,
        _ => false,
    };
    if !fits {
        errors.push(at(
            file,
            start,
            &format!(
                "`.{}.{field}` is {}, and `{}` is not",
                member.name,
                match dim {
                    Dim::Length => "a length such as `10mm`",
                    Dim::Number => "a number",
                    Dim::Text => "a text such as `\"top\"`",
                },
                e.to_source()
            ),
        ));
        return;
    }
    let value = value.expect("it fits");
    let value = match value {
        Val::Q { lo, hi, .. } => Val::Q {
            lo,
            hi,
            length: dim == Dim::Length,
        },
        text => text,
    };
    member
        .fields
        .insert(field.to_string(), (value, Site::new(file, start)));
}

/// A number with its unit as a value: a length in mm, or a plain number.
fn literal(n: &ast::Number) -> Option<Val> {
    let scale = match n.unit.as_deref() {
        None => return Some(Val::point(n.value, false)),
        Some("mm") => 1.0,
        Some("um") => 1e-3,
        Some("nm") => 1e-6,
        Some("cm") => 10.0,
        Some("m") => 1e3,
        Some("mil") => 0.0254,
        Some("in") => 25.4,
        Some(_) => return None,
    };
    Some(Val::point(n.value * scale, true))
}

/// `e` evaluated with no field: numbers, texts, tolerances, ranges and arithmetic.
fn eval_static(e: &Expr) -> Option<Val> {
    eval_with(e, &|_| None)
}

/// `e` evaluated with the members of `unit` (`.outline.height`) and no place.
fn eval(unit: &Unit, e: &Expr) -> Option<Val> {
    eval_with(e, &|p| member_field(unit, p))
}

/// The value of a member's field a path names (`.outline.width`).
fn member_field(unit: &Unit, p: &ast::Path) -> Option<Val> {
    let s = segments(p);
    if !p.leading_dot || s.len() != 2 {
        return None;
    }
    unit.member(s[0])?.fields.get(s[1]).map(|(v, _)| v.clone())
}

fn eval_with(e: &Expr, path: &dyn Fn(&ast::Path) -> Option<Val>) -> Option<Val> {
    let q = |e: &Expr| match eval_with(e, path)? {
        Val::Q { lo, hi, length } => Some((lo, hi, length)),
        Val::Text(_) => None,
    };
    Some(match e {
        Expr::Number(n, _) => literal(n)?,
        Expr::Str(s, _) => Val::Text(s.clone()),
        Expr::Path(p) => path(p)?,
        Expr::Paren(inner, _) => eval_with(inner, path)?,
        Expr::Neg(inner, _) => {
            let (lo, hi, length) = q(inner)?;
            Val::Q {
                lo: -hi,
                hi: -lo,
                length,
            }
        }
        Expr::Tolerance { center, tol, .. } => {
            let (c, _, length) = q(center)?;
            let (t, _, _) = q(tol)?;
            Val::Q {
                lo: c - t,
                hi: c + t,
                length,
            }
        }
        Expr::Range { lo, hi, .. } => {
            let end = |e: &Option<Box<Expr>>| e.as_ref().map(|e| q(e));
            let (a, b) = (end(lo), end(hi));
            let length = [&a, &b]
                .iter()
                .any(|e| matches!(e, Some(Some((_, _, true)))));
            let lo = match a {
                Some(v) => v?.0,
                None => f64::NEG_INFINITY,
            };
            let hi = match b {
                Some(v) => v?.1,
                None => f64::INFINITY,
            };
            Val::Q { lo, hi, length }
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let (a0, a1, la) = q(lhs)?;
            let (b0, b1, lb) = q(rhs)?;
            match op {
                BinOp::Add | BinOp::Sub if la != lb => return None,
                BinOp::Add => Val::Q {
                    lo: a0 + b0,
                    hi: a1 + b1,
                    length: la,
                },
                BinOp::Sub => Val::Q {
                    lo: a0 - b1,
                    hi: a1 - b0,
                    length: la,
                },
                BinOp::Mul | BinOp::Div => {
                    if la && lb {
                        return None;
                    }
                    let (b0, b1) = if *op == BinOp::Div {
                        if b0 <= 0.0 && b1 >= 0.0 {
                            return None;
                        }
                        (1.0 / b1, 1.0 / b0)
                    } else {
                        (b0, b1)
                    };
                    if *op == BinOp::Div && lb {
                        return None;
                    }
                    let products = [a0 * b0, a0 * b1, a1 * b0, a1 * b1];
                    Val::Q {
                        lo: products.iter().copied().fold(f64::INFINITY, f64::min),
                        hi: products.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        length: la || lb,
                    }
                }
            }
        }
        _ => return None,
    })
}

/// A linear form in place fields, with a range of constants.
struct Linear {
    terms: Vec<(PlaceRef, f64)>,
    k: (f64, f64),
}

impl Linear {
    fn negated(mut self) -> Linear {
        for t in &mut self.terms {
            t.1 = -t.1;
        }
        self.k = (-self.k.1, -self.k.0);
        self
    }

    fn plus(mut self, other: Linear) -> Linear {
        for (f, c) in other.terms {
            match self.terms.iter_mut().find(|t| t.0 == f) {
                Some(t) => t.1 += c,
                None => self.terms.push((f, c)),
            }
        }
        self.k = (self.k.0 + other.k.0, self.k.1 + other.k.1);
        self
    }
}

/// `e` as a sum of place fields with coefficients and a range of constants, as
/// `netsmith_solve`'s `linear` reads it: a part with no place is evaluated, one with places is
/// only a sum, a difference or a negation.
fn linear(unit: &Unit, e: &Expr) -> Option<Linear> {
    let mut refs = Vec::new();
    place_refs(e, &mut refs);
    if refs.is_empty() {
        return match eval(unit, e)? {
            Val::Q {
                lo,
                hi,
                length: true,
            } => Some(Linear {
                terms: Vec::new(),
                k: (lo, hi),
            }),
            _ => None,
        };
    }
    match e {
        Expr::Path(_) => Some(Linear {
            terms: vec![(place_ref(e)?, 1.0)],
            k: (0.0, 0.0),
        }),
        Expr::Paren(inner, _) => linear(unit, inner),
        Expr::Neg(inner, _) => linear(unit, inner).map(Linear::negated),
        Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
            ..
        } => Some(linear(unit, lhs)?.plus(linear(unit, rhs)?)),
        Expr::Binary {
            op: BinOp::Sub,
            lhs,
            rhs,
            ..
        } => Some(linear(unit, lhs)?.plus(linear(unit, rhs)?.negated())),
        _ => None,
    }
}

/// A length in mm to the nanometre, as the old design stage rounds one.
fn mm(v: f64) -> f64 {
    if v.is_finite() {
        (v * 1e9).round() / 1e9
    } else {
        v
    }
}

/// What a path of the file names in the design: the parts at it (a part, or each member of a
/// group of one or more, `input_cap[0]`), or a module.
enum Named {
    Parts(Vec<String>),
    Module,
}

fn named(paths: &[String], modules: &BTreeSet<String>, path: &str) -> Option<Named> {
    if paths.iter().any(|p| p == path) {
        return Some(Named::Parts(vec![path.to_string()]));
    }
    let group: Vec<String> = paths
        .iter()
        .filter(|p| {
            p.strip_prefix(path)
                .and_then(|r| r.strip_prefix('['))
                .is_some_and(|r| r.ends_with(']') && !r.contains('.'))
        })
        .cloned()
        .collect();
    if !group.is_empty() {
        return Some(Named::Parts(group));
    }
    let under = format!("{path}.");
    (modules.contains(path) || paths.iter().any(|p| p.starts_with(&under))).then_some(Named::Module)
}

impl Unit {
    /// Puts what the unit states into `realized`.
    fn fill(
        &self,
        board: &str,
        root: InstId,
        held: &Held,
        realized: &mut Realized,
        errors: &mut Vec<String>,
    ) {
        self.add_parts(root, held, realized, errors);
        let design = &mut realized.design;
        let paths: Vec<String> = design.parts.iter().map(|p| p.path.clone()).collect();
        let modules: BTreeSet<String> = design.modules.iter().map(|m| m.path.clone()).collect();
        let layers = design.process.as_ref().map_or(2, |p| p.stackup.layers);
        let mut line_texts: Vec<Site> = Vec::new();
        let features = &mut design.features;

        // The members of the case and the unit.
        for m in &self.members {
            match m.kind {
                Kind::Outline => {
                    if m.name != "outline" {
                        errors.push(format!(
                            "{}: `{}` is an `Outline`, and the board's outline is its member `.outline`",
                            m.decl.place(),
                            m.name
                        ));
                        continue;
                    }
                    features.outline = Some(outline(m, errors));
                }
                Kind::Cutout => {
                    let size = size_of(m, errors);
                    let at = position_of(m, errors);
                    let corner_radius = m.exact("corner_radius", errors).unwrap_or(0.0);
                    if let Some(size) = size {
                        features.cutouts.push(Cutout {
                            name: m.name.clone(),
                            at,
                            size,
                            corner_radius,
                        });
                    }
                }
                Kind::Keepout => {
                    if let Some(k) = keepout(m, layers, errors) {
                        features.keepouts.push(k);
                    }
                }
                Kind::CaseModel => {
                    if let Some(c) = case_model(m, errors) {
                        features.case_models.push(c);
                    }
                }
                Kind::Label => features.labels.push(Label {
                    path: m.name.clone(),
                    text: m.text("text").unwrap_or_default().to_string(),
                    text_height: m.exact("text_height", errors),
                }),
                Kind::MountingHole | Kind::Fiducial | Kind::Panel => {}
            }
        }
        features.cutouts.sort_by(|a, b| a.name.cmp(&b.name));
        features.keepouts.sort_by(|a, b| a.name.cmp(&b.name));
        features.case_models.sort_by(|a, b| a.name.cmp(&b.name));
        features.labels.sort_by(|a, b| a.path.cmp(&b.path));

        // The heights and protrusions the file states, over those the circuit states (P3 3.1),
        // and the case's parts' heights (the old std's `.height &= 0mm` of a hole and a
        // fiducial).
        let mut heights: BTreeMap<String, f64> = features
            .heights
            .iter()
            .map(|h| (h.path.clone(), h.height))
            .collect();
        for m in &self.members {
            if matches!(m.kind, Kind::MountingHole | Kind::Fiducial) {
                heights.insert(m.name.clone(), 0.0);
            }
        }
        let parts_at = |path: &str, what: &str, site: &Site, errors: &mut Vec<String>| match named(
            &paths, &modules, path,
        ) {
            Some(Named::Parts(parts)) => parts,
            _ => {
                errors.push(format!(
                    "{}: `.{path}` is not a part of {board}, so it has no {what}",
                    site.place()
                ));
                Vec::new()
            }
        };
        for (path, (h, site)) in &self.heights {
            for p in parts_at(path, "height", site, errors) {
                // The file's height is the design's, and no longer the picked row's.
                realized.row_heights.retain(|r| *r != p);
                heights.insert(p, mm(*h));
            }
        }
        features.heights = heights
            .into_iter()
            .map(|(path, height)| PartHeight { path, height })
            .collect();
        let mut protrusions = Vec::new();
        for (path, (length, site)) in &self.protrusions {
            for p in parts_at(path, "pin protrusion", site, errors) {
                protrusions.push(PinProtrusion {
                    path: p,
                    length: mm(*length),
                    source: site.place(),
                });
                line_texts.push(site.clone());
            }
        }
        // The file's protrusion of a part replaces the one the circuit states (P3 3.1.1 moves
        // it into the part; the old form states it here).
        features
            .protrusions
            .retain(|p| !protrusions.iter().any(|q| q.path == p.path));
        features.protrusions.extend(protrusions);
        features.protrusions.sort_by(|a, b| a.path.cmp(&b.path));

        // The windows of the places.
        let mut domains: BTreeMap<PlaceRef, (f64, f64)> = BTreeMap::new();
        for (r, narrowings) in &self.narrowed {
            let mut w = (f64::NEG_INFINITY, f64::INFINITY);
            for (lo, hi, _) in narrowings {
                w = (w.0.max(*lo), w.1.min(*hi));
            }
            domains.insert(r.clone(), w);
        }
        // `==` gives a field with no value yet the value of its other side (the old solver's).
        loop {
            let mut changed = false;
            for rel in self.relations.iter().filter(|r| r.op == CmpOp::EqEq) {
                let Some(target) = place_ref(&rel.lhs) else {
                    continue;
                };
                if domains.contains_key(&target) {
                    continue;
                }
                let value = eval_with(&rel.rhs, &|p| match place_ref(&Expr::Path(p.clone())) {
                    Some(r) => domains.get(&r).map(|&(lo, hi)| Val::Q {
                        lo,
                        hi,
                        length: r.1 != PlaceField::Rotation,
                    }),
                    None => member_field(self, p),
                });
                if let Some(Val::Q { lo, hi, .. }) = value {
                    domains.insert(target, (lo, hi));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // The bounds of `>=` and `<=` against what is not a place.
        let mut windows: BTreeMap<PlaceRef, ((f64, f64), Vec<Site>)> = BTreeMap::new();
        for (r, w) in &domains {
            let sites = self
                .narrowed
                .get(r)
                .map(|n| n.iter().map(|(_, _, s)| s.clone()).collect())
                .unwrap_or_default();
            windows.insert(r.clone(), (*w, sites));
        }
        let mut offsets: Vec<(Offset, Site)> = Vec::new();
        for rel in &self.relations {
            let mut refs = Vec::new();
            place_refs(&rel.lhs, &mut refs);
            place_refs(&rel.rhs, &mut refs);
            if refs.len() >= 2 {
                if rel.op != CmpOp::Narrow
                    && let Some(o) = self.offset(rel, &paths, &modules, errors)
                {
                    offsets.push((o, rel.site.clone()));
                }
                continue;
            }
            if rel.op == CmpOp::EqEq {
                continue;
            }
            let (field, other, lower) = match (place_ref(&rel.lhs), place_ref(&rel.rhs), rel.op) {
                (Some(f), None, CmpOp::Ge) => (f, &rel.rhs, true),
                (Some(f), None, CmpOp::Le) => (f, &rel.rhs, false),
                (None, Some(f), CmpOp::Le) => (f, &rel.lhs, true),
                (None, Some(f), CmpOp::Ge) => (f, &rel.lhs, false),
                _ => {
                    errors.push(format!(
                        "{}: the reset road's bridge reads a bound on a place as `.a.place.x >= ...` or `... <= .a.place.x`",
                        rel.site.place()
                    ));
                    continue;
                }
            };
            self.open_outline(other, &field, &rel.site, errors);
            let entry = windows
                .entry(field.clone())
                .or_insert(((f64::NEG_INFINITY, f64::INFINITY), Vec::new()));
            entry.1.push(rel.site.clone());
            match eval(self, other) {
                Some(Val::Q { lo, hi, .. }) => {
                    if lower && hi > entry.0.0 {
                        entry.0.0 = hi;
                    }
                    if !lower && lo < entry.0.1 {
                        entry.0.1 = lo;
                    }
                }
                _ => errors.push(format!(
                    "{}: the bound on `{}.place.{}` cannot be evaluated",
                    rel.site.place(),
                    field.0,
                    field.1.word()
                )),
            }
        }

        // The placements, by path.
        let mut placed: BTreeMap<String, Placement> = BTreeMap::new();
        let owner = |path: &str, module: bool| -> Placement {
            Placement {
                path: path.to_string(),
                module,
                bounds: Vec::new(),
                side: None,
                side_source: String::new(),
                turn_step: None,
            }
        };
        for field in PlaceField::ALL {
            for ((path, f), ((lo, hi), sites)) in &windows {
                if *f != field || (lo.is_infinite() && hi.is_infinite()) {
                    continue;
                }
                let site = sites.first().cloned().unwrap_or_else(|| Site {
                    file: String::new(),
                    line: 0,
                    text: String::new(),
                });
                let targets = match named(&paths, &modules, path) {
                    Some(Named::Parts(parts)) => parts.into_iter().map(|p| (p, false)).collect(),
                    Some(Named::Module) => vec![(path.clone(), true)],
                    None => {
                        errors.push(format!(
                            "{}: `.{path}` is not a part or a module of {board}",
                            site.place()
                        ));
                        continue;
                    }
                };
                if field == PlaceField::Rotation && targets.iter().any(|(_, m)| *m) {
                    errors.push(format!(
                        "{}: `.{path}` is a module, which has no rotation",
                        site.place()
                    ));
                    continue;
                }
                if lo > &(hi + 1e-9) {
                    errors.push(format!(
                        "{}: the requirements on `{path}.place.{}` cannot all hold: it must be at least {lo} and at most {hi}",
                        site.place(),
                        field.word()
                    ));
                }
                line_texts.extend(sites.iter().cloned());
                for (target, module) in targets {
                    let p = placed
                        .entry(target.clone())
                        .or_insert_with(|| owner(&target, module));
                    p.bounds.push(PlaceBound {
                        field,
                        lo: mm(*lo),
                        hi: mm(*hi),
                        source: lines_of(sites),
                    });
                }
            }
        }
        // A module's face is stated on each of its parts (ADR 0048).
        let mut sides: BTreeMap<String, (String, Vec<Site>)> = BTreeMap::new();
        for (path, (side, site)) in &self.sides {
            match named(&paths, &modules, path) {
                Some(Named::Parts(parts)) => {
                    for p in parts {
                        sides.insert(p, (side.clone(), vec![site.clone()]));
                    }
                }
                Some(Named::Module) => {}
                None => errors.push(format!(
                    "{}: `.{path}` is not a part or a module of {board}",
                    site.place()
                )),
            }
        }
        for (path, (side, site)) in &self.sides {
            if !matches!(named(&paths, &modules, path), Some(Named::Module)) {
                continue;
            }
            let under = format!("{path}.");
            for part in paths.iter().filter(|p| p.starts_with(&under)) {
                match sides.get_mut(part) {
                    Some((own, _)) if own != side => errors.push(format!(
                        "{}: `.{path}.place.side` is \"{side}\", and `.{part}.place.side` is \"{own}\": a module with an exception states its parts' faces one by one",
                        site.place()
                    )),
                    Some((_, sites)) => sites.push(site.clone()),
                    None => {
                        sides.insert(part.clone(), (side.clone(), vec![site.clone()]));
                    }
                }
            }
        }
        for (path, (side, sites)) in sides {
            line_texts.extend(sites.iter().cloned());
            let p = placed
                .entry(path.clone())
                .or_insert_with(|| owner(&path, false));
            p.side = Some(side);
            p.side_source = lines_of(&sites);
        }
        for (path, (step, site)) in &self.turn_steps {
            if *step >= 90.0 {
                continue;
            }
            for part in parts_at(path, "turn", site, errors) {
                let p = placed
                    .entry(part.clone())
                    .or_insert_with(|| owner(&part, false));
                p.turn_step = Some(45.0);
            }
        }
        let mut placed: Vec<Placement> = placed.into_values().collect();
        for p in &mut placed {
            p.bounds.sort_by_key(|b| b.field);
        }
        features.constraints.extend(placed);
        features.constraints.sort_by(|a, b| a.path.cmp(&b.path));
        for (o, site) in offsets {
            line_texts.push(site);
            features.offsets.push(o);
        }
        for site in line_texts {
            if !site.text.is_empty() {
                features.line_texts.insert(site.place(), site.text);
            }
        }
    }

    /// An error when a bound is measured from the outline's width or height and the outline
    /// does not state that size as one value (ADR 0045).
    fn open_outline(&self, e: &Expr, field: &PlaceRef, site: &Site, errors: &mut Vec<String>) {
        for size in ["width", "height"] {
            let source = e.to_source();
            if !source.contains(&format!(".outline.{size}")) {
                continue;
            }
            let fixed = self
                .member("outline")
                .and_then(|o| o.quantity(size))
                .is_some_and(|(lo, hi)| (hi - lo).abs() < 1e-9);
            if !fixed {
                errors.push(format!(
                    "{}: `{}.place.{}` is measured from the outline's top left corner, and `outline.{size}` does not state one size, so the board has no fixed outline; give `outline.{size}` a single value (`&= 30mm`), or state the position without it",
                    site.place(),
                    field.0,
                    field.1.word()
                ));
            }
        }
    }

    /// The relation `rel` as an offset of one part's place from another's, as
    /// `netsmith_solve::offsets` reads one; `None` for any other relation.
    fn offset(
        &self,
        rel: &Relation,
        paths: &[String],
        modules: &BTreeSet<String>,
        errors: &mut Vec<String>,
    ) -> Option<Offset> {
        let (l, r) = (linear(self, &rel.lhs)?, linear(self, &rel.rhs)?);
        let mut terms = l.terms;
        for (f, c) in r.terms {
            match terms.iter_mut().find(|t| t.0 == f) {
                Some(t) => t.1 -= c,
                None => terms.push((f, -c)),
            }
        }
        terms.retain(|t| t.1.abs() > 1e-12);
        let [first, second] = terms.as_slice() else {
            return None;
        };
        let (plus, minus) = match (first.1, second.1) {
            (p, m) if (p - 1.0).abs() < 1e-9 && (m + 1.0).abs() < 1e-9 => (&first.0, &second.0),
            (m, p) if (p - 1.0).abs() < 1e-9 && (m + 1.0).abs() < 1e-9 => (&second.0, &first.0),
            _ => return None,
        };
        let (kl, kr) = (l.k, r.k);
        let (lo, hi) = match rel.op {
            CmpOp::EqEq => (kr.0 - kl.0, kr.1 - kl.1),
            CmpOp::Ge => (kr.1 - kl.0, f64::INFINITY),
            CmpOp::Le => (f64::NEG_INFINITY, kr.0 - kl.1),
            CmpOp::Narrow | CmpOp::Default => return None,
        };
        let axis = |f: PlaceField| match f {
            PlaceField::X | PlaceField::Left | PlaceField::Right => Some(0),
            PlaceField::Y | PlaceField::Top | PlaceField::Bottom => Some(1),
            PlaceField::Rotation => None,
        };
        let part = |path: &str| matches!(named(paths, modules, path), Some(Named::Parts(p)) if p.len() == 1 && p[0] == path);
        if axis(plus.1).is_none()
            || axis(plus.1) != axis(minus.1)
            || !part(&plus.0)
            || !part(&minus.0)
            || plus.0 == minus.0
        {
            return None;
        }
        let (lo, hi) = (mm(lo), mm(hi));
        if lo > hi + 1e-9 {
            errors.push(format!(
                "{}: `{}.place.{}` minus `{}.place.{}` cannot be held: it is left at least {lo} mm and at most {hi} mm",
                rel.site.place(),
                plus.0,
                plus.1.word(),
                minus.0,
                minus.1.word()
            ));
            return None;
        }
        Some(Offset {
            a: OffsetEnd {
                path: minus.0.clone(),
                field: minus.1,
            },
            b: OffsetEnd {
                path: plus.0.clone(),
                field: plus.1,
            },
            lo,
            hi,
            source: rel.site.place(),
        })
    }

    /// The parts the case declares, each where the old road puts it: in the natural order of
    /// the paths, in the parts, the sourcing, the origins, the hand-fitted and the doc notes.
    fn add_parts(
        &self,
        root: InstId,
        held: &Held,
        realized: &mut Realized,
        errors: &mut Vec<String>,
    ) {
        let mut members: Vec<&Member> = self
            .members
            .iter()
            .filter(|m| m.kind.part().is_some())
            .collect();
        members.sort_by(|a, b| natural_path_order(&a.name, &b.name));
        let mut known: Held = realized.designators.clone();
        for (path, refdes) in held {
            known.entry(path.clone()).or_insert_with(|| refdes.clone());
        }
        let wanted: Vec<(&str, &str)> = members
            .iter()
            .map(|m| (m.name.as_str(), m.kind.part().expect("a part").1))
            .collect();
        let designators = number(&wanted, &known, errors);
        for (m, refdes) in members.into_iter().zip(designators) {
            if realized.design.parts.iter().any(|p| p.path == m.name) {
                errors.push(format!(
                    "{}: `.{}` is declared in the physical file and is a part of the circuit already",
                    m.decl.place(),
                    m.name
                ));
                continue;
            }
            let (kind, _) = m.kind.part().expect("a part");
            let value = match m.kind {
                Kind::Label => m.text("text").unwrap_or_default().to_string(),
                other => other.name().to_string(),
            };
            let part = Part {
                refdes: refdes.clone(),
                kind: m.kind.name().to_string(),
                provides: Vec::new(),
                declared_kind: Some(kind),
                value,
                package: m.text("package").map(str::to_string),
                path: m.name.clone(),
                pins: Vec::new(),
            };
            let design = &mut realized.design;
            let i = design
                .parts
                .iter()
                .position(|p| natural_path_order(&p.path, &m.name).is_gt())
                .unwrap_or(design.parts.len());
            design.parts.insert(i, part);
            realized.sourcing.insert(
                i.min(realized.sourcing.len()),
                Sourcing {
                    refdes: refdes.clone(),
                    manufacturer: None,
                    mpn: None,
                    suppliers: Vec::new(),
                    assembly: Assembly::None,
                    assembly_stated: true,
                    not_fitted: false,
                },
            );
            realized.origins.insert(i.min(realized.origins.len()), root);
            realized.designators.insert(m.name.clone(), refdes);
            let fitted = &mut design.features.hand_fitted;
            let j = fitted
                .iter()
                .position(|p| natural_path_order(p, &m.name).is_gt())
                .unwrap_or(fitted.len());
            fitted.insert(j, m.name.clone());
            if !m.docs.is_empty() {
                let note = Note {
                    path: m.name.clone(),
                    kind: NoteKind::Doc,
                    text: doc_text(&m.docs),
                    at: Some(NoteAt {
                        file: m.decl.file.clone(),
                        line: m.decl.line,
                    }),
                    anchors: vec![m.name.clone()],
                    result: None,
                    derived: false,
                };
                let notes = &mut design.notes;
                let docs_end = notes
                    .iter()
                    .rposition(|n| n.kind == NoteKind::Doc)
                    .map_or(0, |k| k + 1);
                let k = notes[..docs_end]
                    .iter()
                    .position(|n| natural_path_order(&n.path, &m.name).is_gt())
                    .unwrap_or(docs_end);
                notes.insert(k, note);
            }
        }
    }
}

/// The doc comment lines as one text: the lines of a paragraph joined with a space, a blank
/// line between paragraphs as a line break.
fn doc_text(lines: &[String]) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut open = false;
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            open = false;
        } else if open {
            let p = paragraphs.last_mut().expect("an open paragraph");
            p.push(' ');
            p.push_str(line);
        } else {
            paragraphs.push(line.to_string());
            open = true;
        }
    }
    paragraphs.join("\n")
}

fn outline(m: &Member, errors: &mut Vec<String>) -> Outline {
    let size = |name: &str| {
        m.quantity(name)
            .map(|(lo, hi)| (mm(lo.max(0.0)), mm(hi)))
            .unwrap_or((0.0, f64::INFINITY))
    };
    let (width, height) = (size("width"), size("height"));
    let corner_radius = m.exact("corner_radius", errors).map_or(0.0, mm);
    if corner_radius < 0.0 {
        errors.push(format!(
            "{}: `outline.corner_radius` is {corner_radius} mm, which is below zero",
            m.decl.place()
        ));
    }
    for (name, (_, hi)) in [("width", width), ("height", height)] {
        if hi < 2.0 * corner_radius - 1e-9 {
            errors.push(format!(
                "{}: `outline.{name}` allows at most {hi} mm and the corner radius {corner_radius} mm needs {} mm",
                m.decl.place(),
                2.0 * corner_radius
            ));
        }
    }
    Outline {
        width,
        height,
        corner_radius,
        polygon: None,
    }
}

/// The size of a shape: both `.width` and `.height`, stated, above zero.
fn size_of(m: &Member, errors: &mut Vec<String>) -> Option<(f64, f64)> {
    let missing: Vec<&str> = ["width", "height"]
        .into_iter()
        .filter(|n| m.quantity(n).is_none())
        .collect();
    if let Some(first) = missing.first() {
        errors.push(format!(
            "{}: `{}` is a `{}` and has no {}: say how big it is, for example `.{first} &= 10mm`",
            m.decl.place(),
            m.name,
            m.kind.name(),
            missing.join(" or ")
        ));
        return None;
    }
    let (w, h) = (m.exact("width", errors)?, m.exact("height", errors)?);
    if w <= 0.0 || h <= 0.0 {
        errors.push(format!(
            "{}: `{}` is {w} by {h} mm, and a shape has a size above zero in both",
            m.decl.place(),
            m.name
        ));
        return None;
    }
    Some((mm(w), mm(h)))
}

/// The position of a shape: both `.x` and `.y`, or neither (the layout file gives it).
fn position_of(m: &Member, errors: &mut Vec<String>) -> Option<(f64, f64)> {
    match (m.exact("x", errors), m.exact("y", errors)) {
        (Some(x), Some(y)) => Some((mm(x), mm(y))),
        (None, None) => None,
        _ => {
            errors.push(format!(
                "{}: `{}` states only one of `.x` and `.y`: state both, or neither to take its place from the layout file",
                m.decl.place(),
                m.name
            ));
            None
        }
    }
}

/// A keepout the board draws: unstated, a flag forbids, except on a keepout with a height limit,
/// which forbids nothing it does not say; unstated, the layers are every copper layer.
fn keepout(m: &Member, layers: u32, errors: &mut Vec<String>) -> Option<Keepout> {
    let size = size_of(m, errors);
    let at = position_of(m, errors);
    let available: Vec<String> = netsmith_geom::LayerId::all(layers)
        .into_iter()
        .map(|l| l.word().to_string())
        .collect();
    let layer_list = match m.text("layers") {
        None => available.clone(),
        Some(text) if text.trim() == "all" => available.clone(),
        Some(text) => {
            let mut found: Vec<String> = Vec::new();
            for word in text.split(',').map(str::trim) {
                if available.iter().any(|a| a == word) {
                    if !found.iter().any(|f| f == word) {
                        found.push(word.to_string());
                    }
                } else {
                    errors.push(format!(
                        "{}: `{}.layers` names \"{word}\", and this {layers}-layer board has {}",
                        m.decl.place(),
                        m.name,
                        available
                            .iter()
                            .map(|a| format!("\"{a}\""))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
            found.sort_by_key(|f| available.iter().position(|a| a == f));
            found
        }
    };
    let max_height = m.exact("max_height", errors).map(mm);
    let unstated = max_height.is_none();
    let mut flag = |name: &str| match m.text(name) {
        Some("forbid") => true,
        Some("allow") => false,
        Some(t) => {
            errors.push(format!(
                "{}: `{}.{name}` is \"{t}\", which is not \"forbid\" or \"allow\"",
                m.decl.place(),
                m.name
            ));
            true
        }
        None => unstated,
    };
    let flags = [flag("tracks"), flag("vias"), flag("copper"), flag("parts")];
    if flags == [false; 4] && max_height.is_none() {
        errors.push(format!(
            "{}: `{}` allows tracks, vias, copper and parts, and forbids nothing",
            m.decl.place(),
            m.name
        ));
    }
    Some(Keepout {
        name: m.name.clone(),
        part: None,
        at,
        size: size?,
        layers: layer_list,
        tracks: flags[0],
        vias: flags[1],
        copper: flags[2],
        parts: flags[3],
        max_height,
        on_carrier_face: false,
        polygon: None,
    })
}

/// A STEP file of the case (ADR 0109): its file, where it is, and the fit check's figures.
fn case_model(m: &Member, errors: &mut Vec<String>) -> Option<CaseModel> {
    let Some((Val::Text(file), site)) = m.fields.get("file") else {
        errors.push(format!(
            "{}: `{}` is a `CaseModel` and names no file, so there is no case to place: name it with `.file &= \"case/box.step\"`, relative to the physical file",
            m.decl.place(),
            m.name
        ));
        return None;
    };
    if file.trim().is_empty() {
        errors.push(format!(
            "{}: `{}.file` is empty: name the case's STEP file, relative to the physical file that states it",
            site.place(),
            m.name
        ));
        return None;
    }
    let mut get = |name: &str| m.exact(name, errors).unwrap_or(0.0);
    let offset = [mm(get("x")), mm(get("y")), mm(get("z"))];
    let rotation = [get("rx"), get("ry"), get("rz")];
    let mut figures = CaseFigures::default();
    for (slot, name) in [
        (&mut figures.clearance, "clearance"),
        (&mut figures.reach, "reach"),
        (&mut figures.boss_gap, "boss_gap"),
    ] {
        if let Some(v) = m.exact(name, errors) {
            *slot = mm(v);
        }
    }
    let checked = match m.text("check") {
        None | Some("fit") => true,
        Some("none") => false,
        Some(t) => {
            errors.push(format!(
                "{}: `{}.check` is \"{t}\", which is not \"fit\" or \"none\"",
                m.decl.place(),
                m.name
            ));
            true
        }
    };
    Some(CaseModel {
        name: m.name.clone(),
        file: file.clone(),
        offset,
        rotation,
        figures,
        checked,
        color: m
            .text("color")
            .filter(|t| !t.is_empty())
            .map(str::to_string),
        source: site.place(),
        stated_in: vec![site.file.clone()],
        resolved: None,
    })
}

/// The module and the name of the panel the bridge reads (P2 4.6).
const PANEL_MODULE: &str = "std::mfg::jlcpcb";
const PANEL_TYPE: &str = "VCutPanel";

/// The panel the units of `physical` for `board` state (`.panel: VCutPanel { ... }`, P2 4.6),
/// as the old road's `netsmith_design::design_panel` builds one from a `panel` definition:
/// `None` when they state none.
///
/// The board house's figures are the checked std's (`program`): each `&=` that `VCutPanel`'s
/// body states on one of its members, narrowed further by what the file states. Each member
/// is read at the end the old road reads it: the most for a `max_` member, the least for every
/// other. The panel is named by its `.name`, else the board's name followed by `Panel`
/// (`LedTilePanel`), and repeats `board`.
pub fn panel(
    physical: &Physical,
    board: &str,
    program: &Program,
) -> Result<Option<PanelSpec>, Vec<String>> {
    let unit = read_unit(physical, board)?;
    let mut panels = unit.members.iter().filter(|m| m.kind == Kind::Panel);
    let Some(member) = panels.next() else {
        return Ok(None);
    };
    if let Some(second) = panels.next() {
        return Err(vec![format!(
            "{}: `.{}` is a second panel of {board}, and a board has one",
            second.decl.place(),
            second.name
        )]);
    }
    let Some(def) = program.def_named(&ModulePath::parse(PANEL_MODULE), PANEL_TYPE) else {
        return Err(vec![format!(
            "{}: `.{}` is a `{PANEL_TYPE}`, and the reset road's std has no `{PANEL_MODULE}::{PANEL_TYPE}`",
            member.decl.place(),
            member.name
        )]);
    };
    let def = program.def(def);
    let mut errors = Vec::new();

    // What std states of each member: its `&=`s, in mm for a length.
    let mut figures: BTreeMap<&str, Val> = BTreeMap::new();
    for stmt in &def.body {
        let Stmt::Relation(rel) = stmt else { continue };
        if rel.op != RelOp::Narrow {
            continue;
        }
        let (TExprKind::Place(place), TExprKind::Const(value)) = (&rel.left.kind, &rel.right.kind)
        else {
            continue;
        };
        let (Base::Block, [Step::Member(_, m)]) = (&place.base, place.steps.as_slice()) else {
            continue;
        };
        let member = &def.members[m.index()];
        let value = match (value, &bare(&member.ty)) {
            (Value::Text(t), _) => Val::Text(t.clone()),
            (Value::Range(r), Ty::Quantity(q)) => {
                let length = q.dim == Dimension::METRE;
                let scale = if length { 1000.0 } else { 1.0 };
                Val::Q {
                    lo: r.lo.map_or(f64::NEG_INFINITY, |x| x * scale),
                    hi: r.hi.map_or(f64::INFINITY, |x| x * scale),
                    length,
                }
            }
            _ => continue,
        };
        let merged = match figures.remove(member.name.as_str()) {
            Some(before) => meet(&before, &value).unwrap_or(value),
            None => value,
        };
        figures.insert(&member.name, merged);
    }

    // What the file states, each against std's member of that name.
    for (field, (value, site)) in &member.fields {
        let Some(declared) = def.members.iter().find(|m| &m.name == field) else {
            errors.push(format!(
                "{}: `.{}.{field}`: a `{PANEL_TYPE}` has no member `{field}` ({})",
                site.place(),
                member.name,
                def.members
                    .iter()
                    .map(|m| format!("`{}`", m.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            continue;
        };
        let fits = match (value, bare(&declared.ty)) {
            (Val::Text(_), Ty::Text) => true,
            (Val::Q { length, .. }, Ty::Quantity(q)) if q.dim == Dimension::METRE => {
                *length || matches!(value, Val::Q { lo, hi, .. } if *lo == 0.0 && *hi == 0.0)
            }
            (Val::Q { length: false, .. }, Ty::Quantity(q)) => q.is_number(),
            _ => false,
        };
        if !fits {
            errors.push(format!(
                "{}: `.{}.{field}` is {}, and `{}` is not",
                site.place(),
                member.name,
                match bare(&declared.ty) {
                    Ty::Text => "a text".to_string(),
                    Ty::Quantity(q) if q.dim == Dimension::METRE =>
                        "a length such as `5mm`".to_string(),
                    Ty::Quantity(q) if q.is_number() => "a number".to_string(),
                    _ => "of a type the reset road's bridge does not read".to_string(),
                },
                shown(value)
            ));
            continue;
        }
        let value = match value {
            Val::Q { lo, hi, .. } => Val::Q {
                lo: *lo,
                hi: *hi,
                length: matches!(bare(&declared.ty), Ty::Quantity(q) if q.dim == Dimension::METRE),
            },
            text => text.clone(),
        };
        let merged = match figures.get(field.as_str()) {
            Some(std) => match meet(std, &value) {
                Some(v) => v,
                None => {
                    errors.push(format!(
                        "{}: `.{}.{field}` is {}, and `{PANEL_TYPE}` states {}",
                        site.place(),
                        member.name,
                        shown(&value),
                        shown(std)
                    ));
                    continue;
                }
            },
            None => value,
        };
        figures.insert(&declared.name, merged);
    }

    // Each member at the end the old road reads it.
    let mut get = |name: &str, top: bool| -> Option<f64> {
        match figures.get(name) {
            Some(Val::Q { lo, hi, .. }) => {
                let v = if top { *hi } else { *lo };
                if v.is_finite() {
                    return Some(v);
                }
            }
            Some(Val::Text(_)) => {}
            None => {}
        }
        errors.push(format!(
            "{}: `.{}` is a `{PANEL_TYPE}` and has no value for `{name}`{}",
            member.decl.place(),
            member.name,
            match name {
                "columns" | "rows" => format!(
                    ": say how many, for example `.{}: {PANEL_TYPE} {{ .{name} &= 3 }}`",
                    member.name
                ),
                _ => ", which every panel process states".to_string(),
            }
        ));
        None
    };
    let mut length =
        |name: &str, top: bool| get(name, top).map_or(0.0, |v| (v * 1e6).round() / 1e6);
    let rail = length("rail", false);
    let min_rail = length("min_rail", false);
    let min_size = length("min_size", false);
    let max_size = length("max_size", true);
    let max_assembled_size = length("max_assembled_size", true);
    let min_cut_spacing = length("min_cut_spacing", false);
    let advised_cut_spacing = length("advised_cut_spacing", false);
    let min_edge_clearance = length("min_edge_clearance", false);
    let advised_edge_clearance = length("advised_edge_clearance", false);
    let min_thickness = length("min_thickness", false);
    let tooling_hole = length("tooling_hole", false);
    let fiducial = length("fiducial", false);
    let fiducial_offset = length("fiducial_offset", false);
    let mut count = |name: &str, top: bool| get(name, top).map_or(0, |v| v.round().max(0.0) as u32);
    let columns = count("columns", false);
    let rows = count("rows", false);
    let max_cuts = count("max_cuts", true);
    let text = |name: &str| match figures.get(name) {
        Some(Val::Text(t)) => Some(t.clone()),
        _ => None,
    };
    if errors.is_empty() && (columns == 0 || rows == 0) {
        errors.push(format!(
            "{}: a panel has at least one column and one row, but `.{1}.columns` is {columns} and `.{1}.rows` is {rows}",
            member.decl.place(),
            member.name
        ));
    }
    let name = text("name").unwrap_or_else(|| format!("{board}Panel"));
    if errors.is_empty() {
        Ok(Some(PanelSpec {
            name,
            cell: board.to_string(),
            columns,
            rows,
            rail,
            rules: PanelRules {
                name: PANEL_TYPE.to_string(),
                fabricator: text("fabricator").unwrap_or_default(),
                source: text("source").unwrap_or_default(),
                min_rail,
                min_size,
                max_size,
                max_assembled_size,
                max_cuts,
                min_cut_spacing,
                advised_cut_spacing,
                min_edge_clearance,
                advised_edge_clearance,
                min_thickness,
                tooling_hole,
                fiducial,
                fiducial_offset,
            },
        }))
    } else {
        Err(errors)
    }
}

/// A type with its `optional` taken off.
fn bare(ty: &Ty) -> &Ty {
    match ty {
        Ty::Optional(inner) => bare(inner),
        ty => ty,
    }
}

/// Two values of one member together: the range both allow, or the one text both state;
/// `None` when they have nothing in common.
fn meet(a: &Val, b: &Val) -> Option<Val> {
    match (a, b) {
        (
            Val::Q {
                lo: a0,
                hi: a1,
                length,
            },
            Val::Q { lo: b0, hi: b1, .. },
        ) => {
            let (lo, hi) = (a0.max(*b0), a1.min(*b1));
            (lo <= hi + 1e-12).then_some(Val::Q {
                lo,
                hi: hi.max(lo),
                length: *length,
            })
        }
        (Val::Text(x), Val::Text(y)) => (x == y).then(|| a.clone()),
        _ => None,
    }
}

/// A value as a message writes it: `5mm`, `0mm..8mm`, `"JLCPCB"`.
fn shown(v: &Val) -> String {
    match v {
        Val::Text(t) => format!("\"{t}\""),
        Val::Q { lo, hi, length } => {
            let unit = if *length { "mm" } else { "" };
            let end = |x: f64| {
                if x.is_finite() {
                    format!("{x}{unit}")
                } else {
                    String::new()
                }
            };
            if lo == hi {
                end(*lo)
            } else {
                format!("{}..{}", end(*lo), end(*hi))
            }
        }
    }
}
