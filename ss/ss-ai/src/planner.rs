//! `SSAI::cRoutePlanner` (vtable `0xbc4e3c`): where a car is on the AI lane and which sections it will drive next. Rust transcription of the
//! executable's code, every function replayed against the interpreter in `tools/ai/golden_planner.py` (`ss-sandbox/tests/lane.rs`).
//!
//! * the route is a queue of at most 8 sections, the front being the section of the car (`0xa47bf0` push, `0xa47c10` pop, `0xa47c50` front test);
//! * `update` (`0x52dcc0` + base `0xa486d0`): builds the query from the car record (`0x52db90`, two random draws), refreshes the position
//!   hypotheses (`0x52e170`, `0x52e370`, seed `0xa48ba0`), takes the hypothesis closest in route distance among those on the front section, then
//!   the second section (popping the front), then a hypothesis on a section of positive weight (`0xa493e0` + `0xa49300`), and as last resort the
//!   tree search of `0x52dd90`;
//! * every accepted position runs the post-hook `0xa491b0`, which extends the route while it is shorter than the look-ahead (`0xa48af0`): the next
//!   section is chosen among the successors by weight (`0xa489b0`, `0xa48f70` with the quicksort `0xa485b0`; the weight is `0x52e5b0`);
//! * the timer `+0x94` re-plans the route (`0x52dc40`, `0xa49300`) only after a powerplay (the car flag `+0x16a0` arms it).
//!
//! The random object is the car's (`car+0x58`): a multiplicative generator modulo 2^30 (`0x576500`, `0x576540`); its owner and seeding are
//! unread, the sandbox gives each planner an object seeded with the constructor defaults **[inf]**. The table of the other cars' routes
//! (`car+0x12f0`, count `car+0x15f0`) has readers only (`0x52e0b0`): it is empty, the crowd term of the weight is the constant 1.6.
#![allow(clippy::manual_clamp, clippy::assign_op_pattern)]

use crate::lane::{Lane, Position};

pub const ROUTE_CAP: usize = 8;
pub const HYP_CAP: usize = 16;
/// `0xbc3c84`: look-ahead of the route, metres.
pub const LOOKAHEAD: f32 = 100.0;
const BIG: f32 = 9.0e30;

/// The multiplicative generator of the engine (`0x576500` / `0x576540`): `state' = (state * mult mod 2^30) + 1`.
#[derive(Debug, Clone)]
pub struct Rng {
    pub state: u32,
    pub mult: u32,
}

impl Default for Rng {
    fn default() -> Self {
        Rng { state: 0x075b_cd15, mult: 0x01df_5e0d }
    }
}

impl Rng {
    fn step(&mut self) -> u32 {
        let (a, b) = (self.state as i32, self.mult as i32);
        let (al, bl) = ((a & 0x7fff) as u32, (b & 0x7fff) as u32);
        let mut x = ((a >> 15) as u32).wrapping_mul(bl);
        let y = ((b >> 15) as u32).wrapping_mul(al);
        x = x.wrapping_add(y) << 15 & 0xffff_8000;
        self.state = x.wrapping_add(bl.wrapping_mul(al)).wrapping_add(1) & 0x3fff_ffff;
        self.state
    }

    /// `0x576540`: a float in [0, max).
    pub fn float(&mut self, max: f32) -> f32 {
        let s = self.step();
        ((s as f64 * max as f64) as f32) * f32::from_bits(0x3080_0000)
    }

    /// `0xa48f70`: an index below `n` from the high bits.
    pub fn index(&mut self, n: usize) -> usize {
        let s = self.step() as i32;
        (((s >> 15).wrapping_mul(n as i32)) >> 15) as usize
    }
}

/// The fields of the car record the planner reads (`car+4` dt, `+8` position, `+0x38` heading, `+0x48` velocity, `+0x1618` skill, `+0x169d`,
/// `+0x16a0`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CarInput {
    pub dt: f32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub heading: [f32; 3],
    pub skill: f32,
    pub flag_169d: bool,
    pub flag_16a0: bool,
}

/// Difficulty block values the planner reads: `+0x78` / `+0x7c`, the time to re-plan after a powerplay at skill 0 and 1 (`mgr+0x50` base).
#[derive(Debug, Clone, Copy)]
pub struct Replan {
    pub skill0: f32,
    pub skill1: f32,
}

/// Row 1 of the rotation matrix of a quaternion as `0x576770` computes it.
fn matrix_row1(q: [f32; 4]) -> [f32; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (tz, ty, tx) = (z * 2.0, y * 2.0, x * 2.0);
    let zz2 = z * tz;
    let xx2 = x * tx;
    let yz2 = y * tz;
    let xy2 = x * ty;
    let wx2 = w * tx;
    let wz2 = w * tz;
    [xy2 - wz2, 1.0 - (zz2 + xx2), wx2 + yz2]
}

/// `0x430d70`: unit vector, zero for a zero vector.
fn normalize_zero(v: [f32; 3]) -> [f32; 3] {
    let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    let s = if len != 0.0 { 1.0 / len } else { 0.0 };
    [v[0] * s, s * v[1], s * v[2]]
}

/// `0x42cb70`: unit vector, unchanged for a zero vector.
fn normalize_keep(v: [f32; 3]) -> [f32; 3] {
    let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    if len == 0.0 {
        return v;
    }
    let s = 1.0 / len;
    [v[0] * s, s * v[1], s * v[2]]
}

#[derive(Debug, Clone, Default)]
pub struct Planner {
    /// Sections ahead, the front is the section of the car.
    pub route: Vec<usize>,
    /// `+0x50`: the position of the car on the lane (None while invalid).
    pub pos: Option<Position>,
    pub hyps: Vec<Position>,
    /// `+0x74`.
    pub lookahead: f32,
    /// `+0x78`: seconds since the last full search.
    pub acc: f32,
    /// `+0x7c`: the link changed at the last update.
    pub changed: bool,
    /// `+0x7d`: the route end is a fork.
    pub fork: bool,
    /// `+0x94`: re-plan timer (-1000 = idle).
    pub timer: f32,
    /// The query (`+0x88`): position, velocity, heading, skill and flag of the car.
    q: Query,
}

#[derive(Debug, Clone, Copy, Default)]
struct Query {
    pos: [f32; 3],
    vel: [f32; 3],
    dir_x: f32,
    dir_z: f32,
    flag56: bool,
    skill: f32,
}

impl Planner {
    pub fn new() -> Planner {
        Planner { lookahead: LOOKAHEAD, timer: -1000.0, ..Default::default() }
    }

    pub fn position(&self) -> Option<&Position> {
        self.pos.as_ref()
    }

    /// `0xa462c0`: the planner position when it is valid: set, and its section is in the route.
    pub fn valid_position(&self, lane: &Lane) -> Option<&Position> {
        self.pos.as_ref().filter(|p| self.route.contains(&lane.links[p.link].section))
    }

    fn front_is(&self, sec: usize) -> bool {
        self.route.first() == Some(&sec)
    }

    /// `0xa49300`'s tail and `0xa491b0`: lengths.
    fn section_len(lane: &Lane, s: usize) -> f32 {
        lane.sections[s].length
    }

    fn weight_sec(&self, lane: &Lane, sec: usize, rng: &mut Rng) -> f32 {
        let q = self.q;
        weight(lane, sec, &q, rng)
    }

    /// `0x52db90` (with `0xa47d90`): rebuilds the query from the car record. Two draws of the car's generator; the flags it would set at `+0x54` /
    /// `+0x55` are cleared right after.
    fn build_query(&mut self, car: &CarInput, rng: &mut Rng) {
        self.q = Query { pos: car.pos, vel: car.vel, dir_x: car.heading[0], dir_z: car.heading[2], flag56: car.flag_169d, skill: car.skill };
        let _ = rng.float(1.0);
        let _ = rng.float(1.0);
    }

    /// `0xa1d290`-based remaining distance of the section of `pos`: section length minus the distance of the position from its start.
    fn remaining_in_section(lane: &Lane, pos: &Position) -> f32 {
        let l = &lane.links[pos.link];
        let total = l.distance + lane.length_at(pos.link, pos.lateral) * pos.along;
        Self::section_len(lane, l.section) - total
    }

    /// `0xa463a0`: distance of the position from the start of the route's first section.
    fn route_distance(&self, lane: &Lane, pos: &Position) -> f32 {
        let sec = lane.links[pos.link].section;
        let mut sum = 0.0f32;
        for &s in &self.route {
            if s == sec {
                break;
            }
            sum = Self::section_len(lane, s) + sum;
        }
        let l = &lane.links[pos.link];
        let t = lane.length_at(pos.link, pos.lateral) * pos.along;
        (l.distance + t) + sum
    }

    /// `0xa491b0`: after a position was accepted, extend the route while it is shorter than the look-ahead.
    fn post_hook(&mut self, lane: &Lane, pos: &Position, rng: &mut Rng) {
        let mut remaining = Self::remaining_in_section(lane, pos);
        if 0.0 > remaining {
            remaining = 0.0;
        }
        let mut sum = remaining;
        for &s in self.route.iter().skip(1) {
            sum = Self::section_len(lane, s) + sum;
        }
        if self.lookahead > sum {
            let deficit = self.lookahead - sum;
            self.extend(lane, deficit, rng);
            return;
        }
        if self.fork {
            let last = *self.route.last().unwrap();
            if 15.0 > sum - Self::section_len(lane, last) {
                self.fork = false;
            }
        }
    }

    /// `0xa48af0`.
    fn extend(&mut self, lane: &Lane, mut deficit: f32, rng: &mut Rng) {
        if !(deficit > 0.0) {
            return;
        }
        let Some(&(mut last)) = self.route.last() else { return };
        while self.route.len() != ROUTE_CAP {
            self.fork = lane.sections[last].next.len() > 1;
            let Some(next) = self.choose_next(lane, last, rng) else { break };
            self.route.push(next);
            deficit = deficit - Self::section_len(lane, next);
            last = next;
            if !(deficit > 0.0) {
                break;
            }
        }
    }

    /// `0xa489b0` + `0xa48f70`.
    fn choose_next(&mut self, lane: &Lane, from: usize, rng: &mut Rng) -> Option<usize> {
        let cands: Vec<usize> = lane.sections[from].next.iter().take(4).copied().collect();
        match cands.len() {
            0 => return None,
            1 => return Some(cands[0]),
            _ => {}
        }
        let mut list: Vec<(usize, f32)> = Vec::new();
        for (i, &s) in cands.iter().enumerate() {
            let w = self.weight_sec(lane, s, rng);
            if w > 0.0 {
                list.push((i, w));
            }
        }
        match list.len() {
            0 => return Some(cands[0]),
            1 => return Some(cands[list[0].0]),
            _ => {}
        }
        let n = list.len();
        quicksort(&mut list, 0, n as i32 - 1);
        let diff = list[0].1 - list[1].1;
        let ad = if 0.0 > diff { -0.0 - diff } else { diff };
        if !(1.0e-6 >= ad) {
            return Some(cands[list[0].0]);
        }
        let mut ties = 1usize;
        for k in 0..n - 1 {
            let d = list[k].1 - list[k + 1].1;
            let a = if 0.0 > d { -0.0 - d } else { d };
            if 1.0e-6 < a {
                break;
            }
            ties += 1;
        }
        let pick = rng.index(ties);
        Some(cands[list[pick].0])
    }

    /// `0xa49300`: jump onto the hypothesis `h`: the route restarts at its section and is extended to the look-ahead.
    fn jump(&mut self, lane: &Lane, h: Position, rng: &mut Rng) {
        self.route.clear();
        let l = &lane.links[h.link];
        self.route.push(l.section);
        self.pos = Some(h.clone());
        let total = l.distance + lane.length_at(h.link, h.lateral) * h.along;
        let deficit = self.lookahead - (Self::section_len(lane, l.section) - total);
        if deficit > 0.0 {
            self.extend(lane, deficit, rng);
        }
    }

    /// `0xa493e0`.
    fn try_weighted(&mut self, lane: &Lane, rng: &mut Rng) -> Option<Position> {
        let hyps = self.hyps.clone();
        for h in hyps {
            let w = self.weight_sec(lane, lane.links[h.link].section, rng);
            if w > 1.0e-4 {
                let wp = lane.world(&h);
                let dy = wp[1] - self.q.pos[1];
                let ady = if 0.0 > dy { -0.0 - dy } else { dy };
                if 2.0 > ady {
                    self.jump(lane, h.clone(), rng);
                    return Some(h);
                }
            }
        }
        None
    }

    /// `0x52e370`: adds the projection of `p` on the plane of `link` as a hypothesis.
    fn add_hypothesis(&mut self, lane: &Lane, link: usize, p: [f32; 3]) -> bool {
        if self.hyps.len() == HYP_CAP {
            return false;
        }
        let l = &lane.links[link];
        let n = matrix_row1(l.quat);
        let s = lane.nodes[l.start].pos;
        let dot = (s[2] * n[2] + s[1] * n[1]) + s[0] * n[0];
        let plane = [n[0], n[1], n[2], -0.0 - dot];
        let p0 = [p[0], p[1] - 1000.0, p[2]];
        let p1 = [p[0], p[1] + 1000.0, p[2]];
        let Some(t) = ray_plane(plane, p1, p0) else { return false };
        let pt = [0.0 * t + p[0], (p0[1] - p1[1]) * t + p1[1], 0.0 * t + p[2]];
        let mut pos = lane.position_on(link, pt);
        if -0.0001 > pos.lateral {
            pos.lateral = 0.0;
        } else if pos.lateral > f32::from_bits(0x3f80_0347) {
            pos.lateral = 1.0;
        }
        if -0.0001 > pos.along {
            pos.along = 0.0;
        } else if pos.along > f32::from_bits(0x3f80_0347) {
            pos.along = 1.0;
        }
        self.hyps.push(pos);
        true
    }

    /// `0x52e170`: keeps the hypotheses within 2 (squared metric) of the car, expands the others to their neighbours, reseeds when none is left.
    fn update_hypotheses(&mut self, lane: &Lane, p: [f32; 3]) {
        if !self.hyps.is_empty() {
            let mut kept: Vec<usize> = Vec::new();
            'outer: for h in self.hyps.clone() {
                if kept.len() >= HYP_CAP {
                    break;
                }
                if 2.0 >= lane.metric(h.link, p) {
                    kept.push(h.link);
                    continue;
                }
                let l = &lane.links[h.link];
                let before = kept.len();
                for &nl in &l.next {
                    if 2.0 >= lane.metric(nl, p) {
                        if kept.len() >= HYP_CAP {
                            break 'outer;
                        }
                        kept.push(nl);
                    }
                }
                if before == kept.len() {
                    for &pl in &l.prev {
                        if 2.0 >= lane.metric(pl, p) {
                            if kept.len() >= HYP_CAP {
                                break 'outer;
                            }
                            kept.push(pl);
                        }
                    }
                }
            }
            self.hyps.clear();
            for l in kept {
                self.add_hypothesis(lane, l, p);
            }
        }
        if self.hyps.is_empty() {
            self.reseed(lane, p);
        }
    }

    /// `0xa48ba0`.
    fn reseed(&mut self, lane: &Lane, p: [f32; 3]) {
        self.hyps.clear();
        for l in lane.seed(p) {
            self.add_hypothesis(lane, l, p);
        }
    }

    /// `0x52dc80`: a link outside the route is accepted when its section has weight.
    fn on_left_route(&mut self, lane: &Lane, link: usize, rng: &mut Rng) -> bool {
        self.weight_sec(lane, lane.links[link].section, rng) > 1.0e-5
    }

    /// `0x52dd90`: the position from the tree search, or by dead reckoning along the link when the car is off every link box. `true` when
    /// the planner position was handed to the post-hook (the exe returns a pointer to it), `false` for a null return.
    fn update_position(&mut self, lane: &Lane, dt: f32, rng: &mut Rng) -> bool {
        let q = self.q;
        self.acc = dt + self.acc;
        let (near, far) = lane.search(q.pos, 10.0, 1.5, true);
        let found = if near.is_some() {
            near
        } else {
            let (n2, f2) = lane.search(q.pos, 10.0, 1.5, false);
            n2.or(far).or(f2)
        };
        if !(self.acc > 1.0) && found.is_none() && self.pos.as_ref().is_some_and(|p| self.front_is(lane.links[p.link].section)) {
            let p = self.pos.clone().unwrap();
            let l = &lane.links[p.link];
            let (a, b) = (lane.nodes[l.start].pos, lane.nodes[l.end].pos);
            let dir = normalize_keep([b[0] - a[0], 0.0, b[2] - a[2]]);
            let mov = ((q.vel[2] * dt) * dir[2] + (dt * 0.0) * dir[1]) + (q.vel[0] * dt) * dir[0];
            if !(0.0 < mov) || mov >= self.lookahead {
                return false;
            }
            let mut tmp = p;
            lane.advance(&mut tmp, mov, &self.route);
            let sec = lane.links[tmp.link].section;
            while !self.front_is(sec) {
                if self.route.len() == 1 {
                    return false;
                }
                self.route.remove(0);
            }
            self.pos = Some(tmp);
            return true;
        }
        self.acc = 0.0;
        let found = match found {
            Some(f) => f,
            None => match lane.nearest(q.pos).0 {
                Some(f) => f,
                None => return false,
            },
        };
        let sec = lane.links[found].section;
        if !self.front_is(sec) {
            if !self.on_left_route(lane, found, rng) {
                return true;
            }
            self.route.clear();
            self.route.push(sec);
            self.fork = false;
            self.changed = true;
        }
        self.pos = Some(lane.position_on(found, q.pos));
        true
    }

    /// `0xa486d0`: one planner update for the car record.
    fn base_update(&mut self, lane: &Lane, car: &CarInput, rng: &mut Rng) {
        if self.route.is_empty() {
            return;
        }
        self.build_query(car, rng);
        self.update_hypotheses(lane, car.pos);
        self.changed = false;
        let old = self.pos.as_ref().map(|p| p.link);
        let mut chosen: Option<Position> = None;
        let mut done = false;
        if !self.hyps.is_empty() {
            let off = self.valid_position(lane).map_or(0.0, |p| self.route_distance(lane, p));
            for pass in 0..2usize {
                if pass == 1 && self.route.len() <= 1 {
                    break;
                }
                let mut best = BIG;
                let mut pick: Option<Position> = None;
                for h in &self.hyps {
                    if self.route.get(pass) != Some(&lane.links[h.link].section) {
                        continue;
                    }
                    let l = &lane.links[h.link];
                    let d = (l.distance + lane.length_at(h.link, h.lateral) * h.along) - off;
                    let d = if 0.0 > d { -0.0 - d } else { d };
                    if best > d {
                        best = d;
                        pick = Some(h.clone());
                    }
                }
                if let Some(h) = pick {
                    if pass == 1 {
                        self.route.remove(0);
                    }
                    self.post_hook(lane, &h, rng);
                    self.acc = 0.0;
                    chosen = Some(h);
                    done = true;
                    break;
                }
            }
            if !done {
                chosen = self.try_weighted(lane, rng);
            }
        }
        if chosen.is_none() && self.update_position(lane, car.dt, rng) {
            // the exe runs the post-hook on the planner position inside 0x52dd90 and hands back a pointer to it
            if let Some(p) = self.pos.clone() {
                self.post_hook(lane, &p, rng);
                chosen = Some(p);
            }
        }
        if let Some(p) = chosen {
            if Some(p.link) != old {
                self.changed = true;
            }
            self.pos = Some(p);
        }
    }

    /// `0x52dcc0`: the SSAI update of a car.
    pub fn update(&mut self, lane: &Lane, car: &CarInput, rng: &mut Rng, replan: Replan) {
        if self.timer == -1000.0 && car.flag_16a0 {
            let s = if 0.0 > car.skill { 0.0 } else if car.skill > 1.0 { 1.0 } else { car.skill };
            self.timer = (replan.skill1 - replan.skill0) * s + replan.skill0;
        }
        if self.timer != -1000.0 {
            self.timer = self.timer - car.dt;
            if !(0.0 < self.timer) {
                self.timer = -1000.0;
                self.replan(lane, car, rng);
            }
        }
        self.base_update(lane, car, rng);
    }

    /// `0xa494a0` (slot 1): first fix of a car at `p`: seeds the hypotheses, keeps the one whose lane height is closest to the car among those on
    /// a section of weight above 1e-5, restarts the route there and extends it. The weights draw from the planner's own generator.
    pub fn init(&mut self, lane: &Lane, p: [f32; 3], own: &mut Rng) {
        self.reseed(lane, p);
        if self.hyps.is_empty() {
            return;
        }
        self.q = Query { pos: p, vel: [0.0; 3], dir_x: 0.0, dir_z: 1.0, flag56: false, skill: 1.0 };
        let chosen = if self.hyps.len() == 1 {
            self.hyps[0].clone()
        } else {
            let mut best = BIG;
            let mut pick: Option<Position> = None;
            for h in self.hyps.clone() {
                if !(self.weight_sec(lane, lane.links[h.link].section, own) > 1.0e-5) {
                    continue;
                }
                let l = &lane.links[h.link];
                let (ys, ye) = (lane.nodes[l.start].pos[1], lane.nodes[l.end].pos[1]);
                let d = ((ye - ys) * h.along + ys) - p[1];
                let d = if 0.0 > d { -0.0 - d } else { d };
                if best > d {
                    best = d;
                    pick = Some(h);
                }
            }
            match pick {
                Some(h) => h,
                None => return,
            }
        };
        self.jump(lane, chosen.clone(), own);
        self.pos = Some(chosen);
        self.changed = false;
    }

    /// `0x52dc40`.
    fn replan(&mut self, lane: &Lane, car: &CarInput, rng: &mut Rng) {
        if let Some(p) = self.valid_position(lane).cloned() {
            self.build_query(car, rng);
            self.jump(lane, p, rng);
        }
    }
}

/// `0x448920`: parameter along `a -> b` (0 at `a`, 1 at `b`) where the segment crosses the plane; `None` when both ends are strictly on the same side.
fn ray_plane(pl: [f32; 4], p0: [f32; 3], p1: [f32; 3]) -> Option<f32> {
    let d0 = ((p0[1] * pl[1] + p0[2] * pl[2]) + p0[0] * pl[0]) + pl[3];
    let d1 = ((p1[1] * pl[1] + p1[2] * pl[2]) + p1[0] * pl[0]) + pl[3];
    if d0 == 0.0 {
        return Some(0.0);
    }
    if d1 == 0.0 {
        return Some(1.0);
    }
    let s0 = if 0.0 > d0 { -1.0f32 } else { 1.0 };
    let s1 = if 0.0 > d1 { -1.0f32 } else { 1.0 };
    if s0 == s1 {
        return None;
    }
    Some(d0 / (d0 - d1))
}

/// `0xa485b0`: the quicksort of the fork candidates, descending by weight (pivot = last element, Hoare-style partition).
fn quicksort(a: &mut [(usize, f32)], lo: i32, hi: i32) {
    let mut lo = lo;
    loop {
        let pivot = a[hi as usize].1;
        let (mut i, mut j) = (lo - 1, hi);
        loop {
            while i < hi {
                i += 1;
                if !(a[i as usize].1 > pivot) {
                    break;
                }
            }
            while j > 0 {
                j -= 1;
                if !(pivot > a[j as usize].1) {
                    break;
                }
            }
            if i >= j {
                break;
            }
            a.swap(i as usize, j as usize);
        }
        a.swap(i as usize, hi as usize);
        if i - 1 > lo {
            quicksort(a, lo, i - 1);
        }
        i += 1;
        if hi <= i {
            break;
        }
        lo = i;
    }
}

/// `0x52e5b0`: how much the planner wants the section for the car. A flagged section (extra byte `+0xe`) weighs 999, a closed one (word 0 <= 1e-4
/// or byte `+0xf`) 0; otherwise 1 + 2.5 times how straight the start of the section is ahead of the car, plus the crowd term (1.6), plus a random
/// part of the section's word 0 (1.0).
fn weight(lane: &Lane, sec: usize, q: &Query, rng: &mut Rng) -> f32 {
    let s = &lane.sections[sec];
    let (v1, e4, e8) = (f32::from_bits(s.extra[0]), f32::from_bits(s.extra[1]), f32::from_bits(s.extra[2]));
    let b = s.extra[3].to_le_bytes();
    let (flag1, flag2, closed) = (b[0] != 0, b[2] != 0, b[3] != 0);
    if q.flag56 {
        let mut l = s.first;
        loop {
            let ni = lane.links[l].start;
            if ni != 0 && lane.nodes[ni].extra0 != 0 {
                return 999.0;
            }
            if l == s.last {
                break;
            }
            match lane.links[l].next.first() {
                Some(&n) => l = n,
                None => break,
            }
        }
    }
    if !(v1 > 1.0e-4) || closed {
        return 0.0;
    }
    if flag2 {
        return 999.0;
    }
    let mut w = 1.0f32;
    let first = &lane.links[s.first];
    let (a, e) = (lane.nodes[first.start].pos, lane.nodes[first.end].pos);
    let dn = normalize_zero([e[0] - a[0], e[1] - a[1], e[2] - a[2]]);
    let tx = (a[0] + dn[0] * 10.0) - q.pos[0];
    let tz = (a[2] + dn[2] * 10.0) - q.pos[2];
    let t = normalize_zero([tx, 0.0, tz]);
    let d = normalize_zero([q.dir_x, 0.0, q.dir_z]);
    let mut dot = (d[2] * t[2] + d[1] * t[1]) + t[0] * d[0];
    if -1.0 > dot {
        dot = -1.0;
    } else if dot > 1.0 {
        dot = 1.0;
    }
    let ang = ((dot as f64).acos() * f32::from_bits(0x3ea2_f983) as f64) as f32;
    w = (1.0 - ang) * 2.5 + w;
    if flag1 && !(e4 == 0.0 && e8 == 0.0) {
        let p = (e8 - e4) * q.skill + e4;
        if !(p < rng.float(1.0)) {
            w = 0.75 + w;
        }
    }
    w = (8.0f32 * 0.2f32) + w;
    rng.float(1.0) * v1 + w
}
