//! The placed-board cache (`docs/spec/physical/05-the-routes-file.md` §4): one file for each
//! board of a source, `.netsmith/placed/<stem>.<board>.toml` in the project's folder (found as
//! the routes cache is, [`crate::kept_routes::KeptRoutes::beside_layout`]), holding what the
//! placer gave the board and the seed that placed it.
//!
//! Every run that places a board through [`crate::layout::place_cached`] reads it first: `fab`,
//! the commands that place a board to show or measure it, the editor, `layout capture` and
//! `layout regenerate`. When the file's key is the key of the run, the board is made again from
//! the poses it holds with no placing ([`netsmith_placer::board_from_arranged`]), and the
//! placer's report (the seed it found, the seeds that missed, the work it did) is the file's.
//! Otherwise the board is placed, and `fab`, the editor and `layout capture` keep a board a seed
//! placed for the next run; the commands that write nothing only read it
//! ([`PlacedCache::read_only`]).
//!
//! **It never changes a result** (P5 4.2). The key is a hash of every input of the search for a
//! seed: the board as the placer is handed it (the design, each part's footprint as loaded, the
//! options and requirements it keeps to: [`netsmith_pcb::stage::ToPlace`]), the design, the seeds
//! it may try, its budget and its objective, the source, and the layout file's table for the
//! board but for the place, turn and label of its unlocked entries. Those three do not change
//! which seed places the board or where the placer puts the rest: an unlocked entry is put where
//! it says after placing, and a fault about a part the layout file puts is the file's, not the
//! seed's. So a drag in the editor is a hit, and only what follows the search runs again: the
//! entries are put on the board, and a part with no entry that one of them covers is placed again
//! round them ([`crate::layout::place_cached`]). The key also holds the build of netsmith that
//! wrote it (its version, and the size and time of its executable), so a rebuilt netsmith places
//! again. A clean checkout, which has no file, places the same board.
//!
//! A file that does not hold the key is not used and the reason is said; one that cannot be read
//! is not used either. Nothing a person decides is in it: it is never committed (`.netsmith`
//! ignores itself), and deleting it costs one placement.

use std::path::{Path, PathBuf};

use netsmith_pcb::stage::ToPlace;
use netsmith_pcb::{DesignatorPlace, NmPt, Pose, Pt, Rect, ReferenceSide, Side};
use netsmith_placer::Arranged;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The folder of the files, in the project's folder.
pub const DIR: &str = ".netsmith/placed";

/// The format of the file: a change to what it holds or to what the key covers changes it.
const FORMAT: u32 = 1;

/// Where the placed-board cache of one source is.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCache {
    kept: crate::kept_routes::KeptRoutes,
    /// Whether a board placed now is kept: `fab`, the editor and `layout capture` keep it; a
    /// command that writes nothing only reads ([`PlacedCache::read_only`]).
    write: bool,
}

/// What [`crate::layout::place_cached`] did with the cache.
#[derive(Debug, Clone, PartialEq)]
pub struct CacheUse {
    /// The board's file.
    pub file: PathBuf,
    /// The board was made from the file, with no placing.
    pub hit: bool,
    /// Why the file there was not used (`None`: there was none, or it was used).
    pub not_used: Option<String>,
    /// Why the board placed now was not kept (`None`: it was kept, or it was a hit, or the
    /// command only reads the cache). A board no seed placed is not kept, and says so.
    pub not_kept: Option<String>,
}

impl CacheUse {
    /// What a command says of it, after `<board>: `: the file used, or why the one there was
    /// not; `None` when there is nothing to say (no file was there, and the new one was kept).
    pub fn note(&self) -> Option<String> {
        let file = self.file.display();
        if self.hit {
            return Some(format!(
                "placed as the placement cache keeps it ({file}: the same design, layout file and placer options)"
            ));
        }
        self.not_used
            .as_ref()
            .map(|why| format!("{file} is not used: {why}; placing again"))
    }
}

/// The key of a placement: the build that placed it and the hash of its inputs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Key {
    build: String,
    inputs: String,
}

/// What the file holds for a hit: the seed that placed the board, the seeds that missed before
/// it, the placer's work, and its poses by reference designator.
pub(crate) struct Hit {
    pub used: u64,
    pub missed: Vec<(u64, String)>,
    pub work: u64,
    pub arranged: Arranged,
}

/// The file's text.
#[derive(Serialize, Deserialize)]
struct Record {
    format: u32,
    /// The netsmith that placed it.
    build: String,
    /// The hash of the inputs.
    inputs: String,
    /// The source, from the project's folder with `/`.
    source: String,
    board: String,
    seed: SeedRecord,
    outline: [f64; 4],
    corner_radius: f64,
    /// Each part's pose before its designator was settled, in the order of the board's parts.
    parts: Vec<PoseRecord>,
}

#[derive(Serialize, Deserialize)]
struct SeedRecord {
    /// The seed that placed the board.
    used: u64,
    /// The units of work the placer did.
    work: u64,
    /// Each seed tried before it, with what blocked it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    missed: Vec<Missed>,
}

#[derive(Serialize, Deserialize)]
struct Missed {
    seed: u64,
    why: String,
}

#[derive(Serialize, Deserialize)]
struct PoseRecord {
    refdes: String,
    /// In nanometres.
    at: [i64; 2],
    /// In millionths of a degree.
    turn: i64,
    side: Side,
    text: ReferenceSide,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    designator: Option<DesignatorRecord>,
}

#[derive(Serialize, Deserialize)]
struct DesignatorRecord {
    at: [f64; 2],
    turn: f64,
}

impl PlacedCache {
    /// The cache of the source whose layout file is `layout` (`<stem>.pcb.toml`, which need not
    /// exist).
    pub fn beside_layout(layout: &Path) -> PlacedCache {
        PlacedCache {
            kept: crate::kept_routes::KeptRoutes::beside_layout(layout),
            write: true,
        }
    }

    /// The cache, read and never written: what a command that writes nothing places with.
    pub fn read_only(self) -> PlacedCache {
        PlacedCache {
            write: false,
            ..self
        }
    }

    /// Whether a board placed now is kept.
    pub fn writes(&self) -> bool {
        self.write
    }

    /// The file of `board`.
    pub fn file(&self, board: &str) -> PathBuf {
        let board = board.replace(['/', '\\'], "-");
        self.kept
            .root
            .join(DIR)
            .join(format!("{}.{board}.toml", self.kept.stem))
    }

    /// The seed the file of `board` says placed it, if there is a file of this source and it can
    /// be read: what `layout seed` offers to keep. It is not checked against the inputs.
    pub fn found_seed(&self, board: &str) -> Option<(u64, PathBuf)> {
        let file = self.file(board);
        let record: Record = toml::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
        (record.format == FORMAT && record.source == self.kept.source)
            .then_some((record.seed.used, file))
    }

    /// The hit of `board` for `key`, with the poses in the order of `refdes`: `Ok(None)` when
    /// there is no file, `Err` why the file is not used.
    pub(crate) fn look(
        &self,
        board: &str,
        key: &Key,
        refdes: &[&str],
    ) -> Result<Option<Hit>, String> {
        let file = self.file(board);
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let record: Record = toml::from_str(&text).map_err(|e| e.message().to_string())?;
        if record.format != FORMAT {
            return Err(format!(
                "it is of format {}, and this netsmith reads {FORMAT}",
                record.format
            ));
        }
        if record.source != self.kept.source {
            return Err(format!("it is of another source, {}", record.source));
        }
        if record.build != key.build {
            return Err(format!(
                "it was placed by another build of netsmith ({})",
                record.build
            ));
        }
        if record.inputs != key.inputs {
            return Err(
                "the design, the layout file or the placer's options changed since".to_string(),
            );
        }
        let names: Vec<&str> = record.parts.iter().map(|p| p.refdes.as_str()).collect();
        if names != refdes {
            return Err("its parts are not the board's".to_string());
        }
        let [x0, y0, x1, y1] = record.outline;
        Ok(Some(Hit {
            used: record.seed.used,
            missed: record
                .seed
                .missed
                .into_iter()
                .map(|m| (m.seed, m.why))
                .collect(),
            work: record.seed.work,
            arranged: Arranged {
                outline: Rect::new(Pt::new(x0, y0), Pt::new(x1, y1)),
                corner_radius: record.corner_radius,
                poses: record.parts.iter().map(PoseRecord::pose).collect(),
            },
        }))
    }

    /// Keep what the placer gave `board` for `key`: the seeds of `seeds`, and `arranged`, whose
    /// poses are of the parts `refdes`. Gives the file written.
    pub(crate) fn keep(
        &self,
        board: &str,
        key: &Key,
        seeds: &crate::layout::Seeds,
        refdes: &[&str],
        arranged: &Arranged,
    ) -> Result<PathBuf, String> {
        let file = self.file(board);
        let o = arranged.outline;
        let record = Record {
            format: FORMAT,
            build: key.build.clone(),
            inputs: key.inputs.clone(),
            source: self.kept.source.clone(),
            board: board.to_string(),
            seed: SeedRecord {
                used: seeds.used,
                work: seeds.work,
                missed: seeds
                    .missed
                    .iter()
                    .map(|(seed, why)| Missed {
                        seed: *seed,
                        why: why.clone(),
                    })
                    .collect(),
            },
            outline: [o.min.x, o.min.y, o.max.x, o.max.y],
            corner_radius: arranged.corner_radius,
            parts: refdes
                .iter()
                .zip(&arranged.poses)
                .map(|(r, pose)| PoseRecord::of(r, pose))
                .collect(),
        };
        let text = toml::to_string(&record).map_err(|e| e.to_string())?;
        let folder = self.kept.root.join(DIR);
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        crate::kept_routes::ignore_itself(&self.kept.root)?;
        crate::routes::write_atomic(&file, &text)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(file)
    }

    /// The key of placing `design` from `to_place` (the board handed the placer with the
    /// options of the first seed) under `seeding`, with the layout file's table `table` (`None`:
    /// no layout file) and whether it states the seed. `None` when the build of netsmith cannot
    /// be told: nothing is then read or kept.
    pub(crate) fn key(
        &self,
        design: &netsmith_core::Design,
        to_place: &ToPlace,
        seeding: &crate::layout::Seeding,
        table: Option<Option<&netsmith_pcb::BoardLayout>>,
        stated: bool,
    ) -> Option<Key> {
        let build = build()?;
        let mut hash = Sha256::new();
        let mut put = |name: &str, bytes: &[u8]| {
            hash.update((name.len() as u64).to_le_bytes());
            hash.update(name.as_bytes());
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        put("format", &FORMAT.to_le_bytes());
        put("source", self.kept.source.as_bytes());
        put(
            "design",
            serde_json::to_string(design)
                .unwrap_or_else(|e| format!("(not written: {e})"))
                .as_bytes(),
        );
        // Every field of the board and options the placer reads, footprints and all. Debug
        // output is the same for the same values within one build, and the build is in the key.
        put("to place", format!("{to_place:?}").as_bytes());
        put("seeds", &seeding.seeds.to_le_bytes());
        put("budget", format!("{:?}", seeding.budget).as_bytes());
        put(
            "objective",
            &seeding.routing_objective.to_bits().to_le_bytes(),
        );
        put("stated", &[u8::from(stated)]);
        let table = table.map(|t| t.map(without_unlocked_places));
        put("layout", format!("{table:?}").as_bytes());
        let inputs = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Some(Key { build, inputs })
    }
}

/// `table` with the place, turn and label of each unlocked entry cleared: the placer's search
/// does not read them ([`crate::layout::place_cached`]).
fn without_unlocked_places(table: &netsmith_pcb::BoardLayout) -> netsmith_pcb::BoardLayout {
    let mut table = table.clone();
    for entry in table.parts.values_mut().filter(|e| !e.lock) {
        entry.at = [0.0, 0.0];
        entry.turn = 0.0;
        entry.text = None;
        entry.designator = None;
    }
    table
}

/// The build of the running netsmith: its version, and the size and time of its executable, so
/// that a netsmith built again between releases places again. `None` when the executable
/// cannot be read.
fn build() -> Option<String> {
    static BUILD: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    BUILD
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let meta = std::fs::metadata(exe).ok()?;
            let time = meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?;
            Some(format!(
                "{} {} {}.{:09}",
                env!("CARGO_PKG_VERSION"),
                meta.len(),
                time.as_secs(),
                time.subsec_nanos()
            ))
        })
        .clone()
}

impl PoseRecord {
    fn of(refdes: &str, pose: &Pose) -> PoseRecord {
        PoseRecord {
            refdes: refdes.to_string(),
            at: [pose.at.x, pose.at.y],
            turn: pose.turn,
            side: pose.side,
            text: pose.reference_side,
            designator: pose.designator.map(|d| DesignatorRecord {
                at: [d.at.x, d.at.y],
                turn: d.turn,
            }),
        }
    }

    fn pose(&self) -> Pose {
        Pose {
            at: NmPt::new(self.at[0], self.at[1]),
            turn: self.turn,
            side: self.side,
            reference_side: self.text,
            designator: self.designator.as_ref().map(|d| DesignatorPlace {
                at: Pt::new(d.at[0], d.at[1]),
                turn: d.turn,
            }),
        }
    }
}
