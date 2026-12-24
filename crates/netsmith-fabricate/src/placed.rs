//! A placed board saved to a file, and routed again from it alone: `netsmith board fab
//! --save-placed` writes `<board>.placed.json` into the board's output folder, the board as
//! placed just before it is routed, and `netsmith dev route <file>` routes that board the way
//! `fab` does and writes the board files, with no checking, solving or placing first. It is a
//! router tool, for experiments on the router: what it writes is not a fab package, and no
//! design rules check is run on it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use netsmith_pcb::render_svg;
use netsmith_pcb::stage::{Designed, Routed as RoutedBoard};
pub use netsmith_router::{CoarsePlan, LineClasses};
use netsmith_router::{Costs, RouteOptions};
use serde::{Deserialize, Serialize};

use crate::fab::{
    ROUTING_FAILURE, ROUTING_REPORT, route_with_margin, routing_failure, routing_report,
};
use crate::picture;

/// The version of the file's layout. A file of another version is refused, since the board's
/// fields change with netsmith: save the board again with the `fab` of this build. Format 2
/// (step d of `docs/research/staged-board-design.md`) holds the design beside the board, and
/// the board no longer copies the design's net intent or writes its rules.
pub const FORMAT: u32 = 2;

/// What `<board>.placed.json` holds: the board, with the design it was made from
/// ([`Designed::design`](netsmith_pcb::stage::Designed::design)), which the file holds beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedFile {
    pub format: u32,
    /// The project's `track_margin` that `fab` routed with, which `route` uses unless told
    /// another.
    pub track_margin: f64,
    pub board: netsmith_pcb::stage::Routed,
}

/// The file as written: the board's JSON holds no design, so the design is a field of its own.
#[derive(Serialize)]
struct Written<'a> {
    format: u32,
    track_margin: f64,
    design: &'a netsmith_core::Design,
    board: &'a netsmith_pcb::stage::Routed,
}

#[derive(Deserialize)]
struct Read {
    format: u32,
    track_margin: f64,
    design: netsmith_core::Design,
    board: netsmith_pcb::stage::Routed,
}

/// The name of the file a board is saved to.
pub fn file_name(board: &Designed) -> String {
    format!("{}.placed.json", board.name)
}

/// The file's text for `board`, placed and not routed (the router's seed, with the routes
/// file's copper), which `fab` routes with `track_margin`.
pub fn to_json(board: &RoutedBoard, track_margin: f64) -> String {
    let file = Written {
        format: FORMAT,
        track_margin,
        design: board.designed().design(),
        board,
    };
    serde_json::to_string(&file).expect("a board is plain data")
}

/// Read a file that [`to_json`] wrote.
pub fn from_json(text: &str) -> Result<PlacedFile, String> {
    #[derive(Deserialize)]
    struct Version {
        format: Option<u32>,
    }
    let version: Version =
        serde_json::from_str(text).map_err(|e| format!("not a placed board: {e}"))?;
    if version.format != Some(FORMAT) {
        return Err(format!(
            "a placed board of format {}, but this netsmith reads format {FORMAT}: save it again with `netsmith board fab --save-placed`",
            version
                .format
                .map_or("(none)".to_string(), |f| f.to_string())
        ));
    }
    let read: Read = serde_json::from_str(text)
        .map_err(|e| format!("not a placed board of format {FORMAT}: {e}"))?;
    let mut board = read.board;
    board.placed.designed.design = netsmith_pcb::BoardDesign::new(std::sync::Arc::new(read.design));
    Ok(PlacedFile {
        format: read.format,
        track_margin: read.track_margin,
        board,
    })
}

/// Write `board` into `dir` as [`file_name`], and return the file's path.
pub fn save(dir: &Path, board: &RoutedBoard, track_margin: f64) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(file_name(board.designed()));
    fs::write(&path, to_json(board, track_margin))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// With `save`, [`save`] `board` into `dir` and return the path; without it, remove the file an
/// earlier run saved there, if there is one.
pub fn save_or_remove(
    dir: &Path,
    board: &RoutedBoard,
    track_margin: f64,
    save: bool,
) -> Result<Option<PathBuf>, String> {
    if save {
        return self::save(dir, board, track_margin).map(Some);
    }
    let stale = dir.join(file_name(board.designed()));
    if stale.exists() {
        fs::remove_file(&stale).map_err(|e| format!("{}: {e}", stale.display()))?;
    }
    Ok(None)
}

/// How `route` routes a placed board.
#[derive(Debug, Clone, Default)]
pub struct RouteRequest {
    /// The router's work budget (`RouteOptions::work_budget`); `None` is no limit.
    pub route_budget: Option<u64>,
    /// The track margin over the file's.
    pub margin: Option<f64>,
    /// Told how far the router has got.
    pub progress: Option<fn(&str)>,
    /// The search's cost of a 45 degree bend over the router's own ([`Costs::turn`]).
    pub turn: Option<i64>,
    /// Try at most this many orders of the lines ([`RouteOptions::most_tries`]).
    pub tries: Option<usize>,
    /// Draw each stage of the try that gave the result, and the crowding map, as PNGs.
    pub stages: bool,
    /// Which tries follow a coarse plan ([`RouteOptions::plan`]); `None` is the router's own.
    pub plan: Option<CoarsePlan>,
    /// Which tries route the lines by class ([`RouteOptions::classes`]); `None` is the router's
    /// own.
    pub classes: Option<LineClasses>,
    /// The largest radius of an arc at a bend, in track widths ([`RouteOptions::arcs`]); `None`
    /// is the router's own, 0 draws no arcs.
    pub arcs: Option<f64>,
    /// The rounds of rip-up and re-route of whole nets ([`RouteOptions::rip_rounds`]); `None` is
    /// the router's own, 0 runs none.
    pub rip_rounds: Option<usize>,
    /// The weights of the quality objective ([`RouteOptions::weights`]); `None` is the router's
    /// own costs.
    pub weights: Option<netsmith_router::Weights>,
}

/// What `route` made of a placed board.
#[derive(Debug, Clone)]
pub struct Routed {
    pub board: netsmith_pcb::stage::Routed,
    /// The connections left, as `fab` lists them.
    pub left: Vec<String>,
    pub tries: usize,
    /// The router stopped when its work budget was spent (or it hung: [`Routed::hung`]).
    pub stopped: bool,
    /// The router hung: it was still working at its hang guard.
    pub hung: bool,
    /// The work the router did, in its unit (`RouteOptions::work_budget`).
    pub work: u64,
    pub elapsed: Duration,
    /// The files written, in the order written.
    pub written: Vec<PathBuf>,
}

/// Route the placed board of `file` the way `fab` does (its track margin first where there is
/// room, then the least track) and write its `.kicad_pcb`, `.kicad_pro` and `.svg` into `out`,
/// and `routing-failure.txt` and `routing-report.json` when connections are left (those of an
/// earlier run are removed when none are).
/// With [`RouteRequest::stages`] it also writes a PNG of each stage ([`picture::stage_file`])
/// and `crowding.png`; without it, those of an earlier run are removed.
pub fn route(
    file: PlacedFile,
    out: &Path,
    request: &RouteRequest,
    say: &dyn Fn(String),
) -> Result<Routed, String> {
    // The saved board is placed, and the router's seed: it holds the routes file's copper.
    let mut board = file.board;
    let margin = request.margin.unwrap_or(file.track_margin);
    let started = Instant::now();
    // The pads are drawn from the board as placed, before any copper.
    let painter = if request.stages {
        Some(picture::Painter::new(&board).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let base = RouteOptions {
        progress: request.progress,
        costs: Costs {
            turn: request.turn.unwrap_or(Costs::DEFAULT.turn),
        },
        most_tries: request.tries,
        snapshots: request.stages,
        plan: request.plan.unwrap_or(RouteOptions::default().plan),
        classes: request.classes.unwrap_or(RouteOptions::default().classes),
        arcs: request.arcs.unwrap_or(RouteOptions::default().arcs),
        rip_rounds: request
            .rip_rounds
            .unwrap_or(RouteOptions::default().rip_rounds),
        weights: request.weights,
        ..RouteOptions::default()
    };
    let routing = route_with_margin(&mut board, request.route_budget, base, margin, say);
    let elapsed = started.elapsed();
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let name = &board.placed.designed.name;
    let mut written = Vec::new();
    for (path, contents) in [
        (out.join(format!("{name}.kicad_pcb")), board.kicad_pcb()),
        (
            out.join(format!("{name}.kicad_pro")),
            board.designed().kicad_pro(),
        ),
        (
            out.join(format!("{name}.kicad_dru")),
            board.designed().kicad_dru(),
        ),
        (out.join(format!("{name}.svg")), render_svg(&board)),
    ] {
        fs::write(&path, contents).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(path);
    }
    let mut pictures: Vec<(&str, Vec<u8>)> = Vec::new();
    if let Some(painter) = &painter {
        for stage in &routing.stages {
            pictures.push((picture::stage_file(stage.after), painter.stage(stage)));
        }
        pictures.push((picture::CROWDING_FILE, painter.crowding(&routing.crowding)));
    }
    for file in picture::FILES {
        let path = out.join(file);
        match pictures.iter().find(|(f, _)| *f == file) {
            Some((_, png)) => {
                fs::write(&path, png).map_err(|e| format!("{}: {e}", path.display()))?;
                written.push(path);
            }
            None if path.exists() => {
                fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            None => {}
        }
    }
    let failure = out.join(ROUTING_FAILURE);
    let json = out.join(ROUTING_REPORT);
    if routing.left.is_empty() {
        for stale in [&failure, &json] {
            if stale.exists() {
                fs::remove_file(stale).map_err(|e| format!("{}: {e}", stale.display()))?;
            }
        }
    } else {
        let report = routing_failure(
            name,
            board.placed.designed.outline.min,
            &routing.left,
            routing.tries,
            &routing.why,
        );
        fs::write(&failure, report).map_err(|e| format!("{}: {e}", failure.display()))?;
        written.push(failure);
        fs::write(&json, routing_report(&routing.why, &routing.crowding))
            .map_err(|e| format!("{}: {e}", json.display()))?;
        written.push(json);
    }
    Ok(Routed {
        left: routing.left.lines.iter().map(ToString::to_string).collect(),
        tries: routing.tries,
        stopped: routing.stopped,
        hung: routing.hung,
        work: routing.work,
        elapsed,
        written,
        board,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_another_format_is_refused_with_what_to_do() {
        let e = from_json(r#"{"format": 0, "track_margin": 1.5, "board": {}}"#).unwrap_err();
        assert!(e.contains("format 0"), "{e}");
        assert!(e.contains("--save-placed"), "{e}");
        let e = from_json(r#"{"board": {}}"#).unwrap_err();
        assert!(e.contains("(none)"), "{e}");
        let e = from_json("not json").unwrap_err();
        assert!(e.starts_with("not a placed board"), "{e}");
    }

    /// Format 2 holds the design beside the board, so a board read back has its design's net
    /// intent, and the rules of its process, which the board's JSON does not hold.
    #[test]
    fn a_board_read_back_has_its_design_and_its_rules() {
        let mut board: netsmith_pcb::stage::Routed = serde_json::from_str(include_str!(
            "../../netsmith-pcb/tests/fixtures/led.board.json"
        ))
        .unwrap();
        let mut design = netsmith_core::Design {
            name: board.placed.designed.name.clone(),
            ..Default::default()
        };
        design.features.net_widths = vec![("GND".into(), 0.5)];
        board.placed.designed.design = netsmith_pcb::BoardDesign::new(std::sync::Arc::new(design));
        let text = to_json(&board, 1.5);
        let read = from_json(&text).unwrap();
        assert_eq!(read.track_margin, 1.5);
        assert_eq!(read.board, board);
        assert_eq!(read.board.designed().design(), board.designed().design());
        assert_eq!(
            read.board.placed.designed.rules,
            board.placed.designed.rules
        );
        assert_eq!(read.board.designed().track_width("GND"), 0.5);
    }
}
