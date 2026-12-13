//! Checks a parsed netsmith file: resolves imports and names, turns literals into
//! quantities, checks dimensions, and builds a model for the solver.

mod alternates;
mod assign;
mod attrs;
mod bus_request;
mod buses;
mod busnets;
mod by_name;
mod checker;
mod connect;
mod dc;
mod defaults;
mod diag;
pub mod environment;
mod faults;
mod isolation;
mod keep_apart;
mod layout;
mod lines;
mod load_switch;
mod loader;
mod loads;
mod lower;
mod mate;
mod model;
mod module_physical;
mod optional;
mod pad_setting;
mod pads;
mod params;
mod periph_join;
mod pinedit;
mod pinfile;
mod pinout;
mod pins;
mod polygon;
mod providers;
mod rf;
mod row;
mod scenario;
mod sequence;
mod shared;
mod soft_margin;
mod stack;
mod support;
mod tuning;
mod unused;
mod variants;

pub use assign::{BusLine, PartSpace, PinsOutcome, RootPins, SpaceRequest, Unserved};
pub use attrs::{Marks, MemberRole, SERIES_NAMES};
pub use busnets::{
    BusEnds, BusGroup, bidirectional_rows, bus_beside, bus_groups, joined_without_role,
    unstated_roles,
};
pub use checker::physical_file_name;
pub use diag::{Diagnostic, Source, SourceId, Sources};
pub use faults::{pin_faults, pin_faults_solved};
pub use load_switch::EnableOff;
pub use loader::Loader;
pub use loads::{LoadGroup, worst_of};
pub use lower::closest;
pub use mate::MateKind;
pub use model::{
    Alternate, Balance, Bank, Bookmark, BusAssignment, BusRequest, Catalog, Chain, ChainPin,
    Checkpoint, Contact, ContactSide, DcElement, DcKind, DefaultFrom, DefaultNote, Direction,
    Domain, Draw, EnumId, EnumInfo, EventKind, Field, FieldId, FieldKind, GenericUse, GroundGroup,
    GroundNet, GuidelineRule, InstId, InstKind, Instance, JoinedByName, KeepApart, LayoutGuideline,
    LevelTest, Mate, MateLink, Member, Model, NearSelect, Need, Net, NetRoute, OptionalMark,
    OrderCode, OutlinePolygon, PadContact, PartRules, PartVariants, Peripheral, PeripheralBus,
    PeripheralFunction, PinAssignment, PinDistance, PinKind, PinRequest, PinRow, PinTable, Pinout,
    PolygonCorner, Provider, RExpr, RangeEnd, Relation, Requirement, Role, RowLimit, Scenario,
    ScenarioPath, SequenceEvent, SequenceOrder, SharedMember, SharedRes, Snapshot, SoftMargin,
    SupplyRow, SupplySteps, Tie, Unused, VoltageSteps, Written,
};
pub use pinedit::edit_entry;
pub use pinfile::{BusEntry, EntrySource, PinEntry, PinFile, PinFileError};
pub use providers::generic_is_part_shaped;

use std::collections::BTreeMap;

use checker::Checker;
use netsmith_lang::ast::DefKind;

/// Which provider stands for each use of a generic (ADR 0068): the name of a board or system
/// and, under it, the path of a use (`rf`, `main.reg`) with the id of the provider
/// (`src::rf::AcmeMicroCoax`, a [`Provider::id`]). A use that is not named takes the first
/// provider. A `BTreeMap`, so that nothing depends on a hash order.
pub type Assignment = BTreeMap<String, BTreeMap<String, String>>;

/// One elaborated `board`.
#[derive(Debug, Clone)]
pub struct Board {
    pub name: String,
    pub model: Model,
}

/// One `system`: several boards and the joins between their ports, in one model. The
/// boards keep their own nets (a net never crosses boards); the joins equate the values of
/// ports and balance their currents.
#[derive(Debug, Clone)]
pub struct System {
    pub name: String,
    pub model: Model,
    /// The boards, in the order the system declares them.
    pub boards: Vec<SystemBoard>,
}

/// A board as a member of a system: `.main: PowerBoard`.
#[derive(Debug, Clone)]
pub struct SystemBoard {
    /// The member name in the system (`main`).
    pub name: String,
    /// The board definition it was made from (`PowerBoard`).
    pub type_name: String,
    pub inst: InstId,
}

/// One `panel`: the board it repeats and the panel rules of its fabricator, in one model.
/// The board is not narrowed or joined to anything: a panel repeats it as it is.
#[derive(Debug, Clone)]
pub struct Panel {
    pub name: String,
    pub model: Model,
    /// The board definition it repeats (`.cell: Sensor` gives `Sensor`), if the panel names
    /// one.
    pub cell: Option<String>,
}

pub struct Checked {
    pub boards: Vec<Board>,
    pub systems: Vec<System>,
    pub panels: Vec<Panel>,
    pub diagnostics: Vec<Diagnostic>,
    /// The diagnostics that are parse errors (they are also in `diagnostics`).
    pub syntax: Vec<Diagnostic>,
    pub sources: Sources,
    /// What the run decided about the pin file beside the source (ADR 0101).
    pub pins: PinsOutcome,
}

impl Checked {
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub fn board(&self, name: &str) -> Option<&Board> {
        self.boards.iter().find(|b| b.name == name)
    }

    pub fn system(&self, name: &str) -> Option<&System> {
        self.systems.iter().find(|s| s.name == name)
    }

    /// The boards that are not part of any system. A board that a system places is made
    /// as that system's, with the values its joins give it, not on its own.
    pub fn standalone_boards(&self) -> impl Iterator<Item = &Board> {
        self.boards.iter().filter(|b| {
            !self
                .systems
                .iter()
                .any(|s| s.boards.iter().any(|m| m.type_name == b.name))
        })
    }

    /// Every diagnostic, formatted with its source line.
    pub fn render(&self) -> String {
        self.diagnostics
            .iter()
            .map(|d| d.render(&self.sources))
            .collect()
    }
}

/// Check one source file. Every definition in it is elaborated: boards become
/// [`Board`]s, and parts, interfaces and modules are checked on their own so mistakes
/// in an unused definition still show up.
pub fn check(name: &str, text: &str, loader: &Loader) -> Checked {
    check_with(name, text, loader, &Assignment::new())
}

/// [`check`], with the providers of the generics' uses chosen by `assignment` (ADR 0068).
/// Where it names none, the first provider in scope is used.
pub fn check_with(name: &str, text: &str, loader: &Loader, assignment: &Assignment) -> Checked {
    check_inner(name, text, loader, assignment, None)
}

/// [`check_with`] for one definition of the file only: what a trial of a provider needs,
/// which has no use for the others.
pub fn check_one(
    name: &str,
    text: &str,
    loader: &Loader,
    assignment: &Assignment,
    only: &str,
) -> Checked {
    check_inner(name, text, loader, assignment, Some(only))
}

/// [`check_one`] of the board `board` with alternates fitted (issue 1312): `fitted` maps the
/// path of a member (`u`, `radio.u`) to which of its `alternate` statements stands in its place
/// ([`Alternate::index`]).
pub fn check_fitted(
    name: &str,
    text: &str,
    loader: &Loader,
    assignment: &Assignment,
    board: &str,
    fitted: &BTreeMap<String, usize>,
) -> Checked {
    check_inner_fitted(name, text, loader, assignment, Some(board), fitted)
}

fn check_inner(
    name: &str,
    text: &str,
    loader: &Loader,
    assignment: &Assignment,
    only: Option<&str>,
) -> Checked {
    check_inner_fitted(name, text, loader, assignment, only, &BTreeMap::new())
}

fn check_inner_fitted(
    name: &str,
    text: &str,
    loader: &Loader,
    assignment: &Assignment,
    only: Option<&str>,
    fitted: &BTreeMap<String, usize>,
) -> Checked {
    let mut checker = Checker::new(loader);
    checker.fitted = fitted.clone();
    let root = checker.add_root(name, text);
    let mut boards = Vec::new();
    let mut systems = Vec::new();
    let mut panels = Vec::new();
    for (index, def) in checker.module_defs(root).iter().enumerate() {
        netsmith_core::job::checkpoint();
        // An enum is a type, not a thing to build: it has nothing to elaborate.
        if def.kind == DefKind::Enum {
            continue;
        }
        if only.is_some_and(|only| def.name.name != only) {
            continue;
        }
        let mut model = checker.elaborate(root, index, assignment.get(&def.name.name));
        if matches!(def.kind, DefKind::Board | DefKind::System) {
            let (faults, conflicts) = faults::pin_faults_and_conflicts(&model);
            checker.extend(faults);
            for (insts, d) in conflicts {
                model.add_provider_conflict(&insts, d);
            }
        }
        match def.kind {
            DefKind::Board => boards.push(Board {
                name: def.name.name.clone(),
                model,
            }),
            DefKind::System => {
                let members = model
                    .instance(model.root)
                    .children
                    .iter()
                    .filter_map(|(name, m)| match m {
                        Member::Inst(inst) if model.instance(*inst).kind == InstKind::Board => {
                            Some(SystemBoard {
                                name: name.clone(),
                                type_name: model.instance(*inst).type_name.clone(),
                                inst: *inst,
                            })
                        }
                        _ => None,
                    })
                    .collect();
                systems.push(System {
                    name: def.name.name.clone(),
                    model,
                    boards: members,
                });
            }
            DefKind::Panel => {
                let cell = model
                    .instance(model.root)
                    .children
                    .iter()
                    .find_map(|(_, m)| match m {
                        Member::Inst(inst) if model.instance(*inst).kind == InstKind::Board => {
                            Some(model.instance(*inst).type_name.clone())
                        }
                        _ => None,
                    });
                panels.push(Panel {
                    name: def.name.name.clone(),
                    model,
                    cell,
                });
            }
            _ => {}
        }
    }
    let pins = checker.finish_pins(only.is_none());
    let (diagnostics, syntax, sources) = checker.into_diagnostics();
    Checked {
        boards,
        systems,
        panels,
        diagnostics,
        syntax,
        sources,
        pins,
    }
}
