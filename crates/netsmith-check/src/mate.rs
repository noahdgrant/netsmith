//! Connector mating in a system (ADR 0040).
//!
//! `~` between the `.mating` of two connectors says that the connectors are mated: contact N
//! of one meets contact N of the other. The system names no pins and no nets. After the nets
//! of every board are known, [`Checker::analyse_mates`] reads what each board has behind each
//! contact (its role), checks that the two sides can meet, derives the port joins the mate
//! stands for, finds the grounds it joins and adds the requirement that a contact carries the
//! current through it.
//!
//! # Why a mate derives the signals, and what was weighed (ADR 0040, user decisions of 2026-11-02)
//!
//! Each board of a kit is a stand-alone PCB with its own ground net (five boards, five `GND`
//! nets: ADR 0005 keeps them apart). A carrier has sockets, plug-in boards have matching pin
//! headers, and they touch only through them. The checker should know that the connectors really
//! mate, that the grounds are really joined with enough current rating, and the system should name
//! no pin and no net (ADR 0005, ADR 0010).
//!
//! **Decision.** When a system joins two connectors with `~` of their `.mating`, the signals the
//! mate carries are derived, and an explicit port join for those same signals is refused (one
//! correct way, ADR 0001), with the pins named: `already joined by the mate of ... at contacts
//! ...; remove this one`. A port join stays the way to join ports that no connector carries (a
//! soldered lead, a pad). The rule is "any pin of the two ports is carried by a mate", so a port
//! with only its ground on a mate is refused too. Two ports of one board on the same contacts are
//! ambiguous and refused with the message to give the board one port for that net. This was a
//! breaking change of `examples/two_boards.nsm`, acceptable under ADR 0001.
//!
//! **Rejected** (the options weighed, all against the rules "one correct way, only a board names
//! nets, encapsulation"): the mate stated as well as the port `~`, checked to agree (two
//! statements for one fact, so a third rule would say which wins); pin by pin in the system
//! (`.carrier.slot_a.p3 ~ .sensor.j1.p3`: the system would name pins, which is a net by another
//! name, ten lines per connector); a `harness` or `connection` definition with an explicit pin map
//! (the general answer for adapters, cables that swap order and wire to board; heavier than the kit
//! needs, and the mate is its N-to-N special case, so it can come later without replacing the
//! mate). **The reach rule:** a system reaches the `.mating` of a connector of a board, never its
//! pins and never any other part: the connector's declared interface, ADR 0004's rule applied to
//! a part. A connector inside a module is named by its path through the modules
//! (`.carrier.bay.sock.mating`, issue #1325), and the system reaches nothing else of a module. Rejected: the board declares a port `.deck: Mating` and ties it
//! to the connector, which changes no rule but costs two lines per connector and a second
//! description of the connector that can disagree with the part.
//!
//! **What is built.** `std::parts::connector::Mating` (kind, gender, pitch, rows, positions,
//! `pin_current`, `keyed`) is a `.mating` member of every header and socket. Pitch, gender and count
//! are always true of a part, so the library states them (ADR 0002); the pin current depends on the
//! maker, so it is a column of the `header` catalog (`data/jlcpcb/catalog/header.csv`: 1x2, 1x4,
//! 1x8 and 1x10 headers and sockets, 3 A a contact from JXTCONN and Hanxia datasheets read on
//! 2026-11-02, sources in `data/jlcpcb/README.md`), the 2x3 and 2x5 headers (JXTCONN, 3 A, read
//! 2026-11-15) and the 2x10 header (Hanxia, 3 A, read 2026-11-16). A connector with no row is
//! unrated and the check of the current through it is listed as not evaluated. A
//! catalog row's label is the KiCad symbol's name, so the value field of a schematic reads as
//! before, and headers and sockets carry an LCSC number though they are hand-soldered. Contact N is
//! pin `pN`; a header and its socket number alike. This is a library convention and not a field.
//!
//! **What is checked**, each reported at the `~` with the nets and pins of both sides: kind (one of
//! [`MateKind`], the same on both sides), gender (header with socket, or a soldered kind's module
//! with its host; two headers or two sockets do not mate),
//! positions, rows, pitch. A 1x8 header in a 1x10 socket mates physically, but which eight
//! contacts is a statement someone must make: a partial mate (below). Per contact, ground against power or a
//! signal is a short, two outputs are refused, an input no board drives is refused (an open or
//! passive contact facing an input too), two power contacts have their voltages equated as `~` of
//! rails does, and the currents are balanced as in ADR 0010 (the existing machinery,
//! `Checker::connect_interfaces` and `balance_joins`). Direction is by pin kind only. A mate that
//! carries power or a signal with no contact that is ground on both boards is an error. A
//! connector is in one mate (a stack-through one in two, `stack.rs`), and the two connectors of a
//! mate are on different boards.
//! Voltage disagreement reads like the existing propagation message, with both connectors named.
//! A signal line can go through several mates (a carrier with nothing of its own on a net passes
//! it from one card to another, issue #1426): every mate is read first, the signal contacts join
//! the nets into lines ([`Lines`]), and an input is refused only when nothing on its whole line
//! drives it. Two drivers that only a board between them joins are refused once, at the first
//! mate on the line. A driver, or a rail, that a contact's net reaches through series parts on
//! its board (parts with a `bridge`, a resistor in a `~>` chain) drives the contact, as a passive
//! pin does on one board (issue #1440); the solver's levels check then judges the level across
//! the mate.
//!
//! **A partial mate** (issue #792, the direction ADR 0040 recommends). `.contacts` of a
//! connector's `.mating` (a `Number`, narrowed to a range `first..last` of its contact numbers)
//! says which of its contacts a mate joins; unset is every contact. The system states it beside
//! the mate (`.carrier.slot.mating.contacts &= 3..10`). Contact k of the mate is the k-th of each
//! side's subset ([`Window`]), so the two subsets have as many contacts, and every check above
//! reads only them; the contacts outside stay free and meet nothing. The model keeps where each
//! side's subset starts ([`Mate::a_first`], `b_first`), so the buses and the system scene pair
//! the right pins and pads. A subset is a range and not a list, because the contacts of one row
//! that a smaller connector covers are neighbours. Where in the socket the header goes on the
//! bench is not checked: a 1x8 header fits three places in a 1x10 socket.
//!
//! **Grounds.** Each board keeps its ground net. [`Model::ground_groups`] lists the nets joined by
//! contacts that are ground on both sides (union-find over board and net name), with how many
//! contacts each mate gives, and the editor's System view shows them (`carrier.GND + sensor.GND`).
//! An isolated ground (a barrier that must not join grounds, issue #793) is the `.isolated` of a
//! rail, and the mates must not join it to another ground of its board: `isolation.rs`.
//!
//! **The current in the contacts.** For each rail pair a mate joins and each connector with a
//! `pin_current`, two relations (the current and its negative): `contacts * pin_current >=
//! current`, where `contacts` is the number of contacts that carry the rail's `pos`, and for the
//! ground the sum of the currents of every rail that returns through those contacts against the
//! ground contacts. The current is that of the port joined to fewer others, so a card's own draw
//! is checked and not the whole of a carrier's supply that its other cards share. A connector with
//! a catalog row is picked so that it satisfies them, and the solver's message names the
//! relation (`no header candidate satisfies carrier.slot: ... (1 * carrier.slot.mating.pin_current)
//! must always be at least carrier.cards.current, but 3A is not always above 0A..4A`). Contacts
//! of a multi-pin connector are rated by manufacturers with all contacts loaded, so N contacts
//! carry `N x pin_current`; a derating column is added only if a datasheet gives one. A line of a
//! stack is judged between each two neighbouring boards instead (`stack.rs`).
//!
//! **Turned end for end.** The pairing of contact N with contact `positions + 1 - N` is checked
//! the same way; when it also works, neither connector is keyed (`.mating.keyed`, unset is
//! `"none"`) and some pair of nets would swap places, the board of the first connector gets a
//! guideline finding (`mating`), a `warning:` line, an error with `--strict`. A pinout that reads
//! the same turned round is not reported, because nothing would change. The checker cannot see
//! the PCB; the system scene looks for pin 1 on the pads of every mate that neither connector
//! keys (`pin1_unmarked`, `netsmith-3d`'s `system.rs`, issue #795).
//!
//! **Not built** (issues #16 and #62): edge connectors and the plug-in's `card_thickness` check;
//! flat cables and wire to board (they need a cable or harness definition); a rating of an
//! isolation barrier; side, `.mount` and `.mated_height` (they need the layout file and part
//! heights); derating of several loaded contacts (no datasheet read gives one).
//! Messages are one line each (the multi-line form would need a notes field on diagnostics).
//!
//! Pin ratings are sourced by series from public datasheets, starting with the one series the
//! kit uses, and the rating check is "not evaluated" for a connector with no row.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use netsmith_lang::Span;
use netsmith_lang::ast::{BinOp, CmpOp};
use netsmith_quantity::{Dimension, Quantity};

use crate::checker::Checker;
use crate::model::{
    Contact, ContactSide, Domain, FieldId, GroundGroup, GroundNet, InstId, InstKind, Mate,
    MateDecl, Member, Model, Net, PinKind, RExpr, Relation, Role,
};
use crate::stack::{Nodes, STACK_THROUGH};

/// The kinds of mate (`.mating.kind`, issue #1320). Every kind joins contact N to contact N and
/// has the same checks contact by contact; they differ in the genders that meet and in the seat.
///
/// - `pin_header`: a header in a socket. Each states its seat (`.mating.seat`), which the
///   catalog row gives.
/// - `soldered_pin`: pins soldered in another board's plated holes; `castellated`: a board's
///   edge half-holes soldered to the lands of another; `land_grid`: a module's lands soldered
///   to a land pattern, a surface joint. The three are soldered: a `module` (the board with the
///   pins, castellations or lands) on a `host` (the board with the holes or the land pattern),
///   face to face, so the seat of each side is 0 mm and a seat stated otherwise is refused
///   (`netsmith_design::system_mates`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MateKind {
    PinHeader,
    SolderedPin,
    Castellated,
    LandGrid,
}

impl MateKind {
    /// Every kind, in the order a message lists them.
    pub const ALL: [MateKind; 4] = [
        MateKind::PinHeader,
        MateKind::SolderedPin,
        MateKind::Castellated,
        MateKind::LandGrid,
    ];

    /// The kind a `.mating.kind` names, `None` for a name that is none.
    pub fn of(name: &str) -> Option<MateKind> {
        MateKind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// How `.mating.kind` spells it.
    pub fn name(self) -> &'static str {
        match self {
            MateKind::PinHeader => "pin_header",
            MateKind::SolderedPin => "soldered_pin",
            MateKind::Castellated => "castellated",
            MateKind::LandGrid => "land_grid",
        }
    }

    /// The two genders of the kind: a connector of one meets a connector of the other.
    pub fn genders(self) -> [&'static str; 2] {
        if self.soldered() {
            ["module", "host"]
        } else {
            ["header", "socket"]
        }
    }

    /// Whether the joint is soldered, face to face: its seats are 0 mm, and each connector
    /// sits in or on the other's board.
    pub fn soldered(self) -> bool {
        self != MateKind::PinHeader
    }
}

/// What the board behind one contact has on its net: the role, and the pins that say it.
#[derive(Clone)]
pub(crate) struct Side {
    pub(crate) pin: InstId,
    pub(crate) role: Role,
    pub(crate) net: Option<String>,
    /// The root of the net in the union-find, to see which contacts share one.
    pub(crate) root: Option<usize>,
    outputs: Vec<InstId>,
    inputs: Vec<InstId>,
    bidirectional: Vec<InstId>,
    tri_state: Vec<InstId>,
    open_drain: Vec<InstId>,
    /// The drivers the net reaches through series parts on its board (issue #1440): a pin
    /// that drives, or a rail's `pos` or `neg` (a pull resistor), on a net that a part with a
    /// `bridge` joins to this one, step by step. They drive the line for the rule of an input
    /// that nothing drives, as a passive pin does on one board, but take no part in the rules
    /// of two drivers, which the series part keeps apart.
    through: Vec<InstId>,
}

impl Side {
    fn drives(&self) -> bool {
        self.drives_here() || !self.through.is_empty()
    }

    /// Whether a pin on the contact's own net drives it.
    fn drives_here(&self) -> bool {
        !self.outputs.is_empty()
            || !self.bidirectional.is_empty()
            || !self.tri_state.is_empty()
            || !self.open_drain.is_empty()
    }

    /// Whether a pin on this side drives the line high and low (`output` or `tri_state`).
    fn pushes(&self) -> bool {
        !self.outputs.is_empty() || !self.tri_state.is_empty()
    }
}

/// The window of a mate's contacts and the two sides of each, once they are read.
type Read = (Window, Vec<(Side, Side)>);

/// One pin path of a port with the contacts of the mate it is on, on both boards.
type Carried = (String, Vec<usize>);

/// A net of a board, to find the nets that mated ground contacts join.
type BoardNet = (InstId, String);

/// Which contacts of the two connectors a mate joins: contact `k` of the mate (from 1) is pin
/// `p(a + k)` of the first connector and pin `p(b + k)` of the second. A mate of every contact
/// has `a` and `b` 0; a `.mating.contacts` subset moves them.
#[derive(Debug, Clone, Copy)]
struct Window {
    a: usize,
    b: usize,
    count: usize,
    /// Whether it is every contact of both connectors, as a mate with no subset is.
    every: bool,
}

impl Window {
    /// The window of a mate already read, from where its first contact is on each connector,
    /// to find the contacts a port is on (`every` is read only by the messages of a contact).
    fn of(mate: &Mate) -> Window {
        Window {
            a: mate.a_first.saturating_sub(1),
            b: mate.b_first.saturating_sub(1),
            count: mate.contacts.len(),
            every: false,
        }
    }

    /// Where contact 1 of the mate is on `part`, as an offset, when `part` is one of its two.
    fn offset(&self, decl: &MateDecl, part: InstId) -> usize {
        if part == decl.a { self.a } else { self.b }
    }
}

/// How two sides of a contact meet.
pub(crate) enum Meeting {
    Fine,
    /// The two cannot be joined: what is wrong, in words.
    Refused(String),
}

/// The lines that signal contacts make of the nets of the boards, through every mate of a system
/// (issue #1426). A net is named by its root in the checker's union-find, which is one root for
/// each net of each board; a contact that is power or ground on either side joins nothing. A
/// carrier that only passes a line from one card to another has its net on two mates, so the
/// card that drives the line and the card that reads it are on one line, though neither mate on
/// its own has both.
#[derive(Default)]
struct Lines {
    parent: HashMap<usize, usize>,
    /// What each net has on it, read from the first contact on it: the pins of a net are the
    /// same whichever contact reads them, but for the connector's own (which drive nothing).
    nets: BTreeMap<usize, Side>,
}

impl Lines {
    fn root(&self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(&x) {
            if p == x {
                break;
            }
            x = p;
        }
        x
    }

    /// Join the nets of each signal contact of one mate.
    fn add(&mut self, sides: &[(Side, Side)]) {
        for (a, b) in sides {
            if matches!(a.role, Role::Power | Role::Ground)
                || matches!(b.role, Role::Power | Role::Ground)
            {
                continue;
            }
            for s in [a, b] {
                if let Some(r) = s.root {
                    self.parent.entry(r).or_insert(r);
                    self.nets.entry(r).or_insert_with(|| s.clone());
                }
            }
            if let (Some(ra), Some(rb)) = (a.root, b.root) {
                let (ra, rb) = (self.root(ra), self.root(rb));
                if ra != rb {
                    self.parent.insert(ra, rb);
                }
            }
        }
    }

    /// The line a contact is on, as the root of its nets.
    fn line_of(&self, a: &Side, b: &Side) -> Option<usize> {
        a.root.or(b.root).map(|r| self.root(r))
    }

    /// The nets of one line, each once.
    fn members(&self, line: usize) -> Vec<&Side> {
        self.nets
            .iter()
            .filter(|&(&r, _)| self.root(r) == line)
            .map(|(_, s)| s)
            .collect()
    }

    /// When a contact has an input and nothing on the whole line drives it: how many nets the
    /// line joins, so the message can say whether it reaches past the two boards of the mate.
    fn undriven(&self, a: &Side, b: &Side) -> Option<usize> {
        if a.inputs.is_empty() && b.inputs.is_empty() {
            return None;
        }
        if matches!(a.role, Role::Power | Role::Ground)
            || matches!(b.role, Role::Power | Role::Ground)
        {
            return None;
        }
        let Some(line) = self.line_of(a, b) else {
            return (!a.drives() && !b.drives()).then_some(2);
        };
        let members = self.members(line);
        let driven = a.drives() || b.drives() || members.iter().any(|s| s.drives());
        (!driven).then_some(members.len().max(2))
    }
}

impl Checker<'_> {
    /// Whether an interface is the `.mating` of a connector part.
    pub(crate) fn is_mating(&self, iface: InstId) -> bool {
        let inst = self.model.instance(iface);
        inst.kind == InstKind::Interface
            && inst.type_name == "Mating"
            && inst
                .parent
                .is_some_and(|p| self.model.instance(p).kind == InstKind::Part)
    }

    /// `.carrier.slot_a.mating ~ .sensor.j1.mating`: record that two connectors are mated.
    /// Everything that needs the nets is checked later ([`Checker::analyse_mates`]).
    pub(crate) fn mate(
        &mut self,
        a: InstId,
        b: InstId,
        at_a: &netsmith_lang::ast::Path,
        at_b: &netsmith_lang::ast::Path,
    ) {
        if !(self.is_mating(a) && self.is_mating(b)) {
            let bad = if self.is_mating(a) { at_b } else { at_a };
            self.error(
                bad.span,
                format!(
                    "`{}` is not the `.mating` of a connector; a connector's `.mating` mates only with another connector's",
                    bad.to_source()
                ),
            );
            return;
        }
        let part = |m: InstId| self.model.instance(m).parent.expect("a mating has a part");
        let (pa, pb) = (part(a), part(b));
        let span = Span::new(at_a.span.start, at_b.span.end);
        if self.model.board_of(pa) == self.model.board_of(pb) {
            self.error(
                span,
                format!(
                    "`{}` and `{}` are on the same board; a system mates connectors of different boards",
                    at_a.to_source(),
                    at_b.to_source()
                ),
            );
            return;
        }
        let source = self.cur_source();
        self.model.mate_decls.push(MateDecl {
            a: pa,
            b: pb,
            source,
            span,
            a_at: at_a.span,
            b_at: at_b.span,
        });
    }

    // ---- reading a connector --------------------------------------------------------

    /// `.carrier.slot_a`: the path of a part from the system.
    pub(crate) fn shown(&self, part: InstId) -> String {
        format!("`.{}`", self.model.path_of(part))
    }

    pub(crate) fn text(&self, part: InstId, name: &str) -> Option<String> {
        let mating = self.model.mating_of(part)?;
        match self.model.member(mating, name)? {
            Member::Field(f) => match &self.model.field(f).domain {
                Domain::Text(t) => Some(t.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    fn quantity(&self, part: InstId, name: &str) -> Option<Quantity> {
        let mating = self.model.mating_of(part)?;
        match self.model.member(mating, name)? {
            Member::Field(f) => match &self.model.field(f).domain {
                Domain::Quantity(q) => Some(*q),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn field(&self, part: InstId, name: &str) -> Option<FieldId> {
        let mating = self.model.mating_of(part)?;
        match self.model.member(mating, name)? {
            Member::Field(f) => Some(f),
            _ => None,
        }
    }

    /// The number of contacts of a connector, if it states a whole number.
    fn count(&self, part: InstId, name: &str) -> Option<usize> {
        let q = self.quantity(part, name)?;
        (q.is_point() && q.mid() >= 0.0 && q.mid().fract() == 0.0).then(|| q.mid() as usize)
    }

    // ---- the analysis -----------------------------------------------------------------

    /// Read every mate against the nets of the boards, once the nets are known: the checks of
    /// the connectors, of the contacts, the ports joined by them, the grounds, and the
    /// current each contact carries. Then refuse the port joins the author wrote that a mate
    /// already makes.
    pub(crate) fn analyse_mates(&mut self) {
        let decls = self.admit_mates();
        // Every mate's contacts are read first, so that a line a board only passes from one mate
        // to another (a carrier between two cards) is judged as one line (issue #1426).
        let mut mates = Vec::new();
        let mut windows = Vec::new();
        let mut read = Vec::new();
        for decl in &decls {
            let (mate, contacts) = self.read_sides(decl);
            mates.push(mate);
            let (window, sides) = contacts.unzip();
            windows.push(window);
            read.push(sides);
        }
        // The lines of the stacks, whatever their roles (`stack.rs`).
        let nodes = self.nodes(&read);
        let stacked = self.stack_nodes(&decls, &read, &nodes);
        let refused_nodes = self.read_lines(&decls, &mut read, &nodes, &stacked);
        let mut lines = Lines::default();
        for sides in read.iter().flatten() {
            lines.add(sides);
        }
        let mut refused_lines = Vec::new();
        for (i, decl) in decls.iter().enumerate() {
            let Some(window) = windows[i] else {
                continue;
            };
            let Some(sides) = read[i].take() else {
                continue;
            };
            let refused = sides
                .iter()
                .filter_map(|(a, b)| a.root.or(b.root))
                .any(|r| refused_nodes.contains(&nodes.of(r)));
            read[i] = self.finish_mate(
                decl,
                &mut mates[i],
                window,
                sides,
                &lines,
                &mut refused_lines,
                refused,
            );
        }
        self.refuse_line_conflicts(&decls, &read, &lines, &refused_lines);
        self.equate_stack_rails(&read, &nodes, &stacked);
        self.join_stack_ports(&mut mates, &nodes, &stacked, &refused_nodes);
        // The current through a mate can be read only when every mate's ports are known: a port
        // joined to several is a hub, and what a mate carries is what the other side draws.
        let mut joins_of: HashMap<InstId, usize> = HashMap::new();
        for mate in &mates {
            for &(p, q) in &mate.ports {
                *joins_of.entry(p).or_default() += 1;
                *joins_of.entry(q).or_default() += 1;
            }
        }
        for ((decl, mate), sides) in decls.iter().zip(&mates).zip(&read) {
            let Some(sides) = sides else { continue };
            // The lines of a stack are judged where they are cut, below.
            let rest: Vec<(Side, Side)> = sides
                .iter()
                .filter(|(a, _)| a.root.is_none_or(|r| !stacked.contains(&nodes.of(r))))
                .cloned()
                .collect();
            self.require_current(decl, &rest, &mate.ports, &joins_of);
        }
        self.require_stack_current(&mates, &read, &nodes, &stacked);
        self.model.mates = mates;
        self.refuse_duplicate_joins(&nodes, &stacked);
        self.find_ground_groups();
    }

    pub(crate) fn fail(&mut self, decl: &MateDecl, message: String) {
        self.report(decl.source, decl.span, message);
    }

    /// The mate with the window of its contacts and the two sides of each, when the connectors
    /// mate and every contact has its pin.
    fn read_sides(&mut self, decl: &MateDecl) -> (Mate, Option<Read>) {
        let mut mate = Mate {
            a: decl.a,
            b: decl.b,
            source: decl.source,
            span: decl.span,
            contacts: Vec::new(),
            ports: Vec::new(),
            reversible: None,
            a_first: 1,
            b_first: 1,
        };
        let Some(window) = self.connectors_mate(decl) else {
            return (mate, None);
        };
        mate.a_first = window.a + 1;
        mate.b_first = window.b + 1;

        // Contact k of the mate is the k-th contact of each connector's subset: with no subset,
        // contact N of one is contact N of the other.
        let mut sides: Vec<(Side, Side)> = Vec::new();
        for k in 1..=window.count {
            let (Some(pa), Some(pb)) = (
                self.contact_pin(decl.a, window.a + k),
                self.contact_pin(decl.b, window.b + k),
            ) else {
                for part in [decl.a, decl.b] {
                    let n = window.offset(decl, part) + k;
                    if self.contact_pin(part, n).is_none() {
                        let message = format!(
                            "{} has no pin `p{n}`, so it has no contact {n}; a connector's contact N is its pin `pN`",
                            self.shown(part)
                        );
                        self.fail(decl, message);
                    }
                }
                return (mate, None);
            };
            sides.push((self.side(pa), self.side(pb)));
        }
        (mate, Some((window, sides)))
    }

    /// Judge each contact of a mate read by [`Checker::read_sides`], on its own and on the line
    /// it is part of through every mate, and derive what a sound mate joins. The two sides of
    /// each contact come back when the mate is sound enough to check the current of. `refused`
    /// says that a line of a stack that the mate is on was refused already.
    #[expect(
        clippy::too_many_arguments,
        reason = "one mate and what is known of the others"
    )]
    fn finish_mate(
        &mut self,
        decl: &MateDecl,
        mate: &mut Mate,
        window: Window,
        sides: Vec<(Side, Side)>,
        lines: &Lines,
        refused_lines: &mut Vec<usize>,
        refused: bool,
    ) -> Option<Vec<(Side, Side)>> {
        let mut clean = !refused;
        for (i, (a, b)) in sides.iter().enumerate() {
            let why = match self.meet(a, b) {
                Meeting::Refused(why) => Some(why),
                Meeting::Fine => lines.undriven(a, b).map(|nets| {
                    if nets > 2 {
                        "has an input and nothing that drives it on any board the line reaches through the mates".to_string()
                    } else {
                        "has an input and nothing that drives it on either board".to_string()
                    }
                }),
            };
            if let Some(why) = why {
                clean = false;
                refused_lines.extend(lines.line_of(a, b));
                let message = self.contact_message(decl, window, i + 1, a, b, &why);
                self.fail(decl, message);
            }
        }

        mate.contacts = sides
            .iter()
            .enumerate()
            .map(|(i, (a, b))| Contact {
                number: i + 1,
                a: ContactSide {
                    pin: a.pin,
                    role: a.role,
                    net: a.net.clone(),
                },
                b: ContactSide {
                    pin: b.pin,
                    role: b.role,
                    net: b.net.clone(),
                },
            })
            .collect();

        if clean {
            self.carries_ground(decl, &sides);
            mate.reversible = self.reversible(decl, &sides);
            // A stack's ports are joined over the whole stack (`join_stack_ports`).
            if !self.is_stack_mate(decl.a, decl.b) {
                mate.ports = self.derive_ports(decl, window, &sides);
                self.equate_unported_rails(decl, &sides, &mate.ports);
            }
        }
        clean.then_some(sides)
    }

    /// The pin of a connector for contact `n`.
    fn contact_pin(&self, part: InstId, n: usize) -> Option<InstId> {
        match self.model.member(part, &format!("p{n}"))? {
            Member::Inst(p) if self.model.instance(p).kind == InstKind::Pin => Some(p),
            _ => None,
        }
    }

    /// Which contacts of a connector its `.mating.contacts` says are mated, as the first and
    /// the last: every contact when nothing states it. A subset that is not a range of whole
    /// contact numbers of the connector is refused, with the field and its value.
    fn subset(&self, part: InstId, positions: usize) -> Result<(usize, usize), String> {
        let Some(field) = self.field(part, "contacts") else {
            return Ok((1, positions));
        };
        let q = match &self.model.field(field).domain {
            Domain::Quantity(q) => *q,
            _ => return Ok((1, positions)),
        };
        let whole = |x: f64| x.is_finite() && x.fract() == 0.0;
        if whole(q.lo()) && whole(q.hi()) && q.lo() >= 1.0 && q.hi() <= positions as f64 {
            return Ok((q.lo() as usize, q.hi() as usize));
        }
        Err(format!(
            "`.{}.mating.contacts` is {q}; it says which contacts of the connector are mated, a range of whole contact numbers from 1 to its {positions} positions, such as `1..{}`",
            self.model.path_of(part),
            positions.saturating_sub(1).max(1)
        ))
    }

    /// Whether the two connectors can mate at all: kind, gender, pitch, rows and positions,
    /// and the contacts of each that `.mating.contacts` says are mated. Reports what does not,
    /// and gives the contacts the mate joins when they do.
    fn connectors_mate(&mut self, decl: &MateDecl) -> Option<Window> {
        let (a, b) = (decl.a, decl.b);
        let mut ok = true;
        for part in [a, b] {
            for name in ["kind", "gender", "pitch", "rows", "positions"] {
                let said = match name {
                    "kind" | "gender" => self.text(part, name).is_some(),
                    "positions" | "rows" => self.count(part, name).is_some(),
                    _ => self.quantity(part, name).is_some(),
                };
                if !said {
                    let message = format!(
                        "{} (a `{}`) does not state its `.mating.{name}`, so what it mates with cannot be checked",
                        self.shown(part),
                        self.model.instance(part).type_name
                    );
                    self.fail(decl, message);
                    ok = false;
                }
            }
        }
        if !ok {
            return None;
        }
        let ty = |p: InstId| self.model.instance(p).type_name.clone();
        let (sa, sb) = (self.shown(a), self.shown(b));
        let (ka, kb) = (
            self.text(a, "kind").expect("checked"),
            self.text(b, "kind").expect("checked"),
        );
        if ka != kb {
            self.fail(
                decl,
                format!(
                    "{sa} is a `{ka}` connector and {sb} is a `{kb}` one; connectors of different kinds do not mate"
                ),
            );
            return None;
        }
        let Some(kind) = MateKind::of(&ka) else {
            self.fail(
                decl,
                format!(
                    "{sa} and {sb} are `{ka}` connectors, and the mate kinds are {}",
                    MateKind::ALL
                        .iter()
                        .map(|k| format!("`{}`", k.name()))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
            return None;
        };
        let (ga, gb) = (
            self.text(a, "gender").expect("checked"),
            self.text(b, "gender").expect("checked"),
        );
        let [one, other] = kind.genders();
        // A header joint may also be stack-through: a socket on one face and pins on the other.
        let through = |g: &str| !kind.soldered() && g == STACK_THROUGH;
        for (part, g) in [(a, &ga), (b, &gb)] {
            if g != one && g != other && !through(g) {
                let genders = if kind.soldered() {
                    format!("a `{one}` or a `{other}`")
                } else {
                    format!("a `{one}`, a `{other}` or a `{STACK_THROUGH}`")
                };
                let message = format!(
                    "{} has the gender `{g}`; a `{ka}` is {genders}",
                    self.shown(part)
                );
                self.fail(decl, message);
                return None;
            }
        }
        if ga == gb && !through(&ga) {
            self.fail(
                decl,
                format!(
                    "{sa} and {sb} are both {ga}s ({} and {}); a {ga} mates with a {}",
                    ty(a),
                    ty(b),
                    if ga == one { other } else { one }
                ),
            );
            return None;
        }
        let (pa, pb) = (self.count(a, "positions")?, self.count(b, "positions")?);
        let stated = |c: &Self, part: InstId| {
            c.field(part, "contacts")
                .is_some_and(|f| matches!(c.model.field(f).domain, Domain::Quantity(_)))
        };
        let (said_a, said_b) = (stated(self, a), stated(self, b));
        let ((fa, la), (fb, lb)) = match (self.subset(a, pa), self.subset(b, pb)) {
            (Ok(x), Ok(y)) => (x, y),
            (x, y) => {
                for message in [x.err(), y.err()].into_iter().flatten() {
                    self.fail(decl, message);
                }
                return None;
            }
        };
        let (na, nb) = (la + 1 - fa, lb + 1 - fb);
        if na != nb {
            let message = if !said_a && !said_b {
                let (larger, fewer) = if pa > pb { (a, pb) } else { (b, pa) };
                format!(
                    "{sa} ({}) has {pa} positions and {sb} ({}) has {pb}; a mate joins contact N to contact N, so both need the same number, or the larger one says which of its contacts are mated (`.{}.mating.contacts &= 1..{fewer}`)",
                    ty(a),
                    ty(b),
                    self.model.path_of(larger)
                )
            } else {
                let mated = |part: InstId, f: usize, l: usize, n: usize, positions: usize| {
                    if n == positions {
                        format!("{} all its {n} contacts", self.shown(part))
                    } else {
                        format!("{} {n} of its contacts ({f}..{l})", self.shown(part))
                    }
                };
                format!(
                    "the mate joins {} and {}; a mate joins its contacts one for one, so both sides need the same number (`.mating.contacts` says which contacts of a connector are mated)",
                    mated(a, fa, la, na, pa),
                    mated(b, fb, lb, nb, pb)
                )
            };
            self.fail(decl, message);
            return None;
        }
        let (ra, rb) = (self.count(a, "rows")?, self.count(b, "rows")?);
        if ra != rb {
            self.fail(
                decl,
                format!(
                    "{sa} ({}) has {ra} rows and {sb} ({}) has {rb}",
                    ty(a),
                    ty(b)
                ),
            );
            return None;
        }
        let (la, lb) = (
            self.quantity(a, "pitch").expect("checked"),
            self.quantity(b, "pitch").expect("checked"),
        );
        if la != lb {
            self.fail(
                decl,
                format!(
                    "{sa} ({}) has a pitch of {la} and {sb} ({}) has {lb}; they do not fit together",
                    ty(a),
                    ty(b)
                ),
            );
            return None;
        }
        Some(Window {
            a: fa - 1,
            b: fb - 1,
            count: na,
            every: na == pa && nb == pb,
        })
    }

    /// What is behind a contact: the net of the connector's pin in its board and what it is.
    fn side(&mut self, pin: InstId) -> Side {
        let part = self.model.owner_of(pin);
        let mut side = Side {
            pin,
            role: Role::Open,
            net: None,
            root: None,
            outputs: Vec::new(),
            inputs: Vec::new(),
            bidirectional: Vec::new(),
            tri_state: Vec::new(),
            open_drain: Vec::new(),
            through: Vec::new(),
        };
        side.root = Some(self.find(pin.0));
        let Some(net) = self.model.net_of(pin).cloned() else {
            return side;
        };
        side.net = Some(net.name.clone());
        let (mut pos, mut neg) = (false, false);
        for &p in &net.pins {
            if let Some(iface) = self.model.instance(p).parent
                && let Some((_, rpos, rneg)) = self.model.rail_of(iface)
            {
                pos |= p == rpos;
                neg |= p == rneg;
            }
            if net.terminals.contains(&p) && self.model.owner_of(p) != part {
                match self.model.pin_facts(p).map(|r| r.kind) {
                    Some(PinKind::Output) => side.outputs.push(p),
                    Some(PinKind::Input) => side.inputs.push(p),
                    Some(PinKind::Bidirectional) => side.bidirectional.push(p),
                    Some(PinKind::TriState) => side.tri_state.push(p),
                    Some(PinKind::OpenDrain) => side.open_drain.push(p),
                    _ => {}
                }
            }
        }
        side.role = if pos {
            Role::Power
        } else if neg {
            Role::Ground
        } else if side.drives_here() || !side.inputs.is_empty() {
            Role::Signal
        } else {
            Role::Open
        };
        if matches!(side.role, Role::Signal | Role::Open) && !side.drives_here() {
            side.through = self.through_series(&net, part);
        }
        side
    }

    /// The drivers a net reaches through series parts (parts with a `bridge`, such as a
    /// resistor in a `~>` chain) on its own board, leaving out the pins of `connector`: the
    /// pins that drive a net the bridges join to it, or a rail's `pos` or `neg` on one. A net
    /// that has a driver or a rail is where the walk stops (issue #1440).
    fn through_series(&self, start: &Net, connector: Option<InstId>) -> Vec<InstId> {
        let model = &self.model;
        let mut found = Vec::new();
        let mut seen: HashSet<String> = HashSet::from([start.name.clone()]);
        let mut queue = vec![start.clone()];
        while let Some(net) = queue.pop() {
            for &t in &net.terminals {
                let Some(owner) = model.owner_of(t).filter(|&o| Some(o) != connector) else {
                    continue;
                };
                let Some((a, b)) = model.instance(owner).bridge else {
                    continue;
                };
                let other = if t == a {
                    b
                } else if t == b {
                    a
                } else {
                    continue;
                };
                let Some(far) = model.net_of(other) else {
                    continue;
                };
                if !seen.insert(far.name.clone()) {
                    continue;
                }
                let mut stops = false;
                for &p in &far.pins {
                    if model.owner_of(p) == connector {
                        continue;
                    }
                    let rail = model
                        .instance(p)
                        .parent
                        .and_then(|i| model.rail_of(i))
                        .is_some_and(|(_, pos, neg)| p == pos || p == neg);
                    let drives = far.terminals.contains(&p)
                        && matches!(
                            model.pin_facts(p).map(|r| r.kind),
                            Some(
                                PinKind::Output
                                    | PinKind::Bidirectional
                                    | PinKind::TriState
                                    | PinKind::OpenDrain
                            )
                        );
                    if rail || drives {
                        found.push(p);
                        stops = true;
                    }
                }
                if !stops {
                    queue.push(far.clone());
                }
            }
        }
        found
    }

    /// Whether two sides can meet, and why not.
    pub(crate) fn meet(&self, a: &Side, b: &Side) -> Meeting {
        use Role::*;
        let refuse = |why: &str| Meeting::Refused(why.to_string());
        match (a.role, b.role) {
            (Ground, Ground) | (Power, Power) | (Open, Open) => Meeting::Fine,
            (Ground | Power, Open) | (Open, Ground | Power) => Meeting::Fine,
            (Ground, Power) | (Power, Ground) => {
                refuse("is ground on one board and power on the other")
            }
            (Ground | Power, Signal) | (Signal, Ground | Power) => {
                let other = if a.role == Signal { b.role } else { a.role };
                refuse(&format!(
                    "is a signal on one board and {} on the other",
                    other.word()
                ))
            }
            (Signal, Signal) | (Signal, Open) | (Open, Signal) => {
                if !a.outputs.is_empty() && !b.outputs.is_empty() {
                    return refuse(
                        "is an output on both boards, and two outputs cannot share a net",
                    );
                }
                if (!a.outputs.is_empty() && !b.tri_state.is_empty())
                    || (!a.tri_state.is_empty() && !b.outputs.is_empty())
                {
                    return refuse(
                        "is an output on one board and a tri_state output on the other: a line that several parts drive needs every driver to be tri_state",
                    );
                }
                if (a.pushes() && !b.open_drain.is_empty())
                    || (!a.open_drain.is_empty() && b.pushes())
                {
                    return refuse(
                        "is a push-pull output on one board and an open_drain output on the other: the push-pull output drives the line high while the open_drain pin pulls it low",
                    );
                }
                // An input with nothing that drives it is judged on the whole line, which may
                // reach a driver through another mate: `Lines::undriven`.
                Meeting::Fine
            }
        }
    }

    /// Two drivers that cannot share a line and that only a board between them joins: a card's
    /// output against another card's output through the carrier (issue #1426). The drivers of
    /// one net are a board's own net rule, and those of two nets that one contact joins are that
    /// contact's (`meet`), so only a line of three nets or more is read here, and one whose
    /// contacts were refused already is not read again. It is reported once, at the first mate
    /// on the line.
    fn refuse_line_conflicts(
        &mut self,
        decls: &[MateDecl],
        read: &[Option<Vec<(Side, Side)>>],
        lines: &Lines,
        refused_lines: &[usize],
    ) {
        let mut seen: Vec<usize> = refused_lines.to_vec();
        for (decl, sides) in decls.iter().zip(read) {
            let Some(sides) = sides else { continue };
            for (a, b) in sides {
                let Some(line) = lines.line_of(a, b) else {
                    continue;
                };
                if seen.contains(&line) {
                    continue;
                }
                seen.push(line);
                let members = lines.members(line);
                if members.len() < 3 {
                    continue;
                }
                let on = |f: fn(&Side) -> bool| members.iter().filter(|s| f(s)).count();
                let outputs = on(|s| !s.outputs.is_empty());
                // A driver of one kind on one net and of the other kind on another.
                let mixed = |x: fn(&Side) -> bool, y: fn(&Side) -> bool| {
                    members.iter().enumerate().any(|(i, s)| {
                        x(s) && members.iter().enumerate().any(|(j, t)| i != j && y(t))
                    })
                };
                let why = if outputs >= 2 {
                    "is an output on two boards, and two outputs cannot share a net"
                } else if mixed(|s| !s.outputs.is_empty(), |s| !s.tri_state.is_empty()) {
                    "is an output on one board and a tri_state output on another: a line that several parts drive needs every driver to be tri_state"
                } else if mixed(Side::pushes, |s| !s.open_drain.is_empty()) {
                    "is a push-pull output on one board and an open_drain output on another: the push-pull output drives the line high while the open_drain pin pulls it low"
                } else {
                    continue;
                };
                let nets = members
                    .iter()
                    .filter(|s| s.net.is_some())
                    .map(|s| {
                        let path = self.model.path_of(s.pin);
                        let board = path.split('.').next().unwrap_or_default().to_string();
                        format!("`{}` of `{board}`", s.net.as_deref().unwrap_or_default())
                    })
                    .collect::<Vec<_>>();
                let drivers = members
                    .iter()
                    .flat_map(|s| {
                        s.outputs
                            .iter()
                            .chain(&s.tri_state)
                            .chain(&s.open_drain)
                            .map(|&p| format!("`{}`", self.model.path_of(p)))
                    })
                    .collect::<Vec<_>>();
                let message = format!(
                    "the mates join the nets {} into one line, which {why}: {}",
                    and_list(&nets),
                    drivers.join(", ")
                );
                self.fail(decl, message);
            }
        }
    }

    /// One line for a contact that does not work: both sides, with their nets.
    fn contact_message(
        &self,
        decl: &MateDecl,
        window: Window,
        n: usize,
        a: &Side,
        b: &Side,
        why: &str,
    ) -> String {
        let positions = window.count;
        let describe = |part: InstId, s: &Side| {
            let pin = window.offset(decl, part) + n;
            let net = s
                .net
                .as_ref()
                .map_or("on no net".to_string(), |n| format!("on net `{n}`"));
            let pins = |v: &[InstId], what: &str| {
                if v.is_empty() {
                    String::new()
                } else {
                    format!(
                        " ({what} {})",
                        v.iter()
                            .map(|&p| format!("`{}`", self.model.path_of(p)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            };
            let detail = match s.role {
                Role::Signal => format!(
                    "{}{}{}{}{}",
                    pins(&s.outputs, "output"),
                    pins(&s.tri_state, "tri_state"),
                    pins(&s.open_drain, "open_drain"),
                    pins(&s.inputs, "input"),
                    pins(&s.bidirectional, "bidirectional")
                ),
                _ => String::new(),
            };
            format!(
                "{} pin {pin} is {net}, {}{detail}",
                self.shown(part),
                s.role.word()
            )
        };
        let mut message = format!(
            "contact {n} of the mated connectors {why}: {}; {}",
            describe(decl.a, a),
            describe(decl.b, b)
        );
        if n != positions + 1 - n {
            if window.every {
                message.push_str(&format!(
                    "; a mate joins contact N to contact N, so if one is meant to be turned end for end, its pin {n} would meet pin {}",
                    positions + 1 - n
                ));
            } else {
                message.push_str(&format!(
                    "; if one is meant to be turned end for end, {} pin {} would meet {} pin {}",
                    self.shown(decl.a),
                    window.a + n,
                    self.shown(decl.b),
                    window.b + positions + 1 - n
                ));
            }
        }
        message
    }

    /// A mate that carries power or signals must carry ground too: at least one contact
    /// that is ground on both boards.
    fn carries_ground(&mut self, decl: &MateDecl, sides: &[(Side, Side)]) {
        let carries = sides.iter().any(|(a, b)| {
            matches!(a.role, Role::Power | Role::Signal)
                || matches!(b.role, Role::Power | Role::Signal)
        });
        let grounded = sides
            .iter()
            .any(|(a, b)| a.role == Role::Ground && b.role == Role::Ground);
        if carries && !grounded {
            let first = sides
                .iter()
                .position(|(a, b)| {
                    matches!(a.role, Role::Power | Role::Signal)
                        || matches!(b.role, Role::Power | Role::Signal)
                })
                .expect("it carries");
            let message = format!(
                "the mate of {} and {} carries power or signals (contact {} is {} on {} and {} on {}) but no ground: no contact is ground on both boards, so the two boards share no ground",
                self.shown(decl.a),
                self.shown(decl.b),
                first + 1,
                sides[first].0.role.word(),
                self.shown(decl.a),
                sides[first].1.role.word(),
                self.shown(decl.b),
            );
            self.fail(decl, message);
        }
    }

    /// Whether the mate would also work if one connector were turned end for end (contact N
    /// meeting contact `positions + 1 - N`), and what would swap. A keyed connector goes in
    /// one way only.
    fn reversible(&mut self, decl: &MateDecl, sides: &[(Side, Side)]) -> Option<String> {
        let n = sides.len();
        if n < 2 {
            return None;
        }
        let keyed = |part: InstId| {
            self.text(part, "keyed")
                .is_some_and(|k| !k.is_empty() && k != "none")
        };
        if keyed(decl.a) || keyed(decl.b) {
            return None;
        }
        let turned_ok = (0..n).all(|i| {
            let (a, b) = (&sides[i].0, &sides[n - 1 - i].1);
            // Turned round, a contact is judged on its two sides alone: the lines through the
            // other mates are those of the pinout as it is.
            let undriven =
                (!a.inputs.is_empty() || !b.inputs.is_empty()) && !a.drives() && !b.drives();
            matches!(self.meet(a, b), Meeting::Fine) && !undriven && self.voltages_meet(a, b)
        });
        if !turned_ok {
            return None;
        }
        // The contacts whose partner changes: the first pair that would swap.
        let swapped = (0..n).find(|&i| {
            i < n - 1 - i
                && (sides[i].0.net != sides[n - 1 - i].0.net
                    || sides[i].1.net != sides[n - 1 - i].1.net)
        })?;
        let (i, j) = (swapped, n - 1 - swapped);
        let net = |s: &Side| s.net.clone().unwrap_or_else(|| "no net".to_string());
        Some(format!(
            "the pinout of the mate of {} and {} also works with one connector turned end for end, and neither is keyed: contact {} ({} on {}, {} on {}) and contact {} ({} on {}, {} on {}) would swap places and every contact would still be accepted; only a keyed connector (`.mating.keyed`) goes in one way",
            self.shown(decl.a),
            self.shown(decl.b),
            i + 1,
            net(&sides[i].0),
            self.shown(decl.a),
            net(&sides[i].1),
            self.shown(decl.b),
            j + 1,
            net(&sides[j].0),
            self.shown(decl.a),
            net(&sides[j].1),
            self.shown(decl.b),
        ))
    }

    /// Whether two power contacts can be at one voltage, by what the boards state: rails whose
    /// voltages are known and do not overlap cannot be joined.
    fn voltages_meet(&self, a: &Side, b: &Side) -> bool {
        if a.role != Role::Power || b.role != Role::Power {
            return true;
        }
        let stated = |s: &Side| match self.model.field(self.rail_voltage(s)?).domain {
            Domain::Quantity(q) => Some(q),
            _ => None,
        };
        match (stated(a), stated(b)) {
            (Some(x), Some(y)) => matches!(x.intersect(&y), Ok(Some(_))),
            _ => true,
        }
    }

    // ---- the ports a mate joins -----------------------------------------------------------

    /// The pins of a port with the path of each below the port.
    pub(crate) fn port_pins(&self, port: InstId) -> Vec<(String, InstId)> {
        let mut out = Vec::new();
        let mut stack = vec![(String::new(), port)];
        while let Some((prefix, at)) = stack.pop() {
            for (name, m) in &self.model.instance(at).children {
                if let Member::Inst(i) = m {
                    let path = if prefix.is_empty() {
                        name.clone()
                    } else {
                        format!("{prefix}.{name}")
                    };
                    match self.model.instance(*i).kind {
                        InstKind::Pin => out.push((path, *i)),
                        InstKind::Interface => stack.push((path, *i)),
                        _ => {}
                    }
                }
            }
        }
        out.sort();
        out
    }

    /// The ports (interfaces with pins) a board declares directly.
    pub(crate) fn ports_of(&self, board: InstId) -> Vec<InstId> {
        self.model
            .instance(board)
            .children
            .iter()
            .filter_map(|(_, m)| match m {
                Member::Inst(i)
                    if self.model.instance(*i).kind == InstKind::Interface
                        && !self.port_pins(*i).is_empty() =>
                {
                    Some(*i)
                }
                _ => None,
            })
            .collect()
    }

    /// The contacts of the mate (numbered from 1 within its window) whose pin on `connector`
    /// is on the same net as `pin`.
    fn contacts_on(
        &mut self,
        connector: InstId,
        offset: usize,
        pin: InstId,
        positions: usize,
    ) -> Vec<usize> {
        let root = self.find(pin.0);
        let Some(net) = self.model.net_of(pin) else {
            return Vec::new();
        };
        if net.pins.is_empty() {
            return Vec::new();
        }
        (1..=positions)
            .filter(|&n| {
                self.contact_pin(connector, offset + n)
                    .is_some_and(|c| self.find(c.0) == root)
            })
            .collect()
    }

    /// The pins of two ports that a mate carries, as `(path, contacts)`: the pin of `p` and
    /// the pin of `q` of one path are on the same contact. `None` if a pin has no such
    /// partner and `whole` is set.
    fn carried(
        &mut self,
        decl: &MateDecl,
        window: Window,
        p: InstId,
        q: InstId,
    ) -> Option<(Vec<Carried>, bool)> {
        let positions = window.count;
        // `p` is on the board of `a` and `q` on the board of `b`, or the reverse.
        let on = |m: &Model, port: InstId, part: InstId| m.board_of(port) == m.board_of(part);
        let (cp, cq) = if on(&self.model, p, decl.a) && on(&self.model, q, decl.b) {
            (decl.a, decl.b)
        } else if on(&self.model, p, decl.b) && on(&self.model, q, decl.a) {
            (decl.b, decl.a)
        } else {
            return None;
        };
        let (pp, pq) = (self.port_pins(p), self.port_pins(q));
        let mut found = Vec::new();
        let mut whole = !pp.is_empty() && pp.len() == pq.len();
        for (path, a) in &pp {
            let Some((_, b)) = pq.iter().find(|(qp, _)| qp == path) else {
                whole = false;
                continue;
            };
            let (oa, ob) = (window.offset(decl, cp), window.offset(decl, cq));
            let (ca, cb) = (
                self.contacts_on(cp, oa, *a, positions),
                self.contacts_on(cq, ob, *b, positions),
            );
            let shared: Vec<usize> = ca.iter().copied().filter(|n| cb.contains(n)).collect();
            if shared.is_empty() {
                whole = false;
            } else {
                found.push((path.clone(), shared));
            }
        }
        Some((found, whole))
    }

    /// A port of one board whose pins are all on contacts that the other board's port, of the
    /// same kind, has its pins on, is joined to it by the mate, as `~` between the two
    /// would: the values are equated and the currents are balanced.
    fn derive_ports(
        &mut self,
        decl: &MateDecl,
        window: Window,
        sides: &[(Side, Side)],
    ) -> Vec<(InstId, InstId)> {
        debug_assert_eq!(window.count, sides.len());
        let (Some(ba), Some(bb)) = (self.model.board_of(decl.a), self.model.board_of(decl.b))
        else {
            return Vec::new();
        };
        let mut pairs: Vec<(InstId, InstId)> = Vec::new();
        for p in self.ports_of(ba) {
            for q in self.ports_of(bb) {
                if self.model.instance(p).def != self.model.instance(q).def {
                    continue;
                }
                if let Some((_, true)) = self.carried(decl, window, p, q) {
                    pairs.push((p, q));
                }
            }
        }
        // Two ports of one board on the same contacts (an input and an output on one net) leave
        // the mate unable to say which one the other board's port is joined to.
        let mut joined = Vec::new();
        for &(p, q) in &pairs {
            let on_p: Vec<InstId> = pairs.iter().filter(|x| x.1 == q).map(|x| x.0).collect();
            let on_q: Vec<InstId> = pairs.iter().filter(|x| x.0 == p).map(|x| x.1).collect();
            if on_p.len() > 1 || on_q.len() > 1 {
                let (many, one) = if on_p.len() > 1 {
                    (&on_p, q)
                } else {
                    (&on_q, p)
                };
                let mut names: Vec<String> = many
                    .iter()
                    .map(|&m| format!("`.{}`", self.model.path_of(m)))
                    .collect();
                names.sort();
                let message = format!(
                    "{} are all on the contacts of the mate of {} and {} that `.{}` is on, so the mate cannot say which of them is joined to it; give the board one port for that net",
                    names.join(", "),
                    self.shown(decl.a),
                    self.shown(decl.b),
                    self.model.path_of(one)
                );
                self.fail(decl, message);
                continue;
            }
            let span = decl.span;
            self.connect_interfaces(p, q, span, false);
            self.model.joins.push((p, q));
            joined.push((p, q));
        }
        joined
    }

    /// Power contacts whose rails are not ports of a board (a regulator's output wired
    /// straight to a connector) are not joined as ports, but their voltages must still
    /// agree: the same equality a port join would make, on the rails the contacts sit on.
    fn equate_unported_rails(
        &mut self,
        _decl: &MateDecl,
        sides: &[(Side, Side)],
        ports: &[(InstId, InstId)],
    ) {
        let covered = |this: &Self, pin: InstId| {
            ports.iter().any(|&(p, q)| {
                [p, q].iter().any(|&port| {
                    this.port_pins(port)
                        .iter()
                        .any(|&(_, x)| this.model.net_of(x).is_some_and(|n| n.pins.contains(&pin)))
                })
            })
        };
        for (a, b) in sides {
            if a.role != Role::Power || b.role != Role::Power {
                continue;
            }
            if covered(self, a.pin) && covered(self, b.pin) {
                continue;
            }
            let (Some(va), Some(vb)) = (self.rail_voltage(a), self.rail_voltage(b)) else {
                continue;
            };
            if !self.model.equalities.contains(&(va, vb)) {
                self.model.equalities.push((va, vb));
            }
        }
    }

    /// The voltage field of the rail whose `pos` is on a side's net, the first by path; a
    /// board's own port before one inside a part or module.
    pub(crate) fn rail_voltage(&self, side: &Side) -> Option<FieldId> {
        let net = self.model.net_of(side.pin)?;
        let mut rails: Vec<(bool, String, FieldId)> = Vec::new();
        for &p in &net.pins {
            let Some(iface) = self.model.instance(p).parent else {
                continue;
            };
            if let Some((voltage, pos, _)) = self.model.rail_of(iface)
                && p == pos
            {
                let on_board = self
                    .model
                    .instance(iface)
                    .parent
                    .is_some_and(|o| self.model.instance(o).kind == InstKind::Board);
                rails.push((!on_board, self.model.path_of(iface), voltage));
            }
        }
        rails.sort();
        rails.first().map(|r| r.2)
    }

    // ---- what a contact carries ------------------------------------------------------------

    /// The requirement that the contacts of a mate carry the current through them: each
    /// connector's `pin_current` times the contacts that carry a rail's `pos` (or the ground
    /// that the rails of the mate return through) is at least the current of the rail, in
    /// either direction. A connector with no rating leaves it unevaluated.
    fn require_current(
        &mut self,
        decl: &MateDecl,
        sides: &[(Side, Side)],
        ports: &[(InstId, InstId)],
        joins_of: &HashMap<InstId, usize>,
    ) {
        // A pair of joined ports is one flow, written from both ends. What the mate carries is
        // the current of the port that is joined to fewer others: a plug-in's own draw, not the
        // carrier's whole output, which the other plug-ins share.
        let mut wants: Vec<(usize, Vec<FieldId>)> = Vec::new();
        // The rails that return through one ground (keyed by its net on the first board) add up.
        let mut by_ground: BTreeMap<usize, (usize, Vec<FieldId>)> = BTreeMap::new();
        for &(p, q) in ports {
            let own = if joins_of[&q] < joins_of[&p] { q } else { p };
            let mine = |s: &(Side, Side)| if own == q { s.1.root } else { s.0.root };
            let Some((current, _)) = self.model.draw_of(own) else {
                continue;
            };
            let (Some(Member::Inst(pos)), Some(Member::Inst(neg))) =
                (self.model.member(own, "pos"), self.model.member(own, "neg"))
            else {
                continue;
            };
            let (rpos, rneg) = (self.find(pos.0), self.find(neg.0));
            let power = sides
                .iter()
                .filter(|s| {
                    mine(s) == Some(rpos) && s.0.role == Role::Power && s.1.role == Role::Power
                })
                .count();
            if power > 0 {
                wants.push((power, vec![current]));
            }
            let ground: Vec<&(Side, Side)> = sides
                .iter()
                .filter(|s| {
                    mine(s) == Some(rneg) && s.0.role == Role::Ground && s.1.role == Role::Ground
                })
                .collect();
            if let Some(key) = ground.first().and_then(|s| s.0.root) {
                by_ground
                    .entry(key)
                    .or_insert_with(|| (ground.len(), Vec::new()))
                    .1
                    .push(current);
            }
        }
        wants.extend(by_ground.into_values());
        wants.sort();
        wants.dedup();

        let number = |n: usize| RExpr::Const(Quantity::point(Dimension::NONE, n as f64).unwrap());
        for part in [decl.a, decl.b] {
            let Some(rating) = self.field(part, "pin_current") else {
                continue;
            };
            for (contacts, fields) in &wants {
                let carried = fields
                    .iter()
                    .map(|&f| RExpr::Field(f))
                    .reduce(|x, y| RExpr::Bin(BinOp::Add, Box::new(x), Box::new(y)))
                    .expect("a rail has a current");
                let capacity = RExpr::Bin(
                    BinOp::Mul,
                    Box::new(number(*contacts)),
                    Box::new(RExpr::Field(rating)),
                );
                for current in [carried.clone(), RExpr::Neg(Box::new(carried))] {
                    std::sync::Arc::make_mut(&mut self.model.relations).push(Relation {
                        lhs: capacity.clone(),
                        op: CmpOp::Ge,
                        rhs: current,
                        source: decl.source,
                        span: decl.span,
                        written: None,
                        own: false,
                    });
                }
            }
        }
    }

    // ---- joins the author wrote, and grounds --------------------------------------------------

    /// A port join that a mate already makes is a second way to say it: refuse it.
    fn refuse_duplicate_joins(&mut self, nodes: &Nodes, stacked: &BTreeSet<usize>) {
        let explicit = self.model.explicit_joins.clone();
        let mates = self.model.mates.clone();
        for join in explicit {
            let mut said = false;
            for mate in &mates {
                let decl = MateDecl {
                    a: mate.a,
                    b: mate.b,
                    source: mate.source,
                    span: mate.span,
                    a_at: mate.span,
                    b_at: mate.span,
                };
                if mate.contacts.is_empty() {
                    continue;
                }
                let Some((found, _)) = self.carried(&decl, Window::of(mate), join.a, join.b) else {
                    continue;
                };
                if found.is_empty() {
                    continue;
                }
                let mut contacts: Vec<usize> =
                    found.iter().flat_map(|(_, c)| c.iter().copied()).collect();
                contacts.sort();
                contacts.dedup();
                let list = contacts
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                let message = format!(
                    "`.{}` and `.{}` are already joined by the mate of {} and {} at contact{} {list}; the mate derives this join, so remove this one (a port join is for ports that no connector carries)",
                    self.model.path_of(join.a),
                    self.model.path_of(join.b),
                    self.shown(mate.a),
                    self.shown(mate.b),
                    if contacts.len() == 1 { "" } else { "s" },
                );
                self.report(join.source, join.span, message);
                said = true;
                break;
            }
            if !said && let Some(message) = self.joined_by_stack(join.a, join.b, nodes, stacked) {
                self.report(join.source, join.span, message);
            }
        }
    }

    /// Which boards share a ground through the mates: the nets joined by a contact that is
    /// ground on both sides.
    fn find_ground_groups(&mut self) {
        let mut parent: HashMap<(InstId, String), (InstId, String)> = HashMap::new();
        fn root(
            parent: &HashMap<(InstId, String), (InstId, String)>,
            mut x: (InstId, String),
        ) -> (InstId, String) {
            while let Some(p) = parent.get(&x) {
                x = p.clone();
            }
            x
        }
        let mut per_mate: Vec<Vec<(BoardNet, BoardNet)>> = Vec::new();
        let mates = self.model.mates.clone();
        for mate in &mates {
            let mut pairs = Vec::new();
            let (ba, bb) = (self.model.board_of(mate.a), self.model.board_of(mate.b));
            for c in &mate.contacts {
                if let (Role::Ground, Role::Ground, Some(ba), Some(bb)) =
                    (c.a.role, c.b.role, ba, bb)
                {
                    // A contact its board wires to nothing still joins the two nets on either
                    // side of it in a stack: it is named by its pin, which is no net.
                    let name = |side: &ContactSide| {
                        side.net
                            .clone()
                            .unwrap_or_else(|| format!("pin {}", self.model.path_of(side.pin)))
                    };
                    let (x, y) = ((ba, name(&c.a)), (bb, name(&c.b)));
                    let (rx, ry) = (root(&parent, x.clone()), root(&parent, y.clone()));
                    if rx != ry {
                        parent.insert(rx, ry);
                    }
                    pairs.push((x, y));
                }
            }
            per_mate.push(pairs);
        }
        // A net that a board only passes a ground through (a stack-through contact it wires to
        // nothing) joins the others, and is none of that board's grounds.
        let returns: HashSet<BoardNet> = self
            .model
            .nets
            .iter()
            .filter(|n| {
                n.pins.iter().any(|&p| {
                    self.model
                        .instance(p)
                        .parent
                        .and_then(|i| self.model.rail_of(i))
                        .is_some_and(|(_, _, neg)| neg == p)
                })
            })
            .filter_map(|n| Some((self.model.board_of(*n.pins.first()?)?, n.name.clone())))
            .collect();
        let mut groups: BTreeMap<(usize, String), GroundGroup> = BTreeMap::new();
        for (index, pairs) in per_mate.iter().enumerate() {
            for (x, y) in pairs {
                let r = root(&parent, x.clone());
                let key = (r.0.0, r.1.clone());
                let group = groups.entry(key).or_insert_with(|| GroundGroup {
                    nets: Vec::new(),
                    contacts: Vec::new(),
                });
                for (board, net) in [x, y] {
                    if !returns.contains(&(*board, net.clone())) {
                        continue;
                    }
                    let n = GroundNet {
                        board: *board,
                        net: net.clone(),
                    };
                    if !group.nets.contains(&n) {
                        group.nets.push(n);
                    }
                }
                match group.contacts.iter_mut().find(|(m, _)| *m == index) {
                    Some((_, count)) => *count += 1,
                    None => group.contacts.push((index, 1)),
                }
            }
        }
        let mut out: Vec<GroundGroup> = groups.into_values().collect();
        for g in &mut out {
            g.nets
                .sort_by_key(|n| (self.model.path_of(n.board), n.net.clone()));
        }
        out.sort_by_key(|g| {
            g.nets
                .first()
                .map(|n| (self.model.path_of(n.board), n.net.clone()))
        });
        self.model.ground_groups = out;
    }
}

/// `a`, `a and b`, `a, b and c`.
pub(crate) fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
