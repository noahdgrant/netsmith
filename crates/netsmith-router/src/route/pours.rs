//! The stage that takes tracks off the pours of other nets, and puts them on their own net's.

use super::*;

impl<'a> Router<'a> {
    /// What a step of a line of `net` costs beyond its length on each layer in
    /// [`Self::off_the_pours`]: [`POUR`] on an outer layer another net is poured on, where the
    /// other outer layer is free of other nets' pours (where both are poured, either way cuts
    /// one). An inner signal layer has no pour and costs nothing (issue #833).
    pub(super) fn pour_costs(&self, net: usize) -> Vec<i64> {
        let name = &self.board.placed.designed.nets[net].name;
        let poured = |layer: LayerId| {
            self.board
                .placed
                .designed
                .pours
                .iter()
                .any(|p| p.layer == layer && &p.net != name)
        };
        let (front, back) = (poured(LayerId::Top), poured(LayerId::Bottom));
        let mut costs = vec![0; self.stack.len()];
        costs[FRONT] = if front && !back { POUR } else { 0 };
        costs[BACK] = if back && !front { POUR } else { 0 };
        costs
    }

    /// What a line's copper costs as the search counts it in [`Self::off_the_pours`]: its
    /// length, [`POUR`] more a step on another net's pour, and its vias at [`VIA`] and
    /// [`POUR_VIA`].
    pub(super) fn pour_cost(&self, r: &Routed) -> i64 {
        let cost = self.pour_costs(self.nets[r.line]);
        let steps: f64 = r
            .tracks
            .iter()
            .map(|t| {
                let extra = self.stack.index(t.layer).map_or(0, |l| cost[l]);
                t.from.distance(t.to) / PITCH * (STEP + extra) as f64
            })
            .sum();
        steps.round() as i64 + (VIA + POUR_VIA) * r.vias.len() as i64
    }

    /// The length of `r`'s track on another net's pour, in mm.
    pub(super) fn on_pour(&self, r: &Routed) -> f64 {
        let cost = self.pour_costs(self.nets[r.line]);
        r.tracks
            .iter()
            .filter(|t| self.stack.index(t.layer).is_some_and(|l| cost[l] > 0))
            .map(|t| t.from.distance(t.to))
            .sum()
    }

    /// Take track off other nets' pours on a try that routed every line (issue #431, S7): each
    /// line with track on one, the most first, is searched for again against the copper of all
    /// the others with a step on the pour paying [`POUR`], at the usual room and failing that at
    /// the least, and its new copper is kept only where it costs less so counted
    /// ([`Self::pour_cost`]). A line is never left unrouted, and a board with no such pour is
    /// unchanged. The nets of a diff pair ([`diff_pair_partners`]) are left as they are: moving
    /// one alone pulls it off its partner.
    pub(super) fn off_the_pours(&self, state: &mut State, attempt: usize, attempts: usize) {
        if (0..self.board.placed.designed.nets.len())
            .all(|n| self.pour_costs(n).iter().all(|&c| c == 0))
        {
            return;
        }
        let stage = self.stage.get();
        let failed_in = self.failed_in.borrow().clone();
        self.pouring.set(true);
        self.fine.set(true);
        for _ in 0..POUR_SWEEPS {
            let mut todo: Vec<(usize, f64)> = state
                .routed
                .iter()
                .filter(|r| self.partners[self.nets[r.line]].is_none())
                // On a try with classes, a decoupling or clock line keeps the copper its class
                // gave it, as a pair's does (issue #416).
                .filter(|r| !(self.classed.get() && self.class[r.line].protected()))
                .map(|r| (r.line, self.on_pour(r)))
                .filter(|&(_, mm)| mm > 0.0)
                .collect();
            todo.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let total = todo.len();
            for (k, (line, _)) in todo.into_iter().enumerate() {
                if self.out_of_time() {
                    break;
                }
                self.report(false, Some(&*state), || {
                    format!(
                        "routing, try {attempt} of {attempts}: off the pours, {k} of {total} lines"
                    )
                });
                let Some(at) = state.routed.iter().position(|r| r.line == line) else {
                    continue;
                };
                let old = state.routed.remove(at);
                let kept = match self
                    .try_line(line, state, &[], ROOM_LOOSE, false)
                    .or_else(|| self.try_line(line, state, &[], ROOM_TIGHT, false))
                {
                    Some((new, _)) if self.pour_cost(&new) < self.pour_cost(&old) => new,
                    _ => old,
                };
                state.routed.insert(at, kept);
            }
        }
        self.fine.set(false);
        self.pouring.set(false);
        *self.failed_in.borrow_mut() = failed_in;
        self.stage.set(stage);
    }

    /// Give each decoupling capacitor's pad on a poured return net its own via to the pour, on
    /// a try that routed every line (issue #431, S7): each line past [`Self::routed_lines`] (up to
    /// the lines that share vias) is
    /// searched for against all the other copper, as a pad's line to a plane is, and kept only
    /// if its track is at most [`RETURN_TRACK`] long and the net has no via within
    /// [`RETURN_TRACK`] of the pad already. Nothing else moves and no line is left.
    pub(super) fn to_the_pours(&self, state: &mut State) {
        if self.routed_lines == self.shared_from {
            return;
        }
        let stage = self.stage.get();
        let failed_in = self.failed_in.borrow().clone();
        self.fine.set(true);
        for line in self.routed_lines..self.shared_from {
            if self.out_of_time() {
                break;
            }
            let at = self.lines[line].from_at;
            let net = &self.lines[line].net;
            let near = state
                .routed
                .iter()
                .flat_map(|r| r.vias.iter())
                .any(|v| &v.net == net && v.at.distance(at) <= RETURN_TRACK);
            if near {
                continue;
            }
            if let Some((r, _)) = self.try_line(line, state, &[], ROOM_LOOSE, false) {
                let length: f64 = r.tracks.iter().map(|t| t.from.distance(t.to)).sum();
                if !r.tracks.is_empty() && length <= RETURN_TRACK {
                    state.routed.push(r);
                }
            }
        }
        self.fine.set(false);
        *self.failed_in.borrow_mut() = failed_in;
        self.stage.set(stage);
    }

    /// Route the lines a pour's fill made needless at the start ([`Router::held_from`], issue
    /// #1770) where the try's copper has cut the fill: the fill is worked out again round the
    /// copper the try routed, and each held line, shortest tree first, whose two pads the board
    /// with that copper (`stage::Routed::ratsnest_with_pieces`, what `routes show` and fab's list of
    /// unrouted connections read) does not join is routed, against all the other copper. The
    /// held lines are a spanning tree of their net, so those routed join every pad the fill no
    /// longer does. A held line that cannot be routed is left with the try's other lines.
    /// Nothing else moves, and a try whose fills still join every pad they joined is unchanged.
    pub(super) fn mend_pours(&self, state: &mut State) {
        if self.held_from == self.lines.len() {
            return;
        }
        let mut board = self.board.clone();
        for r in &state.routed {
            board.tracks.extend(r.tracks.iter().cloned());
            board.vias.extend(r.vias.iter().cloned());
        }
        let (_, pieces) = board.ratsnest_with_pieces();
        // Each held line's two ends, as indices of `pieces`; a net with no piece is joined.
        let at = |net: &str, pad: &netsmith_pcb::PadRef, p: Pt| {
            pieces
                .iter()
                .position(|q| q.net == net && &q.pad == pad && q.at.distance(p) < 1e-6)
        };
        let mut sets: Vec<usize> = (0..pieces.len()).collect();
        fn find(sets: &mut [usize], mut i: usize) -> usize {
            while sets[i] != i {
                sets[i] = sets[sets[i]];
                i = sets[i];
            }
            i
        }
        // Pads on one piece already are joined.
        for i in 0..pieces.len() {
            if let Some(j) = (0..i)
                .find(|&j| pieces[j].net == pieces[i].net && pieces[j].piece == pieces[i].piece)
            {
                let (a, b) = (find(&mut sets, i), find(&mut sets, j));
                sets[a] = b;
            }
        }
        let stage = self.stage.get();
        for line in self.held_from..self.lines.len() {
            let l = &self.lines[line];
            let (Some(a), Some(b)) = (at(&l.net, &l.from, l.from_at), at(&l.net, &l.to, l.to_at))
            else {
                continue;
            };
            let (ra, rb) = (find(&mut sets, a), find(&mut sets, b));
            if ra == rb {
                continue;
            }
            let found = if self.out_of_time() {
                None
            } else {
                self.try_line(line, state, &[], ROOM_LOOSE, false)
                    .or_else(|| self.try_line(line, state, &[], ROOM_TIGHT, false))
            };
            match found {
                Some((r, _)) => {
                    state.routed.push(r);
                    sets[ra] = rb;
                }
                None => state.failed.push(line),
            }
        }
        self.stage.set(stage);
    }
}
