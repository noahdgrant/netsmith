//! The system view and the board view of what the reset road built (switch plan E, #1862), read
//! from the [`ResetTrace`] of each board as the old road's are read from `netsmith_check::Model`,
//! into the same [`SystemView`].
//!
//! - **A system** is the boards the snapshot holds of it, which share its resolve
//!   ([`super::analysis::Snapshot::reset_system`]): each board a node with its ports, a join edge
//!   for each pair of ports the system joins or a mate carries, each mate with its contacts, and
//!   the grounds the mates join.
//! - **A board** is its ports, modules and parts as nodes, and a net edge between the members
//!   that share a net, as the old view gives them: a return (a rail's `neg`) is left out, and so
//!   is a net with more members than [`super::system::MOST_ON_A_NET`].
//! - **A mate** is the links of one pair of `Mating`s (12 4.3.2): a contact by its place in
//!   `.contacts`, counted from 1. A contact is `power` on a rail's `pos`, `ground` on its `neg`,
//!   `open` on a net with nothing beside the connector, and else `signal`.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_editor::api::{
    Edge, EdgeKind, GroundGroupView, Location, MateContact, MateView, Port, SystemNode, SystemView,
};
use netsmith_elaborate::model::{Board, Elem, InstId, InstKind, NetId, PinId, PinSource, Slotted};
use netsmith_pipeline::ResetTrace;
use netsmith_pipeline::power::api_location;
use netsmith_quantity::{Dimension, Quantity};
use netsmith_semantics::ids::MemberId;

use super::system::MOST_ON_A_NET;

/// One mate: its pair of `Mating`s, the pins its contacts pair, and where it is made.
type Mate = (
    (InstId, InstId),
    Vec<(PinId, PinId)>,
    netsmith_semantics::At,
);

/// The view of the system `name`, from the traces of its boards by their member names.
pub fn system_view(name: &str, members: &[(String, &ResetTrace)]) -> SystemView {
    let mut view = SystemView {
        name: name.to_string(),
        kind: "system".to_string(),
        nodes: Vec::new(),
        edges: Vec::new(),
        mates: Vec::new(),
        ground_groups: Vec::new(),
    };
    let Some((_, first)) = members.first() else {
        return view;
    };
    let cx = Cx::new(first);
    view.nodes = members
        .iter()
        .map(|(member, trace)| SystemNode {
            id: member.clone(),
            name: member.clone(),
            type_name: cx.type_name(trace.root).to_string(),
            kind: "board".to_string(),
            ports: cx.ports(trace.root),
            at: Some(cx.declared(trace.root)),
        })
        .collect();
    let Some(system) = &first.resolved.elaborated.system else {
        return view;
    };
    // The member a pin is on, by the board it is inside.
    let member_of = |pin: PinId| {
        let owner = cx.board.pin(pin).owner;
        members
            .iter()
            .find(|(_, t)| cx.inside(owner, t.root))
            .map(|(m, _)| m.clone())
    };
    let join = |view: &mut SystemView, a: InstId, b: InstId, at: Option<Location>| {
        let (Some(from), Some(to)) = (
            cx.board.pins.iter().position(|p| p.owner == a),
            cx.board.pins.iter().position(|p| p.owner == b),
        ) else {
            return;
        };
        let (Some(from), Some(to)) = (member_of(PinId::new(from)), member_of(PinId::new(to)))
        else {
            return;
        };
        let label = format!("{} ~ {}", cx.path(a), cx.path(b));
        if !view.edges.iter().any(|e| e.label == label) {
            view.edges.push(Edge {
                from,
                to,
                label,
                kind: EdgeKind::Join,
                at,
            });
        }
    };
    // The joins of ports, one edge for each pair of interfaces.
    for link in system.links.iter().filter(|l| !l.mate) {
        let (a, b) = (
            cx.board.pin(link.left).owner,
            cx.board.pin(link.right).owner,
        );
        join(&mut view, a, b, Some(api_location(first.locate(link.at))));
    }
    // The mates, each the links between one pair of `Mating`s, in the order of their joins.
    let mut mates: Vec<Mate> = Vec::new();
    for link in system.links.iter().filter(|l| l.mate) {
        let key = (
            cx.board.pin(link.left).owner,
            cx.board.pin(link.right).owner,
        );
        match mates.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, pins, _)) => pins.push((link.left, link.right)),
            None => mates.push((key, vec![(link.left, link.right)], link.at)),
        }
    }
    // The ground nets each mate's ground contacts join, with the mate, as the groups they make.
    let mut grounds: Vec<(NetId, NetId, String)> = Vec::new();
    for ((a, b), pins, at) in &mates {
        // The connector a `Mating` is of.
        let connector = |m: InstId| cx.board.inst(m).parent.map_or(m, |(p, _)| p);
        let (ca, cb) = (connector(*a), connector(*b));
        let board_of = |pin: PinId| member_of(pin).unwrap_or_default();
        let mut contacts: Vec<(MateContact, PinId, PinId)> = pins
            .iter()
            .map(|&(l, r)| {
                let contact = MateContact {
                    number: match cx.board.pin(l).elem {
                        Some(Elem::Nth(i)) => i + 1,
                        _ => 0,
                    },
                    a_role: cx.role(l, ca).to_string(),
                    b_role: cx.role(r, cb).to_string(),
                    a_net: Some(cx.board.net(cx.board.pin(l).net).name.text().to_string()),
                    b_net: Some(cx.board.net(cx.board.pin(r).net).name.text().to_string()),
                };
                (contact, l, r)
            })
            .collect();
        contacts.sort_by_key(|(c, _, _)| c.number);
        let (a_board, b_board) = (board_of(pins[0].0), board_of(pins[0].1));
        let label = format!("{} / {}", cx.path(ca), cx.path(cb));
        for (c, l, r) in &contacts {
            if c.a_role == "ground" && c.b_role == "ground" {
                grounds.push((cx.board.pin(*l).net, cx.board.pin(*r).net, label.clone()));
            }
        }
        let contacts: Vec<MateContact> = contacts.into_iter().map(|(c, _, _)| c).collect();
        let linked: BTreeSet<(NetId, NetId)> = pins
            .iter()
            .map(|&(l, r)| (cx.board.pin(l).net, cx.board.pin(r).net))
            .collect();
        let at = api_location(first.locate(*at));
        let carried = cx.carried(&linked, members);
        for &(x, y) in &carried {
            join(&mut view, x, y, Some(at.clone()));
        }
        view.mates.push(MateView {
            a: cx.path(ca),
            b: cx.path(cb),
            a_board,
            b_board,
            contacts,
            ports: carried
                .iter()
                .map(|&(x, y)| format!("{} ~ {}", cx.path(x), cx.path(y)))
                .collect(),
            reversible: None,
            at: Some(at),
        });
    }
    view.ground_groups = ground_groups(&cx, &grounds, members);
    view
}

/// The view of the board `name` the reset road built: its members and the nets they share.
pub fn board_view(name: &str, trace: &ResetTrace) -> SystemView {
    let cx = Cx::new(trace);
    let root = trace.root;
    let members: Vec<(String, InstId)> = cx
        .children(root)
        .into_iter()
        .filter(|&(_, i)| {
            matches!(cx.board.inst(i).kind, InstKind::Module | InstKind::Part) || cx.is_port(i)
        })
        .collect();
    let nodes = members
        .iter()
        .map(|(n, inst)| {
            let kind = cx.board.inst(*inst).kind;
            SystemNode {
                id: n.clone(),
                name: n.clone(),
                type_name: cx.type_name(*inst).to_string(),
                kind: match kind {
                    InstKind::Interface => "port",
                    InstKind::Module => "module",
                    _ => "part",
                }
                .to_string(),
                ports: if kind == InstKind::Interface {
                    Vec::new()
                } else {
                    cx.ports(*inst)
                },
                at: Some(cx.declared(*inst)),
            }
        })
        .collect();
    let mut edges = Vec::new();
    for net in &cx.board.nets {
        let mut touched: Vec<&str> = Vec::new();
        for &pin in &net.pins {
            let pin = cx.board.pin(pin);
            if matches!(pin.source, PinSource::Area) || cx.returns.contains(&pin.net) {
                continue;
            }
            if let Some((n, _)) = members.iter().find(|(_, i)| cx.inside(pin.owner, *i))
                && !touched.contains(&n.as_str())
            {
                touched.push(n);
            }
        }
        if touched.len() < 2 || touched.len() > MOST_ON_A_NET {
            continue;
        }
        for other in &touched[1..] {
            edges.push(Edge {
                from: touched[0].to_string(),
                to: (*other).to_string(),
                label: net.name.text().to_string(),
                kind: EdgeKind::Net,
                at: None,
            });
        }
    }
    SystemView {
        name: name.to_string(),
        kind: "board".to_string(),
        nodes,
        edges,
        mates: Vec::new(),
        ground_groups: Vec::new(),
    }
}

/// The groups of ground nets that the mates' ground contacts join, each net named by its board
/// (`power.GND`), with each mate that joins it and how many of its contacts do
/// (`power.power_out / led.power_in: 1`), as the old view counts them.
fn ground_groups(
    cx: &Cx<'_>,
    grounds: &[(NetId, NetId, String)],
    members: &[(String, &ResetTrace)],
) -> Vec<GroundGroupView> {
    // Each net's group, merged as the contacts join them.
    let mut group: BTreeMap<NetId, usize> = BTreeMap::new();
    let mut groups: Vec<(BTreeSet<NetId>, Vec<String>)> = Vec::new();
    for (a, b, mate) in grounds {
        let found = (group.get(a).copied(), group.get(b).copied());
        let into = match found {
            (Some(x), Some(y)) if x != y => {
                let (nets, contacts) = std::mem::take(&mut groups[y]);
                for n in &nets {
                    group.insert(*n, x);
                }
                groups[x].0.extend(nets);
                groups[x].1.extend(contacts);
                x
            }
            (Some(x), _) | (None, Some(x)) => x,
            (None, None) => {
                groups.push(Default::default());
                groups.len() - 1
            }
        };
        for n in [a, b] {
            group.insert(*n, into);
            groups[into].0.insert(*n);
        }
        groups[into].1.push(mate.clone());
    }
    // Each mate of a group once, with how many of its ground contacts the group has.
    let counted = |mates: Vec<String>| -> Vec<String> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for m in mates {
            match out.iter_mut().find(|(n, _)| *n == m) {
                Some((_, k)) => *k += 1,
                None => out.push((m, 1)),
            }
        }
        out.into_iter().map(|(m, k)| format!("{m}: {k}")).collect()
    };
    let named = |net: NetId| {
        let pin = cx
            .board
            .net(net)
            .pins
            .first()
            .map(|&p| cx.board.pin(p).owner);
        let member = pin.and_then(|o| members.iter().find(|(_, t)| cx.inside(o, t.root)));
        let text = cx.board.net(net).name.text();
        match member {
            Some((m, _)) => format!("{m}.{text}"),
            None => text.to_string(),
        }
    };
    groups
        .into_iter()
        .filter(|(nets, _)| nets.len() > 1)
        .map(|(nets, contacts)| {
            let mut nets: Vec<String> = nets.into_iter().map(named).collect();
            nets.sort();
            GroundGroupView {
                nets,
                contacts: counted(contacts),
            }
        })
        .collect()
}

struct Cx<'a> {
    trace: &'a ResetTrace,
    board: &'a Board,
    program: &'a netsmith_semantics::Program,
    /// The `pos` nets of the rails.
    rails: BTreeSet<NetId>,
    /// The `neg` nets of the rails: the returns, which would join everything.
    returns: BTreeSet<NetId>,
}

impl<'a> Cx<'a> {
    fn new(trace: &'a ResetTrace) -> Cx<'a> {
        let board = &trace.resolved.elaborated.board;
        let program = &trace.checked.program;
        let dc = &trace.resolved.dc;
        let mut rails = BTreeSet::new();
        let mut returns = BTreeSet::new();
        for &(pos, neg) in dc.held.iter().chain(&dc.fed) {
            rails.insert(pos);
            returns.insert(neg);
        }
        for inst in &board.insts {
            if inst.kind != InstKind::Interface {
                continue;
            }
            let def = program.def(inst.def);
            if def.name != "Rail" {
                continue;
            }
            let pin = |name: &str| match inst.members.get(def.member_named(name)?.index())? {
                Slotted::Pin(p) => Some(board.pin(*p).net),
                _ => None,
            };
            if let (Some(pos), Some(neg)) = (pin("pos"), pin("neg"))
                && pos != neg
            {
                rails.insert(pos);
                returns.insert(neg);
            }
        }
        Cx {
            trace,
            board,
            program,
            rails,
            returns,
        }
    }

    /// Whether `inst` is `scope` or inside it.
    fn inside(&self, inst: InstId, scope: InstId) -> bool {
        let mut cur = inst;
        loop {
            if cur == scope {
                return true;
            }
            match self.board.inst(cur).parent {
                Some((parent, _)) => cur = parent,
                None => return false,
            }
        }
    }

    /// The path of `inst` in its unit: `power.power_out` in a system.
    fn path(&self, inst: InstId) -> String {
        self.board.inst(inst).path.0.clone()
    }

    /// The path of `inst` below `scope`: `stage` of `power.stage`.
    fn below(&self, inst: InstId, scope: InstId) -> String {
        let path = &self.board.inst(inst).path.0;
        let prefix = &self.board.inst(scope).path.0;
        if prefix.is_empty() {
            return path.clone();
        }
        path.strip_prefix(prefix.as_str())
            .and_then(|p| p.strip_prefix('.'))
            .unwrap_or(path)
            .to_string()
    }

    fn type_name(&self, inst: InstId) -> &str {
        &self.program.def(self.board.inst(inst).def).name
    }

    fn declared(&self, inst: InstId) -> Location {
        api_location(self.trace.locate(self.board.inst(inst).declared))
    }

    /// The instances `inst` declares, by their paths below it, in their order.
    fn children(&self, inst: InstId) -> Vec<(String, InstId)> {
        self.board
            .insts
            .iter()
            .enumerate()
            .filter(|(_, i)| i.parent.is_some_and(|(p, _)| p == inst))
            .map(|(k, _)| {
                let id = InstId::new(k);
                (self.below(id, inst), id)
            })
            .collect()
    }

    /// An interface with pins: a port a board or a module is joined at. A process is an
    /// interface with none, and a connector's `Mating` is where a mate is made, not a port.
    fn is_port(&self, inst: InstId) -> bool {
        let i = self.board.inst(inst);
        i.kind == InstKind::Interface
            && Some(i.def) != self.program.builtins.mating
            && self.board.pins.iter().any(|p| p.owner == inst)
    }

    /// The ports `inst` declares, with the voltage and current of a rail.
    fn ports(&self, inst: InstId) -> Vec<Port> {
        self.children(inst)
            .into_iter()
            .filter(|&(_, i)| self.is_port(i))
            .map(|(name, i)| Port {
                name,
                voltage: self.text(i, "voltage", Dimension::VOLTAGE),
                current: self.pos_current(i),
            })
            .collect()
    }

    /// A value member of `inst` as the resolve settled it, as a range's text (`3.135V..3.465V`).
    fn text(&self, inst: InstId, name: &str, dim: Dimension) -> Option<String> {
        let i = self.board.inst(inst);
        let member = self.program.def(i.def).member_named(name)?;
        let Slotted::Value(slot) = i.members.get(member.index())? else {
            return None;
        };
        let b = self.trace.resolved.values.get(slot.index())?;
        range_text(dim, b.outer.lo, b.outer.hi)
    }

    /// The current through the `pos` of the rail `inst` at the operating point: what that end
    /// draws, negative when it gives (`std::sources::Rail`'s `.current`). `None` when the
    /// analysis bounds it only on both sides of nothing: a rail whose current enters the board by
    /// another way (a mate's contact), as the power tree leaves it out.
    fn pos_current(&self, inst: InstId) -> Option<String> {
        let i = self.board.inst(inst);
        let member = self.program.def(i.def).member_named("pos")?;
        let Slotted::Pin(pos) = i.members.get(member.index())? else {
            return None;
        };
        let b = self.trace.resolved.dc.pin_currents.get(pos)?;
        let (lo, hi) = (b.outer.lo, b.outer.hi);
        if lo < 0.0 && hi > 0.0 {
            return None;
        }
        range_text(Dimension::CURRENT, lo, hi)
    }

    /// What the contact `pin` of the connector `connector` is on.
    fn role(&self, pin: PinId, connector: InstId) -> &'static str {
        let net = self.board.pin(pin).net;
        if self.returns.contains(&net) {
            "ground"
        } else if self.rails.contains(&net) {
            "power"
        } else if self
            .board
            .net(net)
            .pins
            .iter()
            .all(|&p| self.inside(self.board.pin(p).owner, connector))
        {
            "open"
        } else {
            "signal"
        }
    }

    /// The pairs of ports of two member boards, one of each, of one definition, whose every pin
    /// is on a net a mate's contacts link to the net of the other's pin of that member:
    /// the ports the mate carries from one board to the other.
    fn carried(
        &self,
        linked: &BTreeSet<(NetId, NetId)>,
        members: &[(String, &ResetTrace)],
    ) -> Vec<(InstId, InstId)> {
        let pins_of = |port: InstId| -> Vec<(MemberId, Option<Elem>, NetId)> {
            self.board
                .pins
                .iter()
                .filter(|p| p.owner == port)
                .map(|p| (p.member, p.elem, p.net))
                .collect()
        };
        let ports = |root: InstId| -> Vec<InstId> {
            self.children(root)
                .into_iter()
                .map(|(_, i)| i)
                .filter(|&i| self.is_port(i))
                .collect()
        };
        let mut out = Vec::new();
        for (i, (_, a)) in members.iter().enumerate() {
            for (_, b) in &members[i + 1..] {
                for x in ports(a.root) {
                    for y in ports(b.root) {
                        if self.board.inst(x).def != self.board.inst(y).def {
                            continue;
                        }
                        let (px, py) = (pins_of(x), pins_of(y));
                        let all = !px.is_empty()
                            && px.len() == py.len()
                            && px.iter().all(|(m, e, nx)| {
                                py.iter().any(|(m2, e2, ny)| {
                                    m == m2
                                        && e == e2
                                        && (linked.contains(&(*nx, *ny))
                                            || linked.contains(&(*ny, *nx)))
                                })
                            });
                        if all {
                            out.push((x, y));
                        }
                    }
                }
            }
        }
        out
    }
}

/// `lo..hi` as a range's text (`3.135V..3.465V`); `None` when the resolve did not bound it.
fn range_text(dim: Dimension, lo: f64, hi: f64) -> Option<String> {
    if !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    Quantity::interval(dim, lo, hi).ok().map(|q| q.to_string())
}
