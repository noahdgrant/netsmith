//! The checked program: what the checker hands to elaboration and the solve.
//!
//! Every node has its [`At`] and every reference is resolved to an id. The design is section 3
//! of `docs/research/checker-design.md`. This file belongs to WP0, then WP3 (wave C), then WP4
//! (wave D); the other `ir/` files belong to the package that fills their area.

use std::collections::{BTreeMap, BTreeSet};

pub mod catalog;
pub mod checks;
pub mod generics;
pub mod tables;
pub mod walk;

pub use catalog::{CatalogDecl, CatalogRow};
pub use checks::{Accept, Case, CheckDecl, Template, TemplatePiece};
pub use generics::ProviderIndex;
pub use netsmith_syntax::ast::{
    BinaryOp as BinOp, CurveKind, DefinitionKind as DefKind, PinKind, RelationOp as RelOp,
};
pub use tables::{
    DcElement, DcStmt, Offer, OfferPlacement, OrderRow, OrderRows, OrderTable, PinRow, PinTable,
    Pool, Supplier,
};

pub use crate::consts::ConstRange;
use crate::ids::{BinderId, BranchId, DefId, EnumId, FnId, MemberId, ModuleId, ParamId, VariantId};
use crate::source::{At, FileId, ModulePath};
pub use crate::units::{Dim, QTy, TempKind};

// ---------------------------------------------------------------------------------------------
// The program
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub modules: Vec<Module>,
    pub defs: Vec<Def>,
    pub enums: Vec<Enum>,
    pub fns: Vec<Function>,
    /// generic -> providers, in the project's order of preference of listing.
    pub providers: ProviderIndex,
    /// family -> the part that reads it, its header columns, its files.
    pub catalogs: BTreeMap<String, CatalogDecl>,
    pub builtins: Builtins,
}

impl Program {
    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id.index()]
    }

    pub fn enum_(&self, id: EnumId) -> &Enum {
        &self.enums[id.index()]
    }

    pub fn function(&self, id: FnId) -> &Function {
        &self.fns[id.index()]
    }

    pub fn module(&self, id: ModuleId) -> &Module {
        &self.modules[id.index()]
    }

    pub fn member(&self, def: DefId, member: MemberId) -> &Member {
        &self.def(def).members[member.index()]
    }

    /// The definition of a name in a module.
    pub fn def_named(&self, module: &ModulePath, name: &str) -> Option<DefId> {
        let m = self.modules.iter().find(|m| &m.path == module)?;
        m.defs.iter().copied().find(|&d| self.def(d).name == name)
    }
}

/// A file: a module of the program (page 13, 4.1).
#[derive(Debug, Clone)]
pub struct Module {
    pub path: ModulePath,
    pub file: FileId,
    pub doc: Option<String>,
    pub defs: Vec<DefId>,
    pub enums: Vec<EnumId>,
    pub fns: Vec<FnId>,
}

/// The built-ins the program holds as definitions and enums, and the std definitions the
/// language names (`lang.rs`).
#[derive(Debug, Clone, Default)]
pub struct Builtins {
    pub assembly_mode: Option<EnumId>,
    pub pin_kind: Option<EnumId>,
    pub part_kind: Option<EnumId>,
    /// The built-in generic `Process` (P9), and `HdiProcess`, which provides it.
    pub process: Option<DefId>,
    pub hdi_process: Option<DefId>,
    /// The built-in enums of the process (P9 2): a ply's kind, a surface finish, a solder
    /// mask's colour.
    pub ply_kind: Option<EnumId>,
    pub finish: Option<EnumId>,
    pub mask_colour: Option<EnumId>,
    /// The copper layers and how an area joins its pads (P9 4.3 rule 4, 4.8).
    pub layer: Option<EnumId>,
    pub pad_connection: Option<EnumId>,
    /// The built-in areas on nets (P9 4.8): a plane on an inner layer, a pour on an outer one.
    pub plane: Option<DefId>,
    pub pour: Option<DefId>,
    /// The module of the built-in definitions written in the language (`builtins.nsm`):
    /// `Process` and the types under it. It has no file a project holds.
    pub module: Option<ModuleId>,
    /// The built-in members of every pin (12 2.2), as a definition with no module: a path
    /// through a pin steps into its members (`.a.current` is `Step::Member(pin, current)`).
    pub pin: Option<DefId>,
    /// The std generic every part provides without saying so (06 4.1.3).
    pub part: Option<DefId>,
    /// The std generic every board provides without saying so (06 4.6.5): std's board-wide
    /// checks.
    pub board: Option<DefId>,
    /// What a system may reach (06 4.7.3, 12 4.3.2).
    pub mating: Option<DefId>,
}

// ---------------------------------------------------------------------------------------------
// Definitions and members
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    /// `None` for a built-in made in Rust (`Pin`); the built-ins written in the language
    /// (`Process`) are in `Builtins::module`.
    pub module: Option<ModuleId>,
    pub at: At,
    pub doc: Option<String>,
    pub params: Vec<TypeParam>,
    /// As written, plus `Part` for a part and `Board` for a board.
    pub provides: Vec<DefId>,
    /// All of them; a [`MemberId`] is an index.
    pub members: Vec<Member>,
    /// A generic's member -> this definition's.
    pub inherited: BTreeMap<(DefId, MemberId), MemberId>,
    pub body: Vec<Stmt>,
    pub support: Option<Vec<Stmt>>,
    pub pins: Vec<PinTable>,
    pub pools: Vec<Pool>,
    pub offers: Vec<Offer>,
    pub dc: Vec<DcStmt>,
    pub order: Option<OrderTable>,
    /// Also placed as `Stmt::Check(i)`, so the guards around a check are structural.
    pub checks: Vec<CheckDecl>,
    pub cases: Vec<Case>,
    /// The statement `if`s and `match`es: a [`BranchId`] is an index.
    pub branches: Vec<Branch>,
    /// The names bound by `for`s and aggregates: a [`BinderId`] is an index.
    pub binders: Vec<Binder>,
    /// The raw DC terminals: the first two operands of its own `dc` statement, or of the
    /// first generic it provides that has one (open question 3).
    pub dc_terminals: Option<DcTerminals>,
}

impl Def {
    /// A definition with nothing in it yet.
    pub fn new(name: impl Into<String>, kind: DefKind, module: Option<ModuleId>, at: At) -> Def {
        Def {
            name: name.into(),
            kind,
            module,
            at,
            doc: None,
            params: Vec::new(),
            provides: Vec::new(),
            members: Vec::new(),
            inherited: BTreeMap::new(),
            body: Vec::new(),
            support: None,
            pins: Vec::new(),
            pools: Vec::new(),
            offers: Vec::new(),
            dc: Vec::new(),
            order: None,
            checks: Vec::new(),
            cases: Vec::new(),
            branches: Vec::new(),
            binders: Vec::new(),
            dc_terminals: None,
        }
    }

    pub fn member(&self, id: MemberId) -> &Member {
        &self.members[id.index()]
    }

    pub fn member_named(&self, name: &str) -> Option<MemberId> {
        self.members
            .iter()
            .position(|m| m.name == name)
            .map(MemberId::new)
    }
}

/// `Ic: BuckIc`
#[derive(Debug, Clone)]
pub struct TypeParam {
    pub name: String,
    /// `None` when the bound does not resolve (its error is reported).
    pub bound: Option<DefId>,
    pub at: At,
}

/// A member of a definition.
///
/// `ty` is the type as declared, never [`Ty::Optional`]: `optional` is the flag beside it.
/// A member inherited from a generic has the generic's type, its places (a group's count
/// member, a pin's `from`) written from the generic's block.
#[derive(Debug, Clone)]
pub struct Member {
    pub name: String,
    pub ty: Ty,
    pub own: bool,
    pub optional: bool,
    pub origin: Origin,
    /// The arms it is declared in, inside statement `if`s and `match`es (11 4.3.7): it is
    /// present when any of them is taken. Empty for a member that is always present. One name
    /// declared in two arms of one type is one member (open question 15).
    pub arms: Vec<Arm>,
    /// Declared in the part's `support` section (06 4.1.2; open question 20).
    pub support: bool,
    pub pin: Option<PinFacts>,
    /// The offer a declaration takes one instance from (`.status: .u.gpio`, 07b 2), as a
    /// place from the definition's block: its `.pin` is a pin of the offering part.
    pub takes: Option<Place>,
    pub doc: Option<String>,
}

impl Member {
    /// A member with no arms, facts or doc.
    pub fn new(name: impl Into<String>, ty: Ty, origin: Origin) -> Member {
        Member {
            name: name.into(),
            ty,
            own: false,
            optional: false,
            origin,
            arms: Vec::new(),
            support: false,
            pin: None,
            takes: None,
            doc: None,
        }
    }
}

/// Where a member comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    Declared(At),
    /// A row of a pin table (07 4.1.1).
    PinRow(At),
    /// An offer (07b 2).
    Offer(At),
    Inherited {
        from: DefId,
        member: MemberId,
    },
    BuiltIn,
}

/// What a pin member says beside its type.
#[derive(Debug, Clone, PartialEq)]
pub struct PinFacts {
    /// The declared kind, a default (12 2.2); `None` for a `Pin` written with no kind.
    pub kind: Option<PinKind>,
    pub may_float: bool,
    pub must_join: bool,
    pub abs_min: Option<ConstRange>,
    pub abs_max: Option<ConstRange>,
    /// The pin the absolute limits are against.
    pub from: Option<Place>,
}

/// The raw DC terminals of a definition: the first two operands of a `dc` statement, by the
/// element's order of operands (open question 3), as places from the block of `from`.
#[derive(Debug, Clone, PartialEq)]
pub struct DcTerminals {
    /// The definition whose `dc` statement it is: this one, or a generic it provides.
    pub from: DefId,
    pub element: DcElement,
    /// One for `source(rail: ...)`, two for every other element. An operand that does not
    /// resolve is left out (its error is the DC statement's).
    pub terminals: Vec<Place>,
    pub at: At,
}

/// A statement `if` or `match` of a definition. `members::run` numbers them in the order they
/// are written, outer before inner, everywhere in the body; `members::branch_at` finds one by
/// the span of its statement.
#[derive(Debug, Clone)]
pub struct Branch {
    /// The arm it is inside, when it is nested.
    pub parent: Option<Arm>,
    pub at: At,
}

/// One arm of a [`Branch`]: for an `if`, 0 is `then` and 1 the `else`; for a `match`, the
/// arm's index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Arm {
    pub branch: BranchId,
    pub arm: u32,
}

impl Arm {
    /// The `arm`th arm of a branch.
    pub fn new(branch: BranchId, arm: usize) -> Arm {
        Arm {
            branch,
            arm: arm as u32,
        }
    }
}

/// A name bound by a `for`, an aggregate or a function's parameter.
#[derive(Debug, Clone)]
pub struct Binder {
    pub name: String,
    pub ty: Ty,
    pub at: At,
    pub kind: BinderKind,
}

/// What binds a [`Binder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinderKind {
    /// `fn f(a: Resistance)`
    Parameter,
    /// `for c in .caps { }`
    For,
    /// `sum(c in .caps: c.capacitance)`, and the unnamed binder of `count(S)`.
    Aggregate,
}

impl BinderKind {
    /// What binds it, in a sentence: ``the `for` ``, `the aggregate`, `the parameter`.
    pub fn words(self) -> &'static str {
        match self {
            BinderKind::Parameter => "the parameter",
            BinderKind::For => "the `for`",
            BinderKind::Aggregate => "the aggregate",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Enums and functions
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Enum {
    pub name: String,
    /// `None` for a built-in enum (`AssemblyMode`, `PinKind`, `PartKind`).
    pub module: Option<ModuleId>,
    pub at: At,
    pub doc: Option<String>,
    pub fields: Vec<EnumField>,
    pub variants: Vec<Variant>,
}

impl Enum {
    pub fn variant_named(&self, name: &str) -> Option<VariantId> {
        self.variants
            .iter()
            .position(|v| v.name == name)
            .map(VariantId::new)
    }
}

/// `.temp_min: Temperature`
#[derive(Debug, Clone)]
pub struct EnumField {
    pub name: String,
    pub ty: Ty,
    pub at: At,
    pub doc: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Variant {
    pub name: String,
    pub at: At,
    /// On a variant with data, its source (page 03).
    pub doc: Option<String>,
    /// The value of each field, by the field's index; `None` where it is not given.
    pub values: Vec<Option<Value>>,
}

/// `fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)`
#[derive(Debug, Clone)]
pub struct Function {
    pub name: String,
    pub module: ModuleId,
    pub at: At,
    pub doc: Option<String>,
    /// The parameters: binder `i` is parameter `i`.
    pub binders: Vec<Binder>,
    pub ret: Ty,
    pub body: Option<TExpr>,
}

// ---------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Quantity(QTy),
    Bool,
    Text,
    Enum(EnumId),
    /// `{SimClass}`
    EnumSet(EnumId),
    Pin,
    /// `.pin`'s value: a pin of that part (07b 7.2).
    PartPin(DefId),
    Inst {
        def: DefId,
        args: Vec<Ty>,
    },
    /// A type parameter of the definition the type is written in.
    Param(ParamId),
    Group {
        elem: Box<Ty>,
        count: Count,
    },
    Set(Box<Ty>),
    Curve {
        y: Box<Ty>,
        x: QTy,
    },
    Optional(Box<Ty>),
    /// A type that did not resolve: it silences every message that follows from it.
    Error,
}

impl Ty {
    /// Whether it is one pin: a `Pin`, or a part's pin (`.pin`'s value).
    pub fn is_pin(&self) -> bool {
        matches!(self, Ty::Pin | Ty::PartPin(_))
    }

    /// Whether it holds pins only: a pin, or a group or an optional of them.
    pub fn holds_pins(&self) -> bool {
        match self {
            Ty::Group { elem, .. } | Ty::Optional(elem) => elem.holds_pins(),
            t => t.is_pin(),
        }
    }

    /// Whether it is one value: a quantity, a `Bool`, a text, a variant, a set of variants or
    /// a curve. [`Ty::Error`] is one, so that it silences what follows.
    pub fn is_value(&self) -> bool {
        matches!(
            self,
            Ty::Quantity(_)
                | Ty::Bool
                | Ty::Text
                | Ty::Enum(_)
                | Ty::EnumSet(_)
                | Ty::Curve { .. }
                | Ty::Error
        )
    }

    /// Whether it holds values only: a value, or a set, a group or an optional of them.
    pub fn holds_values(&self) -> bool {
        match self {
            Ty::Set(e) | Ty::Optional(e) | Ty::Group { elem: e, .. } => e.holds_values(),
            t => t.is_value(),
        }
    }
}

/// A group's count.
#[derive(Debug, Clone, PartialEq)]
pub enum Count {
    Fixed(u32),
    Range {
        lo: u32,
        hi: Option<u32>,
    },
    /// `.width x Pin`
    Member(Box<Place>),
}

// ---------------------------------------------------------------------------------------------
// Statements
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// The block's self is the new member.
    Decl {
        member: MemberId,
        block: Vec<Stmt>,
    },
    Relation(Relation),
    Join(Join),
    Chain(Chain),
    /// An index into the definition's `checks`.
    Check(usize),
    Accept(Accept),
    If {
        cond: TExpr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
        branch: BranchId,
    },
    Match {
        scrutinee: TExpr,
        arms: Vec<(Vec<VariantId>, Vec<Stmt>)>,
        branch: BranchId,
    },
    For {
        binder: BinderId,
        set: TExpr,
        body: Vec<Stmt>,
    },
    Unused(Vec<Place>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub left: TExpr,
    pub op: RelOp,
    pub right: TExpr,
    pub at: At,
    /// The source text, for messages.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Join {
    pub left: Place,
    pub right: Place,
    /// The pin pairs the checker computed: by name, by the map, less `except`.
    pub pairs: Vec<(Place, Place)>,
    /// Two interfaces of one kind, joined whole.
    pub whole: bool,
    /// The interfaces joined whole, at every depth: the join itself when it is whole, each
    /// pair of same-kind interfaces a join by name met, and every interface inside those
    /// (less `own` members and all in them, 05 4.2.2). Their shared values are one (05 4.2.2),
    /// and `ends` follows them (10 4.3.5). A group of interfaces joined to a group stays in
    /// `pairs`, as one pair.
    pub interfaces: Vec<(Place, Place)>,
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub links: Vec<Link>,
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    Pin(Place),
    Part(Place),
    Group(Place),
    /// A group written in the chain with no name: the member the checker declared for it.
    Inline(MemberId),
}

// ---------------------------------------------------------------------------------------------
// Places and expressions
// ---------------------------------------------------------------------------------------------

/// A resolved path: where it starts, and each step.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub base: Base,
    pub steps: Vec<Step>,
    pub ty: Ty,
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Base {
    /// The block the path is written in.
    Block,
    /// An enclosing block, this many out.
    Outer(u8),
    Binder(BinderId),
    /// A value's member: `board(T).x`, a question's answer.
    Value(Box<TExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A member of a definition.
    Member(DefId, MemberId),
    /// A field of an enum's value (page 03), by the field's index: `.dielectric.temp_min`.
    Field(EnumId, usize),
    Index(TExpr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TExpr {
    pub kind: TExprKind,
    pub ty: Ty,
    pub at: At,
}

impl TExpr {
    /// An expression that did not type, of [`Ty::Error`].
    pub fn error(at: At) -> TExpr {
        TExpr {
            kind: TExprKind::Error,
            ty: Ty::Error,
            at,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TExprKind {
    Const(Value),
    Place(Place),
    Neg(Box<TExpr>),
    Not(Box<TExpr>),
    Bin(BinOp, Box<TExpr>, Box<TExpr>),
    Range(Option<Box<TExpr>>, Option<Box<TExpr>>),
    Tolerance(Box<TExpr>, Box<TExpr>),
    Else(Box<TExpr>, Box<TExpr>),
    Given(Place),
    Math(MathFn, Vec<TExpr>),
    Question(Question, Vec<QArg>),
    Aggregate {
        kind: AggKind,
        binder: BinderId,
        set: Box<TExpr>,
        filter: Option<Box<TExpr>>,
        body: Box<TExpr>,
    },
    Curve(CurveKind, Vec<(TExpr, TExpr)>),
    CurveRead(Box<TExpr>, Box<TExpr>),
    If(Box<TExpr>, Box<TExpr>, Box<TExpr>),
    Match(Box<TExpr>, Vec<(Vec<VariantId>, TExpr)>),
    Set(Vec<TExpr>),
    Call(FnId, Vec<TExpr>),
    /// A text with `{expr}` parts (`.label ?= "{.capacitance}"`), as `text.rs` types it. A
    /// text with none is a `Const`.
    Template(Template),
    /// An expression that did not parse or type; its error is reported.
    Error,
}

/// The built-in functions of page 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MathFn {
    Min,
    Max,
    Nominal,
    Abs,
    Sqrt,
    Ln,
    Exp,
}

/// The circuit questions of pages 10 and 14.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Question {
    Connected,
    Voltage,
    PartsOn,
    Ends,
    ChainStart,
    Upstream,
    Board,
    Used,
    UpAt,
    TimeAt,
}

impl Question {
    /// Every question, in the order the pages give them.
    pub const ALL: [Question; 10] = [
        Question::Connected,
        Question::Voltage,
        Question::PartsOn,
        Question::Ends,
        Question::ChainStart,
        Question::Upstream,
        Question::Board,
        Question::Used,
        Question::UpAt,
        Question::TimeAt,
    ];

    /// How the source names it.
    pub fn name(self) -> &'static str {
        match self {
            Question::Connected => "connected",
            Question::Voltage => "voltage",
            Question::PartsOn => "parts_on",
            Question::Ends => "ends",
            Question::ChainStart => "chain_start",
            Question::Upstream => "upstream",
            Question::Board => "board",
            Question::Used => "used",
            Question::UpAt => "up_at",
            Question::TimeAt => "time_at",
        }
    }

    /// The question the source names `name`.
    pub fn named(name: &str) -> Option<Question> {
        Question::ALL.into_iter().find(|q| q.name() == name)
    }
}

/// An argument of a question: a value or a type (`parts_on(.a, Capacitor)`).
#[derive(Debug, Clone, PartialEq)]
pub enum QArg {
    Expr(TExpr),
    Type(Ty),
}

/// The aggregates of page 10.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AggKind {
    Count,
    Sum,
    Min,
    Max,
    Any,
    All,
}

/// A constant.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Range(ConstRange),
    Bool(bool),
    Text(String),
    Variant(EnumId, VariantId),
    Variants(EnumId, BTreeSet<VariantId>),
    Curve(CurveKind, Vec<(ConstRange, ConstRange)>),
}
