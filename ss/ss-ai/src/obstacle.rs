//! Obstacle code of the follower (`SSAI::cFollowCloseRacingLine`, docs/44 section 4): the other cars as boxes, a 10 x 15 grid of the lane ahead
//! (`0x529000`, at follower `+0x10b0`), the free lanes, the side to pass on, the predicted samples moved around the first car in the way
//! (`0x520a30`), and the yield to the AI players ahead (`0x521c50`).
//!
//! * `records` is `0x529530`: one oriented box per neighbouring body (the body's local `getAabb` grown by half the own car's diagonal; the box
//!   centre is the body origin plus the unrotated centre of the local box, as the exe computes it). `nearby` is the 100 m filter of `0x4bd680`.
//! * `sweep` is `0x578450`: where a segment from `p` along `d` first meets a box (`MISS` when it does not).
//! * `Grid::update` is `0x529000`: ten rows of 10 m, fifteen columns across the lane, each cell the first box a segment of the column meets.
//!   `free_lanes` is `0x5292e0`, `cell` is `0x528cb0`, `pass` is `0x528d10`.
//! * `Follower::collect` is `0x520f20` (see `racing.rs`); `pick_rivals`, `insert_candidate` and `yield_lookahead` are `0x520b50`, `0x520cb0` and `0x521c50`.
//!
//! The exe keeps pointers to the box records in the grid cells, in the dead stack frame of `0x520f20`; the cells hold the body identifiers here,
//! and a pass that finds no neighbour clears them as `0x528c80` does. The curvature test at the head of `0x521c50` (`0x5203e0`, an angle over
//! 60 m against 0.5) cannot fail: an angle is at most pi.
//! `0x520b50` and `0x521c50` index the array of AI players by the position in the selection list (`players[j]`, `players[k]` for `k < n`), as the code does.
#![allow(clippy::manual_clamp, clippy::needless_range_loop)]

use crate::lane::{Lane, Position};

pub const MISS: f32 = f32::from_bits(0x72e3_3123);
pub const ROWS: usize = 10;
pub const COLS: usize = 15;
const LAT0: f32 = 0.033_333_335;
const LAT_STEP: f32 = 0.066_666_67;
const LAT_HI0: f32 = 0.966_666_64;
const ROW_M: f32 = 10.0;
const NEIGHBOUR_M: f32 = 100.0;
const RIVAL_AHEAD_M: f32 = 25.0;
const RIVAL_MAX: usize = 3;
const RIVAL_HALF_M: f32 = 2.5;
const MIN_WIDTH_M: f32 = 10.0;
const LANE_FRACTION: f32 = 0.9;

/// An oriented box: centre, three axes (columns of the body rotation) and half extents (`0x578450` layout: centre `+0`, axes `+0x10/+0x20/+0x30`,
/// extents `+0x40`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Obb {
    pub center: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub half: [f32; 3],
}

/// A rigid body as the neighbour code reads it: the body origin (`+0x110`), the rotation columns (`+0xe0`), the local box of its shape.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Body {
    pub id: u32,
    pub pos: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// A record of the neighbour list (0x54 bytes).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Neighbour {
    pub obb: Obb,
    pub id: u32,
}

/// An element of the follower's list at `+0x17e0` (0x58 bytes): the box, the identifier and the side (`high`: pass on the high lateral side).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Listed {
    pub obb: Obb,
    pub id: u32,
    pub high: bool,
}

/// What an AI player's blackboard entry gives the yield: `+0x70` (distance covered) and `+0x54` (the desired offset it published).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rival {
    pub progress: f32,
    pub desired: f32,
}

/// The surroundings of a car for one update.
#[derive(Debug, Clone, Copy, Default)]
pub struct Around<'a> {
    /// The other bodies of the world (the car itself excluded).
    pub bodies: &'a [Body],
    /// The AI players by index, `None` for a missing entry.
    pub rivals: &'a [Option<Rival>],
    /// The index of the car among the AI players (`owner+0x1c`).
    pub index: usize,
}

pub fn within_range(car: [f32; 3], body: [f32; 3]) -> bool {
    let (dz, dy, dx) = (body[2] - car[2], body[1] - car[1], body[0] - car[0]);
    NEIGHBOUR_M * NEIGHBOUR_M > (dz * dz + dy * dy) + dx * dx
}

/// `0x529530`.
pub fn records(bodies: &[&Body], margin: f32) -> Vec<Neighbour> {
    bodies
        .iter()
        .map(|b| {
            let half = [(b.max[0] - b.min[0]) * 0.5 + margin, (b.max[1] - b.min[1]) * 0.5 + margin, (b.max[2] - b.min[2]) * 0.5 + margin];
            let mid = [(b.max[0] + b.min[0]) * 0.5, (b.max[1] + b.min[1]) * 0.5, (b.max[2] + b.min[2]) * 0.5];
            let center = [b.pos[0] + mid[0], b.pos[1] + mid[1], b.pos[2] + mid[2]];
            Neighbour { obb: Obb { center, axes: b.axes, half }, id: b.id }
        })
        .collect()
}

/// `0x578450`: the parameter in `[0, 1]` where the segment from `p` along `d` first meets the box, 0 when `p` is inside, `MISS` otherwise.
pub fn sweep(b: &Obb, p: [f32; 3], d: [f32; 3]) -> f32 {
    let v = [p[0] - b.center[0], p[1] - b.center[1], p[2] - b.center[2]];
    let abs = |x: f32| if 0.0 > x { -0.0 - x } else { x };
    let inside = (0..3).all(|k| {
        let a = b.axes[k];
        abs((a[1] * v[1] + a[2] * v[2]) + a[0] * v[0]) <= b.half[k]
    });
    if inside {
        return 0.0;
    }
    let e = [d[0] + v[0], d[1] + v[1], d[2] + v[2]];
    for k in 0..3 {
        let row = b.axes[k];
        let dd = (d[0] * row[0] + d[1] * row[1]) + d[2] * row[2];
        let r = if dd > 0.0 { [-0.0 - row[0], -0.0 - row[1], -0.0 - row[2]] } else { row };
        let h = -0.0 - b.half[k];
        let s0 = ((r[2] * v[2] + r[1] * v[1]) + r[0] * v[0]) + h;
        let s1 = ((e[2] * r[2] + e[1] * r[1]) + e[0] * r[0]) + h;
        let t = if s0 == 0.0 {
            0.0
        } else if s1 == 0.0 {
            1.0
        } else {
            let sign = |x: f32| if 0.0 > x { -1.0f32 } else { 1.0 };
            if sign(s0) == sign(s1) {
                continue;
            }
            let t = s0 / (s0 - s1);
            if t < 0.0 {
                continue;
            }
            t
        };
        let x = d[0] * t + v[0];
        let z = d[2] * t + v[2];
        let y = d[1] * t + v[1];
        let others_inside = (0..3).filter(|&j| j != k).all(|j| {
            let a = b.axes[j];
            abs((a[2] * z + a[0] * x) + y * a[1]) <= b.half[j] + f32::from_bits(0x3586_37bd)
        });
        if !others_inside {
            continue;
        }
        return if t > 1.0 { MISS } else { t };
    }
    MISS
}

/// The grid at follower `+0x10b0`: `ROWS` rows of 10 m ahead of the planner position, `COLS` columns across the lane.
#[derive(Debug, Clone)]
pub struct Grid {
    cells: Vec<Option<u32>>,
    /// Byte `+0x708`: every cell of the last pass held a box (or no pass has run).
    full: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Grid { cells: vec![None; ROWS * COLS], full: true }
    }
}

impl Grid {
    /// A grid with the given cells (row-major, `ROWS * COLS`), as the golden vectors fix them.
    pub fn with_cells(cells: Vec<Option<u32>>, full: bool) -> Grid {
        assert_eq!(cells.len(), ROWS * COLS);
        Grid { cells, full }
    }

    pub fn is_full(&self) -> bool {
        self.full
    }

    /// `0x528c80`: no neighbour, no pass: forget the cells unless the last pass was full.
    pub fn clear(&mut self) {
        if !self.full {
            self.cells.iter_mut().for_each(|c| *c = None);
            self.full = true;
        }
    }

    pub fn cell_at(&self, row: usize, col: usize) -> Option<u32> {
        self.cells[row * COLS + col]
    }

    /// `0x529000`: rebuilds the cells from the boxes along the route from `nav`.
    pub fn update(&mut self, lane: &Lane, route: &[usize], recs: &[Neighbour], nav: &Position) {
        if recs.is_empty() {
            self.clear();
            return;
        }
        self.full = true;
        let mut q = nav.clone();
        let mut pts = [[0.0f32; 3]; COLS];
        let mut lat = LAT0;
        for p in pts.iter_mut() {
            *p = lane.world(&Position { link: q.link, lateral: lat, along: q.along });
            lat += LAT_STEP;
        }
        for row in 0..ROWS {
            lane.advance(&mut q, ROW_M, route);
            let mut lat = LAT0;
            for c in 0..COLS {
                let w = lane.world(&Position { link: q.link, lateral: lat, along: q.along });
                let delta = [w[0] - pts[c][0], w[1] - pts[c][1], w[2] - pts[c][2]];
                let hit = recs.iter().find(|r| {
                    let t = sweep(&r.obb, pts[c], delta);
                    !(0.0 > t) && !(t > 1.0) && t != MISS
                });
                self.cells[row * COLS + c] = hit.map(|r| r.id);
                self.full = self.full && hit.is_some();
                pts[c] = w;
                lat += LAT_STEP;
            }
        }
    }

    /// `0x5292e0`: the lateral coordinates of the columns no cell of any row holds a box in (all of them when the last pass was full).
    pub fn free_lanes(&self) -> Vec<f32> {
        let free = |c: usize| self.full || (0..ROWS).all(|r| self.cells[r * COLS + c].is_none());
        let mut out = Vec::new();
        let mut lat = LAT0;
        for c in 0..COLS {
            if free(c) {
                out.push(lat);
            }
            lat += LAT_STEP;
        }
        out
    }

    /// `0x528cb0`: the box in the cell `along` metres ahead at lateral coordinate `lat`.
    pub fn cell(&self, along: f32, lat: f32) -> Option<u32> {
        let row = (along * 0.1) as i32;
        if row as u32 > 9 {
            return None;
        }
        let col = if lat >= 1.0 {
            14
        } else if 0.0 < lat {
            (lat * 15.0) as i32
        } else {
            0
        };
        self.cells[(row as usize) * COLS + col as usize]
    }

    /// `0x528d10`: the lateral coordinate to pass the box `id` at, on the high side (`mode == 1`: the largest free coordinate beside it) or the
    /// low side (the smallest), over the rows the box occupies.
    pub fn pass(&self, id: u32, mode: u32) -> f32 {
        let mut best = if mode == 1 { 0.0 } else { 1.0 };
        for row in 0..ROWS {
            let mut found = false;
            if mode == 1 {
                let (mut cand, mut lat) = (0.0f32, LAT_HI0);
                for c in (0..COLS).rev() {
                    match self.cells[row * COLS + c] {
                        None => {
                            if !found {
                                cand = lat;
                            }
                        }
                        Some(x) => {
                            if !found {
                                found = x == id;
                            }
                        }
                    }
                    lat -= LAT_STEP;
                }
                if found && cand > best {
                    best = cand;
                }
            } else {
                let (mut cand, mut lat) = (1.0f32, LAT0);
                for c in 0..COLS {
                    match self.cells[row * COLS + c] {
                        None => {
                            if !found {
                                cand = lat;
                            }
                        }
                        Some(x) => {
                            if !found {
                                found = x == id;
                            }
                        }
                    }
                    lat += LAT_STEP;
                }
                if found && best > cand {
                    best = cand;
                }
            }
        }
        best
    }
}

/// `0x520b50`: the indices of the players other than the car (`own_index`) ahead of it by less than 25 m, at most three, by increasing progress.
/// The insert position is the first `j < len` with `players[j].progress` above the new one (the exe compares the players array, not the
/// selection; a missing player reads as progress 0).
pub fn pick_rivals(players: &[Option<Rival>], own_index: usize, travelled: f32) -> Vec<usize> {
    let progress = |j: usize| players.get(j).copied().flatten().map_or(0.0, |q| q.progress);
    let mut out: Vec<usize> = Vec::new();
    for i in 0..8 {
        let Some(Some(p)) = players.get(i) else { continue };
        if i == own_index {
            continue;
        }
        let delta = p.progress - travelled;
        if delta < 0.0 || !(RIVAL_AHEAD_M > delta) {
            continue;
        }
        match (0..out.len()).find(|&j| progress(j) > p.progress) {
            Some(j) if out.len() < 8 => out.insert(j, i),
            Some(_) => {}
            None => out.push(i),
        }
    }
    out.truncate(RIVAL_MAX);
    out
}

/// `0x520cb0`: puts `x` in the list sorted by decreasing distance to `desired`, so that the last element is the nearest.
pub fn insert_candidate(list: &mut Vec<f32>, x: f32, desired: f32) {
    let abs = |v: f32| f32::from_bits(v.to_bits() & 0x7fff_ffff);
    let key = abs(x - desired);
    match list.iter().position(|&c| key > abs(c - desired)) {
        Some(i) if list.len() < 16 => list.insert(i, x),
        Some(_) => {}
        None => list.push(x),
    }
}

/// `0x521c50`: the look-ahead offset moved to the free lateral position nearest to `desired` among the edges of the bands (2.5 m each side of the
/// desired offset of the players ahead), within 0.9 of the lane on each side of the racing line.
pub fn yield_lookahead(lane: &Lane, cp: &Position, human: bool, travelled: f32, desired: f32, lookahead: f32, around: &Around) -> f32 {
    if human {
        return lookahead;
    }
    let l = &lane.links[cp.link];
    let (we, ws) = (lane.nodes[l.end].width, lane.nodes[l.start].width);
    if MIN_WIDTH_M > (we - ws) * cp.along + ws {
        return lookahead;
    }
    let picked = pick_rivals(around.rivals, around.index, travelled);
    if picked.is_empty() {
        return lookahead;
    }
    let mut bands: Vec<(f32, f32)> = (0..picked.len())
        .map(|k| {
            let x = around.rivals.get(k).copied().flatten().map_or(0.0, |r| r.desired);
            (x - RIVAL_HALF_M, x + RIVAL_HALF_M)
        })
        .collect();
    let (lo_e, lo_s) = (lane.line_bounds(l.end).0, lane.line_bounds(l.start).0);
    let lo_lim = ((lo_e - lo_s) * cp.along + lo_s) * LANE_FRACTION;
    let (hi_e, hi_s) = (lane.line_bounds(l.end).1, lane.line_bounds(l.start).1);
    let hi_lim = ((hi_e - hi_s) * cp.along + hi_s) * LANE_FRACTION;
    let mut cands = vec![lookahead];
    let mut x = lookahead;
    while let Some(c) = cands.pop() {
        x = c;
        let Some(i) = bands.iter().position(|&(lo, hi)| x > lo && hi > x) else { break };
        let (lo, hi) = bands.remove(i);
        for edge in [hi, lo] {
            if !(edge < lo_lim) && !(hi_lim < edge) {
                insert_candidate(&mut cands, edge, desired);
            }
        }
    }
    if lo_lim > x {
        lo_lim
    } else if x > hi_lim {
        hi_lim
    } else {
        x
    }
}

