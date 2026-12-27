//! Syntax tree of a physical file (`<stem>.physical.nsm`, ADR 0048) in its old form. Every node
//! keeps its source span so later stages can point at the text that caused a problem. Comments
//! are discarded by the lexer.

use crate::error::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct File {
    /// `//!` lines at the top of the file.
    pub inner_docs: Vec<String>,
    pub imports: Vec<Import>,
    /// The `enclosure` definitions (ADR 0132).
    pub definitions: Vec<Definition>,
    /// `physical for Board { ... }` units (ADR 0048).
    pub physicals: Vec<Physical>,
}

/// `physical for Trellis { ... }`: the physical intent of one board (ADR 0048, "Syntax
/// decisions" 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Physical {
    /// `///` lines above the unit.
    pub docs: Vec<String>,
    /// `//!` lines at the start of the body.
    pub inner_docs: Vec<String>,
    /// The board it belongs to (`Trellis`).
    pub board: Ident,
    pub items: Vec<Item>,
    pub span: Span,
}

/// `case { ... }`: the section of a physical file that holds the outline, openings,
/// mounting holes, fiducials and labels of the board and what the case fixes (ADR 0048,
/// "Syntax decisions" 7). Its contents lift out unchanged into an `enclosure` definition,
/// which a unit then names with a [`CaseOf`] (ADR 0132).
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub items: Vec<Item>,
    pub span: Span,
}

/// `case SnapCase`: the board is in the case that the `enclosure SnapCase { ... }` definition
/// states, whose statements are read as if they were written in the unit's `case { }` section
/// (ADR 0132). Only a board's physical unit may hold one.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseOf {
    /// The enclosure it names (`SnapCase`).
    pub name: Ident,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    /// Written as `'5'`, for names that are not plain identifiers.
    pub quoted: bool,
    pub span: Span,
}

/// `import a::b::X` (`names` is `None`) or `import a::b::{X, Y}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub path: Vec<Ident>,
    pub names: Option<Vec<Ident>>,
    pub span: Span,
}

/// A top-level `enclosure`: what a case fixes of the boards in it (ADR 0132).
#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    /// `///` lines above the definition.
    pub docs: Vec<String>,
    /// `//!` lines at the start of the body.
    pub inner_docs: Vec<String>,
    pub kind: DefKind,
    pub name: Ident,
    pub items: Vec<Item>,
    pub span: Span,
}

/// The kind of a top-level definition of a physical file: there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    /// What a case fixes of the boards in it (outline, openings, holes, keepouts, case
    /// models), shared by the boards whose physical files name it with `case Name` (ADR 0132).
    Enclosure,
}

impl DefKind {
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Enclosure => "enclosure",
        }
    }

    pub fn from_keyword(word: &str) -> Option<Self> {
        (word == "enclosure").then_some(Self::Enclosure)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Decl(Decl),
    Constraint(Constraint),
    /// A `case { ... }` section.
    Case(Case),
    /// `case SnapCase`: the unit's board is in the case an `enclosure` states (ADR 0132).
    CaseOf(CaseOf),
    /// A `row .a1 .. .a12 along x pitch 2.54mm` statement.
    Row(Row),
    /// `.ant within 8mm of .radio.ant`: a part within a distance of a pin (issue #1274).
    Within(Within),
    /// `.radio.ant route one_layer`: how the net of a pin is routed (issue #1274).
    Route(RouteLayers),
    /// A `polygon (0mm, 0mm) (40mm, 0mm) ...` statement; only an `Outline` may hold one (issue
    /// #57).
    Polygon(Polygon),
    /// `anchor .dock = .row_a`: a name for a part or module inside a module that a board's
    /// physical file can reach it by (ADR 0048 decision 4).
    Anchor(Anchor),
    /// A `soft margin 3mm round .u1` statement (issue 1310).
    SoftMargin(SoftMargin),
    /// A `keep 10mm between BuckIc and Crystal` statement (issue 1277).
    KeepApart(KeepApart),
}

/// `keep 10mm between BuckIc and Crystal`: every part of the first kind and every part of the
/// second keep at least this distance between their courtyards, a requirement on where parts go
/// that the placer keeps and `fab` checks (issue 1277, owner decision: a distance between kinds
/// of parts, the kinds those of the standard library and the project).
#[derive(Debug, Clone, PartialEq)]
pub struct KeepApart {
    /// The least distance between the courtyards: one length.
    pub distance: Expr,
    /// The two kinds, a part or a generic in scope (`BuckIc`, `Crystal`); they may be the same.
    pub kinds: [Ident; 2],
    pub span: Span,
}

impl KeepApart {
    /// The statement as it reads, for a message: `keep 10mm between BuckIc and Crystal`.
    pub fn span_text(&self) -> String {
        format!(
            "keep {} between {} and {}",
            self.distance.to_source(),
            self.kinds[0].name,
            self.kinds[1].name
        )
    }
}

/// `soft margin 3mm round .u1`: the placer keeps other parts at least this far from the part's
/// courtyard where it can, and the check says it is a warning where it could not (an error
/// with `--strict`). It is neither a courtyard nor a copper keepout (issue 1310, owner decision:
/// a soft requirement of the physical file).
#[derive(Debug, Clone, PartialEq)]
pub struct SoftMargin {
    /// The distance kept round the part: one length.
    pub margin: Expr,
    /// The part it is kept round (`.u1`).
    pub part: Path,
    pub span: Span,
}

/// `anchor .dock = .row_a`: `.dock` names `.row_a` for every physical file that reaches into
/// the module, so a rename inside the module changes this one line (ADR 0048 decision 4).
#[derive(Debug, Clone, PartialEq)]
pub struct Anchor {
    /// The new name, one segment with a leading dot (`.dock`).
    pub name: Ident,
    /// What it names, a path inside the module (`.row_a`).
    pub target: Path,
    pub span: Span,
}

/// `polygon (0mm, 0mm) (40mm, 0mm) round 2mm (40mm, 15mm) arc through (30mm, 20mm) (0mm, 15mm)`:
/// the board edge as an ordered run of corners (issue #57, owner decision 2026-11-12). The edge
/// runs from each corner to the next and from the last back to the first.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    pub corners: Vec<PolygonCorner>,
    pub span: Span,
}

/// One corner of a [`Polygon`], with what follows it: `round R`, a tangent fillet of radius R
/// at the corner, and `arc through (x, y)`, which makes the edge to the next corner an arc
/// through that point.
#[derive(Debug, Clone, PartialEq)]
pub struct PolygonCorner {
    pub at: Point,
    pub round: Option<Expr>,
    pub through: Option<Point>,
    pub span: Span,
}

/// `(x, y)`: a point of a [`Polygon`].
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub x: Expr,
    pub y: Expr,
    pub span: Span,
}

/// `row .pads.tp1 .. .pads.tp12 along x pitch 2.54mm +/- 0.05mm`: a numbered run of parts on
/// one line, each neighbour at the pitch along the axis (ADR 0048, "Syntax decisions" 10).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The first part of the run (`.pads.tp1`).
    pub first: Path,
    /// The last part of the run (`.pads.tp12`).
    pub last: Path,
    /// The axis the pitch is along.
    pub axis: Axis,
    pub axis_span: Span,
    /// The distance between a part and the next: a length, with or without a window.
    pub pitch: Expr,
    pub span: Span,
}

/// `.ant within 8mm of .radio.ant`: the nearest pad of the part `.ant` (its pads on the net of
/// the pin, when it has any there) is at most the distance from the nearest pad of the pin
/// `.radio.ant`, centre to centre (issue #1274, owner decision: a requirement of the physical
/// file). The subject may be a pin of a part too.
#[derive(Debug, Clone, PartialEq)]
pub struct Within {
    /// The part (or pin) that must be near.
    pub subject: Path,
    /// The most the distance may be: one length.
    pub distance: Expr,
    /// The pin it must be near.
    pub pin: Path,
    pub span: Span,
}

/// `.radio.ant route one_layer`: the net of the pin is routed on one copper layer with no via;
/// `route any_layer` lets a net with a stated impedance, which is routed on one layer by
/// default, change layers (issue #1274).
#[derive(Debug, Clone, PartialEq)]
pub struct RouteLayers {
    /// A pin on the net.
    pub pin: Path,
    /// `true` for `one_layer`, `false` for `any_layer`.
    pub one_layer: bool,
    pub word_span: Span,
    pub span: Span,
}

impl RouteLayers {
    /// The word after `route`.
    pub fn word(&self) -> &'static str {
        if self.one_layer {
            "one_layer"
        } else {
            "any_layer"
        }
    }
}

/// `x` or `y` after `along`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub fn word(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
        }
    }
}

/// `.name: Type` with an optional `{ ... }` body of further items.
#[derive(Debug, Clone, PartialEq)]
pub struct Decl {
    /// `///` lines above the declaration.
    pub docs: Vec<String>,
    pub name: Path,
    pub ty: TypePath,
    pub body: Option<Vec<Item>>,
    pub span: Span,
}

/// `std::pcb::Outline`: the type of a declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct TypePath {
    pub segments: Vec<Ident>,
}

/// `.hole1.place.x` (local) or `hole1.place.x`.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub leading_dot: bool,
    pub segments: Vec<Ident>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub lhs: Expr,
    pub op: CmpOp,
    pub rhs: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    /// `&=` narrow a field to the intersection with a set.
    Narrow,
    /// `?=` give a field a default: its value if no `&=` statement states the field.
    Default,
    /// `==` a relation that must hold in the worst case; a field with no limit yet
    /// takes the computed value.
    EqEq,
    /// `>=`
    Ge,
    /// `<=`
    Le,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(Number, Span),
    Str(String, Span),
    Path(Path),
    Neg(Box<Expr>, Span),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    /// `lo..hi`, or with an open end: `lo..` (no upper limit, `hi` is `None`) or `..hi` (no lower
    /// limit, `lo` is `None`). At least one end is written.
    Range {
        lo: Option<Box<Expr>>,
        hi: Option<Box<Expr>>,
        span: Span,
    },
    /// `center +/- tol`
    Tolerance {
        center: Box<Expr>,
        tol: Box<Expr>,
        span: Span,
    },
    Paren(Box<Expr>, Span),
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Self::Number(_, s)
            | Self::Str(_, s)
            | Self::Neg(_, s)
            | Self::Paren(_, s)
            | Self::Binary { span: s, .. }
            | Self::Range { span: s, .. }
            | Self::Tolerance { span: s, .. } => *s,
            Self::Path(p) => p.span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}

/// A numeric literal with an optional unit suffix, as written (`1.8V`, `5%`, `0x1A`).
/// Resolving SI prefixes and dimensions is a later stage's job.
#[derive(Debug, Clone, PartialEq)]
pub struct Number {
    pub text: String,
    pub value: f64,
    pub unit: Option<String>,
}
