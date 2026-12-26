//! Parts that the board house is to assemble but that have no supplier part number: no offer in
//! any of the project's supply channels (ADR 0143), as `fab` reports them: all together, before
//! anything is placed or routed, each with its reference designator, its path, what its catalog
//! row says, the channels that were tried, and what to write, and where, to say that the board
//! house is not to assemble it (ADR 0024, `.assembly`).

use netsmith_check::Sources;
use netsmith_design::Sourced;

use netsmith_pipeline::Built;
use netsmith_pipeline::supply::Channel;

/// One part to assemble with no supplier part number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unnumbered {
    pub refdes: String,
    /// Its path from the board: `first`, or `pair.a` inside a module.
    pub path: String,
    pub kind: String,
    pub value: String,
    pub mpn: Option<String>,
    /// Where the board declares the part, or, for a part inside a module, the board's member
    /// that holds it: `main.nsm:21`.
    pub declared: String,
    /// For a part inside a module: the module's member in the board, its definition, and
    /// where that is.
    pub module: Option<Module>,
    /// The channel that buys the part and its sku there, when that channel's numbers are not
    /// the board house's (`digikey-retail`, `mouser-retail`, ADR 0143): JLCPCB assembles by
    /// LCSC's numbers, so the part has none to be assembled by. `None` for a part no channel
    /// buys.
    pub bought_in: Option<(Channel, String)>,
}

/// The module that holds a part that the board cannot reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// The board's member that is an instance of it: `pair`.
    pub member: String,
    /// The definition's name: `Pair`.
    pub definition: String,
    /// The part's own name in its module, `a`, or its path inside it when the module holds
    /// the part through another module.
    pub inner: String,
    /// Where the definition of the module that holds the part directly is: `main.nsm:6`.
    pub defined: String,
    /// Whether the part is directly in the module the board's member is an instance of.
    pub direct: bool,
}

fn place(sources: &Sources, source: netsmith_check::SourceId, span: netsmith_lang::Span) -> String {
    let s = sources.get(source);
    let line = s.text[..span.start.min(s.text.len())].matches('\n').count() + 1;
    format!("{}:{line}", s.name)
}

/// The parts of `built` that the board house is to assemble and that have no supplier number in
/// `sourcing` (the sourcing after generic parts were resolved), in the design's order. A generic
/// part that resolved to a row no channel has an offer of is one; a generic part that resolved
/// to no row is not, as `fab` refuses it as unresolved, with the nearest rows.
pub fn find(built: &Built, sourcing: &[Sourced]) -> Vec<Unnumbered> {
    if let Some(trace) = built.trace.reset() {
        return find_reset(built, sourcing, trace);
    }
    let Some(trace) = built.trace.old() else {
        return Vec::new();
    };
    let model = &trace.model;
    let mut found = Vec::new();
    for (i, s) in sourcing.iter().enumerate() {
        let unresolved = s.generic.is_some() && s.resolved_row.is_none();
        if !s.needs_part_number() || s.lcsc_number().is_some() || unresolved {
            continue;
        }
        let (Some(part), Some(origin)) = (built.design.parts.get(i), trace.origins.get(i)) else {
            continue;
        };
        let inst = model.instance(*origin);
        let (source, span) = inst.at();
        // The board's member that holds the part, if the part is inside a module.
        let mut top = *origin;
        while let Some(parent) = model.instance(top).parent
            && !model.path_of(parent).is_empty()
        {
            top = parent;
        }
        let module = (top != *origin).then(|| {
            let holder = model.instance(inst.parent.unwrap_or(top));
            let member = model.instance(top);
            Module {
                member: member.name.clone(),
                definition: holder.type_name.clone(),
                inner: model.path_below(*origin, inst.parent.unwrap_or(top)),
                defined: place(&trace.sources, holder.source, holder.span),
                direct: model.instance(*origin).parent == Some(top),
            }
        });
        let declared = match &module {
            Some(_) => {
                let (source, span) = model.instance(top).at();
                place(&trace.sources, source, span)
            }
            None => place(&trace.sources, source, span),
        };
        found.push(Unnumbered {
            refdes: s.refdes.clone(),
            path: part.path.clone(),
            kind: s.kind.clone(),
            value: s.value.clone(),
            mpn: s.mpn.clone(),
            declared,
            module,
            bought_in: s.channel.zip(s.sku.clone()),
        });
    }
    found
}

/// [`find`] for a board the reset road built: the places are its sources', and the module
/// that holds a part is the instance its board's member is (its definition by name).
fn find_reset(
    built: &Built,
    sourcing: &[Sourced],
    trace: &netsmith_pipeline::ResetTrace,
) -> Vec<Unnumbered> {
    let board = &trace.resolved.elaborated.board;
    let program = &trace.checked.program;
    let at = |a| {
        let l = trace.locate(a);
        format!("{}:{}", l.file, l.line)
    };
    // A path below the path `of`: `pair.a` below `pair` is `a`.
    let below = |path: &str, of: &str| -> String {
        if of.is_empty() {
            path.to_string()
        } else {
            path.strip_prefix(of)
                .and_then(|p| p.strip_prefix('.'))
                .unwrap_or(path)
                .to_string()
        }
    };
    let root = board.inst(trace.root).path.0.clone();
    let mut found = Vec::new();
    for (i, s) in sourcing.iter().enumerate() {
        let unresolved = s.generic.is_some() && s.resolved_row.is_none();
        if !s.needs_part_number() || s.lcsc_number().is_some() || unresolved {
            continue;
        }
        let (Some(part), Some(&origin)) = (built.design.parts.get(i), trace.origins.get(i)) else {
            continue;
        };
        let inst = board.inst(origin);
        // The board's member that holds the part, if the part is inside a module.
        let mut top = origin;
        while let Some((parent, _)) = board.inst(top).parent
            && parent != trace.root
        {
            top = parent;
        }
        let parent = inst.parent.map_or(top, |(p, _)| p);
        let module = (top != origin).then(|| {
            let holder = board.inst(parent);
            Module {
                member: below(&board.inst(top).path.0, &root),
                definition: program.def(holder.def).name.clone(),
                inner: below(&inst.path.0, &holder.path.0),
                defined: at(program.def(holder.def).at),
                direct: parent == top,
            }
        });
        let declared = match &module {
            Some(_) => at(board.inst(top).declared),
            None => at(inst.declared),
        };
        found.push(Unnumbered {
            refdes: s.refdes.clone(),
            path: part.path.clone(),
            kind: s.kind.clone(),
            value: s.value.clone(),
            mpn: s.mpn.clone(),
            declared,
            module,
            bought_in: s.channel.zip(s.sku.clone()),
        });
    }
    found
}

/// What each part is, for a list: `R1 (first, Resistor 1.234k, ZZR-1234)`.
fn describe(u: &Unnumbered) -> String {
    let what = match &u.mpn {
        Some(mpn) if *mpn != u.value => format!("{} {} ({mpn})", u.kind, u.value),
        Some(mpn) => format!("{} {mpn}", u.kind),
        None => format!("{} {}, no manufacturer's number", u.kind, u.value),
    };
    let at = match u.module {
        Some(_) => "its module is at",
        None => "at",
    };
    let bought = match &u.bought_in {
        Some((channel, sku)) => format!(", bought in {channel} as {sku}"),
        None => String::new(),
    };
    format!(
        "{} `{}`: {what}{bought}, {at} {}",
        u.refdes, u.path, u.declared
    )
}

/// The error `fab` prints for `parts`, the project's supply channels being `channels` (the ones
/// tried). It says what to write for each, and where.
pub fn message(board: &str, parts: &[Unnumbered], channels: &[Channel]) -> String {
    let what = if parts.iter().any(|u| u.bought_in.is_some()) {
        "have no LCSC offer in the project's supply channels"
    } else {
        "have no offer in any of the project's supply channels"
    };
    let mut out = format!(
        "{} part(s) {what} (tried: {}), so there is no supplier part number to assemble them by, and `fab` does not package a board that says it will:\n",
        parts.len(),
        Channel::list(channels)
    );
    for u in parts {
        out.push_str(&format!("  {}\n", describe(u)));
    }
    if parts.iter().any(|u| u.bought_in.is_some()) {
        out.push_str(
            "A part bought in a channel of another supplier (`digikey-retail`, `mouser-retail`) has no number for the board house: JLCPCB buys the parts it assembles by LCSC's numbers (the offers of `offers/lcsc.csv`), so a part you buy elsewhere is consigned (you ship it to the board house, which places it) or soldered by hand (ADR 0084, ADR 0143).\n",
        );
    }
    out.push_str(
        "To get past it, say that the board house is not to assemble these parts (they stay out of bom.csv and cpl.csv, and `fab-notes.txt` lists them as `hand-solder:` and as having no part number), or give the part an offer that a channel of the project buys. `fab` has no flag for this; the design says it (`.assembly`, \"Who assembles a part\" in docs/LANGUAGE.md):\n",
    );
    let mut offered_row = false;
    for u in parts {
        match &u.module {
            None => out.push_str(&format!(
                "  {}: in the body of `board {board}` write `.{}.assembly &= AssemblyMode::Hand` (or `AssemblyMode::None` if nobody fits it, or `AssemblyMode::Consigned` if you ship the part to the board house, which then places it)\n",
                u.refdes, u.path
            )),
            Some(m) => {
                out.push_str(&format!(
                    "  {}: `{}` is inside `{}`, and a board cannot reach the parts of a module. ",
                    u.refdes, u.path, m.member
                ));
                out.push_str(&format!(
                    "In the definition of `{}` ({}) write `.{}.assembly &= AssemblyMode::Hand`",
                    m.definition, m.defined, m.inner
                ));
                if m.direct {
                    out.push_str(&format!(
                        "; or, so that each board decides, declare `.assembly_mode: AssemblyMode` there, write `.{}.assembly &= .assembly_mode` and, in the body of `board {board}`, `.{}.assembly_mode &= AssemblyMode::Hand`",
                        m.inner, m.member
                    ));
                }
                out.push('\n');
            }
        }
        if u.mpn.is_some() {
            offered_row = true;
        }
    }
    if offered_row {
        out.push_str(
            "For every part that a catalog row stands for, you can instead put `hand` in the row's `assembly` column in your own catalog file (ADR 0024), or add an offer of its `mpn` to the project's offers (`offers/lcsc.csv`, with a `class` for `jlcpcb-assembly`, which buys only the parts JLCPCB's library lists; ADR 0143) with a number that has a recorded source (data/jlcpcb/README.md).\n",
        );
    }
    out.push_str(
        "The project-wide `assembly = \"hand\"` in netsmith.toml also works, but it is for every part of every board.",
    );
    out
}

/// The lines for `fab-notes.txt` about parts that have no supplier part number and are not
/// assembled by the board house (marked `hand` in the design or by a row) and whose catalog
/// row has a manufacturer's number only: the person ordering must supply them. Empty if there are none.
pub fn note(sourcing: &[Sourced]) -> Option<String> {
    let left: Vec<String> = sourcing
        .iter()
        .filter(|s| s.assembly == netsmith_design::Assembly::Hand)
        .filter(|s| s.sku.is_none() && s.mpn.is_some() && s.generic.is_none())
        .map(|s| s.refdes.clone())
        .collect();
    if left.is_empty() {
        return None;
    }
    Some(format!(
        "the board house does not assemble these (hand-solder, and no LCSC part number: they are not in bom.csv, so buy them yourself): {}",
        left.join(", ")
    ))
}
