//! The syntax tree of the reset language (`docs/spec`). Every node has a byte span.
//!
//! The tree holds what is written, not what it means: a relation's left side is any
//! expression, a type argument any type, and the checker refuses what the spec refuses. Where
//! the parser can tell a construct by its shape alone, the tree has a node for it.

use crate::comments::Comment;
use crate::span::Span;
use crate::units::UnitSpelling;

// ---------------------------------------------------------------------------------------------
// Names, docs, files
// ---------------------------------------------------------------------------------------------

/// A name: a member (`voltage` in `.voltage`), a type (`Rail`), a variant, a function, a word.
#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
    /// Written in single quotes, `.'1'` (page 02).
    pub quoted: bool,
}

/// A doc comment: one or more `///` lines (or `//!` lines for a file).
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    /// The lines, joined with `\n`, each without its slashes and one leading space.
    pub text: String,
    pub span: Span,
}

/// A source file (page 13): its doc comment, then imports, definitions, enums and functions.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub doc: Option<Doc>,
    pub items: Vec<Item>,
    /// Every comment of the file, in order, doc comments included.
    pub comments: Vec<Comment>,
    pub span: Span,
}

/// A piece of source that is not a whole file: what a spec example often is. Items and
/// statements in any order.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub doc: Option<Doc>,
    pub entries: Vec<FragmentEntry>,
    pub comments: Vec<Comment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FragmentEntry {
    Item(Item),
    Stmt(Stmt),
}

/// Something at the top of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub doc: Option<Doc>,
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Import(Import),
    Definition(Definition),
    Enum(EnumDef),
    Fn(FnDef),
    /// An item that did not parse; its errors are reported.
    Error,
}

/// `import std::parts::passive::Capacitor` or `import std::parts::passive::{Resistor, Led}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// The module: `std`, `parts`, `passive`.
    pub module: Vec<Ident>,
    /// The names imported from it.
    pub names: Vec<Ident>,
    /// Whether the names were written in braces.
    pub braced: bool,
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Definitions (page 06), enums (page 03), functions (page 11)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionKind {
    Part,
    Interface,
    Generic,
    Module,
    Board,
    System,
}

impl DefinitionKind {
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "part" => Self::Part,
            "interface" => Self::Interface,
            "generic" => Self::Generic,
            "module" => Self::Module,
            "board" => Self::Board,
            "system" => Self::System,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Part => "part",
            Self::Interface => "interface",
            Self::Generic => "generic",
            Self::Module => "module",
            Self::Board => "board",
            Self::System => "system",
        }
    }
}

/// `module Buck<Ic: BuckIc> provides BuckConverter { ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub kind: DefinitionKind,
    pub kind_span: Span,
    pub name: Ident,
    pub params: Vec<TypeParam>,
    pub provides: Vec<Ident>,
    pub body: Block,
    pub span: Span,
}

/// `Ic: BuckIc`
#[derive(Debug, Clone, PartialEq)]
pub struct TypeParam {
    pub name: Ident,
    pub bound: Ident,
    pub span: Span,
}

/// `enum Dielectric { .temp_min: Temperature  C0G { .temp_min &= -55degC } }`
#[derive(Debug, Clone, PartialEq)]
pub struct EnumDef {
    pub name: Ident,
    pub members: Vec<EnumMember>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumMember {
    /// The doc comment; on a variant with data it is the variant's source (page 03).
    pub doc: Option<Doc>,
    pub kind: EnumMemberKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EnumMemberKind {
    /// A field every variant gives: `.temp_min: Temperature`.
    Field(Decl),
    /// A variant, with its block of field values when the enum has fields.
    Variant {
        name: Ident,
        block: Option<Block>,
    },
    Error,
}

/// `fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)`
#[derive(Debug, Clone, PartialEq)]
pub struct FnDef {
    pub name: Ident,
    pub params: Vec<Param>,
    pub ret: Type,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub ty: Type,
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Statements
// ---------------------------------------------------------------------------------------------

/// `{ statements }`
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    /// A doc comment before the statement. The checker says which statements it may document
    /// (a declaration, an offer).
    pub doc: Option<Doc>,
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `.name: Type { ... }` (page 02)
    Decl(Decl),
    /// `&=`, `==`, `<=`, `>=`, `?=` (page 04)
    Relation(Relation),
    /// `.a ~ .b`, with a map and `except` (page 05)
    Join(Join),
    /// `.a ~> .x ~> .b` (page 05)
    Chain(Chain),
    /// `check [name:] COND else SEVERITY "MESSAGE"` (page 09)
    Check(Check),
    /// `accept PATH.NAME "REASON"` (page 09)
    Accept(Accept),
    /// `if c { } else if d { } else { }` (page 11)
    If(IfStmt),
    /// `match x { V => { } }` (page 11)
    Match(MatchStmt),
    /// `for x in S { }` (page 10)
    For(ForStmt),
    /// `case NAME { }` (page 14)
    Case(Case),
    /// `unused .x` (page 05)
    Unused(Unused),
    /// `pins "PKG" { rows }` (pages 07 and 07b)
    Pins(PinTable),
    /// `order (...) { rows }` or `order (...) from "name"` (pages 07 and 08)
    Order(Order),
    /// `offer .name: Type { } on Pool` (page 07b)
    Offer(Offer),
    /// `dc element(operand: .member, ...)` (pages 07 and 14)
    Dc(Dc),
    /// `support { }` (page 06)
    Support(Support),
    /// An expression alone. Only a fragment holds one (a spec example such as
    /// `parts_on(.a, Capacitor)`); in a file it is an error.
    Expr(Expr),
    /// A statement that did not parse; its errors are reported.
    Error,
}

/// `.name: Type`, with an optional block of statements about the new member.
#[derive(Debug, Clone, PartialEq)]
pub struct Decl {
    pub name: Ident,
    pub ty: Type,
    pub block: Option<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationOp {
    /// `&=`
    Narrow,
    /// `==`
    Equate,
    /// `<=`
    AtMost,
    /// `>=`
    AtLeast,
    /// `?=`
    Default,
}

impl RelationOp {
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Narrow => "&=",
            Self::Equate => "==",
            Self::AtMost => "<=",
            Self::AtLeast => ">=",
            Self::Default => "?=",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub left: Expr,
    pub op: RelationOp,
    pub op_span: Span,
    pub right: Expr,
    pub span: Span,
}

/// `.a ~ .b`, `.header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }`
#[derive(Debug, Clone, PartialEq)]
pub struct Join {
    pub left: Expr,
    pub right: Expr,
    pub map: Option<JoinMap>,
    pub except: Option<Except>,
    pub span: Span,
}

/// `{ .gpio4 ~ .io4; .gpio5 ~ .io5 }`
#[derive(Debug, Clone, PartialEq)]
pub struct JoinMap {
    pub pairs: Vec<MapPair>,
    pub span: Span,
}

/// `.gpio4 ~ .io4`: the left member first.
#[derive(Debug, Clone, PartialEq)]
pub struct MapPair {
    pub left: Path,
    pub right: Path,
    pub span: Span,
}

/// `except { .gnd .vdd }`
#[derive(Debug, Clone, PartialEq)]
pub struct Except {
    pub members: Vec<Path>,
    pub span: Span,
}

/// `.supply.pos ~> .r1 ~> .led ~> .supply.neg`
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub links: Vec<ChainLink>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChainLink {
    /// A pin, a part or a group by its path.
    Expr(Expr),
    /// A group written in the chain with no name: `2 x Capacitor { ... }`. `ty` is a
    /// [`TypeKind::Group`].
    Inline {
        ty: Type,
        block: Option<Block>,
        span: Span,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

/// `check [name:] COND else SEVERITY "MESSAGE"`
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: Option<Ident>,
    pub cond: Expr,
    pub severity: Severity,
    pub severity_span: Span,
    pub message: Text,
    pub span: Span,
}

/// `accept .reg.no_dcr_limit "reason"`: the path to the instance, then the check's name, as
/// one path whose last member is the check.
#[derive(Debug, Clone, PartialEq)]
pub struct Accept {
    pub path: Path,
    pub reason: Text,
    pub span: Span,
}

/// `if c { } else if d { } else { }`
#[derive(Debug, Clone, PartialEq)]
pub struct IfStmt {
    pub cond: Expr,
    pub then_block: Block,
    pub else_branch: Option<ElseBranch>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElseBranch {
    If(Box<IfStmt>),
    Block(Block),
}

/// `match .enable { Enable::Tied => { ... } Enable::External => { ... } }`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchStmt {
    pub scrutinee: Expr,
    pub arms: Vec<MatchStmtArm>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchStmtArm {
    /// `Enum::V` or `Enum::{A, B}`.
    pub pattern: Expr,
    pub block: Block,
    pub span: Span,
}

/// `for e in ends(.bus) { ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct ForStmt {
    pub binder: Ident,
    pub set: Expr,
    pub body: Block,
    pub span: Span,
}

/// `case backup { .usb.on &= false }`
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub name: Ident,
    pub body: Block,
    pub span: Span,
}

/// `unused .x`
#[derive(Debug, Clone, PartialEq)]
pub struct Unused {
    pub paths: Vec<Path>,
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Part tables (pages 07, 07b, 08)
// ---------------------------------------------------------------------------------------------

/// `pins "SOT-23-5" "SOT-353" { rows }`; no package holds for every package.
#[derive(Debug, Clone, PartialEq)]
pub struct PinTable {
    pub packages: Vec<Text>,
    pub rows: Vec<PinRow>,
    pub span: Span,
}

/// `.vout.pos power "OUT" "5" abs_max 6V from .vin.neg in App, Analog "AIN0"`
#[derive(Debug, Clone, PartialEq)]
pub struct PinRow {
    pub pin: Path,
    pub kind: PinKind,
    pub kind_span: Span,
    /// The name the datasheet prints.
    pub name: Text,
    pub pads: Vec<Text>,
    /// The words after the pads, in order.
    pub facts: Vec<PinFact>,
    /// `in App, Analog "AIN0"`
    pub pools: Vec<PoolEntry>,
    pub span: Span,
}

/// The kinds of a pin (page 07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinKind {
    Power,
    Input,
    Output,
    Bidirectional,
    TriState,
    OpenDrain,
    Passive,
    NoConnect,
}

impl PinKind {
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "power" => Self::Power,
            "input" => Self::Input,
            "output" => Self::Output,
            "bidirectional" => Self::Bidirectional,
            "tri_state" => Self::TriState,
            "open_drain" => Self::OpenDrain,
            "passive" => Self::Passive,
            "no_connect" => Self::NoConnect,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Power => "power",
            Self::Input => "input",
            Self::Output => "output",
            Self::Bidirectional => "bidirectional",
            Self::TriState => "tri_state",
            Self::OpenDrain => "open_drain",
            Self::Passive => "passive",
            Self::NoConnect => "no_connect",
        }
    }
}

/// A word of a pin row after its pads, or of a `Pin` type after its kind (page 07, 4.1.7).
#[derive(Debug, Clone, PartialEq)]
pub enum PinFact {
    MayFloat(Span),
    MustJoin(Span),
    AbsMin(Expr),
    AbsMax(Expr),
    /// `from .pin`: the pin the absolute limits are against.
    From(Path),
}

/// `Analog "AIN0"` in `in App, Analog "AIN0"`
#[derive(Debug, Clone, PartialEq)]
pub struct PoolEntry {
    pub pool: Ident,
    /// The pin's name in the pool, for the firmware's pin map.
    pub name: Option<Text>,
    pub span: Span,
}

/// `order (.mpn, .package) { rows }` or `order (.mpn, ...) from "resistor"`
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub columns: Vec<Path>,
    pub body: OrderBody,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OrderBody {
    Rows(Vec<OrderRow>),
    /// `from "resistor"`: the rows are in the catalog file of that name (page 08).
    From(Text),
}

/// `"LDO9-33-SOT" "SOT-23-5" 3.3V +/- 2%  source "..." lcsc "C25804" basic`
#[derive(Debug, Clone, PartialEq)]
pub struct OrderRow {
    /// The values, in the order of the header.
    pub cells: Vec<Expr>,
    pub source: Option<Text>,
    pub suppliers: Vec<SupplierCode>,
    pub span: Span,
}

/// `lcsc "C25804" basic`
#[derive(Debug, Clone, PartialEq)]
pub struct SupplierCode {
    pub supplier: Ident,
    pub code: Text,
    /// The supplier's class of the part, `basic`.
    pub class: Option<Ident>,
    pub span: Span,
}

/// `offer .uart0: Uart { .role &= UartRole::Dte } on App`, or with a block of lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub name: Ident,
    pub ty: Type,
    /// The block of statements about the offered instance, as a declaration's.
    pub block: Option<Block>,
    pub placement: OfferPlacement,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OfferPlacement {
    /// `on App`: every line on any pin of the pool.
    Pool(Ident),
    /// `{ .sclk on .pa5, .pb3 }`: each line on its own pins.
    Lines(Vec<OfferLine>),
}

/// `.sclk on .pa5, .pb3`
#[derive(Debug, Clone, PartialEq)]
pub struct OfferLine {
    pub line: Path,
    pub pins: Vec<Path>,
    pub span: Span,
}

/// `dc resistor(from: .a, to: .b, resistance: .resistance)`
#[derive(Debug, Clone, PartialEq)]
pub struct Dc {
    pub element: Ident,
    pub operands: Vec<DcOperand>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DcOperand {
    pub name: Ident,
    pub value: Expr,
    pub span: Span,
}

/// `support { ... }`: the datasheet's application circuit of a part (page 06).
#[derive(Debug, Clone, PartialEq)]
pub struct Support {
    pub body: Block,
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------

/// A member's type, with its modifiers: `Current own`, `Pin input optional`,
/// `1..8 x Capacitor`, `Voltage over Temperature`.
#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    /// `own` (page 05)
    pub own: Option<Span>,
    /// `optional` (page 04)
    pub optional: Option<Span>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// A value type, an enum or a definition, with type arguments: `Voltage`, `Buck<Lt8641>`.
    Named {
        name: Ident,
        args: Vec<Type>,
    },
    /// A dimension with no name: `V/s`, `K/W`, `m^2`.
    Unit(UnitExpr),
    /// `Pin`, with a kind and the facts of a pin row: `Pin passive`, `Pin input`.
    Pin {
        kind: Option<(PinKind, Span)>,
        facts: Vec<PinFact>,
    },
    /// `{SimClass}`: a set of variants (page 03).
    Set(Ident),
    /// `4 x Capacitor`, `1..8 x Capacitor`, `.width x Pin` (page 02).
    Group {
        count: Box<Expr>,
        elem: Box<Type>,
    },
    /// `Voltage over Temperature`: a `Y` for each `X` (page 11).
    Curve {
        y: Box<Type>,
        x: Box<Type>,
    },
    /// `.u.gpio`: an instance taken from an offer (page 07b).
    Offer(Path),
    Error,
}

/// `V/s`: units joined by `*` and `/`, each with a whole power.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitExpr {
    pub factors: Vec<UnitFactor>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitFactor {
    /// Whether the factor divides (`/ s`); the first factor never does.
    pub divide: bool,
    /// The unit as written (`V`, `ohm`, `m`); the checker reads its spelling.
    pub unit: Ident,
    /// `^2`; 1 when no power is written.
    pub power: i32,
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Expressions (pages 01, 03, 10, 11)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// `3.3V`, `5%`, `4`, `-40degC`.
    Quantity(Quantity),
    Text(Text),
    /// `true`, `false`.
    Bool(bool),
    /// `.a.b[2].c`, or `c.x` from a bound name.
    Path(Path),
    /// A type where a value would be: `parts_on(.a, Capacitor)`, `board(Environment)`.
    TypeName(Ident),
    /// `Color::Red`
    Variant {
        enum_name: Ident,
        variant: Ident,
    },
    /// `Dielectric::{X5R, X7R}`
    VariantSet {
        enum_name: Ident,
        variants: Vec<Ident>,
    },
    /// `{.uart0, .twim0}`
    Set(Vec<Expr>),
    /// `steps { 70degC: 5.5V, 85degC: 4.2V }`, `linear { ... }`
    Curve {
        kind: CurveKind,
        points: Vec<CurvePoint>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        op_span: Span,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `a..b`, `..b`, `a..`
    Range {
        low: Option<Box<Expr>>,
        high: Option<Box<Expr>>,
    },
    /// `3.3V +/- 5%`
    Tolerance {
        value: Box<Expr>,
        tolerance: Box<Expr>,
    },
    /// A function or a question by name: `min(.x)`, `board(Environment)`, `parallel(a, b)`,
    /// `count(S)`.
    Call {
        name: Ident,
        args: Vec<Expr>,
    },
    /// `sum(c in .bulk where c.fitted: c.capacitance)`, `count(o in S: used(o))`.
    Aggregate(Box<Aggregate>),
    /// A member called with a value, a curve read: `.max_voltage(t)`.
    Apply {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    /// A member of a value that is not a path: `board(Environment).temperature`.
    Field {
        base: Box<Expr>,
        name: Ident,
    },
    /// An index of a value that is not a path.
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    /// `if c then a else b`
    If {
        cond: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    /// `match x { V => e; ... }`
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    /// `( e )`
    Paren(Box<Expr>),
    /// An expression that did not parse; its errors are reported.
    Error,
}

/// A number as written, with its unit's spelling. A sign written before a literal belongs to
/// it (page 01, 4.4): `-40degC` is one quantity.
#[derive(Debug, Clone, PartialEq)]
pub struct Quantity {
    pub negative: bool,
    /// The digits, with the decimal point: `"3.3"`.
    pub digits: String,
    pub unit: Option<UnitSpelling>,
}

/// A text literal, with its `{expr}` parts parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub parts: Vec<TextPart>,
    pub span: Span,
}

impl Text {
    /// The text, when it has no `{expr}` part.
    pub fn plain(&self) -> Option<String> {
        let mut s = String::new();
        for part in &self.parts {
            match part {
                TextPart::Str { value, .. } => s.push_str(value),
                TextPart::Interp(_) => return None,
            }
        }
        Some(s)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TextPart {
    Str {
        value: String,
        span: Span,
    },
    /// `{expr}`
    Interp(Expr),
}

/// A path to a member: `.supply.pos.net`, `.decoupling[2].a`, `c.x`.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    /// Whether it starts with a dot, at the block it is written in (page 02). A path with no
    /// dot starts at a bare name, looked up in the enclosing blocks.
    pub dotted: bool,
    /// The members, in order. The first is always a [`PathSegment::Member`].
    pub segments: Vec<PathSegment>,
    pub span: Span,
}

impl Path {
    /// The names of the members, with `[i]` for an index: `supply.pos.net`, `decoupling[_].a`.
    pub fn dotted_names(&self) -> String {
        let mut s = String::new();
        if self.dotted {
            s.push('.');
        }
        for (i, seg) in self.segments.iter().enumerate() {
            match seg {
                PathSegment::Member(id) => {
                    if i > 0 {
                        s.push('.');
                    }
                    if id.quoted {
                        s.push('\'');
                        s.push_str(&id.name);
                        s.push('\'');
                    } else {
                        s.push_str(&id.name);
                    }
                }
                PathSegment::Index(_) => s.push_str("[_]"),
            }
        }
        s
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PathSegment {
    Member(Ident),
    Index(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    Steps,
    Linear,
}

/// `70degC: 5.5V`
#[derive(Debug, Clone, PartialEq)]
pub struct CurvePoint {
    pub x: Expr,
    pub y: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    /// `-x`
    Neg,
    /// `not x`
    Not,
}

/// The binary operators of page 11, apart from `..` and `+/-` (see [`ExprKind::Range`] and
/// [`ExprKind::Tolerance`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Mul,
    Div,
    Add,
    Sub,
    Eq,
    Ne,
    Le,
    Ge,
    Lt,
    Gt,
    In,
    And,
    Or,
    /// `a else b`: the fallback of an `optional` (page 04).
    Else,
}

impl BinaryOp {
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Mul => "*",
            Self::Div => "/",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::In => "in",
            Self::And => "and",
            Self::Or => "or",
            Self::Else => "else",
        }
    }
}

/// `NAME(x in S [where C]: EXPR)` (page 10).
#[derive(Debug, Clone, PartialEq)]
pub struct Aggregate {
    /// `count`, `sum`, `min`, `max`, `any`, `all`; the checker refuses another.
    pub name: Ident,
    pub binder: Ident,
    pub set: Expr,
    pub filter: Option<Expr>,
    pub body: Expr,
}

/// `Dielectric::C0G => 0%`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Expr,
    pub value: Expr,
    pub span: Span,
}
