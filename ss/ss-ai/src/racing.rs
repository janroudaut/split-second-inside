//! `SSAI::cFollowCloseRacingLine` (vtable `0xbc17b4`): the predicted path of an AI car and the aim point, destination speed and lateral offset
//! it produces (docs/44 section 3). The update `0x522510` rebuilds, when the car has passed the first predicted point or is more than
//! `sqrt(18)` m from it, three tables from the navigator position of the car:
//!
//! 1. `0x5214d0`: ten samples of the racing line 10 m apart (the lateral offset moves from the car's own offset to `lookahead` over the
//!    first 30 m), directions smoothed over three samples, the last one repeated: 12 samples;
//! 2. `0x521b10`: nine uniform cubic B-spline segments over four consecutive samples;
//! 3. `0x520590`: the spline evaluated at steps of `0.01 * segments`, keeping a point only when it is 3 m from the last kept one: up to 25
//!    entries of 40 bytes (position, direction, speed, time), then `0x51ffc0` (directions, speeds from the turn angle, times) and
//!    `0x520100` (braking pass).
//!
//! The aim point (`0x51fee0`) is entry 4 plus its direction times the skill curve `DirectionFactorVsSkill`; the destination speed (`0x5204c0`)
//! is the speed of entry 4 times `IdealSpeedMultiplierVsSkill`. Not transcribed: the obstacle avoidance (`0x520f20`, `0x520a30`,
//! `0x521c50`, the lane manager `0x529xxx`), the route planner and the consumers of the lane records of the statistics.
//!
//! Speeds are miles per hour, distances metres; the constants `0.446944445` and `2.2374146` convert between mph and m/s.
#![allow(clippy::manual_clamp, clippy::assign_op_pattern)]

use crate::lane::{Lane, Position};
use crate::obstacle::{records, within_range, yield_lookahead, Around, Body, Grid, Listed, COLS};
use crate::Curve;

pub const PATH_LEN: usize = 25;
const MPH_TO_MPS: f32 = 0.446_944_45;
const MPS_TO_MPH: f32 = 2.237_414_6;

/// One predicted point (40 bytes in the exe).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Entry {
    pub pos: [f32; 3],
    pub delta: [f32; 3],
    pub speed: f32,
    pub time: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct Sample {
    pos: [f32; 3],
    delta: [f32; 3],
}

#[derive(Debug, Clone, Copy, Default)]
struct Segment {
    p: [[f32; 3]; 4],
    t0: f32,
    len: f32,
}

/// The two globals the look-ahead reads (`0x791a10`, `0x791be0`): the tweak `RaceSetupOverlay/AI/Distance to keep the lane at the start of the
/// race` (0 until set) and the race setup's `Game Mode/Type`. While the car has covered less than the distance and the mode is 0 or 1 the
/// look-ahead is the context's desired offset itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartLane {
    pub distance: f32,
    pub mode: u32,
}

impl Default for StartLane {
    fn default() -> Self {
        StartLane { distance: 0.0, mode: 2 }
    }
}

/// The input record of the car (`cAIPlayerInput`) fields the follower reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct CarState {
    /// +0x08.
    pub pos: [f32; 3],
    /// +0x38, +0x3c, +0x40: heading (the y word is read by the move test).
    pub heading: [f32; 3],
    /// +0x15f8, mph.
    pub speed: f32,
    /// +0x1618, `[0, 1]`.
    pub skill: f32,
    /// +0x160c, mph.
    pub speed_limit: f32,
    /// +0x1608: distance covered (metres along the track).
    pub travelled: f32,
    pub start: StartLane,
    /// +0x169e: a human's car.
    pub human: bool,
    /// +0x169f.
    pub flag_169f: bool,
    /// The car's own box in its frame, x and z (min, max): +0x1660 / +0x1670 and +0x1668 / +0x1678.
    pub box_x: [f32; 2],
    pub box_z: [f32; 2],
}

/// Parameters of the static object `0xd726a0` (constructor `0x51f4e0`).
#[derive(Debug, Clone)]
pub struct FollowParams {
    pub direction_factor: Curve,
    pub ideal_speed: Curve,
    pub yield_distance: f32,
    pub yield_distance_obstacles: f32,
    pub braking: f32,
    /// `0xd72808`: index of the predicted point whose direction and speed are used.
    pub target_index: usize,
    /// `0xd7280c`: the entry used when the car is off the track.
    pub off_track_index: usize,
}

impl Default for FollowParams {
    fn default() -> Self {
        FollowParams {
            direction_factor: Curve::new(vec![5.0, 10.0, 20.0, 30.0, 40.0, 40.0], 1.0, 1.0),
            ideal_speed: Curve::new(vec![1.5, 1.275, 1.1, 1.0, 1.0], 1.0, 1.0),
            yield_distance: 30.0,
            yield_distance_obstacles: 17.5,
            braking: 15.0,
            target_index: 4,
            off_track_index: 15,
        }
    }
}

/// `Max Speed for Turn Radius of 20 / 40 / 60 meters` of the car (mph), the defaults of `0x51fd8b` when the car has no per-car info.
#[derive(Debug, Clone, Copy)]
pub struct TurnSpeeds(pub [f32; 3]);

impl Default for TurnSpeeds {
    fn default() -> Self {
        TurnSpeeds([50.0, 100.0, 150.0])
    }
}

/// What the difficulty block gives the look-ahead (`0x5227e0`): the maximum distance to the racing line as a fraction of the width, at
/// skill 0 and skill 1 (`+0xf8`, `+0xfc`).
#[derive(Debug, Clone, Copy, Default)]
pub struct LineBand {
    pub skill0: f32,
    pub skill1: f32,
}

#[derive(Debug, Clone)]
pub struct Follower {
    pub path: [Entry; PATH_LEN],
    samples: Vec<Sample>,
    segments: Vec<Segment>,
    /// `this+0x18`: lateral offset from the racing line, metres, the predicted points converge to.
    pub lookahead: f32,
    /// `this+0x17d0`: the lateral offset the obstacle pass chose, `-1000` for none.
    obstacle_offset: f32,
    /// `this+0x10b0`: the lane grid, and `this+0x17e0`: the boxes of the last pass with the side to pass them on.
    pub grid: Grid,
    pub listed: Vec<Listed>,
    /// Rebuilds since the creation (diagnostics).
    pub rebuilds: u32,
}

impl Default for Follower {
    fn default() -> Self {
        Follower { path: [Entry::default(); PATH_LEN], samples: Vec::new(), segments: Vec::new(), lookahead: 0.0, obstacle_offset: 0.0, grid: Grid::default(), listed: Vec::new(), rebuilds: 0 }
    }
}

/// Output record (`cAIPlayerOutput` fields +4 .. +0xc, +0x14, +0x9c).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Target {
    pub aim: [f32; 3],
    pub speed: f32,
    pub lookahead: f32,
}

/// Unit vector; the sum of squares is `(x^2 + y^2) + z^2` as the x87 code of `0x520590` and `0x51ffc0` adds them.
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    if len == 0.0 {
        return v;
    }
    let inv = 1.0 / len;
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Same with the order `(x^2 + z^2) + y^2` of the sample smoothing of `0x5214d0`.
fn normalize_xzy(v: [f32; 3]) -> [f32; 3] {
    let len = ((v[0] * v[0] + v[2] * v[2]) + v[1] * v[1]).sqrt();
    if len == 0.0 {
        return v;
    }
    let inv = 1.0 / len;
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    ((dy * dy + dz * dz) + dx * dx).sqrt()
}

/// `0x527fe0`: the speed a car may have one `dist` metres before a point where it must have `a` (mph), braking at `decel` m/s^2.
pub fn brake_back(a: f32, decel: f32, dist: f32) -> f32 {
    let ak = a * MPH_TO_MPS;
    let d = ak * ak - decel * dist * 2.0;
    if 0.0 > d {
        return a;
    }
    let s = d.sqrt();
    let t = (ak - s) / decel;
    let t = if 0.0 <= t { t } else { -0.0 - t };
    (ak + t * decel) * MPS_TO_MPH
}

/// `0x528070`: the speed for a turn radius, interpolated between the speeds at 20, 40 and 60 m, kept in [30, 180] mph.
pub fn speed_for_radius(radius: f32, s: [f32; 3]) -> f32 {
    let (x, a, b) = if radius >= 40.0 { (radius - 40.0, s[1], s[2]) } else { (radius - 20.0, s[0], s[1]) };
    let v = x * 0.05 * (b - a) + a;
    if 30.0 > v { 30.0 } else if v > 180.0 { 180.0 } else { v }
}

impl Follower {
    /// `this+0x17d0`.
    pub fn obstacle_offset(&self) -> f32 {
        self.obstacle_offset
    }

    /// `0x5227e0`: the lateral offset from the racing line the predicted points converge to; `desired` is the driving context's offset
    /// `ctx+0x6c` (`Lane::desired_offset`).
    pub fn compute_lookahead(&mut self, lane: &Lane, cp: &Position, car: &CarState, band: LineBand, desired: f32, around: &Around) {
        if self.obstacle_offset != -1000.0 {
            self.lookahead = self.obstacle_offset;
            return;
        }
        let off = lane.offset_m(cp);
        let value = if car.start.distance > car.travelled && car.start.mode < 2 {
            desired
        } else {
            let s2 = car.skill * car.skill;
            let m = (band.skill0 - band.skill1) * (1.0 - s2) + band.skill1;
            let l = &lane.links[cp.link];
            let (we, ws) = (lane.nodes[l.end].width, lane.nodes[l.start].width);
            let w = (we - ws) * cp.along + ws;
            let v = w * m * 0.5;
            let lo = -0.0 - v;
            let c = if lo > off { lo } else if off > v { v } else { off };
            (desired - off) + c
        };
        self.lookahead = yield_lookahead(lane, cp, car.human, car.travelled, desired, value, around);
    }

    /// `0x5214d0`, `0x521b10`, `0x520590`, `0x51ffc0`, `0x520100`: the whole rebuild from the navigator position `cp`.
    #[allow(clippy::too_many_arguments)]
    fn rebuild(&mut self, lane: &Lane, route: &[usize], cp: &Position, car: &CarState, p: &FollowParams, turn: TurnSpeeds, around: &Around) {
        self.collect(lane, route, cp, car, around);
        self.rebuilds += 1;
        let off = lane.offset_m(cp);
        self.build_samples(lane, route, cp, car, p, off);
        self.build_segments();
        self.evaluate(car);
        self.times_and_speeds(car, turn);
        self.brake_pass(car, p);
    }

    /// `0x5214d0`.
    fn build_samples(&mut self, lane: &Lane, route: &[usize], cp: &Position, car: &CarState, p: &FollowParams, off: f32) {
        let yield_d = if car.flag_169f { p.yield_distance_obstacles } else { p.yield_distance };
        let p0 = lane.world(cp);
        let h = normalize([car.heading[0], 0.0, car.heading[2]]);
        let s = &mut self.samples;
        s.clear();
        let first = Sample { pos: p0, delta: h };
        s.extend([first, first, first]);
        let mut q = cp.clone();
        let mut acc = 0.0f32;
        for _ in 0..7 {
            lane.advance(&mut q, 10.0, route);
            acc += 10.0;
            let gain = if yield_d > acc {
                let r = acc / yield_d;
                let r = if 0.0 > r { 1.0 } else if r > 1.0 { 1.0 } else { r };
                (self.lookahead - off) * r + off
            } else {
                self.lookahead
            };
            lane.set_offset(&mut q, 1.0, gain);
            avoid(&self.grid, &self.listed, lane, acc, &mut q);
            s.push(Sample { pos: lane.world(&q), delta: h });
        }
        let n = s.len();
        for i in 1..n - 1 {
            let d1 = normalize_xzy(sub3(s[i].pos, s[i - 1].pos));
            let d2 = normalize_xzy(sub3(s[i + 1].pos, s[i].pos));
            let avg = [(d2[0] + d1[0]) * 0.5, (d2[1] + d1[1]) * 0.5, (d2[2] + d1[2]) * 0.5];
            s[i].delta = normalize_xzy(avg);
        }
        let mut last = s[n - 1];
        last.delta = normalize(sub3(s[n - 1].pos, s[n - 2].pos));
        s[n - 1] = last;
        s.push(last);
        s.push(last);
    }

    /// `0x521b10`.
    fn build_segments(&mut self) {
        let s = &self.samples;
        self.segments.clear();
        for j in 0..s.len().saturating_sub(3) {
            self.segments.push(Segment { p: [s[j].pos, s[j + 1].pos, s[j + 2].pos, s[j + 3].pos], t0: 0.0, len: 1.0 });
        }
    }

    /// `0x520590`.
    fn evaluate(&mut self, car: &CarState) {
        let b0 = &mut self.path[0];
        b0.pos = car.pos;
        b0.speed = car.speed;
        b0.delta = normalize([car.heading[0], 0.0, car.heading[2]]);
        let count = self.segments.len();
        let cf = count as f32;
        if cf <= 0.0 {
            return;
        }
        let step = cf * 0.01;
        let mut u = 0.0f32;
        let mut last = car.pos;
        let mut k = 1usize;
        loop {
            if k >= PATH_LEN {
                break;
            }
            u += step;
            let idx = u as i32;
            let frac = u - idx as f32;
            if idx as usize >= count {
                // past the last segment the slot being filled gets the end of the last segment and its direction, without being kept
                let sg = &self.segments[idx as usize - 1];
                self.path[k].pos = sg.p[3];
                self.path[k].delta = normalize(sub3(sg.p[3], sg.p[0]));
            } else {
                let sg = &self.segments[idx as usize];
                let s = (frac - sg.t0) / sg.len;
                let s2 = s * s;
                let s3 = s2 * s;
                let (a3, a6) = (s2 * 3.0, s2 * 6.0);
                let s3x3 = s3 * 3.0;
                let b0 = ((a3 - s3) - s * 3.0 + 1.0) * 0.166_666_67;
                let b2 = (((a3 - s3x3) + s * 3.0) + 1.0) * 0.166_666_67;
                let b1 = ((s3x3 - a6) + 4.0) * 0.166_666_67;
                let b3 = s3 * 0.166_666_67;
                let mut pos = [0.0f32; 3];
                for c in 0..3 {
                    pos[c] = ((b0 * sg.p[0][c] + b1 * sg.p[1][c]) + b2 * sg.p[2][c]) + b3 * sg.p[3][c];
                }
                let (dx, dy, dz) = (pos[0] - last[0], pos[1] - last[1], pos[2] - last[2]);
                if (dx * dx + dz * dz) + dy * dy >= 9.0 {
                    self.path[k].pos = pos;
                    k += 1;
                    last = pos;
                }
            }
            if !(cf > u) {
                break;
            }
        }
    }

    /// `0x51ffc0`, with `0x51fca0` for the speeds.
    fn times_and_speeds(&mut self, car: &CarState, turn: TurnSpeeds) {
        let v = if 60.0 > car.speed { 60.0 } else { car.speed };
        for k in 0..PATH_LEN - 1 {
            let (a, b) = (self.path[k], self.path[k + 1]);
            let mut d = [b.pos[0] - a.pos[0], 0.0, b.pos[2] - a.pos[2]];
            let len = (d[2] * d[2] + (d[1] * d[1] + d[0] * d[0])).sqrt();
            if len != 0.0 {
                let inv = 1.0 / len;
                d = [d[0] * inv, d[1] * inv, d[2] * inv];
            }
            self.path[k + 1].delta = d;
            let speed = self.turn_speed(k, car, turn);
            self.path[k + 1].speed = speed;
            let (b, a) = (self.path[k + 1], self.path[k]);
            let dd = dist3(b.pos, a.pos);
            self.path[k + 1].time = dd / v + a.time;
        }
    }

    /// `0x51fca0` for the segment from entry `k` to entry `k + 1`.
    fn turn_speed(&self, k: usize, car: &CarState, turn: TurnSpeeds) -> f32 {
        let (a, b) = (&self.path[k + 1], &self.path[k]);
        let dot = a.delta[1] * b.delta[1] + a.delta[2] * b.delta[2] + b.delta[0] * a.delta[0];
        let dot = if 0.0 > dot { 0.0 } else if dot > 1.0 { 1.0 } else { dot };
        let angle = (dot as f64).acos() as f32;
        let v = if 0.017_453_292 > angle {
            car.speed_limit
        } else {
            let chord = dist3(a.pos, b.pos);
            let radius = (chord as f64 / (angle as f64).sin()) as f32;
            speed_for_radius(radius, turn.0)
        };
        if 60.0 > v { 60.0 } else if v > car.speed_limit { car.speed_limit } else { v }
    }

    /// `0x520100`.
    fn brake_pass(&mut self, car: &CarState, p: &FollowParams) {
        for ebx in 0..20usize {
            if ebx < 1 {
                continue;
            }
            if car.speed_limit > self.path[ebx + 1].speed {
                let mut esi = ebx;
                loop {
                    let v = brake_back(self.path[esi + 1].speed, p.braking, 3.0);
                    if self.path[esi].speed > v {
                        self.path[esi].speed = v;
                    }
                    if esi == 1 {
                        break;
                    }
                    esi -= 1;
                }
            }
        }
    }

    /// `0x522510`: the target of the car for this update. `cp` is the navigator position of the car (`None` when it is not on the track).
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, lane: &Lane, route: &[usize], cp: Option<&Position>, car: &CarState, p: &FollowParams, turn: TurnSpeeds, band: LineBand, desired: f32, around: &Around) -> Target {
        if let Some(cp) = cp {
            self.compute_lookahead(lane, cp, car, band, desired, around);
        }
        let Some(cp) = cp else { return Target { aim: [1.0; 3], speed: 0.0, lookahead: self.lookahead } };
        let b1 = self.path[1].pos;
        let (dx, dy, dz) = (b1[0] - car.pos[0], b1[1] - car.pos[1], b1[2] - car.pos[2]);
        let dot = (car.heading[2] * dz + car.heading[1] * dy) + car.heading[0] * dx;
        let rebuild = 0.0 > dot || (dz * dz + dy * dy) + dx * dx > 18.0;
        if rebuild {
            self.rebuild(lane, route, cp, car, p, turn, around);
        }
        Target { aim: self.aim_point(cp, car, p), speed: self.dest_speed(car, p), lookahead: self.lookahead }
    }

    /// `0x520f20`: the boxes of the bodies within 100 m, the grid of the lane ahead, and the lateral offset of the nearest free lane.
    fn collect(&mut self, lane: &Lane, route: &[usize], cp: &Position, car: &CarState, around: &Around) {
        let near: Vec<&Body> = around.bodies.iter().filter(|b| within_range(car.pos, b.pos)).collect();
        self.listed.retain(|e| near.iter().any(|b| b.id == e.id));
        self.obstacle_offset = -1000.0;
        if near.is_empty() || car.human {
            self.grid.clear();
            return;
        }
        let (hx, hz) = ((car.box_x[1] - car.box_x[0]) * 0.5, (car.box_z[1] - car.box_z[0]) * 0.5);
        let margin = (((hx * hx) + (hz * hz)) as f64).sqrt() as f32;
        let recs = records(&near, margin);
        self.grid.update(lane, route, &recs, cp);
        let free = self.grid.free_lanes();
        if free.is_empty() || free.len() == COLS {
            return;
        }
        let (mut best_d, mut best) = (f32::from_bits(0x7f7f_ffff), cp.lateral);
        for &v in &free {
            let d = (cp.lateral - v).abs();
            if best_d > d {
                best_d = d;
                best = v;
            }
        }
        let l = &lane.links[cp.link];
        let (we, ws) = (lane.nodes[l.end].width, lane.nodes[l.start].width);
        let w = (we - ws) * cp.along + ws;
        self.obstacle_offset = (w * 0.5) * (best - 0.5);
        self.listed.clear();
        for r in &recs {
            let c = r.obb.center;
            let x = lane.locate_point(c).map_or(0.5, |k| lane.lateral(k, c));
            self.listed.push(Listed { obb: r.obb, id: r.id, high: best > x });
        }
    }

    /// `0x51fee0`.
    pub fn aim_point(&self, cp: &Position, car: &CarState, p: &FollowParams) -> [f32; 3] {
        let inside = (0.0..=1.0).contains(&cp.lateral) || car.human;
        if inside {
            let k = p.direction_factor.eval(car.skill);
            let e = &self.path[p.target_index];
            [e.pos[0] + e.delta[0] * k, e.pos[1] + e.delta[1] * k, e.pos[2] + e.delta[2] * k]
        } else {
            self.path[p.off_track_index].pos
        }
    }

    /// `0x5204c0`.
    pub fn dest_speed(&self, car: &CarState, p: &FollowParams) -> f32 {
        p.ideal_speed.eval(car.skill) * self.path[p.target_index].speed
    }
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}


/// `0x520a30`: the predicted sample `along` metres ahead moves to the side of the first box in its grid cell.
fn avoid(grid: &Grid, listed: &[Listed], lane: &Lane, along: f32, q: &mut Position) {
    let Some(id) = grid.cell(along, q.lateral) else { return };
    let mode = listed.iter().find(|e| e.id == id).map_or(1, |e| e.high as u32);
    let to = Position { link: q.link, lateral: grid.pass(id, mode), along: q.along };
    lane.set_offset(q, 1.0, lane.offset_m(&to));
}
