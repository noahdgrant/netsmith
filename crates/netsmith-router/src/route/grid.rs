//! The grid, the windows and the masks: what a cell is open to, for one line.

use super::*;

/// Something that copper must keep clear of.
#[derive(Clone, Copy)]
pub(crate) enum Form {
    Rect(Rect),
    /// A track: its two ends, and half its width.
    Segment(Pt, Pt, f64),
    Circle(Pt, f64),
}

impl Form {
    /// How far a point is from the form's edge, zero inside it.
    pub(crate) fn distance(&self, p: Pt) -> f64 {
        match self {
            Form::Rect(r) => {
                let dx = (r.min.x - p.x).max(p.x - r.max.x).max(0.0);
                let dy = (r.min.y - p.y).max(p.y - r.max.y).max(0.0);
                dx.hypot(dy)
            }
            Form::Segment(a, b, half) => {
                let ab = *b - *a;
                let len2 = ab.x * ab.x + ab.y * ab.y;
                let t = if len2 == 0.0 {
                    0.0
                } else {
                    (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0)
                };
                let nearest = Pt::new(a.x + ab.x * t, a.y + ab.y * t);
                (p.distance(nearest) - half).max(0.0)
            }
            Form::Circle(c, radius) => (p.distance(*c) - radius).max(0.0),
        }
    }

    /// How far a track's centre line from `a` to `b` is from the form's edge, zero if it
    /// touches or crosses the form. Exact, not on the grid.
    pub(crate) fn distance_to_line(&self, a: Pt, b: Pt) -> f64 {
        match self {
            Form::Rect(r) => {
                let inside =
                    |p: Pt| r.min.x <= p.x && p.x <= r.max.x && r.min.y <= p.y && p.y <= r.max.y;
                if inside(a) || inside(b) {
                    return 0.0;
                }
                let corners = [
                    r.min,
                    Pt::new(r.max.x, r.min.y),
                    r.max,
                    Pt::new(r.min.x, r.max.y),
                ];
                (0..4)
                    .map(|k| line_gap(a, b, corners[k], corners[(k + 1) % 4]))
                    .fold(f64::MAX, f64::min)
            }
            Form::Segment(c, d, half) => (line_gap(a, b, *c, *d) - half).max(0.0),
            Form::Circle(c, radius) => (point_to_line(*c, a, b) - radius).max(0.0),
        }
    }

    pub(crate) fn bounds(&self) -> Rect {
        match self {
            Form::Rect(r) => *r,
            Form::Segment(a, b, half) => Rect::new(
                Pt::new(a.x.min(b.x), a.y.min(b.y)),
                Pt::new(a.x.max(b.x), a.y.max(b.y)),
            )
            .expanded(*half),
            Form::Circle(c, r) => Rect::new(*c, *c).expanded(*r),
        }
    }
}

/// How far a point is from the segment from `a` to `b`.
pub(super) fn point_to_line(p: Pt, a: Pt, b: Pt) -> f64 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0)
    };
    p.distance(Pt::new(a.x + ab.x * t, a.y + ab.y * t))
}

/// The least distance between the segments `a`-`b` and `c`-`d`, zero if they cross.
pub(super) fn line_gap(a: Pt, b: Pt, c: Pt, d: Pt) -> f64 {
    let side = |p: Pt, q: Pt, r: Pt| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(a, b, c), side(a, b, d));
    let (d3, d4) = (side(c, d, a), side(c, d, b));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    [
        point_to_line(a, c, d),
        point_to_line(b, c, d),
        point_to_line(c, a, b),
        point_to_line(d, a, b),
    ]
    .into_iter()
    .fold(f64::MAX, f64::min)
}

/// A set of the router's layers ([`Stack`]), by index: [`FRONT`], [`BACK`], then the inner
/// signal layers. `layers[l]` says whether layer `l` is in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Layers(u32);

impl Layers {
    /// Every layer: what a hole, a through-hole pad, a via and the board edge are on.
    pub(crate) const ALL: Layers = Layers(u32::MAX);

    /// The outer layers that are asked for, and no inner one.
    pub(crate) fn outer(front: bool, back: bool) -> Layers {
        Layers(u32::from(front) | (u32::from(back) << 1))
    }

    /// One layer.
    pub(crate) fn one(index: usize) -> Layers {
        Layers(1 << index)
    }

    /// The inner layers, and no outer one.
    pub(crate) fn inner() -> Layers {
        Layers(!0b11)
    }

    /// The layers of a pad that is on these outer faces: every layer for a through-hole pad,
    /// which has copper on each, else the face it is on.
    pub(crate) fn of_pad(front: bool, back: bool) -> Layers {
        if front && back {
            Layers::ALL
        } else {
            Layers::outer(front, back)
        }
    }

    /// The set with layer `index` too.
    pub(crate) fn with(self, index: usize) -> Layers {
        Layers(self.0 | 1 << index)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether the two sets share a layer.
    pub(crate) fn meets(self, other: Layers) -> bool {
        self.0 & other.0 != 0
    }
}

impl std::ops::Index<usize> for Layers {
    type Output = bool;

    fn index(&self, index: usize) -> &bool {
        if index < 32 && (self.0 >> index) & 1 == 1 {
            &true
        } else {
            &false
        }
    }
}

pub(crate) struct Obstacle {
    /// The net it carries, as an index into the board's nets.
    pub(crate) net: Option<usize>,
    pub(crate) layers: Layers,
    pub(crate) form: Form,
    /// The space other copper keeps from it, with the router's margin: for copper, the larger
    /// of the rules' clearance and its net's (issue #758).
    pub(crate) clearance: f64,
    /// Whether it is copper (a pad, a track, a via), which copper of a net with a larger
    /// clearance keeps that clearance from (issue #758); a hole, a mask opening, a keepout and
    /// the edge keep their own space whatever the net.
    pub(crate) copper: bool,
}

impl Obstacle {
    /// The space copper of a net whose clearance, with the router's margin, is `own` keeps
    /// from this: the larger of the two clearances when this is copper (issue #758).
    pub(crate) fn space(&self, own: f64) -> f64 {
        if self.copper {
            self.clearance.max(own)
        } else {
            self.clearance
        }
    }
}

pub(super) struct Grid {
    pub(super) origin: Pt,
    pub(super) nx: usize,
    pub(super) ny: usize,
}

impl Grid {
    pub(super) fn over(outline: &Rect) -> Grid {
        Grid {
            origin: outline.min,
            nx: (outline.width() / PITCH).floor() as usize + 1,
            ny: (outline.height() / PITCH).floor() as usize + 1,
        }
    }

    pub(super) fn centre(&self, i: usize, j: usize) -> Pt {
        Pt::new(
            self.origin.x + i as f64 * PITCH,
            self.origin.y + j as f64 * PITCH,
        )
    }

    /// The cell whose centre is nearest.
    pub(super) fn cell(&self, p: Pt) -> (usize, usize) {
        let i = ((p.x - self.origin.x) / PITCH).round().max(0.0) as usize;
        let j = ((p.y - self.origin.y) / PITCH).round().max(0.0) as usize;
        (i.min(self.nx - 1), j.min(self.ny - 1))
    }

    /// The cells of `window` within `reach` of the box.
    pub(super) fn cells_near(
        &self,
        window: &Window,
        bounds: &Rect,
        reach: f64,
    ) -> impl Iterator<Item = (usize, usize)> + use<> {
        let (i0, j0) = self.cell(add_scalar(bounds.min, -reach));
        let (i1, j1) = self.cell(add_scalar(bounds.max, reach));
        let (i0, j0) = (i0.max(window.i0), j0.max(window.j0));
        let (i1, j1) = (
            i1.min(window.i0 + window.nx - 1),
            j1.min(window.j0 + window.ny - 1),
        );
        (j0..=j1).flat_map(move |j| (i0..=i1).map(move |i| (i, j)))
    }
}

/// A rectangle of cells: the part of the grid a search is confined to. Most lines join pads
/// that are near each other, so most are routed in a small window; one that cannot be is
/// tried again in a larger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Window {
    pub(super) i0: usize,
    pub(super) j0: usize,
    pub(super) nx: usize,
    pub(super) ny: usize,
}

impl Window {
    pub(super) fn full(grid: &Grid) -> Window {
        Window {
            i0: 0,
            j0: 0,
            nx: grid.nx,
            ny: grid.ny,
        }
    }

    /// The cells within `margin` mm of the box that spans these spots.
    pub(super) fn around(grid: &Grid, spots: &[Spot], margin: f64) -> Window {
        let cells = (margin / PITCH).ceil() as usize;
        let (mut i0, mut j0, mut i1, mut j1) = (usize::MAX, usize::MAX, 0, 0);
        for &(i, j, _) in spots {
            (i0, j0, i1, j1) = (i0.min(i), j0.min(j), i1.max(i), j1.max(j));
        }
        let (i0, j0) = (i0.saturating_sub(cells), j0.saturating_sub(cells));
        let (i1, j1) = ((i1 + cells).min(grid.nx - 1), (j1 + cells).min(grid.ny - 1));
        Window {
            i0,
            j0,
            nx: i1 - i0 + 1,
            ny: j1 - j0 + 1,
        }
    }

    pub(super) fn cells(&self) -> usize {
        self.nx * self.ny
    }

    pub(super) fn contains(&self, i: usize, j: usize) -> bool {
        (self.i0..self.i0 + self.nx).contains(&i) && (self.j0..self.j0 + self.ny).contains(&j)
    }

    /// The cell's place in a vector over the window.
    pub(super) fn index(&self, i: usize, j: usize) -> usize {
        (j - self.j0) * self.nx + (i - self.i0)
    }

    pub(super) fn covers(&self, grid: &Grid) -> bool {
        *self == Window::full(grid)
    }
}

/// `p` moved by `by` along both axes.
pub(super) fn add_scalar(p: Pt, by: f64) -> Pt {
    Pt::new(p.x + by, p.y + by)
}

/// Which cells of a window a track, or a via, of one net may not use.
pub(super) struct Masks {
    pub(super) window: Window,
    /// By layer of the [`Stack`].
    pub(super) track: Vec<Vec<bool>>,
    pub(super) via: Vec<bool>,
    /// The cells a track at its full width may not use, when `track` is for the narrowest
    /// track the process makes: a track through a cell of this is necked down there. `None`
    /// when `track` is for the full width.
    pub(super) wide: Option<Vec<Vec<bool>>>,
    /// Of the necked cells, those near the line's own pads where only the process's least track
    /// fits: elsewhere a necked track is the width its current needs. `None` when the two are
    /// one width.
    pub(super) pinch: Option<Vec<Vec<bool>>>,
    /// Where a via could stand before [`Router::room_for_vias`] kept only the cells with room
    /// for a cluster: where the others of a cluster stand. `None` when it did not run.
    pub(super) via_alone: Option<Vec<bool>>,
    /// The cells inside a pad of the line's own net, by layer, where a path may turn by more
    /// than 45 degrees: the corner is inside the pad's copper (issue #415). Empty when unset.
    pub(super) free_turn: Vec<Vec<bool>>,
    /// How often lines have fought over each cell while the router negotiated, which makes
    /// a track through it dearer. Empty when it is not negotiating.
    pub(super) history: Vec<Vec<u8>>,
    /// Cells that other nets' routed copper keeps tracks and vias from, which a search for
    /// the nets least in the way may cross at a price.
    pub(super) soft: Option<Soft>,
    /// What a bend of 45 degrees costs ([`Costs::turn`]).
    pub(super) turn: i64,
    /// What a via costs, before what the passes add ([`VIA`], or the weights of a signal net,
    /// [`Weights`]).
    pub(super) via_cost: i64,
    /// What a step's length costs, in hundredths of [`STEP`] and [`DIAGONAL`]: 100, or the
    /// length weight of a signal net ([`Weights`]).
    pub(super) length: i64,
    /// The cells of other nets' escape lanes, which a track or a via of this line pays
    /// [`LANE_TRACK`] or [`LANE_VIA`] to use. `None` when there are none.
    pub(super) lane: Option<LaneCost>,
    /// What a track pays, beyond a step, on each cell by layer for the coarse plan
    /// ([`crate::plan`]): nothing in the line's corridor, and outside it the crowding of the
    /// cell's tile on that layer. `None` when the try follows no plan or nothing costs. The plan
    /// is of the outer layers: an inner layer has no entry and costs nothing.
    pub(super) off_plan: Option<Vec<Vec<i64>>>,
    /// For a net of a diff pair whose partner is routed, the cells beside the partner's tracks
    /// (in the band of [`Router::pair_band`] round their centre lines), by layer: a step onto one costs [`FOLLOW`]
    /// of its length, so the net runs beside its partner (issue #431, S9). Empty when unset.
    pub(super) follow: Vec<Vec<bool>>,
    /// The share of the octile distance the search's estimate is, as a fraction: whole, or
    /// [`FOLLOW`] where a step may cost that little.
    pub(super) estimate: (i64, i64),
    /// What a step costs beyond its length on each layer ([`POUR`] on another net's pour), and
    /// a via beyond [`VIA`] ([`POUR_VIA`]), in the pass off the pours; zero elsewhere.
    pub(super) pour: (Vec<i64>, i64),
    /// On a board with blind and buried vias (issue #1015), the cells where no via may have
    /// copper on each layer of the stack, and which layers the via between two layers is on
    /// ([`Stack::spans`]): a via may stand where it has room on its own layers. Empty and
    /// `None` on any other board, where `via` says where a via may stand.
    pub(super) via_on: Vec<Vec<bool>>,
    pub(super) spans: Option<SpanTable>,
}

pub(super) struct Soft {
    pub(super) track: Vec<Vec<bool>>,
    pub(super) via: Vec<bool>,
    /// What crossing costs, in hundredths of [`SOFT`] and [`SOFT_VIA`] ([`Router::soft_price`]).
    pub(super) price: i64,
}

impl Masks {
    /// Nothing in the way anywhere in the window, on the two outer layers.
    #[cfg(test)]
    pub(super) fn open(window: Window) -> Masks {
        Masks::open_on(window, 2)
    }

    /// Nothing in the way anywhere in the window, on `layers` layers.
    pub(super) fn open_on(window: Window, layers: usize) -> Masks {
        Masks {
            window,
            track: vec![vec![false; window.cells()]; layers],
            via: vec![false; window.cells()],
            wide: None,
            pinch: None,
            via_alone: None,
            free_turn: vec![Vec::new(); layers],
            history: vec![Vec::new(); layers],
            soft: None,
            turn: TURN,
            via_cost: VIA,
            length: 100,
            lane: None,
            off_plan: None,
            follow: vec![Vec::new(); layers],
            estimate: (1, 1),
            pour: (vec![0; layers], 0),
            via_on: Vec::new(),
            spans: None,
        }
    }

    /// Whether a via from layer `from` to layer `to` may stand on the cell: where the masks
    /// leave room for a through via, or on a board with blind and buried vias where they leave
    /// room on the layers of the via between the two (issue #1015). A line whose current needs
    /// vias side by side keeps to the through vias [`Router::room_for_vias`] leaves room for.
    pub(super) fn via_open(&self, i: usize, j: usize, from: usize, to: usize) -> bool {
        let at = self.at(i, j);
        match &self.spans {
            Some(spans) if !self.via_on.is_empty() && self.via_alone.is_none() => {
                let (on, _) = spans[from][to];
                (0..self.layers()).all(|l| !on[l] || !self.via_on[l][at])
            }
            _ => !self.via[at],
        }
    }

    /// How many layers the search runs on.
    pub(super) fn layers(&self) -> usize {
        self.track.len()
    }

    pub(super) fn at(&self, i: usize, j: usize) -> usize {
        self.window.index(i, j)
    }

    /// Whether a path may turn by more than 45 degrees on the cell: it is inside a pad of the
    /// line's net.
    pub(super) fn turns_freely(&self, layer: usize, i: usize, j: usize) -> bool {
        self.free_turn
            .get(layer)
            .and_then(|f| f.get(self.at(i, j)))
            .copied()
            .unwrap_or(false)
    }

    /// Whether a track on the cell has to be necked down.
    pub(super) fn necked(&self, layer: usize, i: usize, j: usize) -> bool {
        self.wide.as_ref().is_some_and(|w| w[layer][self.at(i, j)])
    }

    /// How narrow a track on the cell is: 0 at full width, 1 necked to the width its current
    /// needs, 2 pinched to the process's least.
    pub(super) fn neck(&self, layer: usize, i: usize, j: usize) -> u8 {
        if self.pinch.as_ref().is_some_and(|p| p[layer][self.at(i, j)]) {
            2
        } else {
            u8::from(self.necked(layer, i, j))
        }
    }

    /// What it costs, beyond a step, to put a track on a cell that other nets' routed copper
    /// keeps tracks from.
    pub(super) fn soft_cost(&self, layer: usize, i: usize, j: usize) -> i64 {
        match &self.soft {
            Some(soft) if soft.track.get(layer).is_some_and(|t| t[self.at(i, j)]) => {
                SOFT * soft.price / 100
            }
            _ => 0,
        }
    }

    /// The same for a via.
    pub(super) fn soft_via_cost(&self, i: usize, j: usize) -> i64 {
        match &self.soft {
            Some(soft) if soft.via[self.at(i, j)] => SOFT_VIA * soft.price / 100,
            _ => 0,
        }
    }

    /// What a step of `length` costs onto a cell: less by [`FOLLOW`] on a cell beside a
    /// pair's partner.
    pub(super) fn follow_cost(&self, layer: usize, i: usize, j: usize, length: i64) -> i64 {
        match self.follow.get(layer).and_then(|f| f.get(self.at(i, j))) {
            Some(true) => length * FOLLOW.0 / FOLLOW.1,
            _ => length,
        }
    }

    /// What it costs, beyond a step, to put a track on a cell of another net's escape lane.
    pub(super) fn lane_cost(&self, layer: usize, i: usize, j: usize) -> i64 {
        match &self.lane {
            Some(lane) if lane.track.get(layer).is_some_and(|t| t[self.at(i, j)]) => LANE_TRACK,
            _ => 0,
        }
    }

    /// The same for a via.
    pub(super) fn lane_via_cost(&self, i: usize, j: usize) -> i64 {
        match &self.lane {
            Some(lane) if lane.via[self.at(i, j)] => LANE_VIA,
            _ => 0,
        }
    }

    /// What it costs, beyond a step, to put a track on a cell for the coarse plan.
    pub(super) fn off_plan_cost(&self, layer: usize, i: usize, j: usize) -> i64 {
        self.off_plan
            .as_ref()
            .and_then(|cost| cost.get(layer))
            .map_or(0, |cost| cost[self.at(i, j)])
    }

    /// What it costs, beyond a step, to put a track on the cell.
    pub(super) fn history_cost(&self, layer: usize, i: usize, j: usize) -> i64 {
        self.history
            .get(layer)
            .and_then(|h| h.get(self.at(i, j)))
            .map_or(0, |&h| i64::from(h) * HISTORY_COST)
    }
}

/// How far from an obstacle a mask keeps a track and a via: the room beyond the rules, and
/// the width the track is drawn at.
#[derive(Clone, Copy)]
pub(super) struct Reach {
    pub(super) room: f64,
    pub(super) width: f64,
    /// The clearance of the net the track is of, with the router's margin (issue #758).
    pub(super) clearance: f64,
}

impl Reach {
    /// The key of the masks of the fixed copper made for this reach.
    pub(super) fn key(&self) -> (u64, u64, u64) {
        (
            self.room.to_bits(),
            self.width.to_bits(),
            self.clearance.to_bits(),
        )
    }
}

/// Everything copper must keep clear of, apart from what has been routed.
pub(crate) struct Obstacles {
    pub(crate) list: Vec<Obstacle>,
    /// Where no via may go whatever its net, and how far from the box: a via does not sit
    /// on a pad, and keeps further from the holes of through-hole pads.
    pub(super) via_keepouts: Vec<(Form, f64)>,
}

/// How many obstacles keep each cell of a window from tracks on each layer, and from vias.
/// A cell is open when its count is zero. Counting is what lets one net's own pads be taken
/// away again from counts made for all of them.
pub(super) struct Counts {
    pub(super) window: Window,
    pub(super) track: Vec<Vec<u16>>,
    pub(super) via: Vec<u16>,
    /// On a board with blind and buried vias, what keeps a via's copper from each layer
    /// (issue #1015); empty on any other board.
    pub(super) via_on: Vec<Vec<u16>>,
}

impl Counts {
    pub(super) fn new(window: Window, layers: usize) -> Counts {
        Counts {
            window,
            track: vec![vec![0; window.cells()]; layers],
            via: vec![0; window.cells()],
            via_on: Vec::new(),
        }
    }

    /// The same, counting for each layer too where a via may not have copper.
    pub(super) fn with_spans(window: Window, layers: usize, spans: bool) -> Counts {
        let mut counts = Counts::new(window, layers);
        if spans {
            counts.via_on = vec![vec![0; window.cells()]; layers];
        }
        counts
    }

    /// One more obstacle to a via on every layer at `at`.
    fn block_via(&mut self, at: usize) {
        self.via[at] += 1;
        for on in &mut self.via_on {
            on[at] += 1;
        }
    }

    /// Add one (`up`) or take away one obstacle's reach: the cells within the rules' space
    /// of it, plus the room, for a track of `width` and for a via.
    pub(super) fn stamp(
        &mut self,
        grid: &Grid,
        rules: &netsmith_pcb::Rules,
        o: &Obstacle,
        reach: Reach,
        up: bool,
    ) {
        let Reach {
            room,
            width,
            clearance,
        } = reach;
        let window = self.window;
        let space = o.space(clearance);
        let track_reach = space + width / 2.0 + room;
        let via_reach = space + rules.via_diameter / 2.0 + room;
        let bounds = o.form.bounds();
        let far = track_reach.max(via_reach);
        // Most obstacles are nowhere near a small window.
        let corner = |i: usize, j: usize| grid.centre(i, j);
        let seen = Rect::new(
            corner(window.i0, window.j0),
            corner(window.i0 + window.nx - 1, window.j0 + window.ny - 1),
        );
        if !seen.expanded(PITCH).overlaps(&bounds.expanded(far)) {
            return;
        }
        // Look as far as either goes: a track wider than a via reaches further than it.
        for (i, j) in grid.cells_near(&window, &bounds, far) {
            let d = o.form.distance(grid.centre(i, j));
            let at = window.index(i, j);
            let bump = |c: &mut u16| {
                if up {
                    *c += 1;
                } else {
                    *c -= 1;
                }
            };
            if d < track_reach {
                for (layer, track) in self.track.iter_mut().enumerate() {
                    if o.layers[layer] {
                        bump(&mut track[at]);
                    }
                }
            }
            if d < via_reach {
                bump(&mut self.via[at]);
                for (layer, on) in self.via_on.iter_mut().enumerate() {
                    if o.layers[layer] {
                        bump(&mut on[at]);
                    }
                }
            }
        }
    }

    pub(super) fn stamp_keepout(&mut self, grid: &Grid, form: &Form, reach: f64) {
        for (i, j) in grid.cells_near(&self.window, &form.bounds(), reach) {
            if form.distance(grid.centre(i, j)) < reach {
                let at = self.window.index(i, j);
                self.block_via(at);
            }
        }
    }
}

/// What the copper that never moves keeps cells from, over the whole board, for one room
/// and track width: the board's edge, the pads, the holes and the keepouts.
pub(super) struct Base {
    pub(super) counts: Counts,
}

impl Base {
    pub(super) fn new(
        board: &netsmith_pcb::stage::Routed,
        grid: &Grid,
        fixed: &Obstacles,
        reach: Reach,
        layers: usize,
    ) -> Base {
        let mut counts =
            Counts::with_spans(Window::full(grid), layers, board.designed().has_spans());
        let (outline, rules) = (&board.placed.designed.outline, &board.placed.designed.rules);
        // The grid lies over the outline's bounding box; a cell outside a polygon outline
        // (in a notch, past an arc) is closed to everything, as a cell off the box is.
        let polygon = board.placed.designed.polygon.as_ref();
        for j in 0..grid.ny {
            for i in 0..grid.nx {
                let p = grid.centre(i, j);
                if !outline.contains(&Rect::new(p, p)) || polygon.is_some_and(|s| !s.contains(p)) {
                    let at = counts.window.index(i, j);
                    for track in &mut counts.track {
                        track[at] += 1;
                    }
                    counts.block_via(at);
                }
            }
        }
        for o in &fixed.list {
            counts.stamp(grid, rules, o, reach, true);
        }
        for (form, keep) in &fixed.via_keepouts {
            counts.stamp_keepout(grid, form, *keep);
        }
        Base { counts }
    }
}

/// The cells of `window` that a track, or a via, of `net` may not use: what never moves
/// (`base`, less the net's own pads, `own`), the copper routed so far of other nets
/// (`routed`), and the keep-outs of the holes of routed vias (`keepouts`).
#[allow(clippy::too_many_arguments)]
pub(super) fn masks_for(
    grid: &Grid,
    window: Window,
    board: &netsmith_pcb::stage::Routed,
    base: &Base,
    own: &[&Obstacle],
    routed: &[&Obstacle],
    keepouts: &[(Form, f64)],
    net: usize,
    reach: Reach,
) -> Masks {
    let rules = &board.placed.designed.rules;
    let layers = base.counts.track.len();
    let from = &base.counts;
    let mut counts = Counts::with_spans(window, layers, !from.via_on.is_empty());
    for layer in 0..layers {
        copy_window(&from.track[layer], &mut counts.track[layer], grid, window);
    }
    copy_window(&from.via, &mut counts.via, grid, window);
    for (whole, out) in from.via_on.iter().zip(counts.via_on.iter_mut()) {
        copy_window(whole, out, grid, window);
    }
    for o in own {
        counts.stamp(grid, rules, o, reach, false);
    }
    for o in routed.iter().filter(|o| o.net != Some(net)) {
        counts.stamp(grid, rules, o, reach, true);
    }
    for (form, keep) in keepouts {
        counts.stamp_keepout(grid, form, *keep);
    }
    let mut m = Masks::open_on(window, layers);
    for layer in 0..layers {
        m.track[layer] = counts.track[layer].iter().map(|&c| c > 0).collect();
    }
    m.via = counts.via.iter().map(|&c| c > 0).collect();
    m.via_on = counts
        .via_on
        .iter()
        .map(|on| on.iter().map(|&c| c > 0).collect())
        .collect();
    m
}

/// The rows of a window out of counts over the whole grid.
pub(super) fn copy_window(whole: &[u16], out: &mut [u16], grid: &Grid, window: Window) {
    for j in 0..window.ny {
        let from = (window.j0 + j) * grid.nx + window.i0;
        out[j * window.nx..(j + 1) * window.nx].copy_from_slice(&whole[from..from + window.nx]);
    }
}
